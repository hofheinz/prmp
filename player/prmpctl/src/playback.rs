//! What plays, the volume, the TV itself, and the player's settings.

use crate::client::{Player, refused};
use crate::text::{list, s, texts, word};
use crate::times::parse_position;
use anyhow::{Context, bail};
use serde_json::{Value, json};

#[derive(clap::Subcommand)]
pub enum Cmd {
    /// Show what plays, the volume, the TV, scans and paired devices.
    Status {
        /// Everything the player says about itself, as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Play: continue what is paused, or start the queue (as the app's play
    /// button). Films, channels, recordings and stations have their own
    /// commands to start them.
    Play {
        /// Switch the TV to the player even if it shows another input.
        #[arg(long)]
        force: bool,
    },
    /// Pause.
    Pause,
    /// Play or pause, whatever plays.
    Toggle {
        /// Switch the TV to the player even if it shows another input.
        #[arg(long)]
        force: bool,
    },
    /// Stop whatever plays (music, video, live TV, radio, a web page).
    Stop,
    /// The next track, chapter, episode, channel or station.
    Next,
    /// The previous one (or back to the start).
    Previous,
    /// Jump to a position (1:23:45, 83:12, 90 for seconds) or by some time
    /// (+30, -1:00, +5m).
    Seek {
        #[arg(allow_hyphen_values = true)]
        position: String,
    },
    /// The volume: up, down, mute (again: sound on), unmute, or a level from
    /// 0 to 100 where the player sets the volume itself. Without one: show it.
    Volume {
        #[arg(value_parser = volume_arg)]
        change: Option<String>,
    },
    /// Switch the TV on (showing the player), to standby, or the other way
    /// round, by HDMI-CEC. What plays stops or pauses when it goes off, as
    /// with the TV's own remote.
    TvPower {
        #[arg(value_enum)]
        change: Power,
    },
    /// The player's settings, for all apps: list them, show one, or change
    /// it, e.g. `settings subtitles on`.
    #[command(visible_alias = "setting")]
    Settings {
        /// Its name, as in the list.
        name: Option<String>,
        value: Option<String>,
    },
}

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Power {
    On,
    Off,
    Toggle,
}

fn volume_arg(v: &str) -> Result<String, String> {
    match v {
        "up" | "down" | "mute" | "unmute" => Ok(v.into()),
        n if n.parse::<u8>().is_ok_and(|n| n <= 100) => Ok(v.into()),
        _ => Err("up, down, mute, unmute or a number from 0 to 100".into()),
    }
}

pub fn run(p: &Player, cmd: Cmd) -> anyhow::Result<()> {
    let st = match cmd {
        Cmd::Status { json: true } => {
            println!("{}", serde_json::to_string_pretty(&p.status()?)?);
            return Ok(());
        }
        Cmd::Status { json: false } => return status(p),
        Cmd::Settings { name, value } => return settings(p, name, value),
        Cmd::Volume { change } => {
            let st = match change {
                Some(c) => p.post(&format!("/volume/{c}"), json!({}))?,
                None => p.status()?,
            };
            println!("{}", volume_line(&st));
            return Ok(());
        }
        Cmd::TvPower { change } => {
            println!("{}", tv_line(&p.post(&format!("/tv-power/{}", word(change)), json!({}))?));
            return Ok(());
        }
        Cmd::Play { force } => p.post("/player/play", json!({"force": force}))?,
        Cmd::Toggle { force } => p.post("/player/toggle", json!({"force": force}))?,
        Cmd::Pause => p.post("/player/pause", json!({}))?,
        Cmd::Stop => p.post("/player/stop", json!({}))?,
        Cmd::Next => p.post("/player/next", json!({}))?,
        Cmd::Previous => p.post("/player/previous", json!({}))?,
        Cmd::Seek { position } => {
            let (ms, jump) = parse_position(&position)?;
            seek(p, ms, jump)?
        }
    };
    println!("{}", now_line(&st));
    Ok(())
}

/// Jump in what plays: to `ms`, or by it (`jump`).
fn seek(p: &Player, ms: i64, jump: bool) -> anyhow::Result<Value> {
    let to = if jump {
        let st = p.status()?;
        if st["radio"].is_object() {
            bail!("the radio plays: there is nowhere to jump");
        }
        st["video"]["position_ms"].as_i64().or(st["position_ms"].as_i64()).unwrap_or(0) + ms
    } else {
        ms
    };
    p.post("/player/seek", json!({"position_ms": to.max(0)}))
        .map_err(|e| if refused(&e, "empty_queue") { anyhow::anyhow!("nothing plays") } else { e })
}

fn status(p: &Player) -> anyhow::Result<()> {
    let st = p.status()?;
    let server = &st["server"];
    println!("{} (prmpd {}, interface {})", s(&server["name"]), s(&server["version"]), server["api_version"]);
    if s(&server["version"]) != env!("CARGO_PKG_VERSION") {
        println!("           prmpctl is {}: restart prmpd after an update", env!("CARGO_PKG_VERSION"));
    }
    println!("Plays:     {}", now_line(&st));
    println!("Volume:    {}", volume_line(&st));
    println!("TV:        {}", tv_line(&st));
    let mut scans = Vec::new();
    for (what, key) in [("music", "music_scan"), ("videos", "video_scan")] {
        if st[key]["scanning"] == true {
            scans.push(what);
        }
    }
    if !scans.is_empty() {
        println!("Scanning:  {}", scans.join(", "));
    }
    println!("Parts:     {}", texts(server, "capabilities").join(", "));
    let net = p.get("/pairing")?;
    println!("Addresses: {}, port {}", texts(&net, "addresses").join(", "), net["port"]);
    let devices = p.get("/devices")?;
    println!("Devices:   {} paired", list(&devices, "devices").len());
    Ok(())
}

/// The volume, in one line.
fn volume_line(st: &Value) -> String {
    let v = &st["volume"];
    let level = |v: &Value| if v["muted"] == true { "muted".to_string() } else { format!("{} %", v["level"]) };
    match v["kind"].as_str() {
        Some("software") => level(v),
        Some("cec") => format!("set by the TV or soundbar; the player's own {}", level(&v["player"])),
        _ => format!("not controlled; the player's own {}", level(&v["player"])),
    }
}

/// The TV itself, in one line.
fn tv_line(st: &Value) -> String {
    let p = &st["power"];
    if p["cec"] != true {
        return "no HDMI-CEC".into();
    }
    let on = match p["tv"].as_str() {
        Some("on") => "on",
        Some("standby") => "standby",
        Some("to_on") => "coming on",
        Some("to_standby") => "going to standby",
        _ => "not known",
    };
    if p["active_source"] == true { format!("{on}, showing the player") } else { on.into() }
}

/// What plays, in one line.
pub fn now_line(st: &Value) -> String {
    let v = &st["video"];
    if v.is_object() {
        let what = v["channel"]["name"].as_str().or(v["title"].as_str()).unwrap_or("?");
        let of = match v["online"]["count"].as_u64() {
            Some(n) if n > 1 => format!(", {} of {n}", v["online"]["index"].as_u64().unwrap_or(0) + 1),
            _ => String::new(),
        };
        let wait = match v["wait_ms"].as_u64() {
            Some(ms) => format!(", starts in about {} s", ms.div_ceil(1000)),
            None => String::new(),
        };
        return format!("{what} ({}{wait}{of}).", s(&v["state"]));
    }
    let begins = &st["starting"];
    if let Some(what) = begins["name"].as_str().filter(|n| !n.is_empty()) {
        return format!("{what} (starting).");
    }
    let w = &st["web"];
    if w.is_object() {
        let what = w["name"].as_str().filter(|n| !n.is_empty()).or(w["url"].as_str()).unwrap_or("?");
        let state = match (w["watching"] == true, w["playing"] == true, w["paused"] == true) {
            (false, _, _) => "choosing",
            (true, true, _) => "playing",
            (true, _, true) => "paused",
            _ => "open",
        };
        return format!("Web page {what} ({state}).");
    }
    let r = &st["radio"];
    if r.is_object() {
        return format!("Radio {} ({}).", s(&r["station"]["name"]), s(&r["state"]));
    }
    let t = &st["current"]["track"];
    match st["state"].as_str() {
        Some(state) if t.is_object() && state != "stopped" => {
            format!("{} – {} ({state}).", s(&t["artist"]), s(&t["title"]))
        }
        _ => "Nothing plays.".into(),
    }
}

/// A setting: its name in the interface, what it is, its values (none:
/// asked from the player).
struct Setting(&'static str, &'static str, &'static [&'static str]);

