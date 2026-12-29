//! Photos: albums, folders, and slideshows on the TV.

use crate::client::{Player, percent_encode, query};
use crate::text::{OnOff, list, s, word, write};
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Order {
    /// When they were taken.
    Taken,
    Name,
    /// When the files were changed last.
    Modified,
}

#[derive(clap::Subcommand)]
pub enum Cmd {
    /// List the albums and the folders of the library.
    List,
    /// List what is in a folder (its path within the library).
    Folder { folder: String },
    /// Show an album (by its title), a folder or, without either, what was
    /// shown last, as a slideshow on the TV.
    Show {
        album: Option<String>,
        /// A folder with the folders in it; "" for all photos.
        #[arg(long, conflicts_with = "album")]
        folder: Option<String>,
        /// Begin with this photo (its number).
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
        from: Option<u32>,
        /// In no particular order (else as it is set).
        #[arg(long)]
        shuffle: bool,
        /// Switch the TV to the player even if it shows another input.
        #[arg(long)]
        force: bool,
    },
    /// The next photo.
    Next,
    /// The photo before.
    Previous,
    /// Stay at this photo.
    Pause,
    /// Go on after `pause`.
    Resume,
    /// Close the slideshow.
    Hide,
    /// Make an album of a folder's photos, or an empty one.
    Create {
        title: String,
        #[arg(long)]
        folder: Option<String>,
    },
    /// Delete an album; the photos stay.
    Delete { album: String },
    /// Change how slideshows look; without options, show it.
    Settings {
        /// How long each photo is shown.
        #[arg(long, value_parser = clap::value_parser!(u32).range(3..=600))]
        seconds: Option<u32>,
        /// One photo passes into the next.
        #[arg(long)]
        fade: Option<OnOff>,
        /// The captions of an album are shown.
        #[arg(long)]
        captions: Option<OnOff>,
        #[arg(long)]
        shuffle: Option<OnOff>,
        /// How the photos of a folder are sorted.
        #[arg(long)]
        order: Option<Order>,
    },
    /// Say to whose library the photos belong that a device uploads (its name
    /// as in `list`): to the copied library with this name, or to none.
    Sender { device: String, library: Option<String> },
    /// Save a photo as the player shows it, upright and at most 2160 pixels
    /// wide or high (JPEG).
    Picture { photo: String, file: PathBuf },
}

/// The album with this title (or ID).
fn album(p: &Player, title: &str) -> anyhow::Result<Value> {
    let all = p.get("/photos/albums")?;
    let albums = list(&all, "albums");
    if let Some(a) = albums.iter().find(|a| s(&a["id"]) == title) {
        return Ok(a.clone());
    }
    // Two people may have a "Summer 2026": "anna: Summer 2026" tells them apart.
    if let Some((who, title)) = title.split_once(':') {
        let is = |a: &&&Value| s(&a["library"]) == who.trim() && s(&a["title"]) == title.trim();
        if let Some(a) = albums.iter().find(|a| is(&a)) {
            return Ok(a.clone());
        }
    }
    let low = title.to_lowercase();
    let a = albums.iter().find(|a| s(&a["title"]).to_lowercase() == low);
    a.cloned().ok_or_else(|| anyhow::anyhow!("no album \"{title}\" (prmpctl photos lists them)"))
}

fn folders(v: &Value) {
    for f in list(v, "folders") {
        println!("{:>6}  {}", f["photos"].to_string(), s(&f["folder"]));
    }
}

/// Change the slideshow on the TV.
fn change(p: &Player, body: Value) -> anyhow::Result<()> {
    let mut v = json!({"kind": "photos"});
    v.as_object_mut().zip(body.as_object()).into_iter().for_each(|(v, b)| v.extend(b.clone()));
    let on = p.put("/player/overlay", v)?["overlay"].clone();
    let n = |k: &str| on[k].as_u64().unwrap_or(0);
    let title = Some(s(&on["title"])).filter(|t| !t.is_empty()).unwrap_or("All photos");
    let paused = if on["paused"] == true { ", paused" } else { "" };
    println!("On the TV: {title}, {} of {}{paused}: {}", n("index") + 1, n("count"), s(&on["photo"]["file"]));
    Ok(())
}

