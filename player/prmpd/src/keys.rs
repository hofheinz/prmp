//! The keys of remote controls, whichever way they arrive: from the TV's
//! remote by HDMI-CEC, or from a remote control connected to the player
//! ([`crate::input`]). Every key has a name (0.8.47): prmp's own for those
//! it knows (`up`, `red`, `app1`, listed in [`KNOWN`]), else Linux's
//! (`KEY_PROG1`; `code_750` if it has none, `usage_c0077` if Linux does not
//! know the key) or the TV's code (`cec_5f`, `vendor_1234`). What a key is assigned to is stored under that name,
//! with `_long` behind it for the key held down ([`Slot`]).
//!
//! [`Holds`] tells a short press from a long one and thins out the repeats
//! of a key that is held.

use crate::screen_guide::Lang;
use prmp_cec::key;
use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// Subtitles (no CEC key): prmp's own code.
pub const SUBTITLES: u8 = 0xe0;
/// The app keys of a remote (`app1` … `app4`, for its YouTube, Netflix
/// and other keys): prmp's own codes.
pub const APP_KEYS: [u8; 4] = [0xe1, 0xe2, 0xe3, 0xe4];
/// Settings (CEC "setup menu").
pub const SETUP_MENU: u8 = 0x0a;
/// Record (CEC).
pub const RECORD: u8 = 0x47;
/// Power toggle (CEC).
pub const POWER_TOGGLE: u8 = 0x6b;
/// `KEY_UNKNOWN`: what Linux makes of every key it has no code for.
pub const UNKNOWN: u16 = 240;

/// The keys prmp knows: name, code (of HDMI-CEC, or prmp's own), and what
/// it is called in English and German.
pub const KNOWN: &[(&str, u8, &str, &str)] = &[
    ("up", key::UP, "Up", "Nach oben"),
    ("down", key::DOWN, "Down", "Nach unten"),
    ("left", key::LEFT, "Left", "Links"),
    ("right", key::RIGHT, "Right", "Rechts"),
    ("select", key::SELECT, "OK (centre)", "OK (Mitte)"),
    ("back", key::EXIT, "Back", "Zurück"),
    ("home", key::ROOT_MENU, "Home", "Home"),
    ("settings", SETUP_MENU, "Settings", "Einstellungen"),
    ("info", key::DISPLAY_INFORMATION, "Info", "Info"),
    ("guide", key::ELECTRONIC_PROGRAM_GUIDE, "TV guide", "TV-Programm"),
    ("channel_list", key::AN_CHANNELS_LIST, "Channel list", "Senderliste"),
    ("teletext", key::DATA, "Teletext", "Videotext"),
    ("subtitles", SUBTITLES, "Subtitles", "Untertitel"),
    ("power", POWER_TOGGLE, "Power", "Ein/Aus"),
    ("volume_up", key::VOLUME_UP, "Volume up", "Lauter"),
    ("volume_down", key::VOLUME_DOWN, "Volume down", "Leiser"),
    ("mute", key::MUTE, "Mute", "Stumm"),
    ("channel_up", key::CHANNEL_UP, "Channel up", "Nächster Sender"),
    ("channel_down", key::CHANNEL_DOWN, "Channel down", "Vorheriger Sender"),
    ("last_channel", key::PREVIOUS_CHANNEL, "Last channel", "Letzter Sender"),
    ("play_pause", key::PAUSE_PLAY_FUNCTION, "Play/pause", "Abspielen/Pause"),
    ("play", key::PLAY, "Play", "Abspielen"),
    ("pause", key::PAUSE, "Pause", "Pause"),
    ("stop", key::STOP, "Stop", "Stopp"),
    ("next", key::FORWARD, "Next track", "Nächster Titel"),
    ("previous", key::BACKWARD, "Previous track", "Voriger Titel"),
    ("fast_forward", key::FAST_FORWARD, "Fast forward", "Vorspulen"),
    ("rewind", key::REWIND, "Rewind", "Zurückspulen"),
    ("record", RECORD, "Record", "Aufnahme"),
    ("red", key::F2_RED, "Red key", "Rote Taste"),
    ("green", key::F3_GREEN, "Green key", "Grüne Taste"),
    ("yellow", key::F4_YELLOW, "Yellow key", "Gelbe Taste"),
    ("blue", key::F1_BLUE, "Blue key", "Blaue Taste"),
    ("app1", APP_KEYS[0], "App key 1", "App-Taste 1"),
    ("app2", APP_KEYS[1], "App key 2", "App-Taste 2"),
    ("app3", APP_KEYS[2], "App key 3", "App-Taste 3"),
    ("app4", APP_KEYS[3], "App key 4", "App-Taste 4"),
    ("number_0", key::NUMBER_0, "Number 0", "Ziffer 0"),
    ("number_1", key::NUMBER_0 + 1, "Number 1", "Ziffer 1"),
    ("number_2", key::NUMBER_0 + 2, "Number 2", "Ziffer 2"),
    ("number_3", key::NUMBER_0 + 3, "Number 3", "Ziffer 3"),
    ("number_4", key::NUMBER_0 + 4, "Number 4", "Ziffer 4"),
    ("number_5", key::NUMBER_0 + 5, "Number 5", "Ziffer 5"),
    ("number_6", key::NUMBER_0 + 6, "Number 6", "Ziffer 6"),
    ("number_7", key::NUMBER_0 + 7, "Number 7", "Ziffer 7"),
    ("number_8", key::NUMBER_0 + 8, "Number 8", "Ziffer 8"),
    ("number_9", key::NUMBER_0 + 9, "Number 9", "Ziffer 9"),
];

