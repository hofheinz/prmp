//! Remote controls connected to the player itself (0.8.27): a Bluetooth
//! remote, or a USB one, that Linux presents as an input device
//! (`/dev/input/eventN`). prmpd finds them (again after each reconnect,
//! as a Bluetooth remote sleeps and wakes), takes their keys for itself
//! (`EVIOCGRAB`: not to the console or the web browser too) and hands
//! them on as [`crate::keys::Event`]s, where they join the keys of the
//! TV's remote.
//!
//! Which devices: those named in `[input] devices`, else every Bluetooth
//! input device (from sysfs: its name and bus, before it is opened).

use crate::config::InputConfig;
use crate::keys::{Event, Key, Phase, UNKNOWN};
use crate::player::keys_ctl::Remotes;
use std::collections::BTreeSet;
use std::io::Read;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;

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
/// until it goes away. Their keys go to `tx`; `open` holds those there now.
pub fn start(cfg: &InputConfig, open: Remotes, tx: UnboundedSender<Event>) {
    let names = cfg.devices.clone();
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
                if open.lock().unwrap().contains_key(&d.node) {
                    continue;
                }
                match std::fs::File::open(&d.node) {
                    Ok(f) => {
                        refused.remove(&d.node);
                        open.lock().unwrap().insert(d.node.clone(), d.name.clone());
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
fn read_device(mut f: std::fs::File, d: &Device, tx: &UnboundedSender<Event>) {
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
                (EV_KEY, code, value) => {
                    let phase = match value {
                        0 => Phase::Up,
                        1 => Phase::Down,
                        _ => Phase::Repeat,
                    };
                    let usage = scan.take();
                    let key = match (code, usage) {
                        // Repeats come without the usage: the key held now.
                        (UNKNOWN, None) if phase != Phase::Down => None,
                        (UNKNOWN, Some(u)) => Some(Key::Usage(u)),
                        _ => Some(Key::linux(code)),
                    };
                    if phase == Phase::Down {
                        let usage = usage.map_or_else(String::new, |u| format!(", usage {u:#x}"));
                        tracing::debug!("remote control \"{}\": code {code}{usage}", d.name);
                    }
                    let e = Event { key, phase, from: Some(d.name.clone()), at: Instant::now() };
                    if tx.send(e).is_err() {
                        return;
                    }
                }
                _ => {}
            }
        }
    }
    // A key held then counts as released.
    let _ = tx.send(Event { key: None, phase: Phase::Up, from: Some(d.name.clone()), at: Instant::now() });
    tracing::info!("remote control \"{}\" gone (asleep or out of range); waiting for it", d.name);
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
            ev(EV_MSC, MSC_SCAN, 0xc0077),
            ev(EV_KEY, 240, 1),
            ev(EV_KEY, 240, 2),
            ev(EV_MSC, MSC_SCAN, 0xc0077),
            ev(EV_KEY, 240, 0),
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
        while let Ok(e) = rx.try_recv() {
            assert_eq!(e.from.as_deref(), Some("Remote"));
            got.push(format!("{} {:?}", e.key.map_or("-".into(), |k| k.name()), e.phase));
        }
        let want = [
            "select Down",
            "select Up",
            "volume_up Down",
            "volume_up Repeat",
            "volume_up Up",
            // Keys Linux has no code for are told apart by their usage.
            "usage_c0077 Down",
            "- Repeat",
            "usage_c0077 Up",
            // Gone: whatever was held is not any more.
            "- Up",
        ];
        assert_eq!(got, want);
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
