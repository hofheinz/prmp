//! Recordings of live TV.

use crate::client::{Player, refused};
use crate::playback::now_line;
use crate::text::{gb, list, list_or, s};
use crate::times::{fmt_span, fmt_time, now, parse_length, parse_when};
use crate::tv::{channel, programmes};
use anyhow::bail;
use serde_json::{Value, json};

#[derive(clap::Subcommand)]
pub enum Cmd {
    /// List them: planned, running, done (newest first).
    List,
    /// Plan a recording. From the guide: the next programme on CHANNEL whose
    /// title has the words given, or without words the programme on at --at
    /// (default: now). Any stretch of time, also without a guide: --for or
    /// --until (from --at, default now). The extra minutes before and after
    /// ([recordings]) are added by the player.
    ///
    /// Times: now, +30m, 20:15 (the next 20:15), "tomorrow 20:15",
    /// "2026-12-24 20:15", "24.12. 20:15". Lengths: 90m, 1h30m, 1:30.
    Add(Add),
    /// Cancel a planned recording, or end a running one (what it got is kept).
    Cancel { id: i64 },
    /// Delete a recording and its file.
    #[command(visible_alias = "delete")]
    Remove { id: i64 },
    /// Play a recording on the TV, from where it was left.
    Play {
        id: i64,
        /// From the start.
        #[arg(long)]
        from_start: bool,
        /// Switch the TV to the player even if it shows another input.
        #[arg(long)]
        force: bool,
    },
}

#[derive(clap::Args)]
pub struct Add {
    /// The channel: its number, its name, or a part of the name.
    channel: String,
    /// Words of the programme's title (or subtitle) in the guide.
    title: Vec<String>,
    /// The programme on at this time, or the first with the title from
    /// then; with --for or --until, the start.
    #[arg(long)]
    at: Option<String>,
    /// Record until this time (a stretch of time, not a programme).
    #[arg(long, conflicts_with = "length")]
    until: Option<String>,
    /// Record this long (a stretch of time, not a programme).
    #[arg(long = "for", value_name = "LENGTH")]
    length: Option<String>,
    /// The recording's name (default: the programme's title; for a
    /// stretch of time the words given, else the channel's name).
    #[arg(long)]
    name: Option<String>,
}

pub fn run(p: &Player, cmd: Cmd) -> anyhow::Result<()> {
    match cmd {
        Cmd::List => print(&p.get("/recordings")?),
        Cmd::Add(a) => add(p, a)?,
        Cmd::Cancel { id } => {
            p.post(&format!("/recordings/{id}/stop"), json!({}))?;
            println!("Recording {id} cancelled (or ended; what it got is kept).");
        }
        Cmd::Remove { id } => {
            p.delete(&format!("/recordings/{id}")).map_err(|e| {
                if refused(&e, "recording") {
                    anyhow::anyhow!(
                        "recording {id} is still running: end it with \"prmpctl recordings cancel {id}\" first"
                    )
                } else {
                    e
                }
            })?;
            println!("Recording {id} deleted.");
        }
        Cmd::Play { id, from_start, force } => {
            let body = json!({"resume": !from_start, "force": force});
            println!("{}", now_line(&p.post(&format!("/recordings/{id}/play"), body)?));
        }
    }
    Ok(())
}

/// The recordings, newest first, with the space they take.
fn print(r: &Value) {
    for rec in list_or(r, "recordings", "No recordings.") {
        let mut line = format!(
            "{:>4}  {:<9}  {}  {}  {}",
            rec["id"],
            s(&rec["state"]),
            fmt_span(rec["start"].as_i64().unwrap_or(0), rec["stop"].as_i64().unwrap_or(0)),
            s(&rec["channel"]),
            s(&rec["title"]),
        );
        if let Some(b) = rec["bytes"].as_u64().filter(|b| *b > 0) {
            line.push_str(&format!("  ({})", gb(b)));
        }
        if r["playing"].is_i64() && r["playing"] == rec["id"] {
            line.push_str("  [playing]");
        }
        if let Some(e) = rec["error"].as_str() {
            line.push_str(&format!("  – {e}"));
        }
        println!("{line}");
    }
    let space = &r["space"];
    if let (Some(used), Some(free)) = (space["used"].as_u64(), space["free"].as_u64()) {
        println!("Space: {} used, {} free.", gb(used), gb(free));
    }
}