/// Other codes for keys of [`KNOWN`]: Samsung's own for Back, and CEC's
/// "functions", which TVs send in place of the plain keys.
const SAME: &[(u8, u8)] = &[
    (key::AN_RETURN, key::EXIT),
    (key::PLAY_FUNCTION, key::PLAY),
    (key::STOP_FUNCTION, key::STOP),
    (key::POWER, POWER_TOGGLE),
];

/// Linux's name and code of every key (`linux/input-event-codes.h`).
const LINUX_KEYS: &str = include_str!("linux_keys.txt");

/// The keys of a remote control of the player's own that mean one of
/// [`KNOWN`]: Linux's name, prmp's name.
const LINUX_KNOWN: &[(&str, &str)] = &[
    ("KEY_ESC", "back"),
    ("KEY_1", "number_1"),
    ("KEY_2", "number_2"),
    ("KEY_3", "number_3"),
    ("KEY_4", "number_4"),
    ("KEY_5", "number_5"),
    ("KEY_6", "number_6"),
    ("KEY_7", "number_7"),
    ("KEY_8", "number_8"),
    ("KEY_9", "number_9"),
    ("KEY_0", "number_0"),
    ("KEY_BACKSPACE", "back"),
    ("KEY_ENTER", "select"),
    ("KEY_KPENTER", "select"),
    ("KEY_HOME", "home"),
    ("KEY_UP", "up"),
    ("KEY_PAGEUP", "channel_up"),
    ("KEY_LEFT", "left"),
    ("KEY_RIGHT", "right"),
    ("KEY_DOWN", "down"),
    ("KEY_PAGEDOWN", "channel_down"),
    ("KEY_MUTE", "mute"),
    ("KEY_VOLUMEDOWN", "volume_down"),
    ("KEY_VOLUMEUP", "volume_up"),
    ("KEY_POWER", "power"),
    ("KEY_PAUSE", "pause"),
    ("KEY_COMPOSE", "settings"),
    ("KEY_STOP", "stop"),
    ("KEY_MENU", "settings"),
    ("KEY_SETUP", "settings"),
    ("KEY_SLEEP", "power"),
    ("KEY_BACK", "back"),
    ("KEY_NEXTSONG", "next"),
    ("KEY_PLAYPAUSE", "play_pause"),
    ("KEY_PREVIOUSSONG", "previous"),
    ("KEY_STOPCD", "stop"),
    ("KEY_RECORD", "record"),
    ("KEY_REWIND", "rewind"),
    ("KEY_CONFIG", "settings"),
    ("KEY_HOMEPAGE", "home"),
    ("KEY_EXIT", "back"),
    ("KEY_PLAYCD", "play"),
    ("KEY_PAUSECD", "pause"),
    ("KEY_PLAY", "play"),
    ("KEY_FASTFORWARD", "fast_forward"),
    // The four app keys of some TV-box remotes (Android TV), which their
    // HID usages turn into these: in reading order app1, app2 (top),
    // app3, app4 (bottom).
    ("KEY_KBDILLUMDOWN", "app4"),
    ("KEY_KBDILLUMUP", "app3"),
    ("KEY_CAMERA_ACCESS_DISABLE", "app1"),
    ("KEY_CAMERA_ACCESS_TOGGLE", "app2"),
    ("KEY_OK", "select"),
    ("KEY_SELECT", "select"),
    ("KEY_INFO", "info"),
    ("KEY_PROGRAM", "guide"),
    ("KEY_EPG", "guide"),
    ("KEY_SUBTITLE", "subtitles"),
    ("KEY_TEXT", "teletext"),
    ("KEY_LIST", "channel_list"),
    ("KEY_RED", "red"),
    ("KEY_GREEN", "green"),
    ("KEY_YELLOW", "yellow"),
    ("KEY_BLUE", "blue"),
    ("KEY_CHANNELUP", "channel_up"),
    ("KEY_CHANNELDOWN", "channel_down"),
    ("KEY_LAST", "last_channel"),
    ("KEY_NEXT", "next"),
    ("KEY_PREVIOUS", "previous"),
    ("KEY_CONTEXT_MENU", "settings"),
    ("KEY_NUMERIC_0", "number_0"),
    ("KEY_NUMERIC_1", "number_1"),
    ("KEY_NUMERIC_2", "number_2"),
    ("KEY_NUMERIC_3", "number_3"),
    ("KEY_NUMERIC_4", "number_4"),
    ("KEY_NUMERIC_5", "number_5"),
    ("KEY_NUMERIC_6", "number_6"),
    ("KEY_NUMERIC_7", "number_7"),
    ("KEY_NUMERIC_8", "number_8"),
    ("KEY_NUMERIC_9", "number_9"),
];

