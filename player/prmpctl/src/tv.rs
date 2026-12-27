//! Live TV: the channels, the guide, teletext.

use crate::client::{Player, query};
use crate::playback::now_line;
use crate::text::{OnOff, list, list_or, read, s, texts, when};
use crate::times::{fmt_span, fmt_time, now};
use anyhow::{Context, bail, ensure};
use serde_json::{Map, Value, json};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(clap::Subcommand)]
pub enum Cmd {
    /// List the channels: place in the list, channel number ("-": hidden),
    /// name, stream address.
    #[command(visible_alias = "channels")]
    List,
    /// Watch a channel: its number, its name, or a part of the name.
    /// Without one: the channel watched last.
    Play {
        channel: Option<String>,
        /// Switch the TV to the player even if it shows another input.
        #[arg(long)]
        force: bool,
    },
    /// Back to the channel watched before (again: back and forth).
    Previous {
        /// Switch the TV to the player even if it shows another input.
        #[arg(long)]
        force: bool,
    },
    /// Add one channel by its stream address (udp://, rtp://, rtsp://,
    /// http:// or https://).
    Add {
        name: String,
        url: String,
        /// Its place in the list, from 1 (default: at the end).
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
        at: Option<u32>,
        #[arg(long)]
        group: Option<String>,
        /// The channel's id in the programme guide (else it is paired by name).
        #[arg(long)]
        guide_id: Option<String>,
        /// The address of its logo (http or https).
        #[arg(long)]
        logo: Option<String>,
    },
    /// Change a channel (its number, name or part of the name): give what
    /// changes; "" removes a group, guide id or logo.
    Edit {
        channel: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        url: Option<String>,
        #[arg(long)]
        group: Option<String>,
        #[arg(long)]
        guide_id: Option<String>,
        #[arg(long)]
        logo: Option<String>,
        /// A hidden channel is skipped when switching and has no number.
        #[arg(long, value_enum)]
        hidden: Option<OnOff>,
    },
    /// Move a channel to another place in the list (from 1).
    Move {
        channel: String,
        #[arg(value_parser = clap::value_parser!(u32).range(1..))]
        place: u32,
    },
    /// Take a channel out of the list.
    #[command(visible_alias = "delete")]
    Remove { channel: String },
    /// Replace the channel list with an M3U playlist's channels (channels
    /// already known keep their settings), or with --add add those not in
    /// it yet at its end (e.g. a FRITZ!Box Cable's tvhd.m3u to the
    /// broadcasters' own streams). An http(s) address instead of a file is
    /// downloaded by the player (with [downloads] enabled).
    Import {
        /// The playlist file, or its http:// or https:// address.
        file: PathBuf,
        /// Add to the list instead of replacing it.
        #[arg(long)]
        add: bool,
    },
    /// A channel's programmes from the guide, from now on.
    #[command(visible_alias = "programs")]
    Programmes {
        channel: String,
        /// How many hours ahead.
        #[arg(long, default_value_t = 24)]
        hours: u32,
    },
    /// The programme guide: where it comes from and how its last update went
    /// (without a command), searching it, and showing it on the TV.
    Guide {
        #[command(subcommand)]
        cmd: Option<GuideCmd>,
    },
    /// Teletext of the channel playing (or --channel): print a page (the
    /// broadcaster's first without one), or show it on the TV.
    #[command(visible_alias = "text", args_conflicts_with_subcommands = true)]
    Teletext {
        page: Option<u16>,
        #[arg(long)]
        channel: Option<String>,
        /// A subpage.
        #[arg(long)]
        sub: Option<u16>,
        #[command(subcommand)]
        cmd: Option<TeletextCmd>,
    },
}

#[derive(clap::Subcommand)]
pub enum TeletextCmd {
    /// Show it on the TV, over the channel playing.
    Show {
        page: Option<u16>,
        /// A subpage.
        #[arg(long)]
        sub: Option<u16>,
        /// Over the picture instead of on black.
        #[arg(long)]
        mix: bool,
        /// Switch the TV to the player even if it shows another input.
        #[arg(long)]
        force: bool,
    },
    /// Close it on the TV.
    Hide,
}

