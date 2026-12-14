//! Metadata files (0.6.11): `ABC.prmp.toml` next to `ABC.iso` holds what
//! is known about a video and rarely changes (title, IMDb ID, season and
//! disc, the episode of each title, the main title of a film disc, details
//! and episode names looked up online), but no usage state (resume
//! positions, watched marks). It replaces a Kodi `.nfo`: when scanning, it
//! takes precedence over one, and what it holds seeds the player on a
//! fresh install. prmpd writes these files into the metadata folder
//! (`export/`, mirroring the library), never into the library itself.
//!
//! TOML: readable and easy to edit by hand, one key per line (so a `diff`
//! of two versions shows what changed), comments allowed, multi-line text
//! without escapes; prmpd already reads TOML for its configuration.

use serde::Deserialize;
use serde_json::Value;

/// The format written; files of a newer format are read as far as known.
pub const FORMAT: i64 = 1;

/// `ABC.iso` → `ABC.prmp.toml`.
pub const SUFFIX: &str = ".prmp.toml";

/// Keys of the stored details (as the app stores them) kept in the file.
pub const DETAIL_KEYS: &[&str] = &[
    "label",
    "description",
    "summary",
    "genres",
    "directors",
    "cast",
    "countries",
    "duration_min",
    "release_date",
    "language",
    "wikidata",
    "wikipedia_url",
];

#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
#[serde(default)]
pub struct MetaFile {
    pub format: i64,
    /// `film` or `series` (a disc of a TV series).
    pub kind: Option<String>,
    /// The film's title, or the series' name.
    pub title: Option<String>,
    pub original_title: Option<String>,
    pub year: Option<i32>,
    pub imdb: Option<String>,
    pub tvmaze: Option<i64>,
    pub season: Option<i32>,
    /// A disc with episodes of several seasons: the last of them, `season`
    /// the first (0.7.12; a file name says it as `S5+6D2`).
    pub last_season: Option<i32>,
    pub disc: Option<i32>,
    pub plot: Option<String>,
    /// Details looked up online (Wikidata, Wikipedia), as stored by the app.
    pub details: Option<toml::Table>,
    pub titles: Vec<FileTitle>,
}

/// A title of the disc: a DVD title (counted from 0) or a Blu-ray playlist
/// number, with its length to find it again.
#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
#[serde(default)]
pub struct FileTitle {
    pub id: Option<i64>,
    pub length_ms: Option<u64>,
    /// `main` (a film disc's title played by default), `episode`,
    /// `play_all` or `extra`.
    pub role: Option<String>,
    pub episode: Option<i32>,
    /// Only for an episode of another season than the disc's (on a disc
    /// of several seasons, or without one: for each episode).
    pub season: Option<i32>,
    /// Episodes the title holds, if more than one (0.7.3).
    pub episode_count: Option<i32>,
    /// The name given to the title in the app (0.7.3).
    pub title_name: Option<String>,
    pub name: Option<String>,
    pub airdate: Option<String>,
    pub summary: Option<String>,
}

impl MetaFile {
    pub fn parse(text: &str) -> Result<MetaFile, String> {
        let f: MetaFile = toml::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.message().to_string())?;
        if f.format < 1 {
            return Err("no format number (format = 1)".into());
        }
        Ok(f)
    }

    pub fn series(&self) -> bool {
        self.kind.as_deref() == Some("series") || self.season.is_some()
    }

    /// The video's own fields, as a `.nfo` would give them.
    pub fn to_nfo(&self) -> super::library::Nfo {
        let clean = |s: &Option<String>| s.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        super::library::Nfo {
            title: clean(&self.title),
            original_title: clean(&self.original_title),
            plot: clean(&self.plot),
            year: self.year,
            imdb: self.imdb.clone().filter(|i| super::library::is_imdb(i)),
            series: self.series(),
            season: self.season.filter(|n| (0..1000).contains(n)),
            last_season: self.last_season.filter(|n| (1..1000).contains(n) && self.season.is_some_and(|s| s < *n)),
            disc: self.disc.filter(|n| (0..1000).contains(n)),
        }
    }

    /// The details to store for the video (keys as the app stores them).
    pub fn details_json(&self) -> serde_json::Map<String, Value> {
        let mut d = serde_json::Map::new();
        for (k, v) in self.details.iter().flatten() {
            if let Ok(v) = serde_json::to_value(v) {
                d.insert(k.clone(), v);
            }
        }
        d
    }

    /// The file's text: fixed key order, one value per line.
    pub fn render(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "# prmp metadata file (format {FORMAT}). It replaces a .nfo file next to the\n\
             # video, with the same name and the ending .prmp.toml. Format: prmp's\n\
             # docs/DESIGN.md (8.13d) or the app's help, \"Series on disc\".\n"
        ));
        line(&mut out, "format", &FORMAT.to_string());
        opt_str(&mut out, "kind", &self.kind);
        opt_str(&mut out, "title", &self.title);
        opt_str(&mut out, "original_title", &self.original_title);
        opt_num(&mut out, "year", self.year);
        opt_str(&mut out, "imdb", &self.imdb);
        opt_num(&mut out, "tvmaze", self.tvmaze);
        opt_num(&mut out, "season", self.season);
        opt_num(&mut out, "last_season", self.last_season);
        opt_num(&mut out, "disc", self.disc);
        opt_str(&mut out, "plot", &self.plot);
        if let Some(d) = self.details.as_ref().filter(|d| !d.is_empty()) {
            out.push_str("\n[details]\n");
            for k in DETAIL_KEYS {
                if let Some(v) = d.get(*k) {
                    value(&mut out, k, v);
                }
            }
        }
        for t in &self.titles {
            out.push_str("\n[[titles]]\n");
            opt_num(&mut out, "id", t.id);
            if let Some(ms) = t.length_ms {
                out.push_str(&format!("length_ms = {ms}  # {}\n", clock(ms)));
            }
            opt_str(&mut out, "role", &t.role);
            opt_num(&mut out, "episode", t.episode);
            opt_num(&mut out, "season", t.season);
            opt_num(&mut out, "episode_count", t.episode_count);
            opt_str(&mut out, "title_name", &t.title_name);
            opt_str(&mut out, "name", &t.name);
            opt_str(&mut out, "airdate", &t.airdate);
            opt_str(&mut out, "summary", &t.summary);
        }
        out
    }
}