/// What some keys of Linux's do unless assigned otherwise: Linux's name,
/// an action (see [`crate::actions`]).
const LINUX_USUAL: &[(&str, &str)] = &[
    ("KEY_TV", "live_tv"),
    ("KEY_RADIO", "radio"),
    ("KEY_WWW", "web"),
    ("KEY_LANGUAGE", "audio_track"),
    ("KEY_AUDIO", "audio_track"),
    ("KEY_FULL_SCREEN", "zoom"),
    ("KEY_ASPECT_RATIO", "aspect"),
    ("KEY_SHUFFLE", "shuffle"),
    ("KEY_MEDIA_REPEAT", "repeat"),
    ("KEY_RESTART", "restart"),
];

struct Linux {
    by_code: BTreeMap<u16, &'static str>,
    by_name: BTreeMap<&'static str, u16>,
    known: BTreeMap<u16, u8>,
}

fn linux() -> &'static Linux {
    static L: OnceLock<Linux> = OnceLock::new();
    L.get_or_init(|| {
        let by_code: BTreeMap<u16, &str> = LINUX_KEYS
            .lines()
            .filter_map(|l| l.split_once(' '))
            .filter_map(|(c, n)| Some((c.parse().ok()?, n)))
            .collect();
        let by_name: BTreeMap<&str, u16> = by_code.iter().map(|(c, n)| (*n, *c)).collect();
        let known = LINUX_KNOWN.iter().filter_map(|(n, to)| Some((*by_name.get(n)?, known_code(to)?))).collect();
        Linux { by_code, by_name, known }
    })
}

fn known_code(name: &str) -> Option<u8> {
    KNOWN.iter().find(|k| k.0 == name).map(|k| k.1)
}