const ON_OFF: &[&str] = &["on", "off"];
const SETTINGS: &[Setting] = &[
    Setting("shuffle", "play the queue in random order", ON_OFF),
    Setting("repeat", "repeat the queue, or the track", &["off", "all", "one"]),
    Setting("replaygain", "even out the loudness of music", &["auto", "album", "track", "off"]),
    Setting("layout", "speakers", &["stereo", "5.1"]),
    Setting("upmix", "stereo on 5.1 speakers", &[]),
    Setting("volume_on_tv", "show the volume on the TV when it changes", ON_OFF),
    Setting("subtitles", "at the start of a video", &["off", "forced", "on"]),
    Setting("video_mode", "display mode for videos", &[]),
    Setting("black_bars", "remove black bars by themselves", &["never", "always", "dvd"]),
    Setting("online_autoplay", "playlists of online videos go on by themselves", ON_OFF),
    Setting("tv_standby", "when the TV goes to standby", &["pause", "stop", "rewake"]),
    Setting("tv_on", "when the TV comes on", &["live_tv", "resume", "blank"]),
    Setting("tv_on_idle", "… and nothing was on before", &["blank", "live_tv", "radio"]),
];

fn shown(v: &Value) -> String {
    match v {
        Value::Bool(true) => "on".into(),
        Value::Bool(false) => "off".into(),
        v => s(v).into(),
    }
}