/// Plan a recording: a stretch of time (`--until` or `--for`), else a
/// programme from the guide (see [`pick_programme`]).
fn add(p: &Player, a: Add) -> anyhow::Result<()> {
    let now = now();
    let ch = channel(p, &a.channel)?;
    let on = s(&ch["name"]);
    let from = a.at.map(|a| parse_when(&a, now)).transpose()?.unwrap_or(now);
    let stop = match (a.until, a.length) {
        (Some(u), _) => {
            let t = parse_when(&u, from)?;
            Some(if t > from { t } else { t + 86_400 })
        }
        (None, Some(l)) => Some(from + parse_length(&l)?),
        (None, None) => None,
    };
    let words = a.title.join(" ");
    let body = if let Some(stop) = stop {
        let title = a.name.or(Some(words).filter(|w| !w.is_empty()));
        json!({"channel": ch["id"], "start": from, "stop": stop, "title": title})
    } else {
        let r = programmes(p, &ch, from - 12 * 3600, from + 8 * 86_400)?;
        let all = list(&r, "programmes");
        let Some(x) = pick_programme(all, &a.title, from) else {
            if all.is_empty() {
                bail!(
                    "the guide has no programmes for {on} (prmpctl live-tv guide); give --for or --until to record a stretch of time"
                );
            }
            if words.is_empty() {
                bail!("nothing on {on} at {} in the guide; give --for or --until", fmt_time(from));
            }
            bail!("no programme \"{words}\" on {on} in the guide");
        };
        let title = a.name.map_or_else(|| x["title"].clone(), Value::from);
        json!({"channel": ch["id"], "start": x["start"], "stop": x["stop"], "title": title, "desc": x["desc"]})
    };
    let r = p.post("/recordings", body)?;
    let (start, stop) = (r["start"].as_i64().unwrap_or(0), r["stop"].as_i64().unwrap_or(0));
    println!(
        "{} \"{}\" on {}, {} (recording {}).",
        if r["state"] == "recording" || start <= now { "Recording" } else { "Planned:" },
        s(&r["title"]),
        s(&r["channel"]),
        fmt_span(start, stop),
        r["id"]
    );
    Ok(())
}

/// The programme to record: the first that ends after `from` whose title
/// has all of `words`; without words, the one on at `from`.
fn pick_programme<'a>(list: &'a [Value], words: &[String], from: i64) -> Option<&'a Value> {
    let words: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    list.iter().find(|p| {
        let (start, stop) = (p["start"].as_i64().unwrap_or(0), p["stop"].as_i64().unwrap_or(0));
        if words.is_empty() {
            return start <= from && from < stop;
        }
        let of = |k: &str| p[k].as_str().unwrap_or("").to_lowercase();
        let title = format!("{} {}", of("title"), of("subtitle"));
        stop > from && words.iter().all(|w| title.contains(w.as_str()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programmes_by_title_or_time() {
        let list = vec![
            json!({"start": 1000, "stop": 2000, "title": "Tagesschau"}),
            json!({"start": 2000, "stop": 5000, "title": "Tatort", "subtitle": "Borowski"}),
            json!({"start": 5000, "stop": 6000, "title": "Tagesthemen"}),
            json!({"start": 9000, "stop": 9500, "title": "Tagesschau"}),
        ];
        let at = |w: &[&str], from| {
            pick_programme(&list, &w.iter().map(|s| s.to_string()).collect::<Vec<_>>(), from)
                .map(|p| p["start"].clone())
        };
        assert_eq!(at(&[], 2500), Some(json!(2000)), "on at that time");
        assert_eq!(at(&[], 2000), Some(json!(2000)), "starting then");
        assert_eq!(at(&[], 7000), None);
        assert_eq!(at(&["tagesschau"], 1500), Some(json!(1000)), "running now");
        assert_eq!(at(&["tagesschau"], 2000), Some(json!(9000)), "the next one");
        assert_eq!(at(&["tatort", "borowski"], 0), Some(json!(2000)), "words of title and subtitle");
        assert_eq!(at(&["krimi"], 0), None);
    }
}
