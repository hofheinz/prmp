//! The video library, and the picture of the video playing.

use crate::client::{Player, query};
use crate::playback::now_line;
use crate::text::{list, list_or, s};
use anyhow::{Context, bail};
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(clap::Subcommand)]
pub enum Cmd {
    /// List the films, series discs and video files with their ids, or
    /// those whose title has the words given.
    List { words: Vec<String> },
    /// Play a video on the TV (its id from `list`), from where it was left.
    Play {
        id: i64,
        /// From the start.
        #[arg(long)]
        from_start: bool,
        /// A disc's title (default: the main title, or the next episode).
        #[arg(long)]
        title: Option<i64>,
        /// Switch the TV to the player even if it shows another input.
        #[arg(long)]
        force: bool,
    },
    /// The picture of the video playing (film, TV, online video): show its
    /// settings, or change one: picture (on, off: sound only, also for the
    /// next episode, video or channel), deinterlace (off, auto, on), aspect
    /// (auto, 16:9, 4:3, 1.85:1, 2.35:1), zoom (normal, bars, fill), quality
    /// (fast, normal, high), statistics (on, off); "cycle" takes the next.
    View {
        #[arg(value_enum, requires = "value")]
        setting: Option<ViewSetting>,
        value: Option<String>,
    },
    /// Write a metadata file (NAME.prmp.toml) for each video into the
    /// metadata folder's export/, which mirrors the video library. Next to
    /// the videos they replace .nfo files.
    ExportMetadata {
        /// Only this video.
        #[arg(long)]
        id: Option<i64>,
        /// Then copy the files next to the videos (prmpctl does that, with
        /// your rights; prmpd never writes to the library).
        #[arg(long)]
        to_library: bool,
    },
    /// Download the details of one film or series now (Wikidata,
    /// Wikipedia, TVmaze for a series' episodes) and keep them in the
    /// metadata folder. Needs [downloads] enabled = true.
    Lookup {
        id: i64,
        /// The IMDb ID to look it up by (default: the video's).
        #[arg(long)]
        imdb: Option<String>,
        /// Language of the texts (de, en, …; English where there are none).
        #[arg(long, default_value = "en")]
        lang: String,
    },
    /// Download the details of every film and series with an IMDb ID but
    /// no details yet, one after the other, and show the progress.
    LookupMissing {
        #[arg(long, default_value = "en")]
        lang: String,
        /// Stop a running job instead.
        #[arg(long)]
        cancel: bool,
    },
    /// Search Wikidata for films and series by title (to find the IMDb ID
    /// of a video that has none).
    Search {
        #[arg(required = true)]
        title: Vec<String>,
        #[arg(long, default_value = "en")]
        lang: String,
    },
}

#[derive(Clone, Copy, PartialEq, clap::ValueEnum)]
pub enum ViewSetting {
    Picture,
    Deinterlace,
    Aspect,
    Zoom,
    Quality,
    Statistics,
}

pub fn run(p: &Player, cmd: Cmd) -> anyhow::Result<()> {
    match cmd {
        Cmd::List { words } => print_list(&p.get("/videos?sort=title")?, &words),
        Cmd::Play { id, from_start, title, force } => {
            let body = json!({"resume": !from_start, "title": title, "force": force});
            println!("{}", now_line(&p.post(&format!("/videos/{id}/play"), body)?));
        }
        Cmd::View { setting, value } => view(p, setting, value)?,
        Cmd::ExportMetadata { id, to_library } => {
            export_metadata(&p.post("/videos/export-metadata", json!({"id": id}))?, to_library)?;
        }
        Cmd::Lookup { id, imdb, lang } => {
            let r = p.post(&format!("/videos/{id}/lookup"), json!({"imdb": imdb, "lang": lang}))?;
            let d = &r["details"];
            let eps = list(d, "episodes").len();
            println!(
                "Details of {} stored{}{}.",
                d["label"].as_str().unwrap_or(s(&d["imdb"])),
                if r["poster"] == true { ", with a poster" } else { "" },
                if eps > 0 { format!(", {eps} episodes") } else { String::new() }
            );
        }
        Cmd::LookupMissing { lang, cancel } => {
            p.job("/videos/lookup-missing", json!({"lang": lang}), cancel, "video", "Looking up details")?;
        }
        Cmd::Search { title, lang } => {
            let r = p.get(&query("/videos/lookup/search", &[("q", Some(title.join(" "))), ("lang", Some(lang))]))?;
            for h in list_or(&r, "hits", "Nothing found.") {
                let year = h["year"].as_i64().map(|y| format!(" ({y})")).unwrap_or_default();
                println!("{}  {}{year}  {}", s(&h["imdb"]), s(&h["label"]), h["description"].as_str().unwrap_or(""));
            }
        }
    }
    Ok(())
}