/// A key of a remote control.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Key {
    /// By its HDMI-CEC code, or prmp's own above CEC's range; also the keys
    /// of a remote control of the player's own that mean the same.
    Cec(u8),
    /// A key of a remote control of the player's own that means none of
    /// these, by its Linux code.
    Linux(u16),
    /// One that Linux has no code for, by its HID usage.
    Usage(u32),
    /// A key the TV passes on in its maker's own code.
    Vendor(Vec<u8>),
}

impl Key {
    /// The TV remote's key with this CEC code.
    pub fn cec(code: u8) -> Key {
        Key::Cec(SAME.iter().find(|(c, _)| *c == code).map_or(code, |(_, c)| *c))
    }

    /// The key of a remote control of the player's own with this Linux code.
    pub fn linux(code: u16) -> Key {
        linux().known.get(&code).map_or(Key::Linux(code), |c| Key::Cec(*c))
    }

    /// The code the player acts on, if the key has a meaning of its own.
    pub fn code(&self) -> Option<u8> {
        match self {
            Key::Cec(c) => Some(*c),
            _ => None,
        }
    }

    /// The name settings and the interface use.
    pub fn name(&self) -> String {
        match self {
            Key::Cec(c) => KNOWN.iter().find(|k| k.1 == *c).map_or_else(|| format!("cec_{c:02x}"), |k| k.0.to_string()),
            Key::Linux(c) => linux().by_code.get(c).map_or_else(|| format!("code_{c}"), |n| n.to_string()),
            Key::Usage(u) => format!("usage_{u:x}"),
            Key::Vendor(v) => format!("vendor_{}", v.iter().map(|b| format!("{b:02x}")).collect::<String>()),
        }
    }

    /// A key by its name; also any of Linux's names or its code as a number
    /// (`KEY_EPG` is `guide`).
    pub fn parse(name: &str) -> Option<Key> {
        let n = name.trim();
        let hex = |s: &str| {
            (!s.is_empty() && s.len().is_multiple_of(2) && s.len() <= 28 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                .then(|| {
                    s.as_bytes()
                        .chunks(2)
                        .filter_map(|p| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok())
                        .collect::<Vec<u8>>()
                })
        };
        // A digit is the number key, not the Linux key with that code.
        if let &[d @ b'0'..=b'9'] = n.as_bytes() {
            return Some(Key::Cec(key::NUMBER_0 + d - b'0'));
        }
        if n.eq_ignore_ascii_case("ok") {
            return Some(Key::Cec(key::SELECT));
        }
        if let Some(c) = known_code(&n.to_ascii_lowercase()) {
            return Some(Key::Cec(c));
        }
        if let Some(c) = linux().by_name.get(n.to_ascii_uppercase().as_str()) {
            return Some(Key::linux(*c));
        }
        if let Some(c) = n.strip_prefix("code_").unwrap_or(n).parse::<u16>().ok().filter(|c| (1..=0x2ff).contains(c)) {
            return Some(Key::linux(c));
        }
        if let Some(h) = n.strip_prefix("cec_").and_then(hex) {
            return (h.len() == 1).then(|| Key::cec(h[0]));
        }
        if let Some(u) = n.strip_prefix("usage_") {
            return u32::from_str_radix(u, 16).ok().map(Key::Usage);
        }
        n.strip_prefix("vendor_").and_then(hex).map(Key::Vendor)
    }

    /// What people call the key.
    pub fn text(&self, lang: Lang) -> String {
        match self {
            Key::Cec(c) => match (KNOWN.iter().find(|k| k.1 == *c), lang) {
                (Some(k), Lang::En) => k.2.into(),
                (Some(k), Lang::De) => k.3.into(),
                (None, Lang::En) => format!("TV remote key {c:#04x}"),
                (None, Lang::De) => format!("Taste {c:#04x} der TV-Fernbedienung"),
            },
            Key::Linux(c) => linux().by_code.get(c).map_or_else(
                || match lang {
                    Lang::En => format!("Key {c}"),
                    Lang::De => format!("Taste {c}"),
                },
                |n| n.to_string(),
            ),
            Key::Usage(u) => match lang {
                Lang::En => format!("Key {u:x}"),
                Lang::De => format!("Taste {u:x}"),
            },
            Key::Vendor(v) => {
                let hex = v.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ");
                match lang {
                    Lang::En => format!("TV remote key {hex}"),
                    Lang::De => format!("Taste {hex} der TV-Fernbedienung"),
                }
            }
        }
    }

    /// The action of a key without a CEC code, unless assigned otherwise.
    pub fn usual(&self) -> Option<&'static str> {
        let Key::Linux(c) = self else { return None };
        let name = linux().by_code.get(c)?;
        LINUX_USUAL.iter().find(|(n, _)| n == name).map(|(_, a)| *a)
    }

