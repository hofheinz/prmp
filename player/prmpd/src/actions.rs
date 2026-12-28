//! What a key of a remote control can do: the one list of actions, with
//! what they are called. The app and `prmpctl` show it, the configuration's
//! `[input] keys` and the interface's `/keys` use its names;
//! [`crate::player::remote_ctl`] carries the actions out.
//!
//! An action is written as its name, some with a value behind a colon:
//! `play_pause`, `seek_back:60`, `channel:12`, `channel:Arte`.

use crate::keys::Key;
use crate::words::Lang;
use std::collections::BTreeMap;

/// The groups actions are listed under: name, English, German.
pub const GROUPS: &[(&str, &str, &str)] = &[
    ("playback", "Playback", "Wiedergabe"),
    ("sound", "Sound", "Ton"),
    ("tv", "Live TV and radio", "Fernsehen und Radio"),
    ("open", "Music, web, information pages and photos", "Musik, Web, Infoseiten und Fotos"),
    ("picture", "Picture and display", "Bild und Anzeige"),
    ("lights", "Lights", "Licht"),
    ("other", "TV and keys", "Fernseher und Tasten"),
];

/// Things an action can be given by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// A TV channel, by its name or number.
    Channel,
    /// A favourite radio station, by its name or number in the list.
    Station,
    /// A playlist of the music.
    Playlist,
    /// A playlist of online videos.
    OnlinePlaylist,
    /// A saved web page.
    Page,
    /// An information page, by its name or number.
    InfoPage,
    /// A photo album, by its title.
    Album,
    Room,
    /// `Room/Scene`.
    Scene,
    /// `Room/Atmosphere`.
    Atmosphere,
    Routine,
    /// Another key.
    Key,
}

/// The value an action takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value {
    None,
    /// A number; without `usual` it must be given.
    Number {
        usual: Option<i64>,
        min: i64,
        max: i64,
        unit: &'static str,
    },
    /// Something by its name; `needed`: it must be given.
    Name {
        what: Choice,
        needed: bool,
    },
}

