//! Information pages on the TV.

use crate::client::{Player, query};
use crate::text::{list, list_or, read, s, texts, write};
use serde_json::{Value, json};
use std::path::PathBuf;

/// The number of a page, an item or a view, from 1.
type Number = clap::builder::RangedI64ValueParser<u8>;

fn number() -> Number {
    clap::value_parser!(u8).range(1..)
}

#[derive(clap::Subcommand)]
pub enum Cmd {
    /// List the pages and what is on them.
    List,
    /// Show a page on the TV (its number; the first without one).
    Show {
        #[arg(default_value_t = 1, value_parser = number())]
        page: u8,
        /// Only this item of the page, filling the screen (its number).
        #[arg(long, value_parser = number())]
        item: Option<u8>,
        /// Which view of the item (its number).
        #[arg(long, requires = "item", value_parser = number())]
        view: Option<u8>,
        /// Switch the TV to the player even if it shows another input.
        #[arg(long)]
        force: bool,
    },
    /// Close the page on the TV.
    Hide,
    /// Save a page as a picture (PNG).
    Picture {
        file: PathBuf,
        #[arg(default_value_t = 1, value_parser = number())]
        page: u8,
        /// Only this item of the page, filling the picture (its number).
        #[arg(long, value_parser = number())]
        item: Option<u8>,
        /// Which view of the item (its number).
        #[arg(long, requires = "item", value_parser = number())]
        view: Option<u8>,
    },
    /// The pages as JSON (docs/API.md, `GET /info`), to keep or to change.
    Export { file: Option<PathBuf> },
    /// Take the pages (and `close_after`) from a file `prmpctl info export`
    /// wrote.
    Import { file: PathBuf },
}

pub fn run(p: &Player, cmd: Cmd) -> anyhow::Result<()> {
    match cmd {
        Cmd::List => {
            let shown = p.status()?["overlay"].clone();
            let none = "No pages. Set one up in the app (Settings, Information pages).";
            for (i, page) in list_or(&p.get("/info")?, "pages", none).iter().enumerate() {
                let on = shown["kind"] == "info_page" && shown["page"].as_u64() == Some(i as u64);
                let name = page["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("(no name)");
                println!("{:>2}  {name}{}", i + 1, if on { "  (on the TV)" } else { "" });
                for (j, x) in list(page, "items").iter().enumerate() {
                    println!("      {}  {}", j + 1, item(x));
                }
            }
        }
        Cmd::Show { page, item, view, force } => {
            let body = json!({"kind": "info_page", "page": page - 1, "item": item.map(|i| i - 1),
                              "view": view.map(|v| v - 1), "force": force});
            p.put("/player/overlay", body)?;
            println!("Page {page} is on the TV.");
        }
        Cmd::Hide => crate::tv::hide(p)?,
        Cmd::Picture { file, page, item, view } => {
            let from_0 = |n: u8| (n - 1).to_string();
            let q = [("page", Some(from_0(page))), ("item", item.map(from_0)), ("view", view.map(from_0))];
            write(&file, p.bytes(&query("/info/image", &q))?)?;
        }
        Cmd::Export { file } => {
            let r = p.get("/info")?;
            let keep = json!({"pages": r["pages"], "close_after": r["close_after"]});
            let text = serde_json::to_string_pretty(&keep)?;
            match file {
                Some(f) => write(&f, text + "\n")?,
                None => println!("{text}"),
            }
        }
        Cmd::Import { file } => {
            let r = p.put("/info", serde_json::from_slice(&read(&file)?)?)?;
            println!("{} pages.", list(&r, "pages").len());
        }
    }
    Ok(())
}

/// A page's item in a few words.
fn item(i: &Value) -> String {
    let place = s(&i["place"]["name"]);
    let km = i["km"].as_f64().unwrap_or(0.0);
    match i["kind"].as_str().unwrap_or("") {
        "weather" => format!("weather in {place}, {} days", i["days"]),
        "football" => {
            let leagues: Vec<&str> = list(i, "leagues").iter().filter_map(|l| l["name"].as_str()).collect();
            let teams = texts(i, "teams");
            let teams = if teams.is_empty() { String::new() } else { format!("; favourites: {}", teams.join(", ")) };
            format!("football: {}{teams}", leagues.join(", "))
        }
        "fuel" => format!("fuel prices within {km} km of {place}"),
        "traffic" => format!("motorways within {km} km of {place}"),
        k => k.to_string(),
    }
}
