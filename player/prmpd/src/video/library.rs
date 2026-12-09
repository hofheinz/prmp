//! The video library: a separate folder of disc images (`.iso`, Blu-ray or
//! DVD) and video files, each optionally with a Kodi-style `.nfo` file next
//! to it (`<movie>` with `<title>`, `<plot>`, `<year>`, `<uniqueid
//! type="imdb">`; for a disc of a TV series `<show>` or `<tvshow>` with
//! `<season>` and `<disc>`). Indexed in `videos.db` in the state directory,
//! together with resume positions (per disc and per title), the titles of
//! the discs and the details and posters the app fetched.

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use super::series::{Role, classify_titles};

/// Per title: where it stopped, and whether it was watched.
type TitleState = (Option<i64>, bool);

/// How disc titles are cached.
#[derive(serde::Deserialize, Serialize)]
struct TitleJson {
    id: i64,
    length_ms: Option<u64>,
    #[serde(default)]
    chapters: u32,
}

impl From<TitleJson> for super::dvd::Title {
    fn from(t: TitleJson) -> Self {
        super::dvd::Title { id: t.id, length_ms: t.length_ms, chapters: t.chapters }
    }
}

impl From<super::dvd::Title> for TitleJson {
    fn from(t: super::dvd::Title) -> Self {
        TitleJson { id: t.id, length_ms: t.length_ms, chapters: t.chapters }
    }
}

/// Where the titles of a disc came from, which also says what their ids
/// are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TitleSource {
    /// A DVD's IFO files; ids count from 0 (`dvd://<id>`).
    Ifo,
    /// A Blu-ray's playlists; ids are playlist numbers (`bd://mpls/<id>`).
    Playlists,
    /// Reported by mpv (libbluray); ids count from 0 (`bd://<id>`).
    Mpv,
}

/// The titles of a disc as cached (format 2; format 1 was the bare list).
#[derive(serde::Deserialize, Serialize)]
struct TitlesCache {
    v: i64,
    source: TitleSource,
    /// The version of the Blu-ray reader that tried the disc.
    #[serde(default)]
    reader: i64,
    titles: Vec<TitleJson>,
}

/// Two titles are taken for the same if their lengths differ by no more.
const SAME_LENGTH_MS: u64 = 500;

pub const VIDEO_EXTENSIONS: &[&str] = &["iso", "mkv", "mp4", "m4v", "avi", "webm", "ts", "m2ts", "mov", "mpg"];
const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Bluray,
    Dvd,
    File,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::Bluray => "bluray",
            Kind::Dvd => "dvd",
            Kind::File => "file",
        }
    }
    fn parse(s: &str) -> Kind {
        match s {
            "bluray" => Kind::Bluray,
            "dvd" => Kind::Dvd,
            _ => Kind::File,
        }
    }
}

/// What a `.nfo` file says.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Nfo {
    pub title: Option<String>,
    pub original_title: Option<String>,
    pub plot: Option<String>,
    pub year: Option<i32>,
    pub imdb: Option<String>,
    /// A disc of a TV series: `<show>` or `<tvshow>`.
    pub series: bool,
    pub season: Option<i32>,
    pub disc: Option<i32>,
}

/// Root elements that mean a TV series (Kodi: `tvshow`, `episodedetails`).
const SERIES_ROOTS: &[&str] = &["show", "tvshow", "series", "season", "episodedetails", "episode"];

pub fn is_imdb(s: &str) -> bool {
    (9..=12).contains(&s.len()) && s.starts_with("tt") && s[2..].bytes().all(|b| b.is_ascii_digit())
}

/// The first IMDb id (`tt` and 7 or more digits) anywhere in `text`, as in
/// `https://www.imdb.com/title/tt0082096/` after Kodi's XML.
fn imdb_in_text(text: &str) -> Option<String> {
    let b = text.as_bytes();
    let mut i = 0;
    while let Some(off) = text[i..].find("tt") {
        let at = i + off;
        let digits = b[at + 2..].iter().take_while(|c| c.is_ascii_digit()).count();
        let before_ok = at == 0 || !b[at - 1].is_ascii_alphanumeric();
        if before_ok && (7..=10).contains(&digits) {
            return Some(text[at..at + 2 + digits].to_string());
        }
        i = at + 2;
    }
    None
}

/// The XML part of an `.nfo`: from the first element to the end of the
/// root (Kodi allows a URL after it; some tools write more than one root).
fn nfo_xml(text: &str) -> Option<&str> {
    let mut from = 0;
    // Skip the declaration, comments and a doctype to the first element.
    loop {
        let lt = from + text[from..].find('<')?;
        let rest = &text[lt..];
        if rest.starts_with("<?") {
            from = lt + rest.find("?>")? + 2;
        } else if rest.starts_with("<!--") {
            from = lt + rest.find("-->")? + 3;
        } else if rest.starts_with("<!") {
            from = lt + rest.find('>')? + 1;
        } else {
            let name: String = rest[1..].chars().take_while(|c| !c.is_whitespace() && *c != '>' && *c != '/').collect();
            if name.is_empty() {
                return None;
            }
            let close = format!("</{name}>");
            let end = rest.find(&close).map(|i| i + close.len()).unwrap_or(rest.len());
            return Some(&text[..lt + end]);
        }
    }
}

/// Parse a Kodi-style `.nfo` for a film or a series disc, whatever its root
/// element (`<movie>`, `<tvshow>`, `<show>`, ...): the fields are taken from
/// the root's children, else from anywhere below it. Text that is not XML
/// (or not well-formed) still gives an IMDb id if one appears in it.
pub fn parse_nfo(text: &str) -> Option<Nfo> {
    let text = text.trim_start_matches('\u{feff}');
    let doc = nfo_xml(text).and_then(|x| roxmltree::Document::parse(x).ok());
    let Some(doc) = doc else {
        return imdb_in_text(text).map(|imdb| Nfo { imdb: Some(imdb), ..Nfo::default() });
    };
    let root = doc.root_element();
    let clean = |n: roxmltree::Node| n.text().map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    // Not from inside cast or set entries (their <name>, <title>, ...).
    let skip = ["actor", "set", "director", "credits", "fileinfo", "ratings", "thumb", "fanart"];
    let inside_skipped =
        |n: roxmltree::Node| n.ancestors().any(|a| a != root && skip.iter().any(|s| a.has_tag_name(*s)));
    let tag = |n: roxmltree::Node, name: &str| n.tag_name().name().eq_ignore_ascii_case(name);
    let field = |name: &str| {
        root.children()
            .filter(|n| tag(*n, name))
            .find_map(clean)
            .or_else(|| root.descendants().filter(|n| tag(*n, name) && !inside_skipped(*n)).find_map(clean))
    };
    let imdb = root
        .descendants()
        .filter(|n| tag(*n, "uniqueid"))
        .filter(|n| n.attribute("type").is_some_and(|t| t.eq_ignore_ascii_case("imdb")))
        .filter_map(clean)
        .find(|s| is_imdb(s))
        .or_else(|| ["imdbid", "imdb_id", "imdb", "id"].iter().find_map(|t| field(t).filter(|s| is_imdb(s))))
        .or_else(|| root.descendants().filter(|n| tag(*n, "uniqueid")).filter_map(clean).find(|s| is_imdb(s)))
        .or_else(|| imdb_in_text(text));
    let number = |name: &str| field(name).and_then(|s| s.parse::<i32>().ok()).filter(|n| (0..1000).contains(n));
    let season = number("season");
    let series = SERIES_ROOTS.iter().any(|r| tag(root, r)) || (!tag(root, "movie") && season.is_some());
    Some(Nfo {
        series,
        season,
        disc: number("disc"),
        title: field("title").or_else(|| field("showtitle")),
        original_title: field("originaltitle"),
        plot: field("plot").or_else(|| field("outline")),
        year: field("year")
            .and_then(|y| y.get(..4)?.parse().ok())
            .or_else(|| field("premiered").or_else(|| field("aired")).and_then(|d| d.get(..4)?.parse().ok())),
        imdb,
    })
}

/// Text of a `.nfo` file: UTF-8 (with or without BOM), UTF-16 (by BOM, or
/// by the zero bytes of ASCII text without one), else Latin-1.
pub fn decode_text(b: &[u8]) -> String {
    let utf16 = |b: &[u8], le: bool| {
        let units: Vec<u16> = b
            .chunks_exact(2)
            .map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) })
            .collect();
        String::from_utf16_lossy(&units)
    };
    match b {
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xff, 0xfe, rest @ ..] => utf16(rest, true),
        [0xfe, 0xff, rest @ ..] => utf16(rest, false),
        [a, 0, ..] if *a != 0 => utf16(b, true),
        [0, a, ..] if *a != 0 => utf16(b, false),
        _ => match std::str::from_utf8(b) {
            Ok(s) => s.to_string(),
            Err(_) => b.iter().map(|&c| c as char).collect(),
        },
    }
}

