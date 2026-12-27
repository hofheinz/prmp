//! Lights: music diagnostics and tests, atmospheres, routines.

use crate::client::Player;
use crate::text::{find, list, list_or, s, texts, when, word};
use crate::times::{fmt_time, now};
use serde_json::{Value, json};
use std::time::Duration;

#[derive(clap::Subcommand)]
pub enum Cmd {
    /// Atmospheres: a room's lights drift slowly through a palette, without
    /// music (without a command: the palettes and what runs where).
    #[command(visible_alias = "atmosphere")]
    Atmospheres {
        #[command(subcommand)]
        cmd: Option<AtmosphereCmd>,
    },
    /// Routines: a wake-up light, going to sleep, or a scene, atmosphere or
    /// off at a time (without a command: the routines, their next run and
    /// what runs now). Routines are made in the app.
    #[command(visible_alias = "routine")]
    Routines {
        #[command(subcommand)]
        cmd: Option<RoutineCmd>,
    },
    /// What happens to the light commands: music analysis, dropped
    /// commands, Zigbee deliveries per device and recent problems.
    #[command(visible_alias = "diag")]
    Diagnostics {
        /// Count afresh first.
        #[arg(long)]
        reset: bool,
        /// Show it again every 2 seconds.
        #[arg(long)]
        watch: bool,
    },
    /// Play clicks and change the lights with them, then show the results:
    /// sync (a flash per second for a minute: change the lead in the app
    /// until flash and click coincide) or rate (1 to 8 changes per second:
    /// does the light follow?). The rate test flickers.
    Test {
        #[arg(value_enum)]
        kind: Test,
    },
}

#[derive(clap::Subcommand)]
pub enum RoutineCmd {
    /// The routines, their next run and what runs now.
    List,
    /// Start a routine now (by name or ID), whether its lights are on or not.
    Start { routine: String },
    /// Try a routine: a fade in 30 seconds (else 10 seconds of the scene,
    /// atmosphere or off), then the lights are put back as they were.
    Try { routine: String },
    /// Stop a routine under way: the lights stay as they are (after a try
    /// they are put back).
    Stop { routine: String },
    /// Skip a routine's next run.
    Skip {
        routine: String,
        /// Run it after all (undo the skip).
        #[arg(long)]
        undo: bool,
    },
}

#[derive(clap::Subcommand)]
pub enum AtmosphereCmd {
    /// The palettes, and the atmosphere running in each room.
    List,
    /// Start (or change) the atmosphere in a room (by name or ID) with a
    /// palette (by name or ID); speed and levels default to the palette's.
    Start {
        room: String,
        palette: String,
        /// How fast the lights change: 0 (very slow: every 60 s) to 1 (very
        /// fast: every 2 s); 0.32, 0.53 and 0.73 are a change every 20, 10
        /// and 5 s.
        #[arg(long, value_parser = speed_arg)]
        speed: Option<f64>,
        /// The highest brightness, 1 to 254.
        #[arg(long)]
        brightness: Option<u8>,
        /// How far the lights dim in between, 0 to 1.
        #[arg(long)]
        depth: Option<f64>,
    },
    /// Stop the atmosphere in a room (the lights stay as they are).
    Stop { room: String },
    /// Bring back the palettes prmp comes with: deleted ones return, changed
    /// ones are reset (your own palettes stay).
    Restore,
}

/// An atmosphere's speed: a number from 0 to 1.
fn speed_arg(s: &str) -> Result<f64, String> {
    match s.parse::<f64>() {
        Ok(x) if (0.0..=1.0).contains(&x) => Ok(x),
        _ => Err("a number from 0 (very slow) to 1 (very fast)".into()),
    }
}

#[derive(Clone, Copy, PartialEq, clap::ValueEnum)]
pub enum Test {
    Sync,
    Rate,
    Stop,
}