    /// Keys that repeat while held: moving in lists, volume, channels.
    pub fn repeats(&self) -> bool {
        matches!(
            self,
            Key::Cec(
                key::UP
                    | key::DOWN
                    | key::LEFT
                    | key::RIGHT
                    | key::VOLUME_UP
                    | key::VOLUME_DOWN
                    | key::CHANNEL_UP
                    | key::CHANNEL_DOWN
            )
        )
    }
}

/// What an action is assigned to: a key pressed, or a key held down.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Slot {
    pub key: Key,
    pub long: bool,
}

const LONG: &str = "_long";

impl Slot {
    pub fn name(&self) -> String {
        format!("{}{}", self.key.name(), if self.long { LONG } else { "" })
    }

    pub fn parse(name: &str) -> Option<Slot> {
        let n = name.trim();
        let (n, long) = n.strip_suffix(LONG).map_or((n, false), |n| (n, true));
        Some(Slot { key: Key::parse(n)?, long })
    }

    pub fn text(&self, lang: Lang) -> String {
        let key = self.key.text(lang);
        match (self.long, lang) {
            (false, _) => key,
            (true, Lang::En) => format!("{key}, held"),
            (true, Lang::De) => format!("{key}, lang"),
        }
    }
}

/// What happened to a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Pressed. (A TV sends this again and again for a key that is held.)
    Down,
    /// Still held: the kernel's key repeat.
    Repeat,
    Up,
}

/// A key event from a remote control.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// `None`: the key pressed last (the TV does not say which one goes up).
    pub key: Option<Key>,
    pub phase: Phase,
    /// The remote control's name; `None`: the TV's.
    pub from: Option<String>,
    pub at: Instant,
}

/// What a key does while it is held.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Role {
    /// A long press does something of its own.
    pub long: bool,
    /// Holding the key repeats what the short press does …
    pub repeats: bool,
    /// … or what the long press does.
    pub long_repeats: bool,
}

/// A press to act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Press {
    pub slot: Slot,
    pub from: Option<String>,
    /// The key is held: once more.
    pub again: bool,
}

/// Held keys: at most one repeat this often (the kernel repeats some 30
/// times a second, a TV remote over CEC a few times).
pub const REPEAT_EVERY: Duration = Duration::from_millis(200);
/// A TV sends a held key again within this time (CEC says 0.2 to 0.5 s).
const TV_REPEAT: Duration = Duration::from_millis(700);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Short or long is not known yet; until then.
    Waiting(Instant),
    /// Done, as a long press or a short one: holding it may repeat that.
    Done { long: bool },
    /// Nothing more until it is released.
    Mute,
}

#[derive(Debug)]
struct Down {
    key: Key,
    from: Option<String>,
    role: Role,
    state: State,
    /// Acted on last, and heard of last.
    acted: Instant,
    seen: Instant,
}

/// Turns key events into presses: short, long, and repeated while held.
///
/// A key acts at once when it is pressed, unless a long press of it does
/// something of its own; then a short press acts when the key is released,
/// and a long one as soon as the time is up.
#[derive(Debug, Default)]
pub struct Holds {
    down: Option<Down>,
    /// The TV says when a key is released. Not every TV does: without, its
    /// remote has no long presses, and every message is a new press.
    tv_says_up: bool,
}