/// `1:02:03` or `44:10`.
fn clock(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

fn line(out: &mut String, key: &str, v: &str) {
    out.push_str(key);
    out.push_str(" = ");
    out.push_str(v);
    out.push('\n');
}

fn opt_str(out: &mut String, key: &str, v: &Option<String>) {
    if let Some(v) = v.as_ref().filter(|v| !v.trim().is_empty()) {
        line(out, key, &quote(v));
    }
}

fn opt_num<N: std::fmt::Display>(out: &mut String, key: &str, v: Option<N>) {
    if let Some(v) = v {
        line(out, key, &v.to_string());
    }
}

/// A details value: text, a number, a flag or a list of texts.
fn value(out: &mut String, key: &str, v: &toml::Value) {
    match v {
        toml::Value::String(s) => opt_str(out, key, &Some(s.clone())),
        toml::Value::Integer(n) => line(out, key, &n.to_string()),
        toml::Value::Float(f) if f.is_finite() => line(out, key, &format!("{f:?}")),
        toml::Value::Boolean(b) => line(out, key, &b.to_string()),
        toml::Value::Array(a) => {
            let items: Vec<String> = a.iter().filter_map(|x| x.as_str()).map(quote).collect();
            if items.is_empty() {
                return;
            }
            let one = items.join(", ");
            if one.len() + key.len() < 90 {
                line(out, key, &format!("[{one}]"));
            } else {
                line(out, key, &format!("[\n{}]", items.iter().map(|i| format!("  {i},\n")).collect::<String>()));
            }
        }
        _ => {}
    }
}

/// A TOML string: a basic string, or a multi-line one for text with line
/// breaks.
fn quote(s: &str) -> String {
    let multi = s.contains('\n');
    let mut q = String::with_capacity(s.len() + 8);
    q.push_str(if multi { "\"\"\"\n" } else { "\"" });
    for c in s.chars() {
        match c {
            '\\' => q.push_str("\\\\"),
            '"' => q.push_str("\\\""),
            '\n' if multi => q.push('\n'),
            '\t' => q.push('\t'),
            '\r' => {}
            c if c.is_control() => q.push_str(&format!("\\u{:04x}", c as u32)),
            c => q.push(c),
        }
    }
    q.push_str(if multi { "\"\"\"" } else { "\"" });
    q
}

/// The details as stored by the app, as a table for the file (known keys).
pub fn details_table(details: &Value) -> Option<toml::Table> {
    let o = details.as_object()?;
    let mut t = toml::Table::new();
    for k in DETAIL_KEYS {
        let Some(v) = o.get(*k) else { continue };
        let v = match v {
            Value::String(s) if !s.trim().is_empty() => toml::Value::String(s.clone()),
            Value::Number(n) => match n.as_i64() {
                Some(i) => toml::Value::Integer(i),
                None => toml::Value::Float(n.as_f64().unwrap_or(0.0)),
            },
            Value::Array(a) => {
                let items: Vec<toml::Value> =
                    a.iter().filter_map(|x| x.as_str()).map(|s| toml::Value::String(s.to_string())).collect();
                if items.is_empty() {
                    continue;
                }
                toml::Value::Array(items)
            }
            _ => continue,
        };
        t.insert(k.to_string(), v);
    }
    (!t.is_empty()).then_some(t)
}

/// The title of the disc a title of the file means: the same id if the
/// length agrees (within a second, or unknown), else the only title of that
/// length. Without known titles the id is taken as it is.
pub fn match_title(t: &FileTitle, disc: &[(i64, Option<u64>)]) -> Option<i64> {
    let id = t.id?;
    if disc.is_empty() {
        return Some(id);
    }
    let near = |a: Option<u64>, b: Option<u64>| match (a, b) {
        (Some(a), Some(b)) => a.abs_diff(b) <= 1000,
        _ => true,
    };
    if disc.iter().any(|(d, l)| *d == id && near(*l, t.length_ms)) {
        return Some(id);
    }
    let len = t.length_ms?;
    let mut m = disc.iter().filter(|(_, l)| l.is_some_and(|l| l.abs_diff(len) <= 1000));
    match (m.next(), m.next()) {
        (Some((d, _)), None) => Some(*d),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut details = toml::Table::new();
        details.insert("description".into(), "American TV series".into());
        details.insert("summary".into(), "First line.\nSecond \"line\" with a \\ and\ttab.".into());
        details.insert(
            "cast".into(),
            toml::Value::Array((1..=12).map(|i| toml::Value::String(format!("Actor Number {i}"))).collect()),
        );
        details.insert("genres".into(), toml::Value::Array(vec!["drama".into()]));
        details.insert("duration_min".into(), 45.into());
        let f = MetaFile {
            format: FORMAT,
            kind: Some("series".into()),
            title: Some("Star Trek: Voyager".into()),
            original_title: None,
            year: Some(1995),
            imdb: Some("tt0112178".into()),
            tvmaze: Some(1851),
            season: Some(2),
            last_season: None,
            disc: Some(3),
            plot: Some("Pulled to the far side of the galaxy.".into()),
            details: Some(details),
            titles: vec![
                FileTitle {
                    id: Some(0),
                    length_ms: Some(10_626_000),
                    role: Some("play_all".into()),
                    ..Default::default()
                },
                FileTitle {
                    id: Some(1),
                    length_ms: Some(2_650_500),
                    role: Some("episode".into()),
                    episode: Some(7),
                    name: Some("Elogium".into()),
                    airdate: Some("1995-09-18".into()),
                    summary: Some("Space-dwelling lifeforms.\n\nKes matures.".into()),
                    ..Default::default()
                },
                FileTitle {
                    id: Some(5),
                    length_ms: Some(2_600_000),
                    role: Some("episode".into()),
                    episode: Some(1),
                    season: Some(1),
                    ..Default::default()
                },
            ],
        };
        let text = f.render();
        assert!(text.contains("length_ms = 2650500  # 44:10\n"), "{text}");
        assert!(text.contains("cast = [\n  \"Actor Number 1\",\n"), "{text}");
        assert!(text.contains("genres = [\"drama\"]\n"), "{text}");
        let back = MetaFile::parse(&text).unwrap();
        assert_eq!(back, f);
        let nfo = back.to_nfo();
        assert_eq!(
            (nfo.series, nfo.season, nfo.disc, nfo.imdb.as_deref()),
            (true, Some(2), Some(3), Some("tt0112178"))
        );
        assert_eq!(back.details_json()["duration_min"], 45);

        // Hand-written and partial files; unknown keys of a newer format.
        let f = MetaFile::parse("format = 2\ntitle = \"Alien\"\nimdb = \"tt0078748\"\nnew_key = 1\n").unwrap();
        assert_eq!((f.format, f.series(), f.to_nfo().title.as_deref()), (2, false, Some("Alien")));
        assert!(MetaFile::parse("title = \"no format\"").is_err());
        assert!(MetaFile::parse("format = 1\ntitle = ").is_err());

        // A disc of several seasons (0.7.12): the last after the first.
        let f = MetaFile::parse("format = 1\nkind = \"series\"\nseason = 5\nlast_season = 6\ndisc = 2\n").unwrap();
        assert_eq!((f.to_nfo().season, f.to_nfo().last_season), (Some(5), Some(6)));
        assert!(f.render().contains("season = 5\nlast_season = 6\n"));
        let f = MetaFile::parse("format = 1\nseason = 5\nlast_season = 5\n").unwrap();
        assert_eq!(f.to_nfo().last_season, None);
    }

    #[test]
    fn details_from_json() {
        let d = serde_json::json!({"label": "Alien", "genres": ["horror", 3], "duration_min": 117,
            "fetched": 1700000000, "episodes": [], "summary": " "});
        let t = details_table(&d).unwrap();
        assert_eq!(t.keys().collect::<Vec<_>>(), ["duration_min", "genres", "label"]);
        assert_eq!(t["genres"].as_array().unwrap().len(), 1);
        assert!(details_table(&serde_json::json!({"fetched": 1})).is_none());
    }

    #[test]
    fn titles_matched() {
        let disc = [(1, Some(2_650_000)), (2, Some(2_700_000)), (3, None)];
        let t = |id, len| FileTitle { id: Some(id), length_ms: len, ..Default::default() };
        assert_eq!(match_title(&t(1, Some(2_650_400)), &disc), Some(1));
        // Renumbered: found by its length.
        assert_eq!(match_title(&t(7, Some(2_700_300)), &disc), Some(2));
        assert_eq!(match_title(&t(1, Some(2_700_300)), &disc), Some(2));
        assert_eq!(match_title(&t(3, Some(5)), &disc), Some(3));
        assert_eq!(match_title(&t(9, Some(1_000)), &disc), None);
        assert_eq!(match_title(&t(9, None), &disc), None);
        assert_eq!(match_title(&t(9, None), &[]), Some(9));
    }
}