#[derive(clap::Subcommand)]
pub enum GuideCmd {
    /// Where the guide comes from, its schedule and the last update.
    Status,
    /// Show it on the TV, at the channel playing or the one given. `prmpctl
    /// press` moves in it, as a remote control does.
    Show {
        channel: Option<String>,
        /// The illustrated guide instead of the list.
        #[arg(long)]
        illustrated: bool,
        /// Programmes at this time, e.g. 20:15 or "tomorrow 20:15".
        #[arg(long)]
        at: Option<String>,
        /// Switch the TV to the player even if it shows another input.
        #[arg(long)]
        force: bool,
    },
    /// Close it on the TV.
    Hide,
    /// Programmes on now or to come with all WORDS in their title,
    /// subtitle or description, on the channels not hidden; those found
    /// only by their description come last.
    Search {
        #[arg(required = true)]
        words: Vec<String>,
        /// Number of results (1–500).
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    /// Set the guide's address (XMLTV, http or https, plain or .gz) and
    /// whether the player fetches it again by itself.
    Set {
        /// The address; "" removes it (then the player fetches no guide).
        url: Option<String>,
        /// Fetch again by itself whenever the guide is older than the interval.
        #[arg(long, value_enum)]
        auto: Option<OnOff>,
        /// The interval in hours (3 to 168).
        #[arg(long, value_name = "HOURS")]
        every: Option<u32>,
        /// Details for the ARD channels (and arte, 3sat, KiKA, phoenix,
        /// ZDFinfo, ZDFneo) from the ARD programme guide, on top.
        #[arg(long, value_enum)]
        ard: Option<OnOff>,
        /// Details for channels of a FRITZ!Box Cable from the guide the
        /// broadcasters send in the cable signal.
        #[arg(long, value_enum)]
        dvb: Option<OnOff>,
        /// The player fetches the guide's pictures ahead of time and makes
        /// them small, so that they show at once in the app.
        #[arg(long, value_enum)]
        small_images: Option<OnOff>,
        /// So only for the first so many channels of the list (30 unless
        /// set; 0: all). Pictures of the others follow when they are looked
        /// at.
        #[arg(long, value_name = "N")]
        small_images_channels: Option<u32>,
    },
    /// Fetch the guide now and wait for the result.
    Update,
    /// The guide's channels (as read at its last update), with the
    /// player's channels each is paired with; only those whose id or name
    /// contains WORDS, if given. Pair one by hand with
    /// `prmpctl live-tv edit CHANNEL --guide-id ID`.
    Channels { words: Vec<String> },
    /// What the cable signal of CHANNEL (a FRITZ!Box channel) carries of
    /// the broadcasters' guide: tunes its transponder for up to about a
    /// minute and a quarter and lists the services with their programmes.
    Dvb { channel: String },
}

pub fn run(p: &Player, cmd: Cmd) -> anyhow::Result<()> {
    match cmd {
        Cmd::List => {
            let r = p.get("/tv/channels")?;
            let none = "No channels; import a playlist with: prmpctl live-tv import FILE";
            for (place, c) in list_or(&r, "channels", none).iter().enumerate() {
                let number = match c["number"].as_u64() {
                    Some(0) | None => "  -".to_string(),
                    Some(n) => format!("{n:>3}"),
                };
                let hidden = if c["hidden"] == true { "  (hidden)" } else { "" };
                let guide = c["epg_id"].as_str().map(|g| format!("  [guide: {g}]")).unwrap_or_default();
                println!("{:>3}. {number}  {}{hidden}{guide}  {}", place + 1, s(&c["name"]), s(&c["url"]));
            }
        }
        Cmd::Play { channel: spec, force } => {
            let mut body = json!({"force": force});
            if let Some(c) = spec {
                body["channel"] = channel(p, &c)?["id"].clone();
            }
            println!("{}", now_line(&p.post("/tv/play", body)?));
        }
        Cmd::Previous { force } => {
            println!("{}", now_line(&p.post("/tv/play", json!({"previous": true, "force": force}))?));
        }
        Cmd::Add { name, url, at, group, guide_id, logo } => {
            let body = json!({"name": name, "url": url, "group": group, "epg_id": guide_id, "logo": logo,
                              "index": at.map(|a| a - 1)});
            let c = &p.post("/tv/channels", body)?["channel"];
            println!("Added {} as channel {}.", s(&c["name"]), c["number"]);
        }
        Cmd::Edit { channel: spec, name, url, group, guide_id, logo, hidden } => {
            let c = channel(p, &spec)?;
            let mut body = Map::new();
            for (k, v) in [("name", name), ("url", url), ("group", group), ("epg_id", guide_id), ("logo", logo)] {
                body.extend(v.map(|v| (k.to_string(), v.into())));
            }
            body.extend(hidden.map(|h| ("hidden".to_string(), h.into())));
            ensure!(!body.is_empty(), "nothing to change (see prmpctl help live-tv edit)");
            p.put(&format!("/tv/channels/{}", c["id"]), body.into())?;
            println!("Changed {}.", s(&c["name"]));
        }
        Cmd::Move { channel: spec, place } => {
            let c = channel(p, &spec)?;
            p.post(&format!("/tv/channels/{}/move", c["id"]), json!({"to": place - 1}))?;
            println!("Moved {} to place {place}.", s(&c["name"]));
        }
        Cmd::Remove { channel: spec } => {
            let c = channel(p, &spec)?;
            p.delete(&format!("/tv/channels/{}", c["id"]))?;
            println!("Removed {}.", s(&c["name"]));
        }
        Cmd::Import { file, add } => {
            let mode = if add { "add" } else { "replace" };
            let url = file.to_str().filter(|f| f.starts_with("http://") || f.starts_with("https://"));
            let data = if url.is_some() { Vec::new() } else { read(&file)? };
            let q = [("mode", Some(mode.into())), ("url", url.map(str::to_string))];
            let r = p.send(&query("/tv/channels/import", &q), &data)?;
            if add {
                println!(
                    "{} channels in the playlist: {} added, {} in the list already, {} entries skipped.",
                    r["channels"], r["added"], r["kept"], r["skipped"]
                );
            } else {
                println!(
                    "Imported {} channels ({} known before, {} removed, {} entries skipped).",
                    r["channels"], r["kept"], r["removed"], r["skipped"]
                );
            }
        }
        Cmd::Programmes { channel: spec, hours } => {
            let now = now();
            let c = channel(p, &spec)?;
            println!("{}", s(&c["name"]));
            let r = programmes(p, &c, now, now + hours as i64 * 3600)?;
            for x in list_or(&r, "programmes", "Nothing in the guide (prmpctl live-tv guide).") {
                if x["stop"].as_i64().unwrap_or(0) > now {
                    println!("  {}", programme_line(x, now));
                }
            }
        }
        Cmd::Guide { cmd } => guide(p, cmd.unwrap_or(GuideCmd::Status))?,
        Cmd::Teletext { cmd: Some(TeletextCmd::Show { page, sub, mix, force }), .. } => {
            let mode = if mix { "mix" } else { "page" };
            let body = json!({"kind": "teletext", "page": page, "sub": sub, "mode": mode, "force": force});
            println!("Teletext page {} is on the TV.", p.put("/player/overlay", body)?["overlay"]["page"]);
        }
        Cmd::Teletext { cmd: Some(TeletextCmd::Hide), .. } => hide(p)?,
        Cmd::Teletext { page, channel, sub, cmd: None } => teletext(p, page, channel, sub)?,
    }
    Ok(())
}

/// Close what lies over the picture: guide, teletext or information page.
pub fn hide(p: &Player) -> anyhow::Result<()> {
    p.delete("/player/overlay")?;
    println!("Closed.");
    Ok(())
}

/// The channel meant by `spec`: its number, its name, or a part of the
/// name that only one channel has (shown ones first).
pub fn channel(p: &Player, spec: &str) -> anyhow::Result<Value> {
    pick_channel(list(&p.get("/tv/channels")?, "channels"), spec).cloned()
}

fn pick_channel<'a>(list: &'a [Value], spec: &str) -> anyhow::Result<&'a Value> {
    let spec = spec.trim();
    let name = |c: &Value| c["name"].as_str().unwrap_or("").to_lowercase();
    if let Ok(n) = spec.parse::<u64>() {
        return list
            .iter()
            .find(|c| c["number"].as_u64() == Some(n))
            .with_context(|| format!("no channel number {n} (see prmpctl live-tv list)"));
    }
    let low = spec.to_lowercase();
    if let Some(c) = list.iter().find(|c| name(c) == low) {
        return Ok(c);
    }
    let hits: Vec<&Value> = list.iter().filter(|c| name(c).contains(&low)).collect();
    let shown: Vec<&Value> = hits.iter().copied().filter(|c| c["hidden"] != true).collect();
    match (hits.len(), shown.len()) {
        (0, _) => bail!("no channel \"{spec}\" (see prmpctl live-tv list)"),
        (1, _) => Ok(hits[0]),
        (_, 1) => Ok(shown[0]),
        _ => {
            let names: Vec<&str> = hits.iter().map(|c| s(&c["name"])).collect();
            bail!("\"{spec}\" fits several channels: {}", names.join(", "))
        }
    }
}