impl Holds {
    pub fn event(&mut self, e: Event, long_press: Duration, role: impl Fn(&Key) -> Role) -> Vec<Press> {
        let now = e.at;
        let mut out = Vec::new();
        let same = self.down.as_ref().is_some_and(|d| d.from == e.from && e.key.as_ref().is_none_or(|k| *k == d.key));
        let phase = match e.phase {
            Phase::Down
                if e.from.is_none()
                    && same
                    && self.tv_says_up
                    && self.down.as_ref().is_some_and(|d| now.saturating_duration_since(d.seen) < TV_REPEAT) =>
            {
                Phase::Repeat
            }
            p => p,
        };
        match phase {
            Phase::Down => {
                let Some(key) = e.key else { return out };
                // Two keys overlap: the first was a short press.
                out.extend(self.short());
                let role = role(&key);
                let state = if role.long { State::Waiting(now + long_press) } else { State::Done { long: false } };
                if !role.long {
                    out.push(Press {
                        slot: Slot { key: key.clone(), long: false },
                        from: e.from.clone(),
                        again: false,
                    });
                }
                self.down = Some(Down { key, from: e.from, role, state, acted: now, seen: now });
            }
            Phase::Repeat if same => {
                out.extend(self.expired(now));
                let Some(d) = self.down.as_mut() else { return out };
                d.seen = now;
                let State::Done { long } = d.state else { return out };
                let repeats = if long { d.role.long_repeats } else { d.role.repeats };
                if repeats && now.saturating_duration_since(d.acted) >= REPEAT_EVERY {
                    d.acted = now;
                    out.push(Press { slot: Slot { key: d.key.clone(), long }, from: d.from.clone(), again: true });
                }
            }
            Phase::Repeat => {}
            Phase::Up => {
                self.tv_says_up |= e.from.is_none();
                if same {
                    out.extend(self.expired(now));
                    out.extend(self.short());
                    self.down = None;
                }
            }
        }
        out
    }

    /// When to call [`Holds::expired`].
    pub fn deadline(&self) -> Option<Instant> {
        match self.down.as_ref()?.state {
            State::Waiting(t) => Some(t),
            _ => None,
        }
    }

    /// The time for a long press is up.
    pub fn expired(&mut self, now: Instant) -> Option<Press> {
        let says_up = self.tv_says_up;
        let d = self.down.as_mut()?;
        let State::Waiting(until) = d.state else { return None };
        if now < until {
            return None;
        }
        // A TV that never says when a key goes up: a short press.
        let long = d.from.is_some() || says_up;
        d.state = if long { State::Done { long } } else { State::Mute };
        d.acted = now;
        Some(Press { slot: Slot { key: d.key.clone(), long }, from: d.from.clone(), again: false })
    }

    /// The key held now does nothing more until it is released.
    pub fn mute(&mut self) {
        if let Some(d) = self.down.as_mut() {
            d.state = State::Mute;
        }
    }