pub fn run(p: &Player, cmd: Cmd) -> anyhow::Result<()> {
    match cmd {
        Cmd::Atmospheres { cmd } => atmospheres(p, cmd.unwrap_or(AtmosphereCmd::List)),
        Cmd::Routines { cmd } => routines(p, cmd.unwrap_or(RoutineCmd::List)),
        Cmd::Diagnostics { reset, watch } => {
            if reset {
                p.post("/lights/diagnostics/reset", json!({}))?;
            }
            loop {
                print_diagnostics(&p.get("/lights/diagnostics")?);
                if !watch {
                    return Ok(());
                }
                std::thread::sleep(Duration::from_secs(2));
                println!();
            }
        }
        Cmd::Test { kind } => test(p, kind),
    }
}

fn atmospheres(p: &Player, cmd: AtmosphereCmd) -> anyhow::Result<()> {
    let a = p.get("/lights/atmospheres")?;
    let (palettes, rooms) = (list(&a, "palettes"), list(&a, "rooms"));
    let values = |x: &Value| format!("(speed {}, brightness {}, depth {})", x["speed"], x["brightness"], x["depth"]);
    match cmd {
        AtmosphereCmd::List => {
            println!("Palettes:");
            for x in palettes {
                let colours = texts(x, "colors").join(" ");
                println!("  {:<12} {:<16} {colours} {}", s(&x["id"]), s(&x["name"]), values(x));
            }
            println!("Rooms:");
            for r in rooms {
                let at = &r["atmosphere"];
                let what = at["palette"].as_str().map_or("-".into(), |x| format!("{x} {}", values(at)));
                let shortcuts = texts(r, "shortcuts").join(", ");
                let shortcuts = if shortcuts.is_empty() { shortcuts } else { format!("  [shortcuts: {shortcuts}]") };
                println!("  {:>4}  {:<20} {what}{shortcuts}", r["id"], s(&r["name"]));
            }
        }
        AtmosphereCmd::Start { room, palette, speed, brightness, depth } => {
            let (r, x) = (find(rooms, &room, "room")?, find(palettes, &palette, "palette")?);
            let body = json!({"palette": x["id"], "speed": speed, "brightness": brightness, "depth": depth});
            p.post(&format!("/lights/groups/{}/atmosphere", r["id"]), body)?;
            println!("Atmosphere {} running in {}.", s(&x["name"]), s(&r["name"]));
        }
        AtmosphereCmd::Stop { room } => {
            let r = find(rooms, &room, "room")?;
            p.delete(&format!("/lights/groups/{}/atmosphere", r["id"]))?;
            println!("Atmosphere in {} stopped.", s(&r["name"]));
        }
        AtmosphereCmd::Restore => {
            p.post("/lights/palettes/restore", json!({}))?;
            println!("Built-in palettes restored.");
        }
    }
    Ok(())
}

fn routines(p: &Player, cmd: RoutineCmd) -> anyhow::Result<()> {
    let a = p.get("/lights/routines")?;
    let on = |key: &str, what: &str, body: Value| -> anyhow::Result<String> {
        let r = find(list(&a, "routines"), key, "routine")?;
        p.post(&format!("/lights/routines/{}/{what}", r["id"]), body)?;
        Ok(s(&r["name"]).into())
    };
    match cmd {
        RoutineCmd::List => print_routines(&a),
        RoutineCmd::Start { routine } => println!("Routine {} started.", on(&routine, "start", json!({}))?),
        RoutineCmd::Try { routine } => {
            let name = on(&routine, "start", json!({"try": true}))?;
            println!("Trying routine {name}: the lights are put back after it.");
        }
        RoutineCmd::Stop { routine } => println!("Routine {} stopped.", on(&routine, "stop", json!({}))?),
        RoutineCmd::Skip { routine, undo } => {
            let name = on(&routine, "skip", json!({"skip": !undo}))?;
            if undo {
                println!("Routine {name} runs next time after all.");
            } else {
                println!("Routine {name}: the next run is skipped.");
            }
        }
    }
    Ok(())
}