/// The guide's programmes of a channel from `from` to `to`, at `programmes`.
pub fn programmes(p: &Player, channel: &Value, from: i64, to: i64) -> anyhow::Result<Value> {
    p.get(&format!("/tv/guide?channel={}&from={from}&to={to}", channel["id"]))
}

/// A programme in one line: when, title, episode.
fn programme_line(p: &Value, now: i64) -> String {
    let (start, stop) = (p["start"].as_i64().unwrap_or(0), p["stop"].as_i64().unwrap_or(0));
    let mut line = format!("{}  {}", fmt_span(start, stop), s(&p["title"]));
    for k in ["subtitle", "episode"] {
        if let Some(v) = p[k].as_str().filter(|v| !v.is_empty()) {
            line.push_str(&format!(" · {v}"));
        }
    }
    if start <= now && now < stop {
        line.push_str("  (on now)");
    }
    line
}

fn guide(p: &Player, cmd: GuideCmd) -> anyhow::Result<()> {
    match cmd {
        GuideCmd::Status => print_guide(&p.get("/tv/guide/source")?),
        GuideCmd::Show { channel: spec, illustrated, at, force } => {
            let id = spec.map(|c| channel(p, &c).map(|c| c["id"].clone())).transpose()?;
            let at = at.map(|a| crate::times::parse_when(&a, now())).transpose()?;
            let kind = if illustrated { "guide_page" } else { "guide" };
            p.put("/player/overlay", json!({"kind": kind, "channel": id, "at": at, "force": force}))?;
            println!("The guide is on the TV.");
        }
        GuideCmd::Hide => hide(p)?,
        GuideCmd::Set { url, auto, every, ard, dvb, small_images, small_images_channels } => {
            let given: [(&str, Option<Value>); 7] = [
                ("url", url.map(Value::from)),
                ("auto", auto.map(Value::from)),
                ("every_hours", every.map(Value::from)),
                ("ard", ard.map(Value::from)),
                ("dvb", dvb.map(Value::from)),
                ("small_images", small_images.map(Value::from)),
                ("small_images_channels", small_images_channels.map(Value::from)),
            ];
            let body: Map<String, Value> =
                given.into_iter().filter_map(|(k, v)| v.map(|v| (k.to_string(), v))).collect();
            ensure!(!body.is_empty(), "nothing to change (see prmpctl help live-tv guide set)");
            print_guide(&p.put("/tv/guide/source", body.into())?);
        }
        GuideCmd::Dvb { channel: spec } => {
            let c = channel(p, &spec)?;
            println!("Reading the guide in the signal of {} (up to 75 s)…", s(&c["name"]));
            print_dvb(&p.get(&format!("/tv/guide/dvb?channel={}", c["id"]))?);
        }
        GuideCmd::Search { words, limit } => {
            let q = [("q", Some(words.join(" "))), ("limit", Some(limit.to_string()))];
            let r = p.get(&query("/tv/guide/search", &q))?;
            let chans = p.get("/tv/channels")?;
            let mut in_text = false;
            for x in list_or(&r, "programmes", "Nothing found.") {
                if x["in_text"] == true && !in_text {
                    in_text = true;
                    println!("In the description:");
                }
                let channel = list(&chans, "channels").iter().find(|c| c["id"] == x["channel"]);
                let subtitle = x["subtitle"].as_str().map(|s| format!(" – {s}")).unwrap_or_default();
                let channel = channel.map_or("?", |c| s(&c["name"]));
                println!("{}  {channel}: {}{subtitle}", when(&x["start"]), s(&x["title"]));
            }
        }
        GuideCmd::Channels { words } => {
            let r = p.get("/tv/guide/channels")?;
            let chans = p.get("/tv/channels")?;
            let low = words.join(" ").to_lowercase();
            let none = "No guide channels known yet (prmpctl live-tv guide update).";
            for g in list_or(&r, "channels", none) {
                let (id, names) = (s(&g["id"]), texts(g, "names"));
                if !id.to_lowercase().contains(&low) && !names.iter().any(|n| n.to_lowercase().contains(&low)) {
                    continue;
                }
                let paired: Vec<&str> = list(&chans, "channels")
                    .iter()
                    .filter(|c| list(g, "paired").contains(&c["id"]))
                    .map(|c| s(&c["name"]))
                    .collect();
                let paired = if paired.is_empty() { String::new() } else { format!("  → {}", paired.join(", ")) };
                println!("{id}  {}{paired}", names.join(" / "));
            }
        }
        GuideCmd::Update => update(p)?,
    }
    Ok(())
}

