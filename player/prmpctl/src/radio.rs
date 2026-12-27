//! Internet radio.

use crate::client::{Player, query};
use crate::playback::now_line;
use crate::text::{list, list_or, s, texts, when};
use anyhow::Context;
use serde_json::{Value, json};

#[derive(clap::Subcommand)]
pub enum Cmd {
    /// The favourites (without a command: list them).
    #[command(visible_alias = "favorites")]
    Favourites {
        #[command(subcommand)]
        cmd: Option<FavouritesCmd>,
    },
    /// The stations played lately.
    Recent,
    /// Search the directory (needs [downloads] enabled = true).
    Search {
        /// Part of the station's name.
        #[arg(required = true)]
        words: Vec<String>,
        /// Only stations of this country (two-letter code, e.g. DE).
        #[arg(long)]
        country: Option<String>,
        /// Only stations with this genre tag (e.g. jazz).
        #[arg(long)]
        tag: Option<String>,
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
    /// Play a station: a favourite's number (see `prmpctl radio
    /// favourites`), a directory id (from `search`) or a stream address.
    /// Without one: the station played last.
    Play {
        station: Option<String>,
        /// A name for a stream address.
        #[arg(long)]
        name: Option<String>,
        /// Switch the TV to the player even if it shows another input.
        #[arg(long)]
        force: bool,
    },
}

#[derive(clap::Subcommand)]
pub enum FavouritesCmd {
    /// List them, numbered.
    List,
    /// Add a station: a directory id (from `search`, needs [downloads]) or
    /// a stream address.
    Add {
        station: String,
        /// Its name (default: the directory's, or the address).
        #[arg(long)]
        name: Option<String>,
    },
    /// Remove a favourite by its number.
    #[command(visible_alias = "delete")]
    Remove { number: usize },
}

pub fn run(p: &Player, cmd: Cmd) -> anyhow::Result<()> {
    match cmd {
        Cmd::Favourites { cmd } => favourites(p, cmd.unwrap_or(FavouritesCmd::List))?,
        Cmd::Recent => {
            for x in list_or(&p.get("/radio/recent")?, "recent", "Nothing played yet.") {
                println!("{}  {}", when(&x["played"]), station_line(x));
            }
        }
        Cmd::Search { words, country, tag, limit } => {
            let q =
                [("q", Some(words.join(" "))), ("limit", Some(limit.to_string())), ("country", country), ("tag", tag)];
            for x in list_or(&p.get(&query("/radio/search", &q))?, "stations", "Nothing found.") {
                println!("{}  {}", x["uuid"].as_str().unwrap_or("-"), station_line(x));
            }
        }
        Cmd::Play { station, name, force } => {
            let mut body = json!({"force": force});
            match station.as_deref().map(str::trim) {
                None => {}
                Some(x) if x.contains("://") => {
                    body["url"] = x.into();
                    body["name"] = name.into();
                }
                Some(x) => match x.parse::<u32>() {
                    Ok(n) => body["number"] = n.into(),
                    Err(_) => body["uuid"] = x.into(),
                },
            }
            println!("{}", now_line(&p.post("/radio/play", body)?));
        }
    }
    Ok(())
}

fn favourites(p: &Player, cmd: FavouritesCmd) -> anyhow::Result<()> {
    match cmd {
        FavouritesCmd::List => {
            for (i, x) in list_or(&p.get("/radio/favorites")?, "favorites", "No favourites.").iter().enumerate() {
                println!("{:>3}  {}", i + 1, station_line(x));
            }
        }
        FavouritesCmd::Add { station, name } => {
            let mut body = if station.contains("://") {
                json!({"url": station, "name": ""})
            } else {
                // One played lately is known, else the directory has it.
                let recent = p.get("/radio/recent")?;
                match list(&recent, "recent").iter().find(|x| x["uuid"] == station.as_str()) {
                    Some(x) => x.clone(),
                    None => {
                        let found = p.get(&query("/radio/search", &[("uuid", Some(station))]))?;
                        list(&found, "stations").first().cloned().context("no such station")?
                    }
                }
            };
            if let Some(n) = name {
                body["name"] = n.into();
            }
            if let Some(o) = body.as_object_mut() {
                o.retain(|k, _| !matches!(k.as_str(), "fav_id" | "has_logo" | "played"));
            }
            println!("Added \"{}\".", s(&p.post("/radio/favorites", body)?["name"]));
        }
        FavouritesCmd::Remove { number } => {
            let r = p.get("/radio/favorites")?;
            let x = number.checked_sub(1).and_then(|i| list(&r, "favorites").get(i));
            let x = x.with_context(|| format!("no favourite number {number} (see prmpctl radio favourites)"))?;
            p.delete(&format!("/radio/favorites/{}", x["fav_id"]))?;
            println!("Removed \"{}\".", s(&x["name"]));
        }
    }
    Ok(())
}

/// A station in one line: name, then country, codec and bitrate, tags.
fn station_line(x: &Value) -> String {
    let mut parts = Vec::new();
    for k in ["countrycode", "codec"] {
        if let Some(v) = x[k].as_str().filter(|v| !v.is_empty()) {
            parts.push(v.to_string());
        }
    }
    if let Some(b) = x["bitrate"].as_u64().filter(|b| *b > 0) {
        parts.push(format!("{b} kbit/s"));
    }
    let tags = texts(x, "tags");
    if !tags.is_empty() {
        parts.push(tags[..tags.len().min(4)].join(", "));
    }
    let name = x["name"].as_str().filter(|n| !n.is_empty()).or(x["url"].as_str()).unwrap_or("?");
    if parts.is_empty() { name.to_string() } else { format!("{name}  ({})", parts.join(" · ")) }
}