fn test(p: &Player, kind: Test) -> anyhow::Result<()> {
    p.post("/lights/test", json!({"kind": word(kind)}))?;
    if kind == Test::Stop {
        println!("Test stopped.");
        return Ok(());
    }
    println!("Test running (prmpctl lights test stop to end it)…");
    let mut last = String::new();
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let d = p.get("/lights/diagnostics")?;
        let t = &d["test"];
        let line = format!("  {}/{} changes, lead {} ms", t["done"], t["changes"], t["lead_ms"]);
        if line != last {
            println!("{line}");
            last = line;
        }
        if t["state"] != "running" {
            println!("Test {}.", s(&t["state"]));
            print_diagnostics(&d);
            return Ok(());
        }
    }
}

/// The routines, their next run and what runs now.
fn print_routines(a: &Value) {
    if a["clock"]["synced"] == false {
        println!("Warning: the player's clock is not synchronised; routines may run at the wrong time.");
    }
    let rooms = list(a, "rooms");
    let room = |id: &Value| rooms.iter().find(|r| r["id"] == *id).map_or("?", |r| s(&r["name"]));
    for r in list_or(a, "routines", "No routines (make them in the app: Lights, menu, Routines).") {
        let act = &r["action"];
        let what = match act["kind"].as_str().unwrap_or("") {
            "wake_up" => format!("wake-up light, {} min", act["minutes"]),
            "sleep" => format!("go to sleep, {} min", act["minutes"]),
            "scene" => {
                let scene = rooms.iter().flat_map(|g| list(g, "scenes")).find(|x| x["id"] == act["scene"]);
                format!("scene {}", scene.map_or("?", |x| s(&x["name"])))
            }
            "atmosphere" => format!("atmosphere {}", s(&act["palette"])),
            "off" => "off".into(),
            k => k.into(),
        };
        let rooms: Vec<&str> = list(r, "rooms").iter().map(room).collect();
        let days: Vec<&str> = list(r, "days")
            .iter()
            .filter_map(Value::as_u64)
            .filter_map(|d| ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].get(d as usize - 1).copied())
            .collect();
        let schedule = match (r["time"].as_str(), r["date"].as_str()) {
            (Some(t), Some(d)) => format!("{d} {t}"),
            (Some(t), None) if days.len() == 7 => format!("daily {t}"),
            (Some(t), None) => format!("{} {t}", days.join(",")),
            _ => "by hand".into(),
        };
        let mut notes = Vec::new();
        if r["enabled"] == false {
            notes.push("off".to_string());
        }
        if r["only_if_off"] == true {
            notes.push("only if the lights are off".into());
        }
        if let Some(m) = r["off_after"].as_u64() {
            notes.push(format!("off after {m} min"));
        }
        println!(
            "{:>4}  {:<20} {what}; {}; {schedule}{}",
            r["id"],
            s(&r["name"]),
            rooms.join(", "),
            if notes.is_empty() { String::new() } else { format!(" ({})", notes.join(", ")) }
        );
        if let Some(t) = r["next"]["at"].as_i64() {
            if r["skipped"] == true {
                println!("        next: {} skipped; then {}", fmt_time(t), when(&r["after"]["at"]));
            } else {
                println!("        next: {}", fmt_time(t));
            }
        }
        let run = &r["running"];
        if run.is_object() {
            let mut line = format!("        running ({:.0} %)", run["progress"].as_f64().unwrap_or(0.0) * 100.0);
            if run["try"] == true {
                line.push_str(", a try");
            }
            if let Some(off) = run["off_ms"].as_i64() {
                line.push_str(&format!(", off at {}", fmt_time(off / 1000)));
            }
            println!("{line}");
        }
    }
}

fn ms(v: &Value) -> String {
    v.as_u64().map(|m| format!("{m} ms")).unwrap_or_else(|| "-".into())
}