/// Update the guide and say how it goes. No time limit: reading the cable
/// signal takes a while per transponder, and prmpd always ends an update.
fn update(p: &Player) -> anyhow::Result<()> {
    p.post("/tv/guide/update", json!({}))?;
    println!("Fetching the guide…");
    let start = Instant::now();
    let mut minutes = 0;
    let mut signal = false;
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let r = p.get("/tv/guide/source")?;
        if r["running"] != true {
            print_guide(&r);
            ensure!(r["last"]["ok"] == true, "the guide could not be updated");
            return Ok(());
        }
        if !signal && r["stage"] == "signal" {
            signal = true;
            println!("The guide is there. Reading details from the cable signal (some minutes)…");
        }
        if start.elapsed().as_secs() / 60 > minutes {
            minutes += 1;
            println!("…still running after {minutes} min (Ctrl-C ends only this wait, not the update)");
        }
    }
}

/// The guide's source and how its updates go.
fn print_guide(r: &Value) {
    match r["url"].as_str() {
        Some(u) => println!("Address: {u}"),
        None => println!("Address: none (set one with: prmpctl live-tv guide set URL)"),
    }
    let auto = match (r["auto"] == true, r["url"].is_string()) {
        (true, true) => format!("every {} hours", r["every_hours"]),
        (true, false) => "on, but without an address".into(),
        _ => "off".into(),
    };
    println!("Automatic updates: {auto}");
    println!("Details from the ARD guide: {}", if r["ard"] == false { "off" } else { "on" });
    println!("Details from the cable signal: {}", if r["dvb"] == false { "off" } else { "on" });
    let left = match r["images_left"].as_u64() {
        Some(n) if n > 0 => format!(", {n} still to be fetched"),
        _ => String::new(),
    };
    let of = match r["small_images_channels"].as_u64() {
        Some(0) | None => "all channels".to_string(),
        Some(n) => format!("the first {n} channels"),
    };
    println!(
        "Small pictures: {}",
        if r["small_images"] == true { format!("on, for {of}{left}") } else { "off".into() }
    );
    if r["downloads"] != true {
        println!("Downloads are switched off ([downloads] enabled = false): the player fetches no guide.");
    }
    if r["fetched"].as_i64().unwrap_or(0) > 0 {
        let source = r["source"].as_str().map(|s| format!(", {s}")).unwrap_or_default();
        println!("Guide: from {}{source}", when(&r["fetched"]));
    } else {
        println!("Guide: none");
    }
    let last = &r["last"];
    if last["ok"] == true {
        println!(
            "Last update: {}, {} programmes for {} channels ({} channels in the guide)",
            when(&last["at"]),
            last["programmes"],
            last["channels"],
            last["guide_channels"]
        );
        if last["dvb_channels"].as_u64().unwrap_or(0) > 0 {
            println!("  Details from the cable signal for {} channels", last["dvb_channels"]);
        }
        if let Some(e) = last["dvb_error"].as_str() {
            println!("  From the cable signal: {e}");
        }
    } else if last.is_object() {
        println!("Last update: {}, failed: {}", when(&last["at"]), s(&last["error"]));
    }
    // Also used if the address does not answer (0.8.34).
    if let Some(e) = last["ard_error"].as_str() {
        println!("  The ARD guide failed: {e}");
    } else if last["ard_channels"].as_u64().unwrap_or(0) > 0 {
        println!("  Details from the ARD guide for {} channels", last["ard_channels"]);
    }
    let waiting = r["dvb_waiting"].as_u64().unwrap_or(0);
    if waiting > 0 && r["stage"] != "signal" {
        println!(
            "  Cable signal: {waiting} channel{} to go, once live TV is off and no recording runs",
            if waiting == 1 { "" } else { "s" }
        );
    }
    if r["stage"] == "signal" {
        println!("Updating now: reading the cable signal; the rest of the guide is there.");
    } else if r["running"] == true {
        println!("Updating now.");
    } else if let Some(t) = r["next"].as_i64() {
        println!("Next update: {}", fmt_time(t));
    }
}

