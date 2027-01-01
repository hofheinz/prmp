//! Online videos.

use crate::client::{Player, query};
use crate::playback::now_line;
use crate::text::{list, list_or, s};
use crate::times::local;
use anyhow::bail;
use serde_json::{Value, json};

#[derive(clap::Subcommand)]
pub enum Cmd {
    /// Search (YouTube) and list the results: videos, or playlists; or
    /// the broadcasters' Mediatheken.
    Search {
        /// What to look for. In the Mediatheken also `!ard` (channel),
        /// `#tatort` (topic), `+word` (title), `*word` (description), `>40`
        /// and `<90` (minutes); quote `!` and `>` in the shell.
        #[arg(required = true)]
        words: Vec<String>,
        /// Number of results (1–50; default: [online_video] search_results).
        #[arg(long)]
        limit: Option<u32>,
        /// Search playlists (as channels publish them) instead of videos.
        #[arg(long, conflicts_with = "mediathek")]
        playlists: bool,
        /// Search the public broadcasters' Mediatheken (ARD, ZDF, arte,
        /// 3sat, ORF, SRF and more), newest first.
        #[arg(long)]
        mediathek: bool,
    },
    /// Play a video (or all videos of an online playlist) on the TV, or
    /// one of the player's online playlists (--playlist).
    Play {
        /// The video's or playlist's address (http or https).
        #[arg(required_unless_present = "playlist")]
        url: Option<String>,
        /// One of the player's playlists (see `prmpctl online playlists`).
        #[arg(long, conflicts_with = "url")]
        playlist: Option<i64>,
        /// Start with this entry of the playlist (from 1).
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..))]
        entry: u32,
        /// From the start, not from where it was left.
        #[arg(long)]
        from_start: bool,
        /// Switch the TV to the player even if it shows another input.
        #[arg(long)]
        force: bool,
    },
    /// List the favourites.
    #[command(visible_alias = "favorites")]
    Favourites,
    /// List the videos played lately.
    History,
    /// List the playlists, or the videos of one.
    Playlists { id: Option<i64> },
    /// Keep an online playlist (its address) as one of the player's
    /// playlists; `update` fetches it anew later.
    Save {
        /// The playlist's address (http or https).
        url: String,
        /// The name (default: the online playlist's title).
        #[arg(long)]
        name: Option<String>,
    },
    /// Fetch a playlist kept with `save` anew from its online playlist.
    Update {
        /// The playlist (see `prmpctl online playlists`).
        id: i64,
    },
}

pub fn run(p: &Player, cmd: Cmd) -> anyhow::Result<()> {
    match cmd {
        Cmd::Search { words, limit, playlists, mediathek } => {
            let q = [
                ("q", Some(words.join(" "))),
                ("limit", limit.map(|n| n.to_string())),
                ("kind", Some(if playlists { "playlist" } else { "video" }.into())),
                ("source", Some(if mediathek { "mediathek" } else { "youtube" }.into())),
            ];
            let r = p.get(&query("/online/search", &q))?;
            print(list_or(&r, "results", "Nothing found."));
        }
        Cmd::Play { url, playlist, entry, from_start, force } => {
            let mut body = json!({"resume": !from_start, "force": force});
            match (url, playlist) {
                (_, Some(id)) => {
                    body["playlist"] = id.into();
                    body["index"] = (entry - 1).into();
                }
                (Some(url), None) => body["url"] = url.into(),
                (None, None) => bail!("give an address or --playlist"),
            }
            println!("{}", now_line(&p.post("/online/play", body)?));
        }
        Cmd::Favourites => print(list_or(&p.get("/online/favorites")?, "favorites", "No favourites.")),
        Cmd::History => print(list_or(&p.get("/online/history")?, "history", "Nothing played yet.")),
        Cmd::Playlists { id: None } => {
            for l in list_or(&p.get("/online/playlists")?, "playlists", "No playlists.") {
                let source = l["source"].as_str().map(|s| format!("  <{s}>")).unwrap_or_default();
                println!("{:>4}  {:>4} videos  {}{source}", l["id"], l["length"], s(&l["name"]));
            }
        }
        Cmd::Playlists { id: Some(id) } => {
            let r = p.get(&format!("/online/playlists/{id}"))?;
            println!("{}", s(&r["playlist"]["name"]));
            print(list(&r, "entries"));
        }
        Cmd::Save { url, name } => {
            let l = p.post("/online/playlists", json!({"source": url, "name": name}))?;
            println!("Saved as playlist {} \"{}\" ({} videos).", l["id"], s(&l["name"]), l["length"]);
        }
        Cmd::Update { id } => {
            let l = p.post(&format!("/online/playlists/{id}/update"), json!({}))?;
            println!("Updated \"{}\" ({} videos).", s(&l["name"]), l["length"]);
        }
    }
    Ok(())
}

/// Numbered lines: duration, title, channel and the address.
fn print(list: &[Value]) {
    for (i, v) in list.iter().enumerate() {
        let channel = v["channel"].as_str().map(|c| format!("  ({c})")).unwrap_or_default();
        let kind = if v["kind"] == "playlist" { "  [playlist]" } else { "" };
        // The broadcaster does not send it to where the player is.
        let blocked = if v["blocked"] == true { "  [not available here]" } else { "" };
        // A Mediathek programme's broadcast day.
        let aired = v["aired"].as_i64().map(local);
        let aired = aired.map(|d| format!("  {}-{:02}-{:02}", d.year, d.month, d.day)).unwrap_or_default();
        println!("{:>3}  {:>8}  {}{channel}{aired}{kind}{blocked}", i + 1, duration(v), s(&v["title"]));
        println!("     {:>8}  {}", "", v["url"].as_str().unwrap_or(""));
    }
}

/// "1:02:03" or "4:05"; "live" for streams.
fn duration(v: &Value) -> String {
    match v["duration_ms"].as_u64().map(|ms| ms / 1000) {
        _ if v["live"] == true => "live".into(),
        Some(s) if s >= 3600 => format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60),
        Some(s) => format!("{}:{:02}", s / 60, s % 60),
        None => "-".into(),
    }
}