    /// The key held now, if it still waits: a short press.
    fn short(&mut self) -> Option<Press> {
        let d = self.down.as_mut()?;
        let State::Waiting(_) = d.state else { return None };
        d.state = State::Mute;
        Some(Press { slot: Slot { key: d.key.clone(), long: false }, from: d.from.clone(), again: false })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn names() {
        // Every name and code once, and none that ends like a long press.
        let names: BTreeSet<_> = KNOWN.iter().map(|k| k.0).collect();
        let codes: BTreeSet<_> = KNOWN.iter().map(|k| k.1).collect();
        assert_eq!((names.len(), codes.len()), (KNOWN.len(), KNOWN.len()));
        assert!(names.iter().chain(linux().by_name.keys()).all(|n| !n.to_lowercase().ends_with(LONG)));
        // Linux's names exist, and stand for known keys or actions.
        for (n, to) in LINUX_KNOWN {
            assert!(linux().by_name.contains_key(n), "{n}");
            assert!(known_code(to).is_some(), "{to}");
        }
        for (n, a) in LINUX_USUAL {
            assert_eq!(Key::parse(n).unwrap().usual(), Some(*a));
            assert!(crate::actions::Do::parse(a).is_ok(), "{a}");
        }
        for k in [
            Key::linux(103),
            Key::linux(148),
            Key::linux(750),
            Key::Usage(0xc0077),
            Key::cec(0x5f),
            Key::cec(key::AN_RETURN),
            Key::Vendor(vec![0x12, 0xab]),
        ] {
            assert_eq!(Key::parse(&k.name()), Some(k.clone()), "{}", k.name());
        }
        assert_eq!(Key::linux(103), Key::Cec(key::UP), "the same key on either remote");
        assert_eq!(Key::cec(key::PLAY_FUNCTION).name(), "play");
        assert_eq!(Key::linux(148).name(), "KEY_PROG1");
        assert_eq!(Key::linux(750).name(), "code_750");
        // Other ways to write them.
        assert_eq!(Key::parse("KEY_EPG").unwrap().name(), "guide");
        assert_eq!(Key::parse("key_prog1").unwrap().name(), "KEY_PROG1");
        assert_eq!(Key::parse("588").unwrap().name(), "app1");
        assert_eq!(
            (Key::parse("5").unwrap().name(), Key::parse("OK").unwrap().name()),
            ("number_5".into(), "select".into())
        );
        for bad in ["", "1000", "purple", "cec_", "cec_123", "vendor_1", "vendor_xy", "code_70000"] {
            assert_eq!(Key::parse(bad), None, "{bad}");
        }
        let s = Slot::parse("app1_long").unwrap();
        assert_eq!((s.long, s.key.name(), s.name()), (true, "app1".into(), "app1_long".into()));
        assert_eq!(s.text(Lang::De), "App-Taste 1, lang");
        assert_eq!(Slot::parse("KEY_PROG1_long").unwrap().name(), "KEY_PROG1_long");
    }

    const LONG_PRESS: Duration = Duration::from_millis(600);

    struct T {
        holds: Holds,
        start: Instant,
        role: Role,
    }

    impl T {
        fn new(role: Role) -> T {
            T { holds: Holds::default(), start: Instant::now(), role }
        }

        /// What an event `ms` after the start leads to.
        fn ev(&mut self, ms: u64, from: Option<&str>, key: Option<u8>, phase: Phase) -> Vec<String> {
            let e = Event {
                key: key.map(Key::Cec),
                phase,
                from: from.map(str::to_string),
                at: self.start + Duration::from_millis(ms),
            };
            let role = self.role;
            self.holds.event(e, LONG_PRESS, |_| role).iter().map(show).collect()
        }

        fn time(&mut self, ms: u64) -> Vec<String> {
            self.holds.expired(self.start + Duration::from_millis(ms)).iter().map(show).collect()
        }
    }

    fn show(p: &Press) -> String {
        format!("{}{}", p.slot.name(), if p.again { "+" } else { "" })
    }

    const R: Option<&str> = Some("Remote");

    #[test]
    fn without_a_long_press_a_key_acts_at_once() {
        let mut t = T::new(Role { repeats: true, ..Role::default() });
        assert_eq!(t.ev(0, R, Some(key::UP), Phase::Down), ["up"]);
        assert_eq!(t.holds.deadline(), None);
        // Held: thinned out.
        assert!(t.ev(100, R, Some(key::UP), Phase::Repeat).is_empty());
        assert_eq!(t.ev(250, R, Some(key::UP), Phase::Repeat), ["up+"]);
        assert!(t.ev(283, R, Some(key::UP), Phase::Repeat).is_empty());
        assert_eq!(t.ev(460, R, Some(key::UP), Phase::Repeat), ["up+"]);
        assert!(t.ev(500, R, Some(key::UP), Phase::Up).is_empty());
        assert!(t.ev(900, R, Some(key::UP), Phase::Repeat).is_empty(), "not pressed");
        // A key that does not repeat.
        let mut t = T::new(Role::default());
        assert_eq!(t.ev(0, R, Some(key::SELECT), Phase::Down), ["select"]);
        assert!(t.ev(900, R, Some(key::SELECT), Phase::Repeat).is_empty());
    }

    #[test]
    fn short_and_long() {
        let mut t = T::new(Role { long: true, long_repeats: true, repeats: false });
        // Short: when it goes up.
        assert!(t.ev(0, R, Some(key::MUTE), Phase::Down).is_empty());
        assert!(t.holds.deadline().is_some());
        assert!(t.time(500).is_empty());
        assert_eq!(t.ev(510, R, Some(key::MUTE), Phase::Up), ["mute"]);
        assert_eq!(t.holds.deadline(), None);
        // Long: when the time is up, then repeated while held.
        assert!(t.ev(1000, R, Some(key::MUTE), Phase::Down).is_empty());
        assert_eq!(t.time(1600), ["mute_long"]);
        assert!(t.ev(1700, R, Some(key::MUTE), Phase::Repeat).is_empty());
        assert_eq!(t.ev(1810, R, Some(key::MUTE), Phase::Repeat), ["mute_long+"]);
        assert!(t.ev(1900, R, Some(key::MUTE), Phase::Up).is_empty());
        // The player was busy: what counts is when the key went up.
        assert!(t.ev(3000, R, Some(key::MUTE), Phase::Down).is_empty());
        assert_eq!(t.ev(3700, R, Some(key::MUTE), Phase::Up), ["mute_long"]);
        // The next key before the first is up: both, in order.
        assert!(t.ev(5000, R, Some(key::F2_RED), Phase::Down).is_empty());
        assert_eq!(t.ev(5200, R, Some(key::MUTE), Phase::Down), ["red"]);
        assert!(t.ev(5250, R, Some(key::F2_RED), Phase::Up).is_empty());
        assert_eq!(t.ev(5300, R, Some(key::MUTE), Phase::Up), ["mute"]);
        // Muted (it was learnt): nothing more until released.
        t.ev(7000, R, Some(key::MUTE), Phase::Down);
        assert_eq!(t.time(7700), ["mute_long"]);
        t.holds.mute();
        assert!(t.ev(8000, R, Some(key::MUTE), Phase::Repeat).is_empty());
        assert!(t.ev(8100, R, Some(key::MUTE), Phase::Up).is_empty());
    }

    #[test]
    fn a_tv_that_says_when_a_key_goes_up() {
        let mut t = T::new(Role { repeats: false, ..Role::default() });
        assert_eq!(t.ev(0, None, Some(key::NUMBER_0 + 5), Phase::Down), ["number_5"]);
        assert!(t.ev(100, None, None, Phase::Up).is_empty());
        // The same digit twice in quick succession: two presses.
        assert_eq!(t.ev(250, None, Some(key::NUMBER_0 + 5), Phase::Down), ["number_5"]);
        // Held: the TV sends it again and again, one press.
        assert!(t.ev(650, None, Some(key::NUMBER_0 + 5), Phase::Down).is_empty());
        assert!(t.ev(1050, None, Some(key::NUMBER_0 + 5), Phase::Down).is_empty());
        // Its release got lost: later it is a new press.
        assert_eq!(t.ev(2500, None, Some(key::NUMBER_0 + 5), Phase::Down), ["number_5"]);
        t.ev(2600, None, None, Phase::Up);
        t.role = Role { long: true, ..Role::default() };
        assert!(t.ev(4000, None, Some(key::UP), Phase::Down).is_empty());
        assert!(t.ev(4400, None, Some(key::UP), Phase::Down).is_empty());
        assert_eq!(t.time(4600), ["up_long"]);
        assert!(t.ev(4800, None, Some(key::UP), Phase::Down).is_empty());
    }

    #[test]
    fn a_tv_that_does_not() {
        let mut t = T::new(Role { repeats: true, ..Role::default() });
        for ms in [0, 300, 600] {
            assert_eq!(t.ev(ms, None, Some(key::UP), Phase::Down), ["up"], "every message is a press");
        }
        // No long presses, but the short one still works.
        t.role = Role { long: true, ..Role::default() };
        assert!(t.ev(2000, None, Some(key::F2_RED), Phase::Down).is_empty());
        assert_eq!(t.time(2600), ["red"]);
        assert!(t.time(3000).is_empty());
    }
}
