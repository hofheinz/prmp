//! Remote controls connected to the player itself (0.8.27): a Bluetooth
//! remote, or a USB one, that Linux presents as an input device
//! (`/dev/input/eventN`). prmpd finds them (again after each reconnect,
//! as a Bluetooth remote sleeps and wakes), takes their keys for itself
//! (`EVIOCGRAB`: not to the console or the web browser too) and turns each
//! key into the code of the TV remote's key that does the same over
//! HDMI-CEC, so that they do what the TV remote's keys do (the guide and
//! teletext on the TV, web pages, the user's key assignments). Keys that
//! CEC lacks (subtitles, the app keys) get codes of their own above CEC's
//! range ([`SUBTITLES`], [`APP_KEYS`]).
//!
//! Which devices: those named in `[input] devices`, else every Bluetooth
//! input device (from sysfs: its name and bus, before it is opened).

use crate::config::InputConfig;
use prmp_cec::key;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;

/// Subtitles (no CEC key): prmp's own code.
pub const SUBTITLES: u8 = 0xe0;
/// The app keys of a remote (`app1` … `app4`, for its YouTube, Netflix
/// and other keys, as `[input] keys` names them): prmp's own codes.
pub const APP_KEYS: [u8; 4] = [0xe1, 0xe2, 0xe3, 0xe4];
/// Settings (CEC "setup menu").
pub const SETUP_MENU: u8 = 0x0a;
/// Power toggle (CEC).
pub const POWER_TOGGLE: u8 = 0x6b;