/// One kind of action.
#[derive(Debug, PartialEq, Eq)]
pub struct Action {
    pub name: &'static str,
    /// One of [`GROUPS`].
    pub group: &'static str,
    pub value: Value,
    /// What it is called, in English and German …
    pub text: [&'static str; 2],
    /// … in the list, where a value can still be chosen …
    pub list: [&'static str; 2],
    /// … and with a value, which stands for `{}`.
    pub with: [&'static str; 2],
    /// Holding the key repeats it.
    pub repeats: bool,
    /// The TV guide, teletext, information page or photos on the TV stay.
    pub beside: bool,
}

const fn action(name: &'static str, group: &'static str, en: &'static str, de: &'static str) -> Action {
    Action {
        name,
        group,
        value: Value::None,
        text: [en, de],
        list: [en, de],
        with: ["", ""],
        repeats: false,
        beside: false,
    }
}

impl Action {
    const fn number(
        self,
        usual: Option<i64>,
        (min, max): (i64, i64),
        unit: &'static str,
        en: &'static str,
        de: &'static str,
    ) -> Action {
        Action { value: Value::Number { usual, min, max, unit }, with: [en, de], ..self }
    }

    const fn name(self, what: Choice, needed: bool, en: &'static str, de: &'static str) -> Action {
        Action { value: Value::Name { what, needed }, with: [en, de], ..self }
    }

    const fn listed(self, en: &'static str, de: &'static str) -> Action {
        Action { list: [en, de], ..self }
    }

    const fn repeats(self) -> Action {
        Action { repeats: true, ..self }
    }

    const fn beside(self) -> Action {
        Action { beside: true, ..self }
    }
}

/// Every action.
pub const ACTIONS: &[Action] = &[
    // ---- playback ----
    action("play_pause", "playback", "Play/pause", "Abspielen/Pause").beside(),
    action("play", "playback", "Play", "Abspielen").beside(),
    action("pause", "playback", "Pause", "Pause").beside(),
    action("stop", "playback", "Stop", "Stopp"),
    action("next", "playback", "Next (chapter, episode, track)", "Weiter (Kapitel, Folge, Titel)").beside(),
    action("previous", "playback", "Previous (chapter, episode, track)", "Zurück (Kapitel, Folge, Titel)").beside(),
    action("restart", "playback", "Play from the beginning", "Von vorn abspielen").beside(),
    action("seek_back", "playback", "Jump back", "Zurückspringen")
        .number(Some(10), (1, 3600), "s", "Jump back {}", "{} zurück")
        .repeats()
        .beside(),
    action("seek_forward", "playback", "Jump forward", "Vorspringen")
        .number(Some(10), (1, 3600), "s", "Jump forward {}", "{} vor")
        .repeats()
        .beside(),
    action("shuffle", "playback", "Shuffle on/off", "Zufall an/aus").beside(),
    action("repeat", "playback", "Repeat (off, all, one)", "Wiederholen (aus, alle, einen)").beside(),
    // ---- sound ----
    action("volume_up", "sound", "Louder", "Lauter").repeats().beside(),
    action("volume_down", "sound", "Quieter", "Leiser").repeats().beside(),
    action("mute", "sound", "Mute", "Stumm").beside(),
    action("volume", "sound", "Volume to a level", "Lautstärke auf einen Wert")
        .number(None, (0, 100), "%", "Volume to {}", "Lautstärke auf {}")
        .beside(),
    action("audio_track", "sound", "Next audio track", "Nächste Tonspur").beside(),
    action("audio_later", "sound", "Sound later (video)", "Ton später (Video)")
        .number(Some(50), (10, 1000), "ms", "Sound {} later (video)", "Ton {} später (Video)")
        .repeats()
        .beside(),
    action("audio_earlier", "sound", "Sound earlier (video)", "Ton früher (Video)")
        .number(Some(50), (10, 1000), "ms", "Sound {} earlier (video)", "Ton {} früher (Video)")
        .repeats()
        .beside(),
    action("surround", "sound", "5.1 surround on/off", "5.1-Surround an/aus").beside(),
    action("surround_next", "sound", "Next surround preset", "Nächste Raumklang-Voreinstellung").beside(),
    // ---- live TV and radio ----
    action("live_tv", "tv", "Live TV (last channel)", "Fernsehen (letzter Sender)"),
    action("channel", "tv", "Go to a channel", "Zu einem Sender").name(
        Choice::Channel,
        true,
        "Channel {}",
        "Sender {}",
    ),
    action("channel_up", "tv", "Next channel or station", "Nächster Sender").repeats(),
    action("channel_down", "tv", "Previous channel or station", "Vorheriger Sender").repeats(),
    action("channel_previous", "tv", "Back to the last channel (live TV)", "Zurück zum letzten Sender (Fernsehen)"),
    action("live", "tv", "Back to live, after a pause", "Wieder live, nach einer Pause"),
    action("record", "tv", "Start or stop recording", "Aufnahme starten oder beenden").beside(),
    action("guide", "tv", "TV guide on the TV", "TV-Programm auf dem Fernseher"),
    action("guide_page", "tv", "Illustrated TV guide on the TV", "Bebildertes TV-Programm auf dem Fernseher"),
    action("teletext", "tv", "Teletext on the TV", "Videotext auf dem Fernseher").number(
        None,
        (100, 899),
        "",
        "Teletext page {}",
        "Videotextseite {}",
    ),
    action("radio", "tv", "Radio (last station)", "Radio (letzter Sender)"),
    action("station", "tv", "Play a radio station", "Einen Radiosender einschalten").name(
        Choice::Station,
        true,
        "Radio: {}",
        "Radio: {}",
    ),
    // ---- music, web, information pages, photos ----
    action("music", "open", "Music (the queue)", "Musik (die Warteschlange)"),
    action("playlist", "open", "Play a playlist", "Eine Playlist abspielen").name(
        Choice::Playlist,
        true,
        "Playlist {}",
        "Playlist {}",
    ),
    action("online_playlist", "open", "Play a playlist of online videos", "Eine Playlist aus Online-Videos abspielen")
        .name(Choice::OnlinePlaylist, true, "Online playlist {}", "Online-Playlist {}"),
    action("web", "open", "Open the last web page", "Die letzte Webseite öffnen")
        .name(Choice::Page, false, "Web page {}", "Webseite {}")
        .listed("Open a web page", "Eine Webseite öffnen"),
    action("info_page", "open", "Information page 1", "Infoseite 1")
        .name(Choice::InfoPage, false, "Information page {}", "Infoseite {}")
        .listed("Show an information page", "Eine Infoseite zeigen"),
    action("photos", "open", "Photos (the last ones shown)", "Fotos (die zuletzt gezeigten)")
        .name(Choice::Album, false, "Photos: {}", "Fotos: {}")
        .listed("Show photos", "Fotos zeigen"),
    // ---- picture and display ----
    action("whats_on", "picture", "Show what is on", "Zeigen, was läuft").beside(),
    action("picture", "picture", "Picture off/on", "Bild aus/an").beside(),
    action("subtitles", "picture", "Next subtitles", "Nächste Untertitel"),
    action("zoom", "picture", "Zoom (black bars, fill)", "Zoom (schwarze Balken, füllen)"),
    action("aspect", "picture", "Aspect ratio", "Seitenverhältnis"),
    action("deinterlace", "picture", "Deinterlace", "Deinterlacing"),
    action("quality", "picture", "Picture quality", "Bildqualität"),
    action("statistics", "picture", "Statistics on the TV", "Statistik auf dem Fernseher"),
    // ---- lights ----
    action("lights", "lights", "Lights on/off", "Licht an/aus")
        .name(Choice::Room, false, "Lights on/off: {}", "Licht an/aus: {}")
        .beside(),
    action("lights_on", "lights", "Lights on", "Licht an")
        .name(Choice::Room, false, "Lights on: {}", "Licht an: {}")
        .beside(),
    action("lights_off", "lights", "Lights off", "Licht aus")
        .name(Choice::Room, false, "Lights off: {}", "Licht aus: {}")
        .beside(),
    action("lights_brighter", "lights", "Lights brighter", "Licht heller")
        .name(Choice::Room, false, "Lights brighter: {}", "Licht heller: {}")
        .repeats()
        .beside(),
    action("lights_dimmer", "lights", "Lights dimmer", "Licht dunkler")
        .name(Choice::Room, false, "Lights dimmer: {}", "Licht dunkler: {}")
        .repeats()
        .beside(),
    action("scene", "lights", "Recall a scene", "Eine Szene abrufen")
        .name(Choice::Scene, true, "Scene {}", "Szene {}")
        .beside(),
    action("scene_next", "lights", "Next scene", "Nächste Szene")
        .name(Choice::Room, false, "Next scene: {}", "Nächste Szene: {}")
        .beside(),
    action("atmosphere", "lights", "Start or stop an atmosphere", "Eine Atmosphäre starten oder beenden")
        .name(Choice::Atmosphere, true, "Atmosphere {}", "Atmosphäre {}")
        .beside(),
    action("music_lights", "lights", "Music lights on/off", "Licht zur Musik an/aus").beside(),
    action("routine", "lights", "Start or stop a routine", "Eine Routine starten oder beenden")
        .name(Choice::Routine, true, "Routine {}", "Routine {}")
        .beside(),
    // ---- the TV and keys ----
    action("tv_power", "other", "Switch the TV on or off", "Fernseher ein- oder ausschalten").beside(),
    action("tv_on", "other", "Switch the TV on", "Fernseher einschalten").beside(),
    action("tv_off", "other", "Switch the TV off", "Fernseher ausschalten").beside(),
    action("key", "other", "Act as another key", "Wie eine andere Taste wirken").name(
        Choice::Key,
        true,
        "As the key: {}",
        "Wie die Taste: {}",
    ),
    action("usual", "other", "As usual", "Wie üblich"),
    action("none", "other", "Nothing", "Nichts").beside(),
];

/// Actions as they were called before 0.8.47.
const RENAMED: &[(&str, &str)] = &[
    ("seek_back_minute", "seek_back:60"),
    ("seek_forward_minute", "seek_forward:60"),
    ("info_page_2", "info_page:2"),
    ("info_page_3", "info_page:3"),
    ("info_page_4", "info_page:4"),
    ("info", "statistics"),
    ("osd", "whats_on"),
];

/// Longest value of an action, in characters.
const MAX_VALUE: usize = 200;

/// An action with its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Do {
    pub action: &'static Action,
    pub value: Option<String>,
}

impl Do {
    /// Read `name` or `name:value`; the error says what is wrong.
    pub fn parse(s: &str) -> Result<Do, String> {
        let s = s.trim();
        let (name, value) = s.split_once(':').map_or((s, None), |(n, v)| (n.trim_end(), Some(v.trim())));
        let action = ACTIONS
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| format!("no action \"{name}\" (prmpctl keys actions lists them)"))?;
        let value = value.filter(|v| !v.is_empty());
        let value = match (action.value, value) {
            (Value::None, None) => None,
            (Value::None, Some(_)) => return Err(format!("{name} takes no value")),
            (Value::Number { usual, .. }, None) if usual.is_some() || name.eq_ignore_ascii_case("teletext") => None,
            (Value::Number { min, max, unit, .. }, v) => {
                let n = v.and_then(|v| v.strip_suffix(unit).unwrap_or(v).trim().parse::<i64>().ok());
                let n = n.filter(|n| (min..=max).contains(n));
                let n = n.ok_or_else(|| format!("{name} needs a number from {min} to {max}, e.g. {name}:{max}"))?;
                Some(n.to_string())
            }
            (Value::Name { needed: true, what }, None) => {
                return Err(format!("{name} needs a value, e.g. {name}:{}", what.example()));
            }
            (Value::Name { .. }, None) => None,
            (Value::Name { .. }, Some(v)) if v.chars().count() > MAX_VALUE || v.chars().any(char::is_control) => {
                return Err(format!("{name}: at most {MAX_VALUE} characters"));
            }
            (Value::Name { what: Choice::Key, .. }, Some(v)) => {
                Some(Key::parse(v).ok_or_else(|| format!("no key \"{v}\""))?.name())
            }
            (Value::Name { .. }, Some(v)) => Some(v.to_string()),
        };
        // The usual value need not be said.
        let usual = matches!(action.value, Value::Number { usual: Some(u), .. } if value == Some(u.to_string()));
        Ok(Do { action, value: value.filter(|_| !usual) })
    }

    /// As it is written.
    pub fn name(&self) -> String {
        match &self.value {
            Some(v) => format!("{}:{v}", self.action.name),
            None => self.action.name.to_string(),
        }
    }

    /// The number given, or the usual one.
    pub fn number(&self) -> Option<i64> {
        let Value::Number { usual, .. } = self.action.value else { return None };
        self.value.as_ref().and_then(|v| v.parse().ok()).or(usual)
    }

    /// The other key this one acts as.
    pub fn key(&self) -> Option<Key> {
        (self.action.name == "key").then(|| Key::parse(self.value.as_deref()?)).flatten()
    }

    /// What it is called, with its value.
    pub fn text(&self, lang: Lang) -> String {
        let i = usize::from(lang == Lang::De);
        let value = match self.action.value {
            Value::Number { unit, .. } => self.number().map(|n| with_unit(n, unit)),
            Value::Name { what: Choice::Key, .. } => self.key().map(|k| k.text(lang)),
            _ => self.value.clone(),
        };
        match value {
            Some(v) => self.action.with[i].replace("{}", &v),
            None => self.action.text[i].to_string(),
        }
    }

    /// Holding the key repeats it.
    pub fn repeats(&self) -> bool {
        match self.key() {
            Some(k) => k.repeats(),
            None => self.action.repeats,
        }
    }
}

/// "10 s", "1 min", "50 ms", "30 %".
fn with_unit(n: i64, unit: &str) -> String {
    match unit {
        "s" if n >= 60 && n % 60 == 0 => format!("{} min", n / 60),
        "" => n.to_string(),
        u => format!("{n} {u}"),
    }
}

impl Choice {
    /// What the interface calls it.
    pub fn name(self) -> &'static str {
        match self {
            Choice::Channel => "channel",
            Choice::Station => "station",
            Choice::Playlist => "playlist",
            Choice::OnlinePlaylist => "online_playlist",
            Choice::Page => "web",
            Choice::InfoPage => "info_page",
            Choice::Album => "album",
            Choice::Room => "room",
            Choice::Scene => "scene",
            Choice::Atmosphere => "atmosphere",
            Choice::Routine => "routine",
            Choice::Key => "key",
        }
    }