/// Read and parse a `.nfo`; the second value says what went wrong.
fn read_nfo(p: &Path) -> (Option<Nfo>, Option<String>) {
    let b = match std::fs::read(p) {
        Ok(b) => b,
        Err(e) => return (None, Some(format!("cannot read the .nfo file: {e}"))),
    };
    match parse_nfo(&decode_text(&b)) {
        None => (None, Some("the .nfo file is neither XML nor has an IMDb link".into())),
        Some(n) if n.imdb.is_none() => (Some(n), Some("no IMDb ID in the .nfo file".into())),
        Some(n) => (Some(n), None),
    }
}

/// The `.nfo` for a video: `ABC.nfo` (any case) next to `ABC.iso`; for the
/// only video in a folder also `movie.nfo`, `tvshow.nfo` or `<folder>.nfo`
/// (Kodi's names).
fn nfo_path(video: &Path, single_in_folder: bool) -> Option<PathBuf> {
    let dir = video.parent()?;
    let stem = video.file_stem()?.to_str()?;
    let mut names = vec![format!("{stem}.nfo")];
    if single_in_folder {
        names.push("movie.nfo".into());
        names.push("tvshow.nfo".into());
        if let Some(d) = dir.file_name().and_then(|d| d.to_str()) {
            names.push(format!("{d}.nfo"));
        }
    }
    let entries: Vec<String> = std::fs::read_dir(dir)
        .map(|rd| rd.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect())
        .unwrap_or_default();
    names.iter().find_map(|n| entries.iter().find(|e| e.eq_ignore_ascii_case(n)).map(|e| dir.join(e)))
}

/// Tell a Blu-ray image from a DVD image by the directory names in its file
/// system (`BDMV` or `VIDEO_TS`), which sit near the start of the image.
pub fn disc_kind(path: &Path) -> Kind {
    let mut buf = Vec::new();
    if std::fs::File::open(path).and_then(|f| f.take(16 << 20).read_to_end(&mut buf)).is_err() {
        return Kind::Bluray;
    }
    let has = |pat: &[u8]| buf.windows(pat.len()).any(|w| w == pat);
    if has(b"VIDEO_TS") && !has(b"BDMV") { Kind::Dvd } else { Kind::Bluray }
}

/// A title from the file name: "The_Big_Movie (1999)" → "The Big Movie".
fn title_from_name(path: &Path) -> (String, Option<i32>) {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("").replace(['_', '.'], " ");
    let mut title = stem.trim().to_string();
    let mut year = None;
    if let Some(open) = title.rfind('(') {
        let inner = title[open + 1..].trim_end_matches(')');
        if inner.len() == 4 && inner.bytes().all(|b| b.is_ascii_digit()) {
            year = inner.parse().ok();
            title = title[..open].trim().to_string();
        }
    }
    (title, year)
}

/// Season and disc from a name such as `Series-S2D3` or `Series s02 d03`.
fn season_disc_from_name(path: &Path) -> Option<(i32, i32)> {
    let stem = path.file_stem()?.to_str()?.to_ascii_lowercase();
    let b = stem.as_bytes();
    for i in 0..b.len() {
        if b[i] != b's' || (i > 0 && b[i - 1].is_ascii_alphabetic()) {
            continue;
        }
        let digits = |from: usize| {
            let n = b[from..].iter().take_while(|c| c.is_ascii_digit()).count();
            (n > 0 && n <= 3).then(|| (stem[from..from + n].parse::<i32>().ok(), from + n))
        };
        let Some((Some(season), mut j)) = digits(i + 1) else { continue };
        while j < b.len() && matches!(b[j], b' ' | b'_' | b'-' | b'.') {
            j += 1;
        }
        if b.get(j) != Some(&b'd') {
            continue;
        }
        if let Some((Some(disc), k)) = digits(j + 1) {
            if !b.get(k).is_some_and(|c| c.is_ascii_alphanumeric()) {
                return Some((season, disc));
            }
        }
    }
    None
}

/// Sort key: without a leading article.
fn sort_title(t: &str) -> String {
    let lower = t.to_lowercase();
    for a in ["the ", "a ", "an ", "der ", "die ", "das ", "le ", "la ", "les ", "l'"] {
        if let Some(rest) = lower.strip_prefix(a) {
            return rest.to_string();
        }
    }
    lower
}

#[derive(Debug, Clone, Serialize)]
pub struct Video {
    pub id: i64,
    /// Relative to the video root.
    pub path: String,
    pub kind: Kind,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plot: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imdb: Option<String>,
    pub size: i64,
    pub added: i64,
    /// Where playback stopped last time (absent: from the start).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume_ms: Option<i64>,
    /// Disc title the resume position belongs to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume_title: Option<i64>,
    pub watched: bool,
    pub has_poster: bool,
    pub has_details: bool,
    /// A disc of a TV series.
    pub series: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disc: Option<i32>,
    /// The `.nfo` file read (relative to the video root).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nfo: Option<String>,
    /// Why the `.nfo` gave nothing (unreadable, not XML, no IMDb ID).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nfo_problem: Option<String>,
}

impl Video {
    /// What stands in for a library video while a TV channel plays.
    pub fn for_stream(title: &str, url: &str) -> Video {
        Video {
            id: 0,
            path: url.to_string(),
            kind: Kind::File,
            title: title.to_string(),
            original_title: None,
            year: None,
            plot: None,
            imdb: None,
            size: 0,
            added: 0,
            resume_ms: None,
            resume_title: None,
            watched: false,
            has_poster: false,
            has_details: false,
            series: false,
            season: None,
            disc: None,
            nfo: None,
            nfo_problem: None,
        }
    }
}