pub fn run(p: &Player, cmd: Cmd) -> anyhow::Result<()> {
    match cmd {
        Cmd::List => {
            let all = p.get("/photos")?;
            println!("{} photos, {} of them in no album.", all["photos"], all["loose"]);
            if all["scan"]["scanning"] == true {
                println!("The library is being scanned.");
            }
            if let Some(e) = all["scan"]["last"]["error"].as_str() {
                println!("The last scan failed: {e}");
            }
            for (key, name) in [("unreadable", "file"), ("unreadable_albums", "id")] {
                for u in list(&all, key) {
                    println!("Cannot be read: {}: {}", s(&u[name]), s(&u["why"]));
                }
            }
            println!("Albums:");
            for a in list(&p.get("/photos/albums")?, "albums") {
                let n = |k: &str| a[k].as_u64().unwrap_or(0);
                let mut more = String::new();
                for (k, what) in [("missing", "missing"), ("changed", "changed"), ("new", "new in its folder")] {
                    if n(k) > 0 {
                        more += &format!(", {} {what}", n(k));
                    }
                }
                let whose = a["library"].as_str().map(|l| format!("{l}: ")).unwrap_or_default();
                println!("{:>6}  {whose}{}{more}", n("photos"), s(&a["title"]));
            }
            println!("Folders:");
            folders(&p.get("/photos/folder")?);
            // (None are taken: nothing to say.)
            let copies = p.get("/photos/libraries").unwrap_or_default();
            for (i, l) in list(&copies, "libraries").iter().enumerate() {
                if i == 0 {
                    println!("Libraries copied from computers:");
                }
                let when = match l["complete"].as_i64().unwrap_or(0) {
                    0 => "not complete yet".to_string(),
                    t => format!("as of {}", crate::times::fmt_time(t)),
                };
                println!("{:>6}  {} ({when})", l["photos"], s(&l["name"]));
            }
            let senders = p.get("/photos/uploads/senders").unwrap_or_default();
            let senders: Vec<_> = list(&senders, "senders").iter().filter(|s| s["you"] != true).collect();
            for (i, d) in senders.iter().enumerate() {
                if i == 0 {
                    println!("Uploads that wait for their library, by device:");
                }
                let whose = d["library"].as_str().map_or("nobody's yet".into(), |l| format!("for {l}"));
                println!("{:>6}  {} ({whose})", d["photos"], s(&d["name"]));
            }
        }
        Cmd::Sender { device, library } => {
            let to = format!("/photos/uploads/senders/{}", percent_encode(&device));
            p.put(&to, json!({"library": library}))?;
            match library {
                Some(l) => println!("What {device} uploads goes to the library {l}."),
                None => println!("What {device} uploads stays on the player."),
            }
        }
        Cmd::Folder { folder } => {
            let v = p.get(&query("/photos/folder", &[("folder", Some(folder))]))?;
            folders(&v);
            for f in list(&v, "photos") {
                println!(
                    "{}  {:>5} × {:<5} {}",
                    s(&f["taken"]).replace('T', " "),
                    f["width"],
                    f["height"],
                    s(&f["file"])
                );
            }
        }
        Cmd::Show { album: title, folder, from, shuffle, force } => {
            let mut v = json!({"force": force});
            match (title, folder) {
                (Some(t), _) => v["album"] = album(p, &t)?["id"].clone(),
                (None, Some(f)) => v["folder"] = json!(f),
                _ => {}
            }
            if let Some(n) = from {
                v["index"] = json!(n - 1);
            }
            if shuffle {
                v["shuffle"] = json!(true);
            }
            change(p, v)?;
        }
        Cmd::Next => change(p, json!({"step": 1}))?,
        Cmd::Previous => change(p, json!({"step": -1}))?,
        Cmd::Pause => change(p, json!({"paused": true}))?,
        Cmd::Resume => change(p, json!({"paused": false}))?,
        Cmd::Hide => crate::tv::hide(p)?,
        Cmd::Create { title, folder } => {
            let a = p.post("/photos/albums", json!({"title": title, "folder": folder}))?;
            println!("Album \"{}\" with {} photos.", s(&a["title"]), a["photos"]);
        }
        Cmd::Delete { album: title } => {
            let a = album(p, &title)?;
            p.delete(&format!("/photos/albums/{}", percent_encode(s(&a["id"]))))?;
            println!("Deleted: {}. Its photos stay.", s(&a["title"]));
        }
        Cmd::Settings { seconds, fade, captions, shuffle, order } => {
            let set = [
                ("seconds", seconds.map(|v| json!(v))),
                ("fade", fade.map(Value::from)),
                ("captions", captions.map(Value::from)),
                ("shuffle", shuffle.map(Value::from)),
                ("order", order.map(|o| json!(word(o)))),
            ];
            let set: serde_json::Map<_, _> = set.into_iter().filter_map(|(k, v)| Some((k.to_string(), v?))).collect();
            let r = if set.is_empty() { p.get("/photos")? } else { p.put("/photos", Value::Object(set))? };
            for (k, v) in r["settings"].as_object().into_iter().flatten() {
                println!("{k}: {}", v.as_str().map_or_else(|| v.to_string(), str::to_string));
            }
        }
        Cmd::Picture { photo, file } => {
            let size = Some("2160".to_string());
            write(&file, p.bytes(&query("/photos/image", &[("file", Some(photo)), ("size", size)]))?)?;
        }
    }
    Ok(())
}