/// Linux key codes (`linux/input-event-codes.h`) with their names, and the
/// CEC key (or prmp's own code) each stands for.
const KEYS: &[(u16, &str, Option<u8>)] = &[
    (1, "KEY_ESC", Some(key::EXIT)),
    (2, "KEY_1", Some(key::NUMBER_0 + 1)),
    (3, "KEY_2", Some(key::NUMBER_0 + 2)),
    (4, "KEY_3", Some(key::NUMBER_0 + 3)),
    (5, "KEY_4", Some(key::NUMBER_0 + 4)),
    (6, "KEY_5", Some(key::NUMBER_0 + 5)),
    (7, "KEY_6", Some(key::NUMBER_0 + 6)),
    (8, "KEY_7", Some(key::NUMBER_0 + 7)),
    (9, "KEY_8", Some(key::NUMBER_0 + 8)),
    (10, "KEY_9", Some(key::NUMBER_0 + 9)),
    (11, "KEY_0", Some(key::NUMBER_0)),
    (14, "KEY_BACKSPACE", Some(key::EXIT)),
    (28, "KEY_ENTER", Some(key::SELECT)),
    (96, "KEY_KPENTER", Some(key::SELECT)),
    (102, "KEY_HOME", Some(key::ROOT_MENU)),
    (103, "KEY_UP", Some(key::UP)),
    (104, "KEY_PAGEUP", Some(key::CHANNEL_UP)),
    (105, "KEY_LEFT", Some(key::LEFT)),
    (106, "KEY_RIGHT", Some(key::RIGHT)),
    (108, "KEY_DOWN", Some(key::DOWN)),
    (109, "KEY_PAGEDOWN", Some(key::CHANNEL_DOWN)),
    (113, "KEY_MUTE", Some(key::MUTE)),
    (114, "KEY_VOLUMEDOWN", Some(key::VOLUME_DOWN)),
    (115, "KEY_VOLUMEUP", Some(key::VOLUME_UP)),
    (116, "KEY_POWER", Some(POWER_TOGGLE)),
    (119, "KEY_PAUSE", Some(key::PAUSE)),
    (127, "KEY_COMPOSE", Some(SETUP_MENU)),
    (128, "KEY_STOP", Some(key::STOP)),
    (139, "KEY_MENU", Some(SETUP_MENU)),
    (141, "KEY_SETUP", Some(SETUP_MENU)),
    (142, "KEY_SLEEP", Some(POWER_TOGGLE)),
    (148, "KEY_PROG1", None),
    (149, "KEY_PROG2", None),
    (156, "KEY_BOOKMARKS", None),
    (158, "KEY_BACK", Some(key::EXIT)),
    (163, "KEY_NEXTSONG", Some(key::FORWARD)),
    (164, "KEY_PLAYPAUSE", Some(key::PAUSE_PLAY_FUNCTION)),
    (165, "KEY_PREVIOUSSONG", Some(key::BACKWARD)),
    (166, "KEY_STOPCD", Some(key::STOP)),
    (167, "KEY_RECORD", None),
    (168, "KEY_REWIND", Some(key::REWIND)),
    (171, "KEY_CONFIG", Some(SETUP_MENU)),
    (172, "KEY_HOMEPAGE", Some(key::ROOT_MENU)),
    (174, "KEY_EXIT", Some(key::EXIT)),
    (200, "KEY_PLAYCD", Some(key::PLAY)),
    (201, "KEY_PAUSECD", Some(key::PAUSE)),
    (202, "KEY_PROG3", None),
    (203, "KEY_PROG4", None),
    (207, "KEY_PLAY", Some(key::PLAY)),
    (208, "KEY_FASTFORWARD", Some(key::FAST_FORWARD)),
    (217, "KEY_SEARCH", None),
    (226, "KEY_MEDIA", None),
    // The four app keys of some TV-box remotes (Android TV), which their
    // HID usages turn into these: in reading order app1, app2 (top),
    // app3, app4 (bottom).
    (229, "KEY_KBDILLUMDOWN", Some(APP_KEYS[3])),
    (230, "KEY_KBDILLUMUP", Some(APP_KEYS[2])),
    (240, "KEY_UNKNOWN", None),
    (352, "KEY_OK", Some(key::SELECT)),
    (353, "KEY_SELECT", Some(key::SELECT)),
    (358, "KEY_INFO", Some(key::DISPLAY_INFORMATION)),
    (362, "KEY_PROGRAM", Some(key::ELECTRONIC_PROGRAM_GUIDE)),
    (365, "KEY_EPG", Some(key::ELECTRONIC_PROGRAM_GUIDE)),
    (368, "KEY_LANGUAGE", None),
    (370, "KEY_SUBTITLE", Some(SUBTITLES)),
    (377, "KEY_TV", None),
    (388, "KEY_TEXT", Some(key::DATA)),
    (392, "KEY_AUDIO", None),
    (393, "KEY_VIDEO", None),
    (395, "KEY_LIST", Some(key::AN_CHANNELS_LIST)),
    (398, "KEY_RED", Some(key::F2_RED)),
    (399, "KEY_GREEN", Some(key::F3_GREEN)),
    (400, "KEY_YELLOW", Some(key::F4_YELLOW)),
    (401, "KEY_BLUE", Some(key::F1_BLUE)),
    (402, "KEY_CHANNELUP", Some(key::CHANNEL_UP)),
    (403, "KEY_CHANNELDOWN", Some(key::CHANNEL_DOWN)),
    (405, "KEY_LAST", Some(key::PREVIOUS_CHANNEL)),
    (438, "KEY_CONTEXT_MENU", Some(SETUP_MENU)),
    (512, "KEY_NUMERIC_0", Some(key::NUMBER_0)),
    (513, "KEY_NUMERIC_1", Some(key::NUMBER_0 + 1)),
    (514, "KEY_NUMERIC_2", Some(key::NUMBER_0 + 2)),
    (515, "KEY_NUMERIC_3", Some(key::NUMBER_0 + 3)),
    (516, "KEY_NUMERIC_4", Some(key::NUMBER_0 + 4)),
    (517, "KEY_NUMERIC_5", Some(key::NUMBER_0 + 5)),
    (518, "KEY_NUMERIC_6", Some(key::NUMBER_0 + 6)),
    (519, "KEY_NUMERIC_7", Some(key::NUMBER_0 + 7)),
    (520, "KEY_NUMERIC_8", Some(key::NUMBER_0 + 8)),
    (521, "KEY_NUMERIC_9", Some(key::NUMBER_0 + 9)),
    (580, "KEY_APPSELECT", None),
    (582, "KEY_VOICECOMMAND", None),
    (583, "KEY_ASSISTANT", None),
    (588, "KEY_CAMERA_ACCESS_DISABLE", Some(APP_KEYS[0])),
    (589, "KEY_CAMERA_ACCESS_TOGGLE", Some(APP_KEYS[1])),
];