/// The lights' diagnostics.
fn print_diagnostics(d: &Value) {
    let set = &d["settings"];
    println!(
        "Music lights: {} ({}), lead {} ms, lights: {}",
        if set["enabled"] == true { "on" } else { "off" },
        s(&set["effect"]),
        set["lead_ms"],
        texts(set, "lights").join(", ")
    );
    let m = &d["music"];
    if m.is_object() {
        let e = &m["effect"];
        let g = &m["grid"];
        println!(
            "  last {} s: {} onsets ({} strong), {} pulses on beats, {} on onsets ({} behind the lead), {} too close",
            m["seconds"],
            e["onsets"],
            e["strong_onsets"],
            e["grid_pulses"],
            e["onset_pulses"],
            e["onset_pulses_behind"],
            e["too_close"]
        );
        println!(
            "  commands: {} sent, {} dropped (late), {} dropped (budget), {} waited",
            m["sent"], m["dropped_late"], m["dropped_budget"], m["deferred"]
        );
        println!(
            "  pacing: {} dropped (light not ready), slowed {} times, widest gap {} ms",
            m["dropped_pace"], m["slowed"], m["pace_ms"]
        );
        if g.is_object() {
            println!(
                "  tempo {} BPM, confidence {} ({})",
                g["bpm"],
                g["confidence"],
                if g["used"] == true { "used" } else { "too unsure, onsets used" }
            );
        } else {
            println!("  no tempo found");
        }
    }
    let t = &d["test"];
    if t.is_object() {
        println!("Test: {} ({}), lead {} ms", s(&t["kind"]), s(&t["state"]), t["lead_ms"]);
        for st in list(t, "steps") {
            let rate = st["rate"].as_f64().unwrap_or(0.0);
            let mut line = format!("  {rate}/s: {} due, {} sent", st["due"], st["sent"]);
            if st["unconfirmed"].as_u64().unwrap_or(0) > 0 {
                line += " without confirmation (Zigbee2MQTT)";
            } else {
                line += &format!(
                    ", {} acknowledged (median {}, max {})",
                    st["delivered"],
                    ms(&st["latency"]["median_ms"]),
                    ms(&st["latency"]["max_ms"])
                );
            }
            if st["failed"].as_u64().unwrap_or(0) > 0 {
                line += &format!(", {} FAILED {}", st["failed"], st["errors"]);
            }
            for k in ["late", "missed"] {
                if st[k].as_u64().unwrap_or(0) > 0 {
                    line += &format!(", {} {k}", st[k]);
                }
            }
            println!("{line}");
            for r in list(st, "readback") {
                let light = s(&r["light"]);
                match (r["level"].as_u64(), r["error"].as_str()) {
                    (Some(l), _) => println!(
                        "    {light} reports {l}, last sent {} {}",
                        r["expected"],
                        if r["ok"] == true { "(ok)" } else { "(MISSED A CHANGE)" }
                    ),
                    (None, Some("not_available")) => {}
                    (None, e) => println!("    {light}: no answer ({})", e.unwrap_or("?")),
                }
            }
        }
    }
    let z = &d["zigbee"];
    if z.is_object() {
        println!(
            "Zigbee ({}, last {} s): {} frames, {} confirmed, failed {}, confirm median {} / p90 {} / max {}, stick busy {}x, disconnects {}",
            if z["connected"] == true { "connected" } else { "NOT CONNECTED" },
            z["seconds"],
            z["sent"],
            z["delivered"],
            z["failed"],
            ms(&z["latency"]["median_ms"]),
            ms(&z["latency"]["p90_ms"]),
            ms(&z["latency"]["max_ms"]),
            z["slot_waits"],
            z["disconnects"]
        );
        for dev in list(z, "devices") {
            println!(
                "  {}: {} sent, {} confirmed, {} failed, median {}, link quality {}, rssi {}, heard {} s ago",
                s(&dev["name"]),
                dev["sent"],
                dev["delivered"],
                dev["failed"],
                ms(&dev["latency"]["median_ms"]),
                dev["lqi"],
                dev["rssi"],
                dev["heard_s_ago"]
            );
        }
        let problems = list(z, "problems");
        if !problems.is_empty() {
            println!("  recent problems (newest first):");
        }
        for p in problems.iter().take(10) {
            let ago = (now() - p["at"].as_i64().unwrap_or(0) / 1000).max(0);
            println!("    {ago:>5} s ago  {}: {}", s(&p["target"]), s(&p["what"]));
        }
    } else {
        println!("Zigbee: delivery statistics only with prmp's own coordinator.");
    }
}