fn settings(p: &Player, name: Option<String>, value: Option<String>) -> anyhow::Result<()> {
    let Some(name) = name else {
        let st = p.status()?;
        for Setting(name, what, values) in SETTINGS {
            let values = if values.is_empty() { format!("see `settings {name}`") } else { values.join(", ") };
            println!("{name:<16} {:<8} {what} ({values})", shown(&st[*name]));
        }
        return Ok(());
    };
    let name = name.replace('-', "_");
    let Setting(name, what, values) = SETTINGS
        .iter()
        .find(|s| s.0 == name)
        .with_context(|| format!("no setting \"{name}\" (`prmpctl settings` lists them)"))?;
    let st = match value {
        None => p.status()?,
        Some(v) => {
            if !values.is_empty() && !values.contains(&v.as_str()) {
                bail!("{name}: {}", values.join(", "));
            }
            let v = if *values == ON_OFF { json!(v == "on") } else { json!(v) };
            p.put("/player/options", json!({*name: v}))?
        }
    };
    println!("{name}: {} ({what})", shown(&st[*name]));
    match *name {
        "video_mode" => {
            println!("auto: follows each video.");
            let r = p.get("/player/video-modes")?;
            match list(&r, "modes") {
                [] => println!("No TV connected (or its modes cannot be read)."),
                modes => {
                    println!("Modes of {}:", s(&r["connector"]));
                    for m in modes {
                        let preferred = if m["preferred"] == true { "  (preferred)" } else { "" };
                        println!("  {}{preferred}", s(&m["name"]));
                    }
                }
            }
        }
        "upmix" => {
            let r = p.get("/player/upmix")?;
            let names: Vec<&str> = list(&r, "presets").iter().map(|x| s(&x["name"])).collect();
            println!("Values: {}, custom (as set in the app)", names.join(", "));
        }
        _ => println!("Values: {}", values.join(", ")),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_plays() {
        assert_eq!(now_line(&json!({"state": "stopped"})), "Nothing plays.");
        assert_eq!(
            now_line(&json!({"state": "playing", "current": {"track": {"artist": "A", "title": "T"}}})),
            "A – T (playing)."
        );
        assert_eq!(
            now_line(&json!({"video": {"title": "x", "channel": {"name": "SRF 1"}, "state": "playing"}})),
            "SRF 1 (playing)."
        );
        assert_eq!(
            now_line(&json!({"video": {"title": "x", "state": "loading", "online": {"count": 3, "index": 1}}})),
            "x (loading, 2 of 3)."
        );
        assert_eq!(
            now_line(&json!({"video": {"title": "x", "state": "loading", "wait_ms": 5100}})),
            "x (loading, starts in about 6 s)."
        );
        assert_eq!(now_line(&json!({"starting": {"kind": "online", "name": "x"}, "state": "paused"})), "x (starting).");
        assert_eq!(
            now_line(&json!({"web": {"name": "Football", "playing": true, "watching": true}})),
            "Web page Football (playing)."
        );
        assert_eq!(now_line(&json!({"web": {"name": "Football", "playing": true}})), "Web page Football (choosing).");
        assert_eq!(now_line(&json!({"radio": {"station": {"name": "R"}, "state": "playing"}})), "Radio R (playing).");
    }

    #[test]
    fn volume_and_tv() {
        assert!(volume_arg("70").is_ok() && volume_arg("mute").is_ok() && volume_arg("101").is_err());
        assert_eq!(volume_line(&json!({"volume": {"kind": "software", "level": 40, "muted": false}})), "40 %");
        let cec = json!({"volume": {"kind": "cec", "player": {"level": 100, "muted": true}}});
        assert_eq!(volume_line(&cec), "set by the TV or soundbar; the player's own muted");
        assert_eq!(tv_line(&json!({"power": {"cec": false}})), "no HDMI-CEC");
        let on = json!({"power": {"cec": true, "tv": "on", "active_source": true}});
        assert_eq!(tv_line(&on), "on, showing the player");
    }
}