/// The Linux name of a key code (for the log), if known.
pub fn key_name(code: u16) -> Option<&'static str> {
    KEYS.iter().find(|k| k.0 == code).map(|k| k.1)
}

/// A key's code from its Linux name (`KEY_PROG1`) or number (`148`).
fn key_code(name: &str) -> Option<u16> {
    let n = name.trim();
    n.parse().ok().or_else(|| KEYS.iter().find(|k| k.1.eq_ignore_ascii_case(n)).map(|k| k.0))
}

/// What prmp makes of the keys: the built-in table, with `[input] keys`
/// on top (Linux key → one of prmp's key names, see
/// [`crate::player::remote_ctl::KEYS`]).
#[derive(Debug, Clone)]
pub struct KeyMap(BTreeMap<u16, u8>);

impl KeyMap {
    pub fn new(extra: &BTreeMap<String, String>) -> Self {
        let mut m: BTreeMap<u16, u8> = KEYS.iter().filter_map(|k| Some((k.0, k.2?))).collect();
        for (from, to) in extra {
            let Some(code) = key_code(from) else {
                tracing::warn!("[input] keys: no key \"{from}\" (a name such as KEY_PROG1, or a number)");
                continue;
            };
            match crate::player::remote_ctl::key_code(to) {
                Some(k) => {
                    m.insert(code, k);
                }
                None => tracing::warn!("[input] keys: \"{to}\" is no key of prmp's (e.g. app1, home, subtitles)"),
            }
        }
        KeyMap(m)
    }

    /// The CEC key (or prmp's own code) for a Linux key code.
    pub fn get(&self, code: u16) -> Option<u8> {
        self.0.get(&code).copied()
    }
}

/// A key pressed on a remote control.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Press {
    /// The input device's name.
    pub device: String,
    /// The Linux key code.
    pub code: u16,
    /// The HID usage the device reported with it (`MSC_SCAN`), if any.
    pub scan: Option<u32>,
    /// Held down: the kernel's key repeat.
    pub repeat: bool,
}

impl Press {
    /// "KEY_UP (103)", for the log.
    pub fn describe(&self) -> String {
        let name = key_name(self.code).map_or_else(|| format!("key {}", self.code), |n| format!("{n} ({})", self.code));
        match self.scan {
            Some(s) => format!("{name}, usage {s:#x}"),
            None => name,
        }
    }
}

/// Keys that repeat while held: moving in lists, seeking, volume.
pub fn repeats(k: u8) -> bool {
    matches!(
        k,
        key::UP
            | key::DOWN
            | key::LEFT
            | key::RIGHT
            | key::VOLUME_UP
            | key::VOLUME_DOWN
            | key::CHANNEL_UP
            | key::CHANNEL_DOWN
    )
}

/// Held keys: at most one repeat this often (the kernel repeats some 30
/// times a second, a TV remote over CEC a few times).
pub const REPEAT_EVERY: Duration = Duration::from_millis(200);

/// An input device as sysfs describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// `/dev/input/eventN`.
    pub node: PathBuf,
    pub name: String,
    /// Linux bus type (`BUS_BLUETOOTH` = 5, `BUS_USB` = 3).
    pub bus: u16,
}

const BUS_BLUETOOTH: u16 = 5;