/// The report of `guide dvb`.
fn print_dvb(r: &Value) {
    println!(
        "{:.1} s, {} kB in {} packets, {} sections ({} damaged); EIT of this transponder: {} now/next, {} schedule; of others: {}{}",
        r["seconds"].as_f64().unwrap_or(0.0),
        r["bytes"].as_u64().unwrap_or(0) / 1000,
        r["packets"],
        r["sections"],
        r["crc_errors"],
        r["present_following"],
        r["schedule"],
        r["other"],
        if r["complete"] == true { "; complete" } else { "" }
    );
    for x in list(r, "services") {
        let range = match (x["first"].as_i64(), x["last"].as_i64()) {
            (Some(a), Some(b)) => format!(", {} to {}", fmt_time(a), fmt_time(b)),
            _ => String::new(),
        };
        let ch = x["channel"].as_str().map(|c| format!("  → {c}")).unwrap_or_default();
        println!(
            "  {:>5} {}: {} programmes ({} with long texts){range}{ch}",
            x["service"],
            s(&x["name"]),
            x["events"],
            x["long_texts"]
        );
    }
    let p = &r["sample"];
    if p.is_object() {
        println!();
        println!("{}  {}", when(&p["start"]), s(&p["title"]));
        for k in ["subtitle", "category", "year"] {
            if !p[k].is_null() {
                println!("  {}", p[k].as_str().map_or_else(|| p[k].to_string(), str::to_string));
            }
        }
        if let Some(d) = p["desc"].as_str() {
            println!("  {}", d.replace('\n', "\n  "));
        }
    } else if r["service"].is_null() {
        println!("The channel's service was not found in the signal.");
    } else {
        println!("No programmes for the channel in the signal.");
    }
}

