//! Web pages on the TV.

use crate::client::Player;
use crate::playback::now_line;
use crate::text::{OnOff, list_or, s, word};
use serde_json::json;

#[derive(clap::Subcommand)]
pub enum Cmd {
    /// List the saved pages.
    List,
    /// Open a saved page (its number) or an address on the TV. Without one:
    /// the page opened last.
    Open {
        page: Option<String>,
        /// Switch the TV to the player even if it shows another input.
        #[arg(long)]
        force: bool,
    },
    /// Watch the video chosen on the open page: full screen, or its stream
    /// to mpv.
    Watch,
    /// Full screen on (or off) for the open page.
    Fullscreen {
        #[arg(value_enum, default_value = "on")]
        state: OnOff,
    },
    /// The open page's size: larger (in), smaller (out) or back to the
    /// default ([web] zoom); without one, show it. Remembered for the site.
    Zoom {
        #[arg(value_enum, default_value = "get", hide_default_value = true)]
        step: Zoom,
    },
    /// Save a page.
    Add {
        name: String,
        url: String,
        /// How the page goes full screen: auto, video, off, key:KEY (e.g.
        /// key:f) or click:CSS-SELECTOR.
        #[arg(long, default_value = "auto")]
        fullscreen: String,
        /// Hand the page's stream to mpv instead of playing it in the
        /// browser (only where the site allows it).
        #[arg(long)]
        mpv: bool,
        /// Take the page over as soon as a video plays, instead of waiting
        /// for `prmpctl web watch` (or the app) after choosing.
        #[arg(long)]
        auto: bool,
    },
    /// Remove a saved page (its number).
    #[command(visible_alias = "delete")]
    Remove { number: u64 },
}

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Zoom {
    In,
    Out,
    Reset,
    #[value(hide = true)]
    Get,
}

pub fn run(p: &Player, cmd: Cmd) -> anyhow::Result<()> {
    match cmd {
        Cmd::List => {
            for b in list_or(&p.get("/web/bookmarks")?, "bookmarks", "No saved pages.") {
                let mut extra = String::new();
                if b["play"] == "mpv" {
                    extra.push_str("  [mpv]");
                }
                if b["start"] == "auto" {
                    extra.push_str("  [starts by itself]");
                }
                if b["fullscreen"] != "auto" {
                    extra.push_str(&format!("  [full screen: {}]", s(&b["fullscreen"])));
                }
                println!("{:>3}  {}  {}{extra}", b["id"], s(&b["name"]), s(&b["url"]));
            }
        }
        Cmd::Open { page, force } => {
            let mut body = json!({"force": force});
            match page.as_deref().map(str::trim) {
                None => {}
                Some(x) => match x.parse::<u64>() {
                    Ok(n) => body["bookmark"] = n.into(),
                    Err(_) => body["url"] = x.into(),
                },
            }
            println!("{}", now_line(&p.post("/web/play", body)?));
        }
        Cmd::Watch => println!("{}", now_line(&p.post("/web/watch", json!({}))?)),
        Cmd::Fullscreen { state } => {
            let done = p.post("/web/fullscreen", json!({"on": bool::from(state)}))?["done"] == true;
            println!("{}", if done { "Done." } else { "The page did not do it." });
        }
        Cmd::Zoom { step } => println!("{} %", p.post("/web/input", json!({"zoom": word(step)}))?["zoom"]),
        Cmd::Add { name, url, fullscreen, mpv, auto } => {
            let body = json!({"name": name, "url": url, "fullscreen": fullscreen,
                              "play": if mpv { "mpv" } else { "browser" },
                              "start": if auto { "auto" } else { "confirm" }});
            println!("Added as number {}.", p.post("/web/bookmarks", body)?["id"]);
        }
        Cmd::Remove { number } => {
            p.delete(&format!("/web/bookmarks/{number}"))?;
            println!("Removed page {number}.");
        }
    }
    Ok(())
}