/// The input devices sysfs lists (`/sys/class/input/eventN`).
pub fn devices(sys: &Path, dev: &Path) -> Vec<Device> {
    let Ok(dir) = std::fs::read_dir(sys) else { return vec![] };
    let mut v: Vec<Device> = dir
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.strip_prefix("event").filter(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()))?;
            let read = |f: &str| std::fs::read_to_string(e.path().join("device").join(f)).ok();
            let name = read("name").map(|s| s.trim().to_string()).unwrap_or_default();
            let bus = read("id/bustype").and_then(|s| u16::from_str_radix(s.trim(), 16).ok()).unwrap_or(0);
            Some(Device { node: dev.join(&n), name, bus })
        })
        .collect();
    v.sort_by(|a, b| a.node.cmp(&b.node));
    v
}

/// The Bluetooth connections Linux has now (`/sys/class/bluetooth/hci0:64`).
fn links(sys: &Path) -> BTreeSet<String> {
    let Ok(dir) = std::fs::read_dir(sys) else { return BTreeSet::new() };
    dir.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.contains(':')).collect()
}

/// Says in the log when Bluetooth connections come and go (0.8.43). A
/// remote control may have lost its connection although its input device is
/// still there, or have one but no input device: neither shows otherwise.
#[derive(Debug, Default)]
struct Links {
    had: BTreeSet<String>,
    /// Looks in a row without a connection though a remote is open.
    alone: u32,
}

impl Links {
    /// What to say about the connections `now`; `open`: a Bluetooth remote
    /// control's input device is there.
    fn look(&mut self, now: BTreeSet<String>, open: bool) -> Option<String> {
        let changed = now != self.had;
        self.had = now;
        self.alone = if open && self.had.is_empty() { self.alone + 1 } else { 0 };
        if self.alone == 2 {
            // Not at the first look: the device goes a moment later.
            return Some("no connection, but the remote control's input device is still there".into());
        }
        changed.then(|| match self.had.len() {
            0 => "no connection any more".into(),
            1 => "1 connection".into(),
            n => format!("{n} connections"),
        })
    }
}

/// Whether prmpd takes this device: named in `[input] devices` (a part of
/// its name, case ignored), or, with none named, on Bluetooth.
pub fn wanted(d: &Device, names: &[String]) -> bool {
    if names.iter().all(|n| n.trim().is_empty()) {
        return d.bus == BUS_BLUETOOTH;
    }
    let name = d.name.to_lowercase();
    names.iter().map(|n| n.trim().to_lowercase()).any(|n| !n.is_empty() && name.contains(&n))
}

/// Start watching for remote controls: a thread looks every
/// [`SCAN_EVERY`] for new devices; each device read by a thread of its own
/// until it goes away. Key presses go to `tx`.
pub fn start(cfg: &InputConfig, tx: UnboundedSender<Press>) {
    let names = cfg.devices.clone();
    let open: Arc<Mutex<BTreeSet<PathBuf>>> = Arc::default();
    let spawned = std::thread::Builder::new().name("input-scan".into()).spawn(move || {
        let mut refused: BTreeSet<PathBuf> = BTreeSet::new();
        let mut bluetooth = Links::default();
        let mut first = true;
        loop {
            // The remote controls there now, and how many of them on Bluetooth.
            let (mut found, mut remotes) = (0, 0);
            for d in devices(Path::new("/sys/class/input"), Path::new("/dev/input")) {
                if !wanted(&d, &names) {
                    continue;
                }
                found += 1;
                remotes += u32::from(d.bus == BUS_BLUETOOTH);
                if open.lock().unwrap().contains(&d.node) {
                    continue;
                }
                match std::fs::File::open(&d.node) {
                    Ok(f) => {
                        refused.remove(&d.node);
                        open.lock().unwrap().insert(d.node.clone());
                        let (open, tx) = (open.clone(), tx.clone());
                        let r = std::thread::Builder::new().name("input".into()).spawn(move || {
                            read_device(f, &d, &tx);
                            open.lock().unwrap().remove(&d.node);
                        });
                        if let Err(e) = r {
                            tracing::warn!("remote control: no thread to read it ({e})");
                        }
                    }
                    Err(e) => {
                        if refused.insert(d.node.clone()) {
                            let hint = if e.kind() == std::io::ErrorKind::PermissionDenied {
                                ": the user prmpd runs as needs the group \"input\""
                            } else {
                                ""
                            };
                            tracing::warn!(
                                "remote control \"{}\": cannot read {} ({e}){hint}",
                                d.name,
                                d.node.display()
                            );
                        }
                    }
                }
            }
            let class = Path::new("/sys/class/bluetooth");
            if let Some(what) = bluetooth.look(links(class), remotes > 0) {
                tracing::info!("Bluetooth: {what}");
            }
            // Not on a player without Bluetooth, which waits for none.
            let adapter = || std::fs::read_dir(class).is_ok_and(|mut d| d.next().is_some());
            if std::mem::take(&mut first) && found == 0 && (adapter() || !names.is_empty()) {
                tracing::info!("no remote control connected yet; waiting for one");
            }
            std::thread::sleep(SCAN_EVERY);
        }
    });
    if let Err(e) = spawned {
        tracing::warn!("remote controls: cannot start ({e})");
    }
}