pub struct VideoLibrary {
    root: PathBuf,
    conn: Mutex<Connection>,
    /// Details and posters the apps fetched (the metadata folder).
    meta: std::sync::Arc<crate::metadata::MetaStore>,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS videos(
  id INTEGER PRIMARY KEY, path TEXT UNIQUE NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL,
  nfo_mtime INTEGER NOT NULL DEFAULT 0, kind TEXT NOT NULL, title TEXT NOT NULL, sort_title TEXT NOT NULL,
  original_title TEXT, year INTEGER, plot TEXT, imdb TEXT, local_poster TEXT, added INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS video_state(
  key TEXT PRIMARY KEY, resume_ms INTEGER, resume_title INTEGER, watched INTEGER NOT NULL DEFAULT 0,
  updated INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS video_details(key TEXT PRIMARY KEY, json TEXT NOT NULL, fetched INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS title_state(
  key TEXT NOT NULL, title INTEGER NOT NULL, resume_ms INTEGER, watched INTEGER NOT NULL DEFAULT 0,
  updated INTEGER NOT NULL, PRIMARY KEY(key, title));
CREATE TABLE IF NOT EXISTS disc_titles(path TEXT PRIMARY KEY, size INTEGER NOT NULL, mtime INTEGER NOT NULL, json TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS title_episode(
  key TEXT NOT NULL, title INTEGER NOT NULL, episode INTEGER NOT NULL, PRIMARY KEY(key, title));
";

/// Columns added after the first release: (table, column, type).
const ADDED_COLUMNS: &[(&str, &str, &str)] = &[
    ("videos", "series", "INTEGER NOT NULL DEFAULT 0"),
    ("videos", "season", "INTEGER"),
    ("videos", "disc", "INTEGER"),
    ("videos", "skey", "TEXT"),
    ("videos", "nfo", "TEXT"),
    ("videos", "nfo_problem", "TEXT"),
    ("video_state", "first_episode", "INTEGER"),
    ("video_state", "main_title", "INTEGER"),
];

const NFO_READER: i64 = 3;

fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    let mut reread = false;
    for (table, col, ty) in ADDED_COLUMNS {
        let has: bool =
            conn.prepare(&format!("SELECT 1 FROM pragma_table_info('{table}') WHERE name = ?1"))?.exists([col])?;
        if !has {
            conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {col} {ty}"))?;
            reread |= *table == "videos";
        }
    }
    // The .nfo reader's version: a newer one reads every .nfo again
    // (1: series files; 2: any root element, nested tags, movie.nfo;
    // 3: UTF-16 and Latin-1 files, problems reported).
    let reader: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if reread || reader < NFO_READER {
        conn.execute_batch(&format!("UPDATE videos SET nfo_mtime = -1; PRAGMA user_version = {NFO_READER};"))?;
    }
    Ok(())
}

/// Before 0.6.0 details lived in `videos.db` and posters in
/// `state_dir/posters`: move both to the metadata folder (once).
fn move_to_metadata(conn: &Connection, posters: &Path, meta: &crate::metadata::MetaStore) -> anyhow::Result<()> {
    let old_poster = |key: &str| {
        let name: String = key.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        let hash = &crate::auth::sha256_hex(key.as_bytes())[..12];
        posters.join(format!("{name:.40}-{hash}.img"))
    };
    let details: Vec<(String, String)> = conn
        .prepare("SELECT key, json FROM video_details")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut keys: Vec<String> = conn
        .prepare("SELECT DISTINCT coalesce(imdb, 'path:' || path) FROM videos")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut moved = 0;
    for (key, json) in &details {
        if let Ok(v) = serde_json::from_str::<Value>(json) {
            if !meta.has_video_details(key) && meta.set_video_details(key, &v).is_ok() {
                moved += 1;
            }
        }
        keys.push(key.clone());
    }
    if posters.is_dir() {
        for key in &keys {
            let f = old_poster(key);
            if let Ok(data) = std::fs::read(&f) {
                if meta.video_poster(key).is_some() || meta.set_video_poster(key, &data).is_ok() {
                    let _ = std::fs::remove_file(&f);
                    moved += 1;
                }
            }
        }
        let _ = std::fs::remove_dir(posters);
    }
    conn.execute("DELETE FROM video_details", [])?;
    if moved > 0 {
        tracing::info!("video library: {moved} details and posters moved to {}", meta.root().display());
    }
    Ok(())
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn mtime(md: &std::fs::Metadata) -> i64 {
    md.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Key for details and posters: the IMDb ID if known (survives renaming
/// and re-ripping), else the path. The discs of a series share it.
fn key_of(path: &str, imdb: Option<&str>) -> String {
    imdb.map(str::to_string).unwrap_or_else(|| format!("path:{path}"))
}

/// Key for the playback state: like [`key_of`], but per disc of a series.
fn state_key(path: &str, imdb: Option<&str>, season: Option<i32>, disc: Option<i32>) -> String {
    match imdb {
        Some(id) if season.is_some() || disc.is_some() => {
            let mut k = id.to_string();
            if let Some(s) = season {
                k += &format!(":s{s}");
            }
            if let Some(d) = disc {
                k += &format!(":d{d}");
            }
            k
        }
        _ => key_of(path, imdb),
    }
}

/// A title of a disc, with its role and playback state.
#[derive(Debug, Clone, Serialize)]
pub struct TitleInfo {
    pub id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length_ms: Option<u64>,
    pub chapters: u32,
    pub role: Role,
    /// Episode number within the season.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episode: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume_ms: Option<i64>,
    pub watched: bool,
}

/// How the first episode number of a disc was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FirstEpisode {
    /// Set in the app.
    Set,
    /// Counted from the earlier discs of the season.
    Counted,
    /// Assumed: as many episodes on each earlier disc as on this one.
    Guessed,
}

#[derive(Debug, Clone, Serialize)]
pub struct Titles {
    /// Titles could be read (DVD), or were seen while playing (Blu-ray).
    pub known: bool,
    pub titles: Vec<TitleInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_episode: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_episode_from: Option<FirstEpisode>,
    /// A film disc: the title played by default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub main_title: Option<i64>,
    /// The user chose the main title (else it is guessed from the lengths).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub main_title_set: bool,
    /// Several titles are about as long as the guessed main title.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub main_ambiguous: bool,
    /// The ids are Blu-ray playlist numbers (else titles count from 0).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub playlists: bool,
    /// Episode numbers were set for single titles.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub episodes_set: bool,
}

impl Titles {
    /// Episode titles by episode number (else in the order on the disc).
    pub fn episodes(&self) -> Vec<&TitleInfo> {
        let mut e: Vec<_> = self.titles.iter().filter(|t| t.role == Role::Episode).collect();
        e.sort_by_key(|t| t.episode.unwrap_or(i32::MAX));
        e
    }
}

/// Episode numbers set per title make a title an episode, or with 0 not.
fn apply_set_episodes(titles: &[super::dvd::Title], roles: &mut [Role], set: &HashMap<i64, i32>) {
    for (t, role) in titles.iter().zip(roles.iter_mut()) {
        match set.get(&t.id) {
            Some(0) if *role == Role::Episode => *role = Role::Extra,
            Some(n) if *n > 0 => *role = Role::Episode,
            _ => {}
        }
    }
}

#[derive(Debug, Default, Clone, Copy, Serialize)]
pub struct ScanStats {
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    pub total: usize,
}

impl VideoLibrary {
    pub fn open(
        root: impl Into<PathBuf>,
        state_dir: &Path,
        meta: std::sync::Arc<crate::metadata::MetaStore>,
    ) -> anyhow::Result<Self> {
        let conn = Connection::open(state_dir.join("videos.db"))?;
        conn.execute_batch("PRAGMA journal_mode=WAL;")?;
        conn.execute_batch(SCHEMA)?;
        migrate(&conn)?;
        move_to_metadata(&conn, &state_dir.join("posters"), &meta)?;
        Ok(VideoLibrary { root: root.into(), conn: Mutex::new(conn), meta })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Walk the video folder and bring the index up to date.
    pub fn scan(&self) -> anyhow::Result<ScanStats> {
        let mut found = Vec::new();
        walk(&self.root, &mut found);
        found.sort();
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let mut known: HashMap<String, (i64, i64, i64)> = HashMap::new();
        {
            let mut q = tx.prepare("SELECT path, size, mtime, nfo_mtime FROM videos")?;
            for r in q.query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))? {
                let (p, v) = r?;
                known.insert(p, v);
            }
        }
        let mut stats = ScanStats::default();
        // Videos per folder, for folder-wide posters.
        let mut per_dir: HashMap<PathBuf, usize> = HashMap::new();
        for p in &found {
            *per_dir.entry(p.parent().unwrap_or(Path::new("")).to_path_buf()).or_default() += 1;
        }
        for abs in &found {
            let Ok(rel) = abs.strip_prefix(&self.root) else { continue };
            let Some(rel) = rel.to_str() else { continue };
            let Ok(md) = std::fs::metadata(abs) else { continue };
            let single = per_dir.get(abs.parent().unwrap_or(Path::new(""))).copied() == Some(1);
            let nfo_path = nfo_path(abs, single);
            let nfo_md = nfo_path.as_ref().and_then(|p| std::fs::metadata(p).ok());
            let (size, mt, nfo_mt) = (md.len() as i64, mtime(&md), nfo_md.as_ref().map(mtime).unwrap_or(0));
            let previous = known.remove(rel);
            if previous == Some((size, mt, nfo_mt)) {
                continue;
            }
            let (nfo, nfo_problem) = match &nfo_path {
                None => (None, None),
                Some(p) => read_nfo(p),
            };
            if let (Some(p), Some(problem)) = (&nfo_path, &nfo_problem) {
                tracing::warn!("video library: {}: {problem}", p.display());
            }
            let nfo_rel = nfo_path.as_ref().and_then(|p| p.strip_prefix(&self.root).ok()?.to_str().map(str::to_string));
            let nfo = nfo.unwrap_or_default();
            let (name_title, name_year) = title_from_name(abs);
            let title = nfo.title.clone().unwrap_or(name_title);
            let from_name = season_disc_from_name(abs);
            let season = nfo.season.or(from_name.map(|s| s.0));
            let disc = nfo.disc.or(from_name.map(|s| s.1));
            let series = nfo.series || season.is_some();
            let skey = state_key(rel, nfo.imdb.as_deref(), season, disc);
            let ext = abs.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            let kind = if ext == "iso" { disc_kind(abs) } else { Kind::File };
            let poster =
                local_poster(abs, single).and_then(|p| p.strip_prefix(&self.root).ok()?.to_str().map(str::to_string));
            // Keys the state and details had (an IMDb id read now changes them).
            let old_keys: Option<(String, String)> = tx
                .query_row(
                    "SELECT coalesce(skey, imdb, 'path:' || path), coalesce(imdb, 'path:' || path) FROM videos WHERE path = ?1",
                    [rel],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            tx.execute(
                "INSERT INTO videos(path, size, mtime, nfo_mtime, kind, title, sort_title, original_title, year, plot, imdb,
                   local_poster, added, series, season, disc, skey, nfo, nfo_problem)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)
                 ON CONFLICT(path) DO UPDATE SET size=?2, mtime=?3, nfo_mtime=?4, kind=?5, title=?6, sort_title=?7,
                   original_title=?8, year=?9, plot=?10, imdb=?11, local_poster=?12, series=?14, season=?15, disc=?16,
                   skey=?17, nfo=?18, nfo_problem=?19",
                params![
                    rel,
                    size,
                    mt,
                    nfo_mt,
                    kind.as_str(),
                    title,
                    sort_title(&title),
                    nfo.original_title,
                    nfo.year.or(name_year),
                    nfo.plot,
                    nfo.imdb,
                    poster,
                    now(),
                    series,
                    season,
                    disc,
                    skey,
                    nfo_rel,
                    nfo_problem
                ],
            )?;
            if let Some((old_state, old_details)) = old_keys {
                if old_state != skey {
                    tx.execute("UPDATE OR IGNORE video_state SET key = ?2 WHERE key = ?1", [&old_state, &skey])?;
                    tx.execute("UPDATE OR IGNORE title_state SET key = ?2 WHERE key = ?1", [&old_state, &skey])?;
                }
                let details = key_of(rel, nfo.imdb.as_deref());
                if old_details != details {
                    self.meta.move_video(&old_details, &details);
                }
            }
            if previous.is_some() { stats.updated += 1 } else { stats.added += 1 }
        }
        for gone in known.keys() {
            tx.execute("DELETE FROM videos WHERE path = ?1", [gone])?;
            tx.execute("DELETE FROM disc_titles WHERE path = ?1", [gone])?;
            stats.removed += 1;
        }
        stats.total = tx.query_row("SELECT count(*) FROM videos", [], |r| r.get::<_, i64>(0))? as usize;
        tx.commit()?;
        Ok(stats)
    }

    const SELECT: &'static str =
        "SELECT v.id, v.path, v.kind, v.title, v.original_title, v.year, v.plot, v.imdb, v.size, v.added,
            s.resume_ms, s.resume_title, coalesce(s.watched, 0), v.local_poster,
            NULL,
            v.series, v.season, v.disc, v.nfo, v.nfo_problem
         FROM videos v LEFT JOIN video_state s ON s.key = coalesce(v.skey, v.imdb, 'path:' || v.path)";

    fn row(&self, r: &rusqlite::Row) -> rusqlite::Result<Video> {
        let path: String = r.get(1)?;
        let imdb: Option<String> = r.get(7)?;
        let local: Option<String> = r.get(13)?;
        let key = key_of(&path, imdb.as_deref());
        let has_poster = local.is_some() || self.meta.video_poster(&key).is_some();
        let has_details = self.meta.has_video_details(&key);
        Ok(Video {
            id: r.get(0)?,
            kind: Kind::parse(&r.get::<_, String>(2)?),
            title: r.get(3)?,
            original_title: r.get(4)?,
            year: r.get(5)?,
            plot: r.get(6)?,
            imdb,
            size: r.get(8)?,
            added: r.get(9)?,
            resume_ms: r.get(10)?,
            resume_title: r.get(11)?,
            watched: r.get::<_, i64>(12)? != 0,
            has_poster,
            has_details,
            series: r.get::<_, i64>(15)? != 0,
            season: r.get(16)?,
            disc: r.get(17)?,
            nfo: r.get(18)?,
            nfo_problem: r.get(19)?,
            path,
        })
    }

    /// All videos, by title (`sort = "title"`), newest first (`"added"`) or
    /// by year (`"year"`).
    pub fn list(&self, sort: &str) -> anyhow::Result<Vec<Video>> {
        let order = match sort {
            "added" => "v.added DESC, v.sort_title, v.season, v.disc",
            "year" => "v.year DESC, v.sort_title, v.season, v.disc",
            _ => "v.sort_title, v.year, v.season, v.disc",
        };
        let conn = self.conn.lock().unwrap();
        let mut q = conn.prepare(&format!("{} ORDER BY {order}", Self::SELECT))?;
        let rows = q.query_map([], |r| self.row(r))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Have the next scan read every `.nfo` again.
    pub fn reread_nfo(&self) -> anyhow::Result<()> {
        self.conn.lock().unwrap().execute("UPDATE videos SET nfo_mtime = -1", [])?;
        Ok(())
    }

    pub fn get(&self, id: i64) -> anyhow::Result<Option<Video>> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.query_row(&format!("{} WHERE v.id = ?1", Self::SELECT), [id], |r| self.row(r)).optional()?)
    }

    pub fn absolute(&self, v: &Video) -> PathBuf {
        self.root.join(&v.path)
    }

    fn key(v: &Video) -> String {
        key_of(&v.path, v.imdb.as_deref())
    }

    fn skey(v: &Video) -> String {
        state_key(&v.path, v.imdb.as_deref(), v.season, v.disc)
    }

    /// Remember where playback stopped; `None` marks the video as watched.
    pub fn set_resume(&self, v: &Video, at: Option<(i64, Option<i64>)>) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        let (ms, title, watched) = match at {
            Some((ms, t)) => (Some(ms), t, 0),
            None => (None, None, 1),
        };
        conn.execute(
            "INSERT INTO video_state(key, resume_ms, resume_title, watched, updated) VALUES(?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(key) DO UPDATE SET resume_ms=?2, resume_title=?3, watched=max(watched, ?4), updated=?5",
            params![Self::skey(v), ms, title, watched, now()],
        )?;
        Ok(())
    }

    /// Forget where the disc stopped (an episode ended), keeping the rest.
    pub fn clear_resume(&self, v: &Video) -> anyhow::Result<()> {
        self.conn.lock().unwrap().execute(
            "UPDATE video_state SET resume_ms = NULL, resume_title = NULL, updated = ?2 WHERE key = ?1",
            params![Self::skey(v), now()],
        )?;
        Ok(())
    }

    /// Remember where playback of one title stopped; `None`: watched.
    pub fn set_title_resume(&self, v: &Video, title: i64, at: Option<i64>) -> anyhow::Result<()> {
        self.conn.lock().unwrap().execute(
            "INSERT INTO title_state(key, title, resume_ms, watched, updated) VALUES(?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(key, title) DO UPDATE SET resume_ms=?3, watched=max(watched, ?4), updated=?5",
            params![Self::skey(v), title, at, at.is_none() as i64, now()],
        )?;
        Ok(())
    }

    /// Forget the resume positions and watched marks (of one title, or all).
    pub fn reset_state(&self, v: &Video, title: Option<i64>) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        let key = Self::skey(v);
        match title {
            Some(t) => {
                conn.execute("DELETE FROM title_state WHERE key = ?1 AND title = ?2", params![key, t])?;
                conn.execute("UPDATE video_state SET watched = 0 WHERE key = ?1", [&key])?;
            }
            None => {
                conn.execute("DELETE FROM title_state WHERE key = ?1", [&key])?;
                // Keep a first episode set in the app.
                conn.execute(
                    "UPDATE video_state SET resume_ms = NULL, resume_title = NULL, watched = 0 WHERE key = ?1",
                    [&key],
                )?;
                conn.execute(
                    "DELETE FROM video_state WHERE key = ?1 AND first_episode IS NULL AND main_title IS NULL",
                    [&key],
                )?;
            }
        }
        Ok(())
    }

    /// Set (or with `None` clear) the number of the first episode on a disc.
    pub fn set_first_episode(&self, v: &Video, first: Option<i32>) -> anyhow::Result<()> {
        anyhow::ensure!(first.is_none_or(|n| (0..10_000).contains(&n)), "episode number out of range");
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO video_state(key, first_episode, updated) VALUES(?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET first_episode=?2, updated=?3",
            params![Self::skey(v), first, now()],
        )?;
        // Numbering from here on replaces numbers set for single titles
        // (titles marked as no episode stay so).
        conn.execute("DELETE FROM title_episode WHERE key = ?1 AND episode > 0", [Self::skey(v)])?;
        Ok(())
    }

    /// Set (or with `None` clear) the title played by default on a film disc.
    pub fn set_main_title(&self, v: &Video, title: Option<i64>) -> anyhow::Result<()> {
        anyhow::ensure!(title.is_none_or(|t| (0..100_000).contains(&t)), "title out of range");
        self.conn.lock().unwrap().execute(
            "INSERT INTO video_state(key, main_title, updated) VALUES(?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET main_title=?2, updated=?3",
            params![Self::skey(v), title, now()],
        )?;
        Ok(())
    }

    /// The titles of a disc as far as known: cached, or read from the
    /// image now (fast: a few sectors). Titles mpv reported for a Blu-ray
    /// (before 0.6.9) are replaced by its playlists, and what was kept per
    /// title is moved to the playlist of the same length.
    pub fn disc_titles(&self, v: &Video) -> Option<(TitleSource, Vec<super::dvd::Title>)> {
        if v.kind == Kind::File {
            return None;
        }
        let abs = self.absolute(v);
        let md = std::fs::metadata(&abs).ok()?;
        let (size, mt) = (md.len() as i64, mtime(&md));
        let cached: Option<String> = self
            .conn
            .lock()
            .unwrap()
            .query_row(
                "SELECT json FROM disc_titles WHERE path = ?1 AND size = ?2 AND mtime = ?3",
                params![v.path, size, mt],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten();
        let to_titles = |t: Vec<TitleJson>| -> Vec<super::dvd::Title> { t.into_iter().map(Into::into).collect() };
        let mut from_mpv = None;
        if let Some(j) = cached {
            if let Ok(c) = serde_json::from_str::<TitlesCache>(&j) {
                let retry = c.source == TitleSource::Mpv && c.reader < super::bluray::READER;
                if !retry {
                    return Some((c.source, to_titles(c.titles)));
                }
                from_mpv = Some(to_titles(c.titles));
            } else if let Ok(t) = serde_json::from_str::<Vec<TitleJson>>(&j) {
                // Format 1: read from a DVD, or reported by mpv.
                if v.kind == Kind::Dvd {
                    let t = to_titles(t);
                    self.store_titles(v, TitleSource::Ifo, &t);
                    return Some((TitleSource::Ifo, t));
                }
                from_mpv = Some(to_titles(t));
            }
        }
        if v.kind == Kind::Dvd {
            let t = super::dvd::read_titles(&abs)?;
            self.store_titles(v, TitleSource::Ifo, &t);
            return Some((TitleSource::Ifo, t));
        }
        match (super::bluray::read_titles(&abs), from_mpv) {
            (Some(t), old) => {
                if let Some(old) = old {
                    if let Err(e) = self.renumber(v, &old, &t) {
                        tracing::warn!("{}: keeping the state of its titles failed: {e}", v.path);
                    }
                }
                self.store_titles(v, TitleSource::Playlists, &t);
                Some((TitleSource::Playlists, t))
            }
            (None, Some(old)) => {
                self.store_titles(v, TitleSource::Mpv, &old);
                Some((TitleSource::Mpv, old))
            }
            (None, None) => None,
        }
    }

    /// The titles of a disc as far as known.
    pub fn raw_titles(&self, v: &Video) -> Option<Vec<super::dvd::Title>> {
        self.disc_titles(v).map(|t| t.1)
    }

    /// Keep the titles of a disc (read, or reported by mpv).
    pub fn store_titles(&self, v: &Video, source: TitleSource, titles: &[super::dvd::Title]) {
        let Ok(md) = std::fs::metadata(self.absolute(v)) else { return };
        let cache = TitlesCache {
            v: 2,
            source,
            reader: super::bluray::READER,
            titles: titles.iter().cloned().map(Into::into).collect(),
        };
        let Ok(text) = serde_json::to_string(&cache) else { return };
        let _ = self.conn.lock().unwrap().execute(
            "INSERT OR REPLACE INTO disc_titles(path, size, mtime, json) VALUES(?1, ?2, ?3, ?4)",
            params![v.path, md.len() as i64, mtime(&md), text],
        );
    }

    /// Titles mpv reported while playing: kept if nothing better is known.
    pub fn store_seen_titles(&self, v: &Video, titles: &[super::dvd::Title]) {
        if v.kind == Kind::Bluray && self.disc_titles(v).is_none() {
            self.store_titles(v, TitleSource::Mpv, titles);
        }
    }

    /// Move what was kept per title (resume, watched, episode number, main
    /// title) from mpv's title numbers to the playlist of the same length;
    /// forget it where that is not clear.
    fn renumber(&self, v: &Video, old: &[super::dvd::Title], new: &[super::dvd::Title]) -> anyhow::Result<()> {
        let near =
            |a: Option<u64>, b: Option<u64>| matches!((a, b), (Some(a), Some(b)) if a.abs_diff(b) <= SAME_LENGTH_MS);
        let map: HashMap<i64, i64> = old
            .iter()
            .filter(|o| old.iter().filter(|x| near(x.length_ms, o.length_ms)).count() == 1)
            .filter_map(|o| {
                let mut m = new.iter().filter(|n| near(n.length_ms, o.length_ms));
                match (m.next(), m.next()) {
                    (Some(n), None) => Some((o.id, n.id)),
                    _ => None,
                }
            })
            .collect();
        let key = Self::skey(v);
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        for table in ["title_state", "title_episode"] {
            let cols = if table == "title_state" { "resume_ms, watched, updated" } else { "episode" };
            let rows: Vec<(i64, Vec<rusqlite::types::Value>)> = {
                let mut q = tx.prepare(&format!("SELECT title, {cols} FROM {table} WHERE key = ?1"))?;
                let n = cols.split(',').count();
                q.query_map([&key], |r| Ok((r.get(0)?, (1..=n).map(|i| r.get(i)).collect::<Result<Vec<_>, _>>()?)))?
                    .collect::<Result<_, _>>()?
            };
            tx.execute(&format!("DELETE FROM {table} WHERE key = ?1"), [&key])?;
            for (title, values) in rows {
                let Some(t) = map.get(&title) else { continue };
                let marks = vec!["?"; values.len()].join(", ");
                let mut p: Vec<rusqlite::types::Value> = vec![key.clone().into(), (*t).into()];
                p.extend(values);
                tx.execute(
                    &format!("INSERT OR REPLACE INTO {table}(key, title, {cols}) VALUES(?, ?, {marks})"),
                    rusqlite::params_from_iter(p),
                )?;
            }
        }
        let state: Option<(Option<i64>, Option<i64>)> = tx
            .query_row("SELECT resume_title, main_title FROM video_state WHERE key = ?1", [&key], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        if let Some((resume, main)) = state {
            let resume = resume.map(|t| map.get(&t).copied());
            let main = main.and_then(|t| map.get(&t).copied());
            match resume {
                Some(None) => tx.execute(
                    "UPDATE video_state SET resume_ms = NULL, resume_title = NULL, main_title = ?2 WHERE key = ?1",
                    params![key, main],
                )?,
                Some(Some(t)) => tx.execute(
                    "UPDATE video_state SET resume_title = ?2, main_title = ?3 WHERE key = ?1",
                    params![key, t, main],
                )?,
                None => tx.execute("UPDATE video_state SET main_title = ?2 WHERE key = ?1", params![key, main])?,
            };
        }
        tx.commit()?;
        tracing::info!("{}: titles read from its playlists ({} of {} titles kept)", v.path, map.len(), old.len());
        Ok(())
    }

    /// Episode numbers set in the app, per title (0: not an episode).
    fn set_episodes(&self, v: &Video) -> anyhow::Result<HashMap<i64, i32>> {
        let conn = self.conn.lock().unwrap();
        let mut q = conn.prepare("SELECT title, episode FROM title_episode WHERE key = ?1")?;
        let m = q.query_map([Self::skey(v)], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        Ok(m)
    }

    /// Set the episode number of one title (0: not an episode; `None`: as
    /// counted).
    pub fn set_title_episode(&self, v: &Video, title: i64, episode: Option<i32>) -> anyhow::Result<()> {
        anyhow::ensure!(episode.is_none_or(|n| (0..10_000).contains(&n)), "episode number out of range");
        anyhow::ensure!((0..100_000).contains(&title), "title out of range");
        let conn = self.conn.lock().unwrap();
        match episode {
            Some(n) => conn.execute(
                "INSERT OR REPLACE INTO title_episode(key, title, episode) VALUES(?1, ?2, ?3)",
                params![Self::skey(v), title, n],
            )?,
            None => {
                conn.execute("DELETE FROM title_episode WHERE key = ?1 AND title = ?2", params![Self::skey(v), title])?
            }
        };
        Ok(())
    }

    /// Forget all episode numbers set per title.
    pub fn clear_title_episodes(&self, v: &Video) -> anyhow::Result<()> {
        self.conn.lock().unwrap().execute("DELETE FROM title_episode WHERE key = ?1", [Self::skey(v)])?;
        Ok(())
    }

    /// Other discs of the same series and season.
    fn siblings(&self, v: &Video) -> anyhow::Result<Vec<Video>> {
        let all = self.list("title")?;
        Ok(all
            .into_iter()
            .filter(|o| {
                o.id != v.id
                    && o.series
                    && o.season == v.season
                    && match (&v.imdb, &o.imdb) {
                        (Some(a), Some(b)) => a == b,
                        (None, None) => o.title == v.title,
                        _ => false,
                    }
            })
            .collect())
    }

    fn episode_count(&self, v: &Video) -> Option<usize> {
        let (source, t) = self.disc_titles(v)?;
        let lengths: Vec<_> = t.iter().map(|t| t.length_ms).collect();
        let mut roles = classify_titles(&lengths, true, source != TitleSource::Playlists);
        apply_set_episodes(&t, &mut roles, &self.set_episodes(v).ok()?);
        Some(roles.iter().filter(|r| **r == Role::Episode).count())
    }

    /// The titles of a disc with their roles, episode numbers and state.
    pub fn titles(&self, v: &Video) -> anyhow::Result<Titles> {
        let raw = self.disc_titles(v);
        let known = raw.is_some();
        let playlists = raw.as_ref().is_some_and(|r| r.0 == TitleSource::Playlists);
        let raw = raw.map(|r| r.1).unwrap_or_default();
        let lengths: Vec<_> = raw.iter().map(|t| t.length_ms).collect();
        let mut roles = classify_titles(&lengths, v.series, !playlists);
        let key = Self::skey(v);
        let (state, set_first, set_main): (HashMap<i64, TitleState>, Option<i32>, Option<i64>) = {
            let conn = self.conn.lock().unwrap();
            let mut q = conn.prepare("SELECT title, resume_ms, watched FROM title_state WHERE key = ?1")?;
            let state = q
                .query_map([&key], |r| Ok((r.get(0)?, (r.get(1)?, r.get::<_, i64>(2)? != 0))))?
                .collect::<rusqlite::Result<_>>()?;
            let (first, main) = conn
                .query_row("SELECT first_episode, main_title FROM video_state WHERE key = ?1", [&key], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })
                .optional()?
                .unwrap_or((None, None));
            (state, first, main)
        };
        // A film disc: the main title the user chose, else the guess.
        let (mut main_title, mut main_ambiguous) = (None, false);
        if !v.series {
            let (guess, ambiguous) = super::series::main_title(&lengths);
            main_title = guess.map(|i| raw[i].id);
            main_ambiguous = ambiguous;
            if let Some(m) = set_main {
                for (t, role) in raw.iter().zip(roles.iter_mut()) {
                    *role = if t.id == m { Role::Main } else { Role::Extra };
                }
                main_title = Some(m);
                main_ambiguous = false;
            }
        }
        let set_episodes = if v.series { self.set_episodes(v)? } else { HashMap::new() };
        apply_set_episodes(&raw, &mut roles, &set_episodes);
        let count = roles.iter().filter(|r| **r == Role::Episode).count();
        let (first, from) = if !v.series || count == 0 {
            (None, None)
        } else if let Some(n) = raw
            .iter()
            .zip(&roles)
            .filter(|(_, r)| **r == Role::Episode)
            .enumerate()
            .find_map(|(k, (t, _))| Some(set_episodes.get(&t.id).copied().filter(|n| *n > 0)? - k as i32))
        {
            // The first title with a number set: the episodes before it
            // count up to it.
            (Some(n.max(1)), Some(FirstEpisode::Set))
        } else if let Some(n) = set_first {
            (Some(n), Some(FirstEpisode::Set))
        } else {
            // Count the episodes of the earlier discs of the season.
            let disc = v.disc.unwrap_or(1).max(1);
            let earlier: Vec<Video> =
                self.siblings(v)?.into_iter().filter(|o| o.disc.is_some_and(|d| d >= 1 && d < disc)).collect();
            let mut discs: Vec<i32> = earlier.iter().filter_map(|o| o.disc).collect();
            discs.sort_unstable();
            discs.dedup();
            let counts: Option<Vec<usize>> = earlier.iter().map(|o| self.episode_count(o)).collect();
            match counts {
                Some(c) if discs.len() as i32 == disc - 1 => {
                    (Some(1 + c.iter().sum::<usize>() as i32), Some(FirstEpisode::Counted))
                }
                _ if disc == 1 => (Some(1), Some(FirstEpisode::Counted)),
                _ => (Some(1 + (disc - 1) * count as i32), Some(FirstEpisode::Guessed)),
            }
        };
        let mut next = first;
        let titles = raw
            .iter()
            .zip(&roles)
            .map(|(t, role)| {
                let episode = if *role == Role::Episode {
                    // A number set for this title; the next ones follow.
                    let e = set_episodes.get(&t.id).copied().filter(|n| *n > 0).or(next);
                    next = e.map(|n| n + 1);
                    e
                } else {
                    None
                };
                let (resume_ms, watched) = state.get(&t.id).copied().unwrap_or((None, false));
                TitleInfo {
                    id: t.id,
                    length_ms: t.length_ms,
                    chapters: t.chapters,
                    role: *role,
                    episode,
                    resume_ms,
                    watched,
                }
            })
            .collect();
        Ok(Titles {
            known,
            titles,
            first_episode: first,
            first_episode_from: from,
            main_title,
            main_title_set: set_main.is_some(),
            main_ambiguous,
            playlists,
            episodes_set: !set_episodes.is_empty(),
        })
    }

    /// Details fetched by the app (from Wikidata/Wikipedia, by IMDb ID).
    pub fn details(&self, v: &Video) -> anyhow::Result<Option<Value>> {
        self.meta.video_details(&Self::key(v))
    }

    pub fn set_details(&self, v: &Video, details: &Value) -> anyhow::Result<()> {
        self.meta.set_video_details(&Self::key(v), details)
    }

    /// Drop cached details and the fetched poster of one video.
    pub fn clear_details(&self, v: &Video) -> anyhow::Result<()> {
        self.meta.clear_video(&Self::key(v));
        Ok(())
    }

    /// The poster: an image next to the video, else one the app fetched.
    pub fn poster(&self, v: &Video) -> Option<(Vec<u8>, std::time::SystemTime)> {
        let local: Option<String> = self
            .conn
            .lock()
            .unwrap()
            .query_row("SELECT local_poster FROM videos WHERE id = ?1", [v.id], |r| r.get(0))
            .ok()
            .flatten();
        let file = local.map(|p| self.root.join(p)).or_else(|| self.meta.video_poster(&Self::key(v)))?;
        let md = std::fs::metadata(&file).ok()?;
        Some((std::fs::read(&file).ok()?, md.modified().unwrap_or(UNIX_EPOCH)))
    }

    /// Store a poster fetched by the app (JPEG or PNG).
    pub fn set_poster(&self, v: &Video, data: &[u8]) -> anyhow::Result<()> {
        self.meta.set_video_poster(&Self::key(v), data)
    }
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            walk(&p, out);
        } else if p
            .extension()
            .and_then(|x| x.to_str())
            .is_some_and(|x| VIDEO_EXTENSIONS.contains(&x.to_ascii_lowercase().as_str()))
        {
            out.push(p);
        }
    }
}

/// `ABC-poster.jpg`, `ABC.jpg` (also `.png`), or, when the folder holds
/// only this video, `poster.jpg` or `folder.jpg`.
fn local_poster(video: &Path, single_in_folder: bool) -> Option<PathBuf> {
    let stem = video.file_stem()?.to_str()?;
    let dir = video.parent()?;
    let mut names = Vec::new();
    for ext in IMAGE_EXTENSIONS {
        names.push(format!("{stem}-poster.{ext}"));
        names.push(format!("{stem}.{ext}"));
    }
    if single_in_folder {
        for ext in IMAGE_EXTENSIONS {
            names.push(format!("poster.{ext}"));
            names.push(format!("folder.{ext}"));
        }
    }
    names.into_iter().map(|n| dir.join(n)).find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NFO: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?>
<movie>
    <title>Das Boot</title>
    <originaltitle>Das Boot</originaltitle>
    <plot>U-96 &amp; its crew.</plot>
    <year>1981</year>
    <uniqueid type="tmdb">387</uniqueid>
    <uniqueid type="imdb" default="true">tt0082096</uniqueid>
</movie>
https://www.imdb.com/title/tt0082096/
"#;

    #[test]
    fn nfo() {
        let n = parse_nfo(NFO).unwrap();
        assert_eq!(n.title.as_deref(), Some("Das Boot"));
        assert_eq!(n.plot.as_deref(), Some("U-96 & its crew."));
        assert_eq!(n.year, Some(1981));
        assert_eq!(n.imdb.as_deref(), Some("tt0082096"));
        let show = parse_nfo(SHOW).unwrap();
        assert_eq!(show.title.as_deref(), Some("Star Trek: Voyager"));
        assert_eq!(
            (show.series, show.season, show.disc, show.imdb.as_deref()),
            (true, Some(2), Some(3), Some("tt0112178"))
        );
        assert!(!n.series);
        assert!(parse_nfo("<tvshow><title>x</title></tvshow>").unwrap().series);
        assert!(parse_nfo("<episodedetails><title>x</title></episodedetails>").unwrap().series);
        assert!(parse_nfo("not xml").is_none());
        // Other roots, nested and differently cased tags, junk around it.
        let n = parse_nfo(
            "<?xml version=\"1.0\"?>\n<!-- by a tool -->\n<video><info><Title>Alien</Title><ids>\
             <uniqueid type=\"IMDB\">tt0078748</uniqueid></ids></info><actor><name>Sigourney</name>\
             <title>Ripley</title></actor><year>1979-05-25</year></video>\n<video>second root</video>",
        )
        .unwrap();
        assert_eq!(
            (n.title.as_deref(), n.imdb.as_deref(), n.year, n.series),
            (Some("Alien"), Some("tt0078748"), Some(1979), false)
        );
        // A show without a season is still a series; a URL-only file or
        // broken XML still gives the IMDb id.
        let n = parse_nfo("<tvshow><title>Lost</title><uniqueid type=\"imdb\">tt0411008</uniqueid></tvshow>").unwrap();
        assert!(n.series && n.imdb.as_deref() == Some("tt0411008"));
        assert_eq!(parse_nfo("https://www.imdb.com/title/tt0082096/\n").unwrap().imdb.as_deref(), Some("tt0082096"));
        assert_eq!(
            parse_nfo("<movie><title>A & B</title><id>tt0082096</id>").unwrap().imdb.as_deref(),
            Some("tt0082096")
        );
        assert_eq!(
            parse_nfo("<movie><uniqueid type=\"tmdb\">tt0082096</uniqueid></movie>").unwrap().imdb.as_deref(),
            Some("tt0082096")
        );
        assert_eq!(imdb_in_text("attt1234567 tt12"), None);
        let old = parse_nfo("<movie><title>Old</title><id>tt1234567</id></movie>").unwrap();
        assert_eq!(old.imdb.as_deref(), Some("tt1234567"));
        let bad = parse_nfo("<movie><uniqueid type=\"imdb\">12</uniqueid></movie>").unwrap();
        assert_eq!(bad.imdb, None);
    }

    const SHOW: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?>
<show>
<title>Star Trek: Voyager</title>
<plot>Pulled to the far side of the galaxy.</plot>
<year>1995</year>
<season>2</season>
<disc>3</disc>
<uniqueid type="imdb">tt0112178</uniqueid>
</show>
"#;

    #[test]
    fn nfo_found_later_keeps_state() {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let r = root.path();
        std::fs::create_dir(r.join("Alien")).unwrap();
        std::fs::write(r.join("Alien/film.mkv"), b"x").unwrap();
        let lib = VideoLibrary::open(r, state.path(), test_meta(state.path())).unwrap();
        lib.scan().unwrap();
        let v = lib.list("title").unwrap().remove(0);
        assert_eq!(v.imdb, None);
        lib.set_resume(&v, Some((60_000, None))).unwrap();
        lib.set_details(&v, &serde_json::json!({"label": "Alien"})).unwrap();
        // Kodi's movie.nfo in the film's folder, with a <video> root.
        std::fs::write(
            r.join("Alien/MOVIE.NFO"),
            "<video><title>Alien</title><uniqueid type=\"imdb\">tt0078748</uniqueid></video>",
        )
        .unwrap();
        lib.scan().unwrap();
        let v = lib.list("title").unwrap().remove(0);
        assert_eq!(v.imdb.as_deref(), Some("tt0078748"));
        assert_eq!(v.resume_ms, Some(60_000));
        assert!(lib.details(&v).unwrap().is_some());
    }

    fn test_meta(state: &Path) -> std::sync::Arc<crate::metadata::MetaStore> {
        std::sync::Arc::new(crate::metadata::MetaStore::open(&state.join("metadata")).unwrap())
    }

    #[test]
    fn real_series_nfo() {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let r = root.path();
        let mut dvd = vec![0u8; 40_000];
        dvd[32_800..32_808].copy_from_slice(b"VIDEO_TS");
        std::fs::write(r.join("StarTrekVoyager-S2D3-tt0112178.iso"), &dvd).unwrap();
        std::fs::write(r.join("StarTrekVoyager-S2D3-tt0112178.nfo"), include_str!("../testdata/voyager.nfo")).unwrap();
        let lib = VideoLibrary::open(r, state.path(), test_meta(state.path())).unwrap();
        lib.scan().unwrap();
        let v = lib.list("title").unwrap().remove(0);
        assert_eq!(v.imdb.as_deref(), Some("tt0112178"));
        assert!(v.series);
        assert_eq!(v.nfo.as_deref(), Some("StarTrekVoyager-S2D3-tt0112178.nfo"));
        assert_eq!(v.nfo_problem, None);

        // The same file saved as UTF-16 (with and without BOM) and as Latin-1.
        let text = include_str!("../testdata/voyager.nfo").replace("Star Trek", "Stär Trek");
        let le: Vec<u8> = text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        let be: Vec<u8> = [0xfe, 0xff].into_iter().chain(text.encode_utf16().flat_map(|u| u.to_be_bytes())).collect();
        let latin1: Vec<u8> = text.chars().map(|c| c as u32 as u8).collect();
        for b in [le, be, latin1] {
            let n = parse_nfo(&decode_text(&b)).unwrap();
            assert_eq!((n.imdb.as_deref(), n.title.as_deref()), (Some("tt0112178"), Some("Stär Trek: Voyager")));
        }

        // A problem is reported, and a user's rescan reads the file again.
        std::fs::write(r.join("StarTrekVoyager-S2D3-tt0112178.nfo"), "<show><title>X</title></show>").unwrap();
        lib.reread_nfo().unwrap();
        lib.scan().unwrap();
        let v = lib.list("title").unwrap().remove(0);
        assert_eq!(v.nfo_problem.as_deref(), Some("no IMDb ID in the .nfo file"));
    }

    #[test]
    fn names() {
        let sd = |n: &str| season_disc_from_name(Path::new(n));
        assert_eq!(sd("/v/StarTrekVoyager-S2D3-tt0112178.iso"), Some((2, 3)));
        assert_eq!(sd("Show s02 d01.iso"), Some((2, 1)));
        assert_eq!(sd("Show_S1_D12.iso"), Some((1, 12)));
        assert_eq!(sd("Disc S2D3x.iso"), None);
        assert_eq!(sd("Glass Doors.iso"), None);
        assert_eq!(sd("Mass Destruction (2001).iso"), None);
        assert_eq!(title_from_name(Path::new("/v/The_Big_Movie (1999).iso")), ("The Big Movie".into(), Some(1999)));
        assert_eq!(sort_title("The Big Movie"), "big movie");
        assert_eq!(sort_title("Die Hard"), "hard");
    }

    #[test]
    fn scan_state_details_posters() {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let r = root.path();
        // A fake DVD image (ISO 9660 directory name) and a fake Blu-ray.
        let mut dvd = vec![0u8; 40_000];
        dvd[32_800..32_808].copy_from_slice(b"VIDEO_TS");
        std::fs::write(r.join("Boot.iso"), &dvd).unwrap();
        std::fs::write(r.join("Boot.nfo"), NFO).unwrap();
        std::fs::create_dir(r.join("sub")).unwrap();
        let mut bd = vec![0u8; 40_000];
        bd[30_000..30_005].copy_from_slice(b"\x08BDMV");
        std::fs::write(r.join("sub/Other_Film (2010).iso"), &bd).unwrap();
        std::fs::write(r.join("sub/folder.jpg"), [0xff, 0xd8, 0xff]).unwrap();
        std::fs::write(r.join("clip.mkv"), b"x").unwrap();
        std::fs::write(r.join("notes.txt"), b"x").unwrap();

        let lib = VideoLibrary::open(r, state.path(), test_meta(state.path())).unwrap();
        let s = lib.scan().unwrap();
        assert_eq!((s.added, s.total), (3, 3));
        let all = lib.list("title").unwrap();
        let titles: Vec<_> = all.iter().map(|v| v.title.as_str()).collect();
        assert_eq!(titles, ["Das Boot", "clip", "Other Film"]);
        let boot = &all[0];
        assert_eq!((boot.kind, boot.year, boot.imdb.as_deref()), (Kind::Dvd, Some(1981), Some("tt0082096")));
        let other = &all[2];
        assert_eq!((other.kind, other.year, other.has_poster), (Kind::Bluray, Some(2010), true));
        assert!(!boot.has_poster && !boot.has_details);

        // Unchanged files are skipped; a changed .nfo is re-read.
        assert_eq!(lib.scan().unwrap().updated, 0);
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(r.join("Boot.nfo"), NFO.replace("Das Boot", "Das Boot (Director's Cut)")).unwrap();
        assert_eq!(lib.scan().unwrap().updated, 1);
        let boot = lib.get(boot.id).unwrap().unwrap();
        assert_eq!(boot.title, "Das Boot (Director's Cut)");

        lib.set_resume(&boot, Some((61_000, Some(2)))).unwrap();
        lib.set_details(&boot, &serde_json::json!({"directors": ["Wolfgang Petersen"]})).unwrap();
        lib.set_poster(&boot, &[0xff, 0xd8, 0xff, 0xe0]).unwrap();
        assert!(lib.set_poster(&boot, b"GIF89a").is_err());
        let boot = lib.get(boot.id).unwrap().unwrap();
        assert_eq!(
            (boot.resume_ms, boot.resume_title, boot.has_details, boot.has_poster),
            (Some(61_000), Some(2), true, true)
        );
        assert_eq!(lib.details(&boot).unwrap().unwrap()["directors"][0], "Wolfgang Petersen");
        lib.set_resume(&boot, None).unwrap();
        let boot = lib.get(boot.id).unwrap().unwrap();
        assert!(boot.watched && boot.resume_ms.is_none());
        lib.clear_details(&boot).unwrap();
        assert!(!lib.get(boot.id).unwrap().unwrap().has_poster);

        std::fs::remove_file(r.join("clip.mkv")).unwrap();
        assert_eq!(lib.scan().unwrap().removed, 1);
    }

    #[test]
    fn series_discs() {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let r = root.path();
        // Play all, three episodes of about 45 minutes, a trailer.
        let ep =
            [[0x00, 0x44, 0x10, 0x40], [0x00, 0x45, 0x00, 0x40], [0x00, 0x43, 0x30, 0x40], [0x00, 0x02, 0x00, 0x40]];
        let img = crate::video::dvd::test_image(&[&[1, 2, 3], &[1], &[2], &[3], &[4]], &ep);
        std::fs::write(r.join("Voyager-S2D2.iso"), &img).unwrap();
        std::fs::write(r.join("Voyager-S2D2.nfo"), SHOW.replace("<disc>3", "<disc>2")).unwrap();
        // Disc 3: found by its name; disc 1 is missing at first.
        std::fs::write(r.join("Voyager-S2D3.iso"), &img).unwrap();
        std::fs::write(r.join("Voyager-S2D3.nfo"), SHOW.replace("<disc>3</disc>", "")).unwrap();
        let lib = VideoLibrary::open(r, state.path(), test_meta(state.path())).unwrap();
        lib.scan().unwrap();
        let all = lib.list("title").unwrap();
        assert_eq!(
            all.iter().map(|v| (v.series, v.season, v.disc)).collect::<Vec<_>>(),
            [(true, Some(2), Some(2)), (true, Some(2), Some(3))]
        );
        let (d2, d3) = (&all[0], &all[1]);
        assert_eq!(d2.kind, Kind::Dvd);
        let t = lib.titles(d3).unwrap();
        assert!(t.known);
        let roles: Vec<_> = t.titles.iter().map(|t| (t.role, t.episode)).collect();
        assert_eq!(
            roles,
            [
                (Role::PlayAll, None),
                (Role::Episode, Some(7)),
                (Role::Episode, Some(8)),
                (Role::Episode, Some(9)),
                (Role::Extra, None)
            ]
        );
        assert_eq!(t.first_episode_from, Some(FirstEpisode::Guessed));

        // With disc 1 present the episodes are counted.
        std::fs::write(r.join("Voyager-S2D1.iso"), &img).unwrap();
        std::fs::write(r.join("Voyager-S2D1.nfo"), SHOW.replace("<disc>3", "<disc>1")).unwrap();
        lib.scan().unwrap();
        let t = lib.titles(d3).unwrap();
        assert_eq!((t.first_episode, t.first_episode_from), (Some(7), Some(FirstEpisode::Counted)));
        lib.set_first_episode(d3, Some(8)).unwrap();
        let t = lib.titles(d3).unwrap();
        assert_eq!((t.first_episode, t.first_episode_from), (Some(8), Some(FirstEpisode::Set)));

        // State per title and per disc; the discs do not share it.
        lib.set_title_resume(d3, 1, None).unwrap();
        lib.set_title_resume(d3, 2, Some(90_000)).unwrap();
        lib.set_resume(d3, Some((90_000, Some(2)))).unwrap();
        let t = lib.titles(d3).unwrap();
        assert!(t.titles[1].watched && !t.titles[2].watched);
        assert_eq!(t.titles[2].resume_ms, Some(90_000));
        assert!(lib.titles(d2).unwrap().titles.iter().all(|t| !t.watched && t.resume_ms.is_none()));
        let d3v = lib.get(d3.id).unwrap().unwrap();
        assert_eq!((d3v.resume_ms, d3v.resume_title), (Some(90_000), Some(2)));
        assert_eq!(lib.get(d2.id).unwrap().unwrap().resume_ms, None);
        // Details are shared by the discs of the series.
        lib.set_details(d2, &serde_json::json!({"episodes": []})).unwrap();
        assert!(lib.get(d3.id).unwrap().unwrap().has_details);
        // Resetting keeps the first episode that was set.
        lib.reset_state(d3, None).unwrap();
        let t = lib.titles(d3).unwrap();
        assert!(t.titles.iter().all(|t| !t.watched));
        assert_eq!(t.first_episode, Some(8));
    }

    #[test]
    fn bluray_playlists_replace_mpv_titles() {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let r = root.path();
        const MIN: u32 = 45_000 * 60;
        // Four episodes (43 to 46 minutes), "play all", an extra.
        let names = ["00001", "00002", "00003", "00004"];
        let mut eps: Vec<crate::video::bluray::image::List> =
            (1..=4u32).map(|i| (i, vec![(names[i as usize - 1], 0, (42 + i) * MIN)], 6)).collect();
        eps.push((0, (1..=4u32).map(|i| (names[i as usize - 1], 0, (42 + i) * MIN)).collect(), 24));
        eps.push((800, vec![("00009", 0, 5 * MIN)], 1));
        std::fs::write(r.join("Trek-S1D3.iso"), crate::video::bluray::image::bluray(&eps)).unwrap();
        std::fs::write(
            r.join("Trek-S1D3.nfo"),
            "<show><title>Trek</title><season>1</season><disc>3</disc><uniqueid type=\"imdb\">tt0060028</uniqueid></show>",
        )
        .unwrap();
        let lib = VideoLibrary::open(r, state.path(), test_meta(state.path())).unwrap();
        lib.scan().unwrap();
        let v = lib.list("title").unwrap().remove(0);
        assert_eq!((v.kind, v.series), (Kind::Bluray, true));
        // As 0.6.8 kept them: mpv's titles (play all, the episodes, a
        // title of unclear length twice), state by mpv's numbers.
        let min = 60_000u64;
        let old = format!(
            "[{{\"id\":0,\"length_ms\":{}}},{{\"id\":1,\"length_ms\":{}}},{{\"id\":2,\"length_ms\":{}}},\
             {{\"id\":3,\"length_ms\":{}}},{{\"id\":4,\"length_ms\":{}}},{{\"id\":5,\"length_ms\":{}}},{{\"id\":6,\"length_ms\":{}}}]",
            182 * min,
            43 * min + 120,
            44 * min,
            45 * min,
            46 * min,
            20 * min,
            20 * min
        );
        {
            let md = std::fs::metadata(r.join("Trek-S1D3.iso")).unwrap();
            let c = lib.conn.lock().unwrap();
            c.execute(
                "INSERT INTO disc_titles(path, size, mtime, json) VALUES(?1, ?2, ?3, ?4)",
                params![v.path, md.len() as i64, mtime(&md), old],
            )
            .unwrap();
        }
        lib.set_title_resume(&v, 2, None).unwrap();
        lib.set_title_resume(&v, 5, None).unwrap();
        lib.set_resume(&v, Some((60_000, Some(3)))).unwrap();
        let t = lib.titles(&v).unwrap();
        assert!(t.known && t.playlists);
        let got: Vec<_> = t.titles.iter().map(|t| (t.id, t.role, t.episode, t.watched)).collect();
        assert_eq!(
            got,
            [
                (0, Role::PlayAll, None, false),
                (1, Role::Episode, Some(9), false),
                (2, Role::Episode, Some(10), true),
                (3, Role::Episode, Some(11), false),
                (4, Role::Episode, Some(12), false),
                (800, Role::Extra, None, false),
            ]
        );
        let again = lib.get(v.id).unwrap().unwrap();
        assert_eq!((again.resume_ms, again.resume_title), (Some(60_000), Some(3)));
        // Read once: the cache now says where the titles came from.
        assert_eq!(lib.disc_titles(&v).unwrap().0, TitleSource::Playlists);

        // Episode numbers per title: one is no episode, the extra is one,
        // the next ones follow a number set.
        // The extra as the episode after the four keeps their numbers.
        lib.set_title_episode(&v, 800, Some(13)).unwrap();
        let got: Vec<_> = lib.titles(&v).unwrap().titles.iter().map(|t| t.episode).collect();
        assert_eq!(got, [None, Some(9), Some(10), Some(11), Some(12), Some(13)]);
        lib.set_title_episode(&v, 3, Some(0)).unwrap();
        lib.set_title_episode(&v, 800, Some(15)).unwrap();
        lib.set_title_episode(&v, 2, Some(13)).unwrap();
        let t = lib.titles(&v).unwrap();
        let got: Vec<_> = t.titles.iter().map(|t| (t.id, t.role, t.episode)).collect();
        // Counted from title 2 backwards (12) and on.
        assert_eq!(t.first_episode_from, Some(FirstEpisode::Set));
        assert_eq!(
            got,
            [
                (0, Role::PlayAll, None),
                (1, Role::Episode, Some(12)),
                (2, Role::Episode, Some(13)),
                (3, Role::Extra, None),
                (4, Role::Episode, Some(14)),
                (800, Role::Episode, Some(15)),
            ]
        );
        assert!(t.episodes_set);
        assert_eq!(t.episodes().iter().map(|e| e.id).collect::<Vec<_>>(), [1, 2, 4, 800]);
        // Numbering the disc anew keeps only "no episode".
        lib.set_first_episode(&v, Some(1)).unwrap();
        let t = lib.titles(&v).unwrap();
        let got: Vec<_> = t.titles.iter().map(|t| t.episode).collect();
        assert_eq!(got, [None, Some(1), Some(2), None, Some(3), None]);
        // Resetting the watched state keeps the numbers.
        lib.reset_state(&v, None).unwrap();
        assert_eq!(lib.titles(&v).unwrap().titles[3].role, Role::Extra);
    }
}
