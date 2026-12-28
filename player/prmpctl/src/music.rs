//! The music library: rescans, playlists, pictures of artists.

use crate::client::{Player, query, refused};
use crate::text::{list_or, read, s, write};
use anyhow::Context;
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, clap::ValueEnum)]
pub enum Library {
    All,
    Music,
    #[value(alias = "video")]
    Videos,
    #[value(alias = "photo")]
    Photos,
}

/// Scan the libraries again; with `All` those the player has.
pub fn rescan(p: &Player, what: Library) -> anyhow::Result<()> {
    let mut none = true;
    let all = [
        (Library::Music, "music", "no_music"),
        (Library::Videos, "videos", "no_videos"),
        (Library::Photos, "photos", "no_photos"),
    ];
    for (lib, name, off) in all {
        if what != Library::All && what != lib {
            continue;
        }
        match p.post(&format!("/{name}/rescan"), json!({})) {
            Ok(_) => println!("Scanning: {name}."),
            Err(e) if refused(&e, "busy") => println!("Already scanning: {name}."),
            Err(e) if what == Library::All && refused(&e, off) => continue,
            Err(e) => return Err(e),
        }
        none = false;
    }
    if none {
        println!("The player has no libraries to scan.");
    }
    Ok(())
}

#[derive(clap::Subcommand)]
pub enum PlaylistCmd {
    /// List them.
    List,
    /// Import an M3U/M3U8 playlist (paths relative to the music library,
    /// absolute paths under it, or ending in Artist_Album/file).
    Import {
        file: PathBuf,
        /// Playlist name (default: from the file, or the file name).
        #[arg(long)]
        name: Option<String>,
    },
    /// Export a playlist as M3U8 (to standard output without a file).
    Export { id: i64, file: Option<PathBuf> },
}

pub fn playlists(p: &Player, cmd: PlaylistCmd) -> anyhow::Result<()> {
    match cmd {
        PlaylistCmd::List => {
            for l in list_or(&p.get("/music/playlists")?, "playlists", "No playlists.") {
                println!("{:>4}  {:>5} tracks  {}", l["id"], l["length"], s(&l["name"]));
            }
        }
        PlaylistCmd::Import { file, name } => {
            let data = read(&file)?;
            let name = name.or_else(|| {
                let text = String::from_utf8_lossy(&data);
                let named = text.lines().any(|l| l.trim().starts_with("#PLAYLIST:"));
                (!named).then(|| file.file_stem().map(|s| s.to_string_lossy().into_owned())).flatten()
            });
            let r = p.send(&query("/music/playlists/import", &[("name", name)]), &data)?;
            let l = &r["playlist"];
            println!(
                "Imported \"{}\" (playlist {}): {} entries, {} not found in the music library.",
                s(&l["name"]),
                l["id"],
                l["length"],
                r["missing"]
            );
        }
        PlaylistCmd::Export { id, file } => {
            let r = p.get(&format!("/music/playlists/{id}/m3u8"))?;
            let text = r.as_str().context("unexpected response")?;
            match file {
                Some(f) => write(&f, text)?,
                None => print!("{text}"),
            }
        }
    }
    Ok(())
}

#[derive(clap::Subcommand)]
pub enum ArtistCmd {
    /// Download a picture of an artist (by the MusicBrainz ID in the tags,
    /// else the only MusicBrainz artist of the name), or remove it.
    Picture {
        /// The album artist's name, as in the library.
        name: String,
        /// The MusicBrainz artist (if several are called the same; see
        /// `candidates`).
        #[arg(long)]
        mbid: Option<String>,
        /// A picture from `candidates` (File:… on Wikimedia Commons).
        #[arg(long)]
        file: Option<String>,
        /// Remove the downloaded picture instead.
        #[arg(long, conflicts_with_all = ["mbid", "file"])]
        remove: bool,
    },
    /// List pictures of the artist (and of others with that name) to
    /// choose from.
    Candidates { name: String },
    /// Download pictures of all artists that have none (in their folders
    /// or downloaded) and were never looked up; shows the progress.
    #[command(name = "pictures-missing")]
    PicturesMissing {
        /// Stop a running job instead.
        #[arg(long)]
        cancel: bool,
    },
}

pub fn artists(p: &Player, cmd: ArtistCmd) -> anyhow::Result<()> {
    match cmd {
        ArtistCmd::Picture { name, remove: true, .. } => {
            let r = p.delete(&query("/music/artist/image", &[("name", Some(name))]))?;
            println!("{}", if r["removed"] == true { "Removed." } else { "There was no downloaded picture." });
        }
        ArtistCmd::Picture { name, mbid, file, .. } => {
            let r = p.post("/music/artist/image/lookup", json!({"name": name, "mbid": mbid, "file": file}))?;
            print_attribution(&r["download"]);
        }
        ArtistCmd::Candidates { name } => {
            let r = p.get(&query("/music/artist/image/candidates", &[("name", Some(name))]))?;
            for c in list_or(&r, "candidates", "Nothing found.") {
                let dis = match c["disambiguation"].as_str() {
                    Some(d) if !d.is_empty() => format!(" ({d})"),
                    _ => String::new(),
                };
                println!("{}{dis}  --mbid {}", s(&c["artist"]), s(&c["mbid"]));
                println!("  --file \"{}\"  {}, {}", s(&c["file"]), s(&c["author"]), s(&c["license"]));
            }
        }
        ArtistCmd::PicturesMissing { cancel } => {
            p.job("/music/artists/images-missing", json!({}), cancel, "artist", "Looking up pictures")?;
        }
    }
    Ok(())
}

/// Where a downloaded picture is from.
fn print_attribution(d: &Value) {
    match d["state"].as_str() {
        Some("image") => {
            println!("Picture of {} stored: {}", s(&d["name"]), s(&d["file"]));
            println!("  by {}, {} ({})", s(&d["author"]), s(&d["license"]), s(&d["page"]));
        }
        _ => println!("No picture of {}: {}", s(&d["name"]), s(&d["reason"])),
    }
}