/// How often to look for new input devices.
pub const SCAN_EVERY: Duration = Duration::from_secs(2);

const EV_KEY: u16 = 1;
const EV_MSC: u16 = 4;
const MSC_SCAN: u16 = 4;

/// `EVIOCGRAB`: `_IOW('E', 0x90, int)`.
const EVIOCGRAB: libc::c_ulong =
    (1 << 30) | ((std::mem::size_of::<libc::c_int>() as libc::c_ulong) << 16) | (0x45 << 8) | 0x90;

/// Read one device until it goes away (unplugged, out of range, off).
fn read_device(mut f: std::fs::File, d: &Device, tx: &UnboundedSender<Press>) {
    // SAFETY: a valid descriptor and an int argument, as EVIOCGRAB takes.
    let grabbed = unsafe { libc::ioctl(f.as_raw_fd(), EVIOCGRAB as _, 1 as libc::c_int) } == 0;
    if grabbed {
        tracing::info!("remote control \"{}\" connected ({})", d.name, d.node.display());
    } else {
        tracing::warn!(
            "remote control \"{}\" connected ({}), but another program takes its keys too: {}",
            d.name,
            d.node.display(),
            std::io::Error::last_os_error()
        );
    }
    let size = std::mem::size_of::<libc::input_event>();
    let mut buf = vec![0u8; size * 32];
    let mut scan = None;
    loop {
        let n = match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                // ENODEV: gone (asleep, out of range); else log it.
                if e.raw_os_error() != Some(libc::ENODEV) {
                    tracing::warn!("remote control \"{}\": {e}", d.name);
                }
                break;
            }
        };
        for chunk in buf[..n].chunks_exact(size) {
            // SAFETY: `input_event` is plain data of exactly `size` bytes,
            // read unaligned from the kernel's bytes.
            let ev: libc::input_event = unsafe { std::ptr::read_unaligned(chunk.as_ptr().cast()) };
            match (ev.type_, ev.code, ev.value) {
                (EV_MSC, MSC_SCAN, v) => scan = Some(v as u32),
                (EV_KEY, code, 1 | 2) => {
                    let press = Press { device: d.name.clone(), code, scan: scan.take(), repeat: ev.value == 2 };
                    if tx.send(press).is_err() {
                        return;
                    }
                }
                (EV_KEY, ..) => scan = None,
                _ => {}
            }
        }
    }
    tracing::info!("remote control \"{}\" gone (asleep or out of range); waiting for it", d.name);
}