/// Show or change the picture of the video playing.
fn view(p: &Player, setting: Option<ViewSetting>, value: Option<String>) -> anyhow::Result<()> {
    let st = p.status()?;
    let v = &st["video"];
    if !v.is_object() {
        bail!("no video is playing");
    }
    let on = |b: &Value| if *b == true { "on" } else { "off" }.to_string();
    let now = |v: &Value, k: ViewSetting| match k {
        ViewSetting::Picture => on(&v["picture"]),
        ViewSetting::Statistics => on(&v["view"]["statistics"]),
        k => s(&v["view"][crate::text::word(k)]).into(),
    };
    let (Some(k), Some(to)) = (setting, value) else {
        for k in <ViewSetting as clap::ValueEnum>::value_variants() {
            println!("{:<12} {}", crate::text::word(*k), now(v, *k));
        }
        return Ok(());
    };
    let name = crate::text::word(k);
    let to = if matches!(k, ViewSetting::Picture | ViewSetting::Statistics) {
        match to.as_str() {
            "on" => json!(true),
            "off" => json!(false),
            "cycle" => json!(now(v, k) == "off"),
            _ => bail!("{name}: on, off"),
        }
    } else {
        json!(to)
    };
    let st = p.put("/player/video", json!({name.as_str(): to}))?;
    println!("{name}: {}", now(&st["video"], k));
    Ok(())
}

/// The videos, or those whose title has all of `words`.
fn print_list(r: &Value, words: &[String]) {
    let words: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    let fits = |v: &&Value| {
        let t = v["title"].as_str().unwrap_or("").to_lowercase();
        words.iter().all(|w| t.contains(w.as_str()))
    };
    let mut none = true;
    for v in list(r, "videos").iter().filter(fits) {
        none = false;
        let mut line = format!("{:>5}  {}", v["id"], s(&v["title"]));
        if let Some(y) = v["year"].as_i64() {
            line.push_str(&format!(" ({y})"));
        }
        // A disc of several seasons: "seasons 5–6".
        let season = v["season"].as_i64().map(|s| match v["last_season"].as_i64() {
            Some(l) => format!("seasons {s}–{l}"),
            None => format!("season {s}"),
        });
        if let (Some(s), Some(d)) = (&season, v["disc"].as_i64()) {
            line.push_str(&format!("  {s}, disc {d}"));
        } else if let Some(s) = &season {
            line.push_str(&format!("  {s}"));
        }
        if v["watched"] == true {
            line.push_str("  ✓");
        } else if v["resume_ms"].as_i64().is_some_and(|ms| ms > 0) {
            line.push_str("  (started)");
        }
        println!("{line}");
    }
    if none {
        println!("No videos.");
    }
}

/// Report an export of metadata files; `to_library`: copy them next to the
/// videos.
fn export_metadata(r: &Value, to_library: bool) -> anyhow::Result<()> {
    let folder = PathBuf::from(r["folder"].as_str().context("unexpected response")?);
    let library = PathBuf::from(r["library"].as_str().context("unexpected response")?);
    println!(
        "Metadata files in {}: {} written, {} unchanged, {} removed.",
        folder.display(),
        r["written"],
        r["unchanged"],
        r["removed"]
    );
    for f in list(r, "failed") {
        println!("  failed: {}: {}", s(&f["video"]), s(&f["error"]));
    }
    let files = list(r, "files");
    if !to_library {
        println!(
            "Copy them next to the videos with:
  cp -r '{}/.' '{}/'",
            folder.display(),
            library.display()
        );
        println!("(or run this command again with --to-library).");
    } else {
        let (mut copied, mut failed) = (0, 0);
        for f in files {
            let Some(rel) = f["file"].as_str() else { continue };
            let (from, to) = (folder.join(rel), library.join(rel));
            match std::fs::copy(&from, &to) {
                Ok(_) => copied += 1,
                Err(e) => {
                    failed += 1;
                    println!("  cannot write {}: {e}", to.display());
                }
            }
        }
        println!(
            "{copied} files copied next to the videos{}.",
            if failed > 0 { format!(", {failed} failed") } else { String::new() }
        );
        if copied > 0 {
            println!("Rescan the video library to read them: prmpctl rescan videos");
        }
    }
    let nfos: Vec<&str> = files.iter().filter_map(|f| f["nfo"].as_str()).collect();
    if !nfos.is_empty() {
        println!("Once the files are next to the videos, these .nfo files are no longer read and can be removed:");
        for n in nfos {
            println!("  {}", library.join(n).display());
        }
    }
    Ok(())
}