/// Print a page.
fn teletext(p: &Player, page: Option<u16>, spec: Option<String>, sub: Option<u16>) -> anyhow::Result<()> {
    let id = spec.map(|c| channel(p, &c).map(|c| c["id"].to_string())).transpose()?;
    let info = p.get(&query("/tv/teletext", &[("channel", id.clone())]))?;
    let number = page.or(info["initial_page"].as_u64().map(|n| n as u16)).unwrap_or(100);
    let q = [("channel", id), ("sub", sub.map(|s| s.to_string()))];
    let r = p.get(&query(&format!("/tv/teletext/page/{number}"), &q))?;
    for row in list(&r, "rows") {
        println!("{}", plain(row["text"].as_str().unwrap_or("")));
    }
    let source = match info["site"].as_str() {
        Some(site) if info["source"] == "web" => format!("{site} on the web"),
        _ => "the stream".to_string(),
    };
    println!();
    println!("{}, from {source}: {} ({} pages so far)", s(&info["name"]), s(&r["state"]), list(&info, "pages").len());
    if let Some(m) = r["message"].as_str() {
        println!("{m}");
    }
    if r["found"] != true {
        match r["next"].as_u64() {
            Some(n) => println!("There is no page {number}; the next is {n}."),
            None => println!("Page {number} has not come yet; try again in a moment."),
        }
    } else if !list(&r, "subpages").is_empty() {
        println!("Subpage {} of {}.", r["sub"], list(&r, "subpages").len());
    }
    Ok(())
}

/// A teletext row for the terminal: block mosaics (private use characters
/// U+E200 to U+E27F, 6 bits) as the nearest block character.
fn plain(text: &str) -> String {
    text.chars()
        .map(|c| match u32::from(c) {
            m @ 0xE200..=0xE27F => {
                let bits = (m & 0x3f) as u8;
                match (bits & 0b11 != 0, bits & 0b11_0000 != 0, bits) {
                    (_, _, 0) => ' ',
                    (_, _, 63) => '█',
                    (true, false, _) => '▀',
                    (false, true, _) => '▄',
                    _ => '▒',
                }
            }
            _ => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_by_number_or_name() {
        let list = vec![
            json!({"id": 1, "number": 1, "name": "SRF 1"}),
            json!({"id": 2, "number": 2, "name": "SRF 1 HD", "hidden": true}),
            json!({"id": 3, "number": 3, "name": "SRF zwei"}),
            json!({"id": 4, "number": 4, "name": "ARD"}),
        ];
        assert_eq!(pick_channel(&list, "3").unwrap()["id"], 3);
        assert_eq!(pick_channel(&list, "srf 1").unwrap()["id"], 1, "the exact name");
        assert_eq!(pick_channel(&list, "zwei").unwrap()["id"], 3);
        assert_eq!(pick_channel(&list, "1 hd").unwrap()["id"], 2, "a hidden one, when it is the only one");
        assert!(pick_channel(&list, "srf").is_err(), "several");
        assert!(pick_channel(&list, "9").is_err());
        assert!(pick_channel(&list, "ZDF").is_err());
    }
}