/// Passes on key presses with held keys thinned out (see [`repeats`],
/// [`REPEAT_EVERY`]).
#[derive(Debug, Default)]
pub struct Repeats {
    last: Option<(u16, Instant)>,
}

impl Repeats {
    /// Whether to act on this press.
    pub fn pass(&mut self, p: &Press, k: u8, now: Instant) -> bool {
        if !p.repeat {
            self.last = Some((p.code, now));
            return true;
        }
        if !repeats(k) {
            return false;
        }
        match self.last {
            Some((c, at)) if c == p.code && now.duration_since(at) < REPEAT_EVERY => false,
            _ => {
                self.last = Some((p.code, now));
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bluetooth_connections_are_told_apart_from_devices() {
        let dir = tempfile::tempdir().unwrap();
        for n in ["hci0", "hci0:64"] {
            std::fs::create_dir(dir.path().join(n)).unwrap();
        }
        let one = links(dir.path());
        assert_eq!(one, BTreeSet::from(["hci0:64".to_string()]), "not the adapter itself");
        assert!(links(&dir.path().join("none")).is_empty());
        let mut l = Links::default();
        assert_eq!(l.look(BTreeSet::new(), false), None, "nothing there at the start");
        assert_eq!(l.look(one.clone(), false).as_deref(), Some("1 connection"));
        assert_eq!(l.look(one.clone(), true), None);
        // The connection is lost, the input device stays: said once.
        assert_eq!(l.look(BTreeSet::new(), true).as_deref(), Some("no connection any more"));
        assert!(l.look(BTreeSet::new(), true).unwrap().contains("still there"));
        assert_eq!(l.look(BTreeSet::new(), true), None);
        assert_eq!(l.look(one, true).as_deref(), Some("1 connection"));
    }

    #[test]
    fn key_table() {
        let m = KeyMap::new(&BTreeMap::new());
        assert_eq!(m.get(103), Some(key::UP));
        assert_eq!(m.get(158), Some(key::EXIT), "back");
        assert_eq!(m.get(172), Some(key::ROOT_MENU), "home");
        assert_eq!(m.get(352), Some(key::SELECT));
        assert_eq!(m.get(164), Some(key::PAUSE_PLAY_FUNCTION));
        assert_eq!(m.get(370), Some(SUBTITLES));
        assert_eq!(m.get(398), Some(key::F2_RED));
        assert_eq!(m.get(11), Some(key::NUMBER_0));
        assert_eq!(m.get(405), Some(key::PREVIOUS_CHANNEL));
        assert_eq!(m.get(148), None, "app keys: only as configured");
        // No code twice in the table.
        let codes: BTreeSet<u16> = KEYS.iter().map(|k| k.0).collect();
        assert_eq!(codes.len(), KEYS.len());
        // Configured: by name or number; unknown names are left out.
        let extra: BTreeMap<String, String> = [
            ("KEY_PROG1", "app1"),
            ("217", "app2"),
            ("key_info", "subtitles"),
            ("KEY_NOPE", "app3"),
            ("KEY_PROG2", "nothing"),
        ]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        let m = KeyMap::new(&extra);
        assert_eq!(m.get(148), Some(APP_KEYS[0]));
        assert_eq!(m.get(217), Some(APP_KEYS[1]));
        assert_eq!(m.get(358), Some(SUBTITLES));
        assert_eq!(m.get(149), None);
        let p = Press { device: "Remote".into(), code: 148, scan: Some(0xc0077), repeat: false };
        assert_eq!(p.describe(), "KEY_PROG1 (148), usage 0xc0077");
        assert_eq!(Press { code: 999, scan: None, ..p }.describe(), "key 999");
    }

    #[test]
    fn app_keys() {
        let map = KeyMap::new(&Default::default());
        let got: Vec<_> = [588, 589, 230, 229].iter().map(|&c| map.get(c)).collect();
        assert_eq!(got, APP_KEYS.map(Some));
        // The configuration still decides.
        let map = KeyMap::new(&[("229".to_string(), "info".to_string())].into());
        assert_eq!(map.get(229), Some(key::DISPLAY_INFORMATION));
    }

    #[test]
    fn held_keys() {
        let mut r = Repeats::default();
        let t = Instant::now();
        let press = |code, repeat| Press { device: "Remote".into(), code, scan: None, repeat };
        assert!(r.pass(&press(115, false), key::VOLUME_UP, t));
        assert!(!r.pass(&press(115, true), key::VOLUME_UP, t + Duration::from_millis(50)));
        assert!(r.pass(&press(115, true), key::VOLUME_UP, t + Duration::from_millis(250)));
        assert!(!r.pass(&press(115, true), key::VOLUME_UP, t + Duration::from_millis(300)));
        // OK held: once.
        assert!(r.pass(&press(352, false), key::SELECT, t));
        assert!(!r.pass(&press(352, true), key::SELECT, t + Duration::from_secs(1)));
    }

    /// Kernel events as the device node gives them: scan codes, presses,
    /// repeats and releases, among synchronisation events.
    #[test]
    fn reads_events() {
        let ev = |type_: u16, code: u16, value: i32| {
            let e = libc::input_event { time: libc::timeval { tv_sec: 0, tv_usec: 0 }, type_, code, value };
            // SAFETY: plain data, read as its bytes.
            unsafe {
                std::slice::from_raw_parts((&e as *const libc::input_event).cast::<u8>(), std::mem::size_of_val(&e))
            }
            .to_vec()
        };
        let mut bytes = Vec::new();
        for e in [
            ev(EV_MSC, MSC_SCAN, 0xc0041),
            ev(EV_KEY, 352, 1),
            ev(0, 0, 0),
            ev(EV_KEY, 352, 0),
            ev(EV_KEY, 115, 1),
            ev(EV_KEY, 115, 2),
            ev(EV_KEY, 115, 0),
            ev(EV_MSC, MSC_SCAN, 0x70004),
            ev(EV_KEY, 30, 0),
        ] {
            bytes.extend(e);
        }
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("event0");
        std::fs::write(&path, bytes).unwrap();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let dev = Device { node: path.clone(), name: "Remote".into(), bus: BUS_BLUETOOTH };
        read_device(std::fs::File::open(&path).unwrap(), &dev, &tx);
        let mut got = Vec::new();
        while let Ok(p) = rx.try_recv() {
            got.push((p.code, p.scan, p.repeat));
        }
        assert_eq!(got, [(352, Some(0xc0041), false), (115, None, false), (115, None, true)]);
    }

    #[test]
    fn finds_devices() {
        let d = tempfile::tempdir().unwrap();
        let add = |n: &str, name: &str, bus: &str| {
            let p = d.path().join(n).join("device");
            std::fs::create_dir_all(p.join("id")).unwrap();
            std::fs::write(p.join("name"), format!("{name}\n")).unwrap();
            std::fs::write(p.join("id/bustype"), format!("{bus}\n")).unwrap();
        };
        add("event3", "Some Remote", "0005");
        add("event1", "Keyboard", "0003");
        add("event12", "Some Remote Consumer Control", "0005");
        std::fs::create_dir_all(d.path().join("input7")).unwrap();
        let found = devices(d.path(), Path::new("/dev/input"));
        let nodes: Vec<String> = found.iter().map(|d| d.node.display().to_string()).collect();
        assert_eq!(nodes, ["/dev/input/event1", "/dev/input/event12", "/dev/input/event3"]);
        let bt: Vec<&str> = found.iter().filter(|d| wanted(d, &[])).map(|d| d.name.as_str()).collect();
        assert_eq!(bt, ["Some Remote Consumer Control", "Some Remote"]);
        let named: Vec<&str> =
            found.iter().filter(|d| wanted(d, &["keyboard".into()])).map(|d| d.name.as_str()).collect();
        assert_eq!(named, ["Keyboard"]);
    }
}