    /// A value, for the messages and the documentation.
    pub fn example(self) -> &'static str {
        match self {
            Choice::Channel => "12",
            Choice::Station => "3",
            Choice::Playlist | Choice::OnlinePlaylist => "Evening",
            Choice::Page => "Weather",
            Choice::InfoPage => "2",
            Choice::Album => "Summer 2026",
            Choice::Room => "Kitchen",
            Choice::Scene => "Kitchen/Evening",
            Choice::Atmosphere => "Kitchen/Ocean",
            Choice::Routine => "Wake up",
            Choice::Key => "red",
        }
    }
}

/// Assignments as stored by an older player, or written in the
/// configuration: names as they are now. Those that make no sense are left
/// out, each with a reason.
pub fn read_assigned(m: &BTreeMap<String, String>) -> (BTreeMap<String, String>, Vec<String>) {
    let (mut out, mut bad) = (BTreeMap::new(), Vec::new());
    for (k, a) in m {
        let a = RENAMED.iter().find(|(old, _)| old == a).map_or(a.as_str(), |(_, new)| new);
        match (crate::keys::Slot::parse(k), Do::parse(a)) {
            (Some(s), Ok(d)) => {
                out.insert(s.name(), d.name());
            }
            (None, _) => bad.push(format!("no key \"{k}\" (prmpctl keys names lists them)")),
            (_, Err(e)) => bad.push(format!("{k}: {e}")),
        }
    }
    (out, bad)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn the_list() {
        let names: BTreeSet<_> = ACTIONS.iter().map(|a| a.name).collect();
        assert_eq!(names.len(), ACTIONS.len(), "every name once");
        for a in ACTIONS {
            assert!(GROUPS.iter().any(|g| g.0 == a.group), "{}: group", a.name);
            assert!(a.text.iter().chain(&a.list).all(|t| !t.is_empty() && !t.contains("{}")), "{}", a.name);
            let valued = a.value != Value::None;
            assert!(a.with.iter().all(|t| t.contains("{}") == valued), "{}: text with a value", a.name);
        }
        for (old, new) in RENAMED {
            assert!(!names.contains(old), "{old} means something else now");
            assert_eq!(Do::parse(new).unwrap().name(), *new);
        }
    }

    #[test]
    fn written_and_read() {
        let d = |s: &str| Do::parse(s).map(|d| d.name());
        assert_eq!(d("play_pause").unwrap(), "play_pause");
        assert_eq!(d(" Seek_Back : 60 ").unwrap(), "seek_back:60");
        assert_eq!(d("seek_back:10").unwrap(), "seek_back", "the usual value");
        assert_eq!(d("seek_back:90 s").unwrap(), "seek_back:90");
        assert_eq!(d("channel:Das Erste HD").unwrap(), "channel:Das Erste HD");
        assert_eq!(d("scene:Kitchen/8:30").unwrap(), "scene:Kitchen/8:30");
        assert_eq!(d("web").unwrap(), "web");
        assert_eq!(d("teletext").unwrap(), "teletext");
        assert_eq!(d("teletext:300").unwrap(), "teletext:300");
        assert_eq!(d("key:KEY_EPG").unwrap(), "key:guide");
        for bad in [
            "",
            "launch",
            "play_pause:3",
            "seek_back:0",
            "seek_back:x",
            "volume",
            "volume:101",
            "channel",
            "channel:",
            "key:purple",
            "teletext:99",
            "scene:a\nb",
        ] {
            assert!(Do::parse(bad).is_err(), "{bad}");
        }
        assert!(Do::parse("channel").unwrap_err().contains("channel:12"));
    }

    #[test]
    fn in_words() {
        let t = |s: &str, l| Do::parse(s).unwrap().text(l);
        assert_eq!(t("seek_back", Lang::En), "Jump back 10 s");
        assert_eq!(t("seek_back:60", Lang::De), "1 min zurück");
        assert_eq!(t("seek_forward:90", Lang::De), "90 s vor");
        assert_eq!(t("channel:Arte", Lang::De), "Sender Arte");
        assert_eq!(t("web", Lang::En), "Open the last web page");
        assert_eq!(t("teletext", Lang::En), "Teletext on the TV");
        assert_eq!(t("key:red", Lang::De), "Wie die Taste: Rote Taste");
        assert!(Do::parse("key:up").unwrap().repeats() && !Do::parse("key:red").unwrap().repeats());
    }

    #[test]
    fn older_assignments_go_on_working() {
        let m = |v: &[(&str, &str)]| v.iter().map(|(k, a)| (k.to_string(), a.to_string())).collect::<BTreeMap<_, _>>();
        let old = m(&[
            ("up", "zoom"),
            ("red", "info_page_2"),
            ("blue", "info_page"),
            ("left", "seek_back_minute"),
            ("app1", "osd"),
            ("app2", "info"),
        ]);
        let (new, bad) = read_assigned(&old);
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(
            new,
            m(&[
                ("up", "zoom"),
                ("red", "info_page:2"),
                ("blue", "info_page"),
                ("left", "seek_back:60"),
                ("app1", "whats_on"),
                ("app2", "statistics"),
            ])
        );
        assert_eq!(read_assigned(&new).0, new, "read again: the same");
        let (new, bad) = read_assigned(&m(&[("KEY_EPG", "record"), ("purple", "zoom"), ("up", "launch")]));
        assert_eq!((new, bad.len()), (m(&[("guide", "record")]), 2));
    }
}
