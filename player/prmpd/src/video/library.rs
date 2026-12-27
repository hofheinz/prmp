//! The video library: a separate folder of disc images (`.iso`, Blu-ray or
//! DVD) and video files, each optionally with a Kodi-style `.nfo` file next
//! to it (`<movie>` with `<title>`, `<plot>`, `<year>`, `<uniqueid
//! type="imdb">`; for a disc of a TV series `<show>` or `<tvshow>` with
//! `<season>` and `<disc>`). Indexed in `videos.db` in the state directory,
//! together with resume positions (per disc and per title), the titles of
//! the discs and the details and posters the app fetched.

use crate::clock::now;
use crate::db::{Db, has_column};
use crate::util::mtime;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use super::dvd::Segment;
use super::metafile::{FileTitle, MetaFile};
use super::series::{EpisodeLength, Role, classify_titles};

/// Per title: where it stopped, and whether it was watched.
type TitleState = (Option<i64>, bool);

/// How disc titles are cached.
#[derive(serde::Deserialize, Serialize)]
struct TitleJson {
    id: i64,
    length_ms: Option<u64>,
    #[serde(default)]
    chapters: u32,
    /// Its segments (reader 2): `[src, start, end, ms]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    segs: Vec<[u64; 4]>,
}

impl From<TitleJson> for super::dvd::Title {
    fn from(t: TitleJson) -> Self {
        let segments = t.segs.iter().map(|s| Segment { src: s[0], start: s[1], end: s[2], ms: s[3] }).collect();
        super::dvd::Title { id: t.id, length_ms: t.length_ms, chapters: t.chapters, segments }
    }
}

impl From<super::dvd::Title> for TitleJson {
    fn from(t: super::dvd::Title) -> Self {
        let segs = t.segments.iter().map(|s| [s.src, s.start, s.end, s.ms]).collect();
        TitleJson { id: t.id, length_ms: t.length_ms, chapters: t.chapters, segs }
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
    /// The version of the disc readers that tried the disc
    /// (`bluray::READER`).
    #[serde(default)]
    reader: i64,
    titles: Vec<TitleJson>,
}

/// Where a disc's titles came from, and the titles.
type DiscTitles = (TitleSource, Vec<super::dvd::Title>);

/// The titles of a disc in the cache.
enum Cached {
    Current(TitlesCache),
    /// Read by an older reader.
    Old(TitlesCache),
    /// Format 1.
    Bare(Vec<TitleJson>),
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
    /// A disc with episodes of several seasons: the last (from a metadata
    /// file; a file name says it as `S5+6D2`).
    pub last_season: Option<i32>,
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
    // A disc of several seasons (0.7.12): one <season> each, the first
    // and last count (`<season>5</season><season>6</season>`).
    let seasons: Vec<i32> = root
        .children()
        .filter(|n| tag(*n, "season"))
        .filter_map(|n| clean(n)?.parse::<i32>().ok())
        .filter(|n| (0..1000).contains(n))
        .collect();
    let season = seasons.iter().min().copied().or_else(|| number("season"));
    let last_season = seasons.iter().max().copied().filter(|l| season.is_some_and(|s| *l > s));
    let series = SERIES_ROOTS.iter().any(|r| tag(root, r)) || (!tag(root, "movie") && season.is_some());
    Some(Nfo {
        series,
        season,
        last_season,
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
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| if le { u16::from_le_bytes(c) } else { u16::from_be_bytes(c) })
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

/// A metadata file (`ABC.prmp.toml`, any case) next to `ABC.iso`.
fn prmp_path(video: &Path) -> Option<PathBuf> {
    let dir = video.parent()?;
    let want = format!("{}{}", video.file_stem()?.to_str()?, super::metafile::SUFFIX);
    std::fs::read_dir(dir).ok()?.filter_map(|e| e.ok()?.file_name().into_string().ok()).find_map(|e| {
        let full = dir.join(&e);
        (e.eq_ignore_ascii_case(&want) && full.is_file()).then_some(full)
    })
}

/// Read a metadata file; the second value says what went wrong.
fn read_prmp(p: &Path) -> (Option<super::metafile::MetaFile>, Option<String>) {
    let b = match std::fs::read(p) {
        Ok(b) => b,
        Err(e) => return (None, Some(format!("cannot read the metadata file: {e}"))),
    };
    match super::metafile::MetaFile::parse(&decode_text(&b)) {
        Err(e) => (None, Some(format!("not a prmp metadata file: {}", e.trim()))),
        Ok(f) if f.format > super::metafile::FORMAT => {
            let problem = format!("written by a newer prmp (format {}), read as far as known", f.format);
            (Some(f), Some(problem))
        }
        Ok(f) => (Some(f), None),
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
    clean_title(path.file_stem().and_then(|s| s.to_str()).unwrap_or(""))
}

/// A title from part of a file name: separators become spaces, a year in
/// brackets at the end is taken off.
fn clean_title(name: &str) -> (String, Option<i32>) {
    let stem = name.replace(['_', '.'], " ");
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

/// Season and disc from a name such as `Series-S2D3` or `Series s02 d03`;
/// a disc with episodes of several seasons: `Series-S5+6D2` (0.7.12).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct NameSeason {
    season: i32,
    /// The last season of a disc with episodes of several (`S5+6`: 6).
    last: Option<i32>,
    disc: i32,
}

fn season_disc_from_name(path: &Path) -> Option<NameSeason> {
    season_disc_in_name(path).map(|(n, _)| n)
}

/// The name of a series from a file name with season and disc: what comes
/// before them (`Star_Trek-S2D3` → "Star Trek"), else the folder's name.
fn series_from_name(path: &Path) -> Option<String> {
    let (_, at) = season_disc_in_name(path)?;
    let stem = path.file_stem()?.to_str()?;
    let (name, _) = clean_title(stem[..at].trim_end_matches([' ', '-', '_', '.', ',']));
    let name = name.trim_end_matches([' ', '-', ',']).to_string();
    if !name.is_empty() {
        return Some(name);
    }
    let folder = path.parent()?.file_name()?.to_str()?;
    Some(clean_title(folder).0).filter(|n| !n.is_empty())
}

/// Season(s), disc and where they start in the file name.
fn season_disc_in_name(path: &Path) -> Option<(NameSeason, usize)> {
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
        // `S5+6`: the seasons a disc's episodes come from, the last after `+`.
        let mut last = None;
        if b.get(j) == Some(&b'+') {
            match digits(j + 1) {
                Some((Some(l), k)) if l > season => (last, j) = (Some(l), k),
                _ => continue,
            }
        }
        while j < b.len() && matches!(b[j], b' ' | b'_' | b'-' | b'.') {
            j += 1;
        }
        if b.get(j) != Some(&b'd') {
            continue;
        }
        if let Some((Some(disc), k)) = digits(j + 1)
            && !b.get(k).is_some_and(|c| c.is_ascii_alphanumeric())
        {
            return Some((NameSeason { season, last, disc }, i));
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

/// The order of the list of videos.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoSort {
    #[default]
    Title,
    /// Newest in the library first.
    Added,
    /// Newest film first.
    Year,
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
    /// How long what it belongs to is, where the player saw it (0.8.60).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume_length_ms: Option<i64>,
    pub watched: bool,
    pub has_poster: bool,
    pub has_details: bool,
    /// A disc of a TV series.
    pub series: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season: Option<i32>,
    /// A disc with episodes of several seasons, from `season` to this one
    /// (0.7.12).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_season: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disc: Option<i32>,
    /// The `.nfo` file read (relative to the video root).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nfo: Option<String>,
    /// Why the `.nfo` gave nothing (unreadable, not XML, no IMDb ID).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nfo_problem: Option<String>,
    /// The key of its playback state, its own even if another file has the
    /// same metadata (see [`state_key`] and `own_state_key`); empty: not
    /// from the library, worked out from the fields.
    #[serde(skip)]
    pub state_key: String,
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
            resume_length_ms: None,
            watched: false,
            has_poster: false,
            has_details: false,
            series: false,
            season: None,
            last_season: None,
            disc: None,
            nfo: None,
            nfo_problem: None,
            state_key: String::new(),
        }
    }
}

/// Where playback of a video stopped.
#[derive(Debug, Clone, Copy, Default)]
pub struct StoppedAt {
    pub ms: i64,
    /// The disc title it is in.
    pub title: Option<i64>,
    /// The length of the title or file, if known.
    pub length_ms: Option<i64>,
}

pub struct VideoLibrary {
    root: PathBuf,
    db: Db,
    /// Details and posters the apps fetched (the metadata folder).
    meta: std::sync::Arc<crate::metadata::MetaStore>,
    /// Blu-ray images whose playlists could not be read (by size and
    /// modification time), so that they are not tried each time.
    unreadable: Mutex<HashMap<String, (i64, i64)>>,
    /// Series orders by series, with the database's change count and the
    /// details' hash they hold for (a series page asks for every disc).
    series_orders: Mutex<HashMap<String, CachedOrder>>,
}

/// A series order with the database's change count and the details'
/// hash it was laid out for.
type CachedOrder = (i64, i64, Option<SeriesOrder>);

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
CREATE TABLE IF NOT EXISTS title_name(
  key TEXT NOT NULL, title INTEGER NOT NULL, name TEXT NOT NULL, PRIMARY KEY(key, title));
";

/// What is kept per title of a disc, by its state key: (table, columns).
const TITLE_TABLES: [(&str, &str); 3] = [
    ("title_state", "resume_ms, watched, updated"),
    ("title_episode", "episode, season, count"),
    ("title_name", "name"),
];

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
    // An episode of another season than the disc's (0.6.11).
    ("title_episode", "season", "INTEGER"),
    // A title that holds several episodes (0.7.3): how many.
    ("title_episode", "count", "INTEGER"),
    // A disc with episodes of several seasons (0.7.12): the last.
    ("videos", "last_season", "INTEGER"),
    // How much of a film is left (0.8.60).
    ("video_state", "resume_length_ms", "INTEGER"),
];

const NFO_READER: i64 = 5;

fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    let mut reread = false;
    for (table, col, ty) in ADDED_COLUMNS {
        if !has_column(conn, table, col)? {
            conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {col} {ty}"))?;
            reread |= *table == "videos";
        }
    }
    // The .nfo reader's version: a newer one reads every .nfo again
    // (1: series files; 2: any root element, nested tags, movie.nfo;
    // 3: UTF-16 and Latin-1 files, problems reported; 4: `.prmp.toml`
    // files, series names from file names without season and disc;
    // 5: discs of several seasons, `S5+6D2`).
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
        if let Ok(v) = serde_json::from_str::<Value>(json)
            && !meta.has_video_details(key)
        {
            // Not written (no space?): kept, and tried at the next start.
            if let Err(e) = meta.set_video_details(key, &v) {
                tracing::warn!("video library: details of {key} not moved: {e}");
                continue;
            }
            moved += 1;
        }
        conn.execute("DELETE FROM video_details WHERE key = ?1", [key])?;
        keys.push(key.clone());
    }
    if posters.is_dir() {
        for key in &keys {
            let f = old_poster(key);
            if let Ok(data) = std::fs::read(&f)
                && (meta.video_poster(key).is_some() || meta.set_video_poster(key, &data).is_ok())
            {
                let _ = std::fs::remove_file(&f);
                moved += 1;
            }
        }
        let _ = std::fs::remove_dir(posters);
    }
    if moved > 0 {
        tracing::info!("video library: {moved} details and posters moved to {}", meta.root().display());
    }
    Ok(())
}

/// Key for details and posters: the IMDb ID if known (survives renaming
/// and re-ripping), else the path. The discs of a series share it.
fn key_of(path: &str, imdb: Option<&str>) -> String {
    imdb.map(str::to_string).unwrap_or_else(|| format!("path:{path}"))
}

/// Key for the playback state: like [`key_of`], but per disc of a series
/// (`last`: the last season of a disc with episodes of several).
fn state_key(path: &str, imdb: Option<&str>, season: Option<i32>, last: Option<i32>, disc: Option<i32>) -> String {
    match imdb {
        Some(id) if season.is_some() || disc.is_some() => {
            let mut k = id.to_string();
            if let Some(s) = season {
                k += &format!(":s{s}");
                if let Some(l) = last {
                    k += &format!("+{l}");
                }
            }
            if let Some(d) = disc {
                k += &format!(":d{d}");
            }
            k
        }
        _ => key_of(path, imdb),
    }
}

/// A state key of the video at `path`'s own: `base` (see [`state_key`])
/// unless another video has it, else `base#2`, `base#3`, … The key it has
/// is kept as long as it still fits. So two files with the same metadata
/// (the same film twice, as DVD and Blu-ray, …) each keep their own
/// position and watched mark, and the first keeps the key it always had.
fn own_state_key(conn: &Connection, base: &str, path: &str) -> rusqlite::Result<String> {
    let taken = |k: &str| -> rusqlite::Result<bool> {
        conn.query_row("SELECT count(*) FROM videos WHERE skey = ?1 AND path != ?2", [k, path], |r| r.get::<_, i64>(0))
            .map(|n| n > 0)
    };
    let current: Option<String> =
        conn.query_row("SELECT skey FROM videos WHERE path = ?1", [path], |r| r.get(0)).optional()?.flatten();
    if let Some(c) = current.filter(|c| base_state_key(c) == base)
        && !taken(&c)?
    {
        return Ok(c);
    }
    let mut n = 1;
    loop {
        let k = if n == 1 { base.to_string() } else { format!("{base}#{n}") };
        if !taken(&k)? {
            return Ok(k);
        }
        n += 1;
    }
}

/// `key` without the `#n` that [`own_state_key`] adds.
fn base_state_key(key: &str) -> &str {
    match key.rsplit_once('#') {
        Some((base, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => base,
        _ => key,
    }
}

/// Give each video a state key of its own where several share one (all
/// libraries before 0.7.9: the state was the IMDb ID's, so a film's copies
/// showed one position). The first indexed keeps the state; the others
/// start afresh.
fn separate_shared_state(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute("UPDATE videos SET skey = coalesce(imdb, 'path:' || path) WHERE skey IS NULL", [])?;
    let shared: Vec<(String, String)> = conn
        .prepare(
            "SELECT skey, path FROM videos
             WHERE skey IN (SELECT skey FROM videos GROUP BY skey HAVING count(*) > 1) ORDER BY skey, id",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut first: Option<&str> = None;
    for (key, path) in &shared {
        if first != Some(key.as_str()) {
            first = Some(key);
            continue;
        }
        let own = own_state_key(conn, base_state_key(key), path)?;
        conn.execute("UPDATE videos SET skey = ?2 WHERE path = ?1", [path, &own])?;
        tracing::info!("video library: {path} has the same metadata as another video; it keeps its own playback state");
    }
    Ok(())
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
    /// The episode belongs to another season than the disc (set in the
    /// app); it is left out of the disc's numbering.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season: Option<i32>,
    /// A title that holds several episodes: the last of them (0.7.3).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_episode: Option<i32>,
    /// The name given to the title in the app (0.7.3).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume_ms: Option<i64>,
    pub watched: bool,
}

/// How the first episode number of a disc was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FirstEpisode {
    /// Set in the app (or by a metadata file).
    Set,
    /// Counted from the earlier discs of the season.
    Counted,
    /// An earlier disc is missing (or its titles cannot be read): it is
    /// assumed to hold as many episodes as the season's discs on average.
    Guessed,
}

/// How one earlier disc of the season counts towards a disc's first
/// episode number (`Titles::episode_basis`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiscEpisodes {
    pub disc: i32,
    /// The disc in the library; absent: not in the library.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video: Option<i64>,
    /// Its episodes of the season (assumed, if `from` is `guessed`).
    pub episodes: i32,
    /// Its first and last episode numbers (`last` < `first`: none).
    pub first: i32,
    pub last: i32,
    /// Their seasons, on a disc without a season of its own (0.7.10).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_season: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_season: Option<i32>,
    /// `set`: numbered on that disc, the count starts from there;
    /// `counted`: its titles were counted; `guessed`: assumed.
    pub from: FirstEpisode,
    /// The disc's first and last season, where they are not this disc's
    /// (0.7.12: a disc of several seasons counted from those before it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seasons: Option<[i32; 2]>,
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
    /// The earlier discs the first episode number was counted over, from
    /// disc 1 or the last disc with numbers set.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub episode_basis: Vec<DiscEpisodes>,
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
    /// How long the season's episodes are: what tells episodes from
    /// extras (0.6.12).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episode_length: Option<EpisodeLength>,
    /// The season's episodes in the episode guide and on its discs in the
    /// library (0.6.12).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season_count: Option<SeasonCount>,
    /// The guide's episodes laid over the discs' seasons in broadcast
    /// order, where the guide's seasons are not the discs' (0.7.13).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series_order: Option<SeriesOrder>,
}

/// Where the episode guide numbers a series' seasons otherwise than its
/// discs (TVmaze numbers some by year: Columbo's run 1968–2003), its
/// episodes in broadcast order are laid over the discs' seasons: a
/// season's episodes follow those of the seasons before it, as the discs
/// number them (0.7.13).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SeriesOrder {
    /// Per season of the discs, `[season, first, last]`: the places of
    /// its episodes in the guide's order (from 1). A season after one
    /// without discs is not laid out.
    pub seasons: Vec<[i32; 3]>,
    /// The discs' numbers were counted or set (not estimated).
    pub exact: bool,
    /// Episodes in the guide.
    pub guide: i32,
    /// The guide's first and last season (as it numbers them).
    pub guide_seasons: [i32; 2],
}

impl SeriesOrder {
    /// The place in the guide's order (from 1) of episode `n` of `season`.
    fn place(&self, season: i32, n: i32) -> Option<usize> {
        let [_, first, last] = *self.seasons.iter().find(|s| s[0] == season)?;
        let p = first + n - 1;
        (n >= 1 && p <= last).then_some(p as usize)
    }
}

/// The episode guide's regular episodes in broadcast order.
fn guide_in_order(d: &Value) -> Vec<&Value> {
    let mut eps: Vec<&Value> = d["episodes"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|e| e["season"].as_i64().is_some() && e["number"].as_i64().is_some_and(|n| n >= 1))
                .collect()
        })
        .unwrap_or_default();
    eps.sort_by_key(|e| (e["season"].as_i64(), e["number"].as_i64()));
    eps
}

/// How many episodes the episode guide lists for the season, and how many
/// the discs of the season in the library hold (more: extras taken for
/// episodes, or episodes of another season).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SeasonCount {
    pub guide: i32,
    /// The discs whose titles are known (this one included).
    pub discs: i32,
    pub episodes: i32,
}

/// What the other discs of a disc's season say about its episodes.
struct Season {
    length: Option<EpisodeLength>,
    /// The other discs by number: the disc in the library and what it
    /// holds, if its titles are known.
    discs: std::collections::BTreeMap<i32, (i64, Option<DiscSummary>)>,
    /// The season's episodes in the episode guide.
    guide_episodes: Option<i32>,
}

impl Titles {
    /// Episode titles by episode number (else in the order on the disc),
    /// episodes of another season last.
    pub fn episodes(&self) -> Vec<&TitleInfo> {
        let mut e: Vec<_> = self.titles.iter().filter(|t| t.role == Role::Episode).collect();
        e.sort_by_key(|t| (t.season.is_some(), t.season, t.episode.unwrap_or(i32::MAX)));
        e
    }
}

/// An episode number set for a title in the app (0: not an episode), and
/// the season if it is not the disc's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetEpisode {
    pub episode: i32,
    pub season: Option<i32>,
    /// Episodes the title holds (a double-length pilot: 2).
    pub count: i32,
}

type SetEpisodes = HashMap<i64, SetEpisode>;

/// Episode numbers set per title make a title an episode, or with 0 not.
fn apply_set_episodes(titles: &[super::dvd::Title], roles: &mut [Role], set: &SetEpisodes) {
    for (t, role) in titles.iter().zip(roles.iter_mut()) {
        match set.get(&t.id).map(|s| s.episode) {
            Some(0) if *role == Role::Episode => *role = Role::Extra,
            Some(n) if n > 0 => *role = Role::Episode,
            _ => {}
        }
    }
}

/// An episode of the disc's own season (not one set to another season).
fn of_season(set: &SetEpisodes, id: i64) -> bool {
    set.get(&id).is_none_or(|s| s.season.is_none())
}

/// Episodes title `id` holds.
fn span(set: &SetEpisodes, id: i64) -> i32 {
    set.get(&id).map_or(1, |s| s.count.max(1))
}

/// Episodes of the disc's season (titles holding several count for each).
fn season_count(titles: &[super::dvd::Title], roles: &[Role], set: &SetEpisodes) -> i32 {
    season_episodes(titles, roles, set).map(|t| span(set, t.id)).sum()
}

/// The disc's episodes of its season, in disc order.
fn season_episodes<'a>(
    titles: &'a [super::dvd::Title],
    roles: &'a [Role],
    set: &'a SetEpisodes,
) -> impl Iterator<Item = &'a super::dvd::Title> {
    titles.iter().zip(roles).filter(|(t, r)| **r == Role::Episode && of_season(set, t.id)).map(|(t, _)| t)
}

/// The first episode number that numbers set for single titles give: the
/// first such title's number, less the episodes before it.
fn set_start(titles: &[super::dvd::Title], roles: &[Role], set: &SetEpisodes) -> Option<i32> {
    let mut before = 0;
    season_episodes(titles, roles, set)
        .find_map(|t| {
            let found = set.get(&t.id).map(|s| s.episode).filter(|n| *n > 0).map(|n| n - before);
            before += span(set, t.id);
            found
        })
        .map(|n| n.max(1))
}

/// Episode number and (if not the disc's) season of each title: the
/// season's episodes count on from `first`, and from each number set.
fn number_titles(
    titles: &[super::dvd::Title],
    roles: &[Role],
    set: &SetEpisodes,
    first: Option<i32>,
) -> Vec<(Option<i32>, Option<i32>)> {
    let mut next = first;
    titles
        .iter()
        .zip(roles)
        .map(|(t, role)| {
            if *role != Role::Episode {
                return (None, None);
            }
            match set.get(&t.id) {
                Some(s) if s.season.is_some() => (Some(s.episode).filter(|n| *n > 0), s.season),
                s => {
                    let e = s.map(|s| s.episode).filter(|n| *n > 0).or(next);
                    next = e.map(|n| n + span(set, t.id));
                    (e, None)
                }
            }
        })
        .collect()
}

/// Where a count over discs starts: the first episode, whether it is
/// exact (not guessed), and the discs it follows from.
type Start<P> = (P, bool, Vec<DiscEpisodes>);

/// What one disc contributes to the numbering of the later discs.
#[derive(Debug, Clone, Copy)]
struct DiscSummary {
    /// Its episodes of the season.
    count: i32,
    /// Numbers set on it: its first and last episode.
    numbered: Option<(i32, i32)>,
}

/// Where the episode numbers of disc `disc` start, counted over the
/// earlier discs of its season: `discs` maps disc numbers to the disc in
/// the library (and what it holds, if its titles are known). A disc with
/// numbers set restarts the count after its last episode; a missing disc
/// (or one whose titles are unknown) is assumed to hold `guess` episodes.
/// The season's first disc starts at `start` (after a disc of several
/// seasons ending with this one, else 1).
fn count_over_discs(
    disc: i32,
    discs: &std::collections::BTreeMap<i32, (i64, Option<DiscSummary>)>,
    guess: i32,
    start: Start<i32>,
) -> (i32, FirstEpisode, Vec<DiscEpisodes>) {
    let (mut next, mut exact, mut basis) = start;
    for d in 1..disc {
        let first = next;
        let (video, episodes, from) = match discs.get(&d) {
            Some((id, Some(s))) => match s.numbered {
                Some((f, last)) => {
                    next = (last + 1).max(f);
                    exact = true;
                    basis.clear();
                    basis.push(DiscEpisodes {
                        disc: d,
                        video: Some(*id),
                        episodes: s.count,
                        first: f,
                        last,
                        first_season: None,
                        last_season: None,
                        from: FirstEpisode::Set,
                        seasons: None,
                    });
                    continue;
                }
                None => (Some(*id), s.count, FirstEpisode::Counted),
            },
            Some((id, None)) => (Some(*id), guess, FirstEpisode::Guessed),
            None => (None, guess, FirstEpisode::Guessed),
        };
        exact &= from == FirstEpisode::Counted;
        next += episodes;
        basis.push(DiscEpisodes {
            disc: d,
            video,
            episodes,
            first,
            last: next - 1,
            first_season: None,
            last_season: None,
            from,
            seasons: None,
        });
    }
    (next, if exact { FirstEpisode::Counted } else { FirstEpisode::Guessed }, basis)
}

// ---- numbering on series discs without a season (0.7.10) ----

/// Where an episode stands: its season (none: not known) and number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Pos {
    season: Option<i32>,
    episode: i32,
}

/// The series' regular episodes in order, from the episode guide (seasons
/// 1 and on): counting on goes over a season's end into the next season.
/// Empty: no guide; numbers go on within their season.
#[derive(Debug, Default)]
struct EpisodeOrder(Vec<(i32, i32)>);

impl EpisodeOrder {
    fn from_details(d: Option<&Value>) -> EpisodeOrder {
        // A metadata file lists only its own episodes: no order to count by.
        let Some(d) = d.filter(|d| d["source"] != "file") else { return EpisodeOrder::default() };
        let mut eps: Vec<(i32, i32)> = d["episodes"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|e| Some((e["season"].as_i64()? as i32, e["number"].as_i64()? as i32)))
                    .filter(|(s, n)| *s >= 1 && *n >= 1)
                    .collect()
            })
            .unwrap_or_default();
        eps.sort_unstable();
        eps.dedup();
        EpisodeOrder(eps)
    }

    fn index(&self, p: Pos) -> Option<usize> {
        let s = p.season?;
        self.0.iter().position(|&(a, b)| a == s && b == p.episode)
    }

    /// `k` episodes after `p`; past the guide's end in its last season.
    fn fwd(&self, p: Pos, k: i32) -> Pos {
        match self.index(p) {
            Some(i) => {
                let j = i + k.max(0) as usize;
                match self.0.get(j) {
                    Some(&(s, e)) => Pos { season: Some(s), episode: e },
                    None => {
                        let &(s, e) = self.0.last().unwrap();
                        Pos { season: Some(s), episode: e + (j - (self.0.len() - 1)) as i32 }
                    }
                }
            }
            None => Pos { season: p.season, episode: p.episode + k },
        }
    }

    /// `k` episodes before `p`, if there is such an episode.
    fn back(&self, p: Pos, k: i32) -> Option<Pos> {
        match self.index(p) {
            Some(i) => {
                let j = i.checked_sub(k.max(0) as usize)?;
                let (s, e) = self.0[j];
                Some(Pos { season: Some(s), episode: e })
            }
            None => (p.episode - k >= 1).then_some(Pos { season: p.season, episode: p.episode - k }),
        }
    }

    /// The `n`th episode of the series (from 1).
    fn nth(&self, n: i32) -> Pos {
        match self.0.first() {
            Some(&(s, e)) => self.fwd(Pos { season: Some(s), episode: e }, n.max(1) - 1),
            None => Pos { season: None, episode: n.max(1) },
        }
    }
}

/// Where each title of a disc without a season stands: a title with its
/// episode set starts a run that the next titles count on (over season
/// ends, by `order`), up to the next title set; the titles before the
/// first one set count back from it. With none set, the episodes count on
/// from `start`. A number set without a season is of season `default`
/// (on a disc of several seasons, its first; 0.7.12).
fn number_seasonless(
    titles: &[super::dvd::Title],
    roles: &[Role],
    set: &SetEpisodes,
    start: Option<Pos>,
    default: Option<i32>,
    order: &EpisodeOrder,
) -> Vec<Option<Pos>> {
    let eps: Vec<usize> = (0..titles.len()).filter(|&i| roles[i] == Role::Episode).collect();
    let set_pos = |i: usize| {
        set.get(&titles[i].id)
            .filter(|s| s.episode > 0)
            .map(|s| Pos { season: s.season.or(default), episode: s.episode })
    };
    let first_set = eps.iter().position(|&i| set_pos(i).is_some());
    let mut pos = vec![None; titles.len()];
    let mut next = if first_set.is_some() { None } else { start };
    for &i in &eps {
        let here = set_pos(i).or(next);
        pos[i] = here;
        next = here.map(|p| order.fwd(p, span(set, titles[i].id)));
    }
    if let Some(k) = first_set {
        let mut after = pos[eps[k]];
        for &i in eps[..k].iter().rev() {
            after = after.and_then(|p| order.back(p, span(set, titles[i].id)));
            pos[i] = after;
        }
    }
    pos
}

/// The last episode a disc without a season holds (`pos` from
/// [`number_seasonless`]), counting a title holding several.
fn last_seasonless(
    titles: &[super::dvd::Title],
    set: &SetEpisodes,
    pos: &[Option<Pos>],
    order: &EpisodeOrder,
) -> Option<Pos> {
    titles.iter().zip(pos).rev().find_map(|(t, p)| p.map(|p| order.fwd(p, span(set, t.id) - 1)))
}

/// Numbers of a disc without a season: as in [`Titles`], and per title
/// its episode and season.
struct SeasonlessNumbers {
    first: Option<i32>,
    from: Option<FirstEpisode>,
    basis: Vec<DiscEpisodes>,
    numbers: Vec<(Option<i32>, Option<i32>)>,
}

/// Where a disc's first episode number `n` set for the whole disc stands:
/// on a disc of several seasons in its first, else the series' `n`th.
fn first_pos(v: &Video, n: i32, order: &EpisodeOrder) -> Pos {
    match v.season {
        Some(s) => Pos { season: Some(s), episode: n.max(1) },
        None => order.nth(n),
    }
}

/// The average of the known discs' episodes (and `own`), for a disc
/// whose titles are unknown.
fn guess_episodes(known: impl Iterator<Item = i32>, own: i32) -> i32 {
    let known: Vec<i32> = known.chain([own]).filter(|c| *c > 0).collect();
    if known.is_empty() { own } else { (known.iter().sum::<i32>() + known.len() as i32 / 2) / known.len() as i32 }
}

/// Discs of one series: the same IMDb ID, else (both without) the same title.
fn same_series(a: &Video, b: &Video) -> bool {
    match (&a.imdb, &b.imdb) {
        (Some(x), Some(y)) => x == y,
        (None, None) => a.title.to_lowercase() == b.title.to_lowercase(),
        _ => false,
    }
}

/// What an earlier disc without a season holds: its episodes and, if
/// numbers are set on it, its last episode.
type SeasonlessDisc = (i32, Option<Pos>);

/// Where disc `disc` without a season starts, counted from the series'
/// first episode (or `start`) over the earlier such discs (as
/// [`count_over_discs`]).
fn count_seasonless(
    disc: i32,
    discs: &std::collections::BTreeMap<i32, (i64, Option<SeasonlessDisc>)>,
    guess: i32,
    order: &EpisodeOrder,
    start: Start<Pos>,
) -> (Pos, FirstEpisode, Vec<DiscEpisodes>) {
    let (mut next, mut exact, mut basis) = start;
    for d in 1..disc {
        let first = next;
        let (video, episodes, from) = match discs.get(&d) {
            Some((id, Some((count, Some(last))))) => {
                next = order.fwd(*last, 1);
                exact = true;
                basis.clear();
                basis.push(DiscEpisodes {
                    disc: d,
                    video: Some(*id),
                    episodes: *count,
                    first: last.episode,
                    last: last.episode,
                    first_season: last.season,
                    last_season: last.season,
                    from: FirstEpisode::Set,
                    seasons: None,
                });
                continue;
            }
            Some((id, Some((count, None)))) => (Some(*id), *count, FirstEpisode::Counted),
            Some((id, None)) => (Some(*id), guess, FirstEpisode::Guessed),
            None => (None, guess, FirstEpisode::Guessed),
        };
        exact &= from == FirstEpisode::Counted;
        let last = if episodes > 0 {
            order.fwd(first, episodes - 1)
        } else {
            Pos { season: first.season, episode: first.episode - 1 }
        };
        next = order.fwd(first, episodes);
        basis.push(DiscEpisodes {
            disc: d,
            video,
            episodes,
            first: first.episode,
            last: last.episode,
            first_season: first.season,
            last_season: last.season,
            from,
            seasons: None,
        });
    }
    (next, if exact { FirstEpisode::Counted } else { FirstEpisode::Guessed }, basis)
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
        let db = Db::plain(&state_dir.join("videos.db"))?;
        let conn = db.conn();
        conn.execute_batch(SCHEMA)?;
        migrate(&conn)?;
        move_to_metadata(&conn, &state_dir.join("posters"), &meta)?;
        drop(conn);
        Ok(VideoLibrary {
            root: root.into(),
            db,
            meta,
            unreadable: Default::default(),
            series_orders: Default::default(),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Walk the video folder and bring the index up to date.
    ///
    /// A missing folder is an error, as for music (0.8.32): a disk not
    /// mounted does not mean that every video is gone.
    pub fn scan(&self) -> anyhow::Result<ScanStats> {
        let indexed = self.db.conn().query_row("SELECT EXISTS(SELECT 1 FROM videos)", [], |r| r.get(0))?;
        if let Some(e) = crate::watch::missing("video", &self.root, indexed) {
            anyhow::bail!(e);
        }
        let (mut found, mut unread) = (Vec::new(), Vec::new());
        walk(&self.root, &mut found, &mut unread);
        found.sort();
        let mut conn = self.db.conn();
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
        // Files gone are dropped first, so that a file renamed or moved
        // finds its state key free again.
        let present: HashSet<&str> =
            found.iter().filter_map(|abs| abs.strip_prefix(&self.root).ok()?.to_str()).collect();
        // What lies in a folder that could not be read is not gone (0.8.57).
        let unread = |p: &str| unread.iter().any(|d| self.root.join(p).starts_with(d));
        known.retain(|p, _| present.contains(p.as_str()) || !unread(p));
        let gone: Vec<String> = known.keys().filter(|p| !present.contains(p.as_str())).cloned().collect();
        for p in &gone {
            known.remove(p);
            tx.execute("DELETE FROM videos WHERE path = ?1", [p])?;
            tx.execute("DELETE FROM disc_titles WHERE path = ?1", [p])?;
            stats.removed += 1;
        }
        // Metadata files read: what they hold beyond the video's own fields
        // is taken in after the scan.
        let mut imports = Vec::new();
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
            // A metadata file of prmp's own, else a .nfo.
            let prmp = prmp_path(abs);
            let nfo_path = prmp.clone().or_else(|| nfo_path(abs, single));
            let nfo_md = nfo_path.as_ref().and_then(|p| std::fs::metadata(p).ok());
            let (size, mt, nfo_mt) = (md.len() as i64, mtime(&md), nfo_md.as_ref().map(mtime).unwrap_or(0));
            let previous = known.remove(rel);
            if previous == Some((size, mt, nfo_mt)) {
                continue;
            }
            let (nfo, nfo_problem) = match (&prmp, &nfo_path) {
                (Some(p), _) => {
                    let (file, problem) = read_prmp(p);
                    let nfo = file.as_ref().map(|f| f.to_nfo());
                    if let Some(f) = file {
                        imports.push((rel.to_string(), f));
                    }
                    (nfo, problem)
                }
                (None, None) => (None, None),
                (None, Some(p)) => read_nfo(p),
            };
            if let (Some(p), Some(problem)) = (&nfo_path, &nfo_problem) {
                tracing::warn!("video library: {}: {problem}", p.display());
            }
            let nfo_rel = nfo_path.as_ref().and_then(|p| p.strip_prefix(&self.root).ok()?.to_str().map(str::to_string));
            let nfo = nfo.unwrap_or_default();
            let (name_title, name_year) = title_from_name(abs);
            let from_name = season_disc_from_name(abs);
            // A series disc named by the file: the series' name, without
            // season and disc, so that its discs belong together.
            let name_title = if from_name.is_some() { series_from_name(abs).unwrap_or(name_title) } else { name_title };
            let title = nfo.title.clone().unwrap_or(name_title);
            let season = nfo.season.or(from_name.map(|n| n.season));
            // Several seasons: from the metadata file, else the name's
            // (if it starts with the season the metadata gives).
            let last_season = nfo
                .last_season
                .or(from_name.filter(|n| Some(n.season) == season).and_then(|n| n.last))
                .filter(|l| season.is_some_and(|s| *l > s));
            let disc = nfo.disc.or(from_name.map(|n| n.disc));
            let series = nfo.series || season.is_some();
            let skey = own_state_key(&tx, &state_key(rel, nfo.imdb.as_deref(), season, last_season, disc), rel)?;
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
                   local_poster, added, series, season, disc, skey, nfo, nfo_problem, last_season)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)
                 ON CONFLICT(path) DO UPDATE SET size=?2, mtime=?3, nfo_mtime=?4, kind=?5, title=?6, sort_title=?7,
                   original_title=?8, year=?9, plot=?10, imdb=?11, local_poster=?12, series=?14, season=?15, disc=?16,
                   skey=?17, nfo=?18, nfo_problem=?19, last_season=?20",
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
                    nfo_problem,
                    last_season
                ],
            )?;
            if let Some((old_state, old_details)) = old_keys {
                if old_state != skey {
                    tx.execute("UPDATE OR IGNORE video_state SET key = ?2 WHERE key = ?1", [&old_state, &skey])?;
                    // Until 0.8.57 the numbers and names given to titles
                    // stayed behind.
                    for (table, _) in TITLE_TABLES {
                        let q = format!("UPDATE OR IGNORE {table} SET key = ?2 WHERE key = ?1");
                        tx.execute(&q, [&old_state, &skey])?;
                    }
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
        separate_shared_state(&tx)?;
        stats.total = tx.query_row("SELECT count(*) FROM videos", [], |r| r.get::<_, i64>(0))? as usize;
        tx.commit()?;
        drop(conn);
        for (rel, f) in imports {
            if let Err(e) = self.import_file(&rel, &f) {
                tracing::warn!("video library: {rel}: taking in its metadata file failed: {e}");
            }
        }
        Ok(stats)
    }

    const SELECT: &'static str =
        "SELECT v.id, v.path, v.kind, v.title, v.original_title, v.year, v.plot, v.imdb, v.size, v.added,
            s.resume_ms, s.resume_title, coalesce(s.watched, 0), v.local_poster,
            NULL,
            v.series, v.season, v.disc, v.nfo, v.nfo_problem, coalesce(v.skey, v.imdb, 'path:' || v.path),
            v.last_season, s.resume_length_ms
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
            state_key: r.get(20)?,
            last_season: r.get(21)?,
            resume_length_ms: r.get(22)?,
            path,
        })
    }

    /// All videos.
    pub fn list(&self, sort: VideoSort) -> anyhow::Result<Vec<Video>> {
        let order = match sort {
            VideoSort::Title => "v.sort_title, v.year, v.season, v.disc",
            VideoSort::Added => "v.added DESC, v.sort_title, v.season, v.disc",
            VideoSort::Year => "v.year DESC, v.sort_title, v.season, v.disc",
        };
        let conn = self.db.conn();
        let mut q = conn.prepare(&format!("{} ORDER BY {order}", Self::SELECT))?;
        let rows = q.query_map([], |r| self.row(r))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Have the next scan read every `.nfo` again.
    pub fn reread_nfo(&self) -> anyhow::Result<()> {
        self.db.conn().execute("UPDATE videos SET nfo_mtime = -1", [])?;
        Ok(())
    }

    pub fn get(&self, id: i64) -> anyhow::Result<Option<Video>> {
        let conn = self.db.conn();
        Ok(conn.query_row(&format!("{} WHERE v.id = ?1", Self::SELECT), [id], |r| self.row(r)).optional()?)
    }

    pub fn absolute(&self, v: &Video) -> PathBuf {
        self.root.join(&v.path)
    }

    fn key(v: &Video) -> String {
        key_of(&v.path, v.imdb.as_deref())
    }

    fn skey(v: &Video) -> String {
        if v.state_key.is_empty() {
            state_key(&v.path, v.imdb.as_deref(), v.season, v.last_season, v.disc)
        } else {
            v.state_key.clone()
        }
    }

    /// Remember where playback stopped; `None` marks the video as watched.
    pub fn set_resume(&self, v: &Video, at: Option<StoppedAt>) -> anyhow::Result<()> {
        self.db.conn().execute(
            "INSERT INTO video_state(key, resume_ms, resume_title, resume_length_ms, watched, updated)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(key) DO UPDATE SET resume_ms=?2, resume_title=?3, resume_length_ms=?4,
               watched=max(watched, ?5), updated=?6",
            params![
                Self::skey(v),
                at.map(|a| a.ms),
                at.and_then(|a| a.title),
                at.and_then(|a| a.length_ms),
                at.is_none() as i64,
                now()
            ],
        )?;
        Ok(())
    }

    /// Forget where the disc stopped (an episode ended), keeping the rest.
    pub fn clear_resume(&self, v: &Video) -> anyhow::Result<()> {
        self.db.conn().execute(
            "UPDATE video_state SET resume_ms = NULL, resume_title = NULL, resume_length_ms = NULL, updated = ?2
             WHERE key = ?1",
            params![Self::skey(v), now()],
        )?;
        Ok(())
    }

    /// Remember where playback of one title stopped; `None`: watched.
    pub fn set_title_resume(&self, v: &Video, title: i64, at: Option<i64>) -> anyhow::Result<()> {
        self.db.conn().execute(
            "INSERT INTO title_state(key, title, resume_ms, watched, updated) VALUES(?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(key, title) DO UPDATE SET resume_ms=?3, watched=max(watched, ?4), updated=?5",
            params![Self::skey(v), title, at, at.is_none() as i64, now()],
        )?;
        Ok(())
    }

    /// Forget the resume positions and watched marks (of one title, or all).
    pub fn reset_state(&self, v: &Video, title: Option<i64>) -> anyhow::Result<()> {
        let mut conn = self.db.conn();
        let conn = conn.transaction()?;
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
                    "UPDATE video_state SET resume_ms = NULL, resume_title = NULL, resume_length_ms = NULL, watched = 0
                     WHERE key = ?1",
                    [&key],
                )?;
                conn.execute(
                    "DELETE FROM video_state WHERE key = ?1 AND first_episode IS NULL AND main_title IS NULL",
                    [&key],
                )?;
            }
        }
        conn.commit()?;
        Ok(())
    }

    /// Set (or with `None` clear) the number of the first episode on a disc.
    pub fn set_first_episode(&self, v: &Video, first: Option<i32>) -> anyhow::Result<()> {
        anyhow::ensure!(first.is_none_or(|n| (0..10_000).contains(&n)), "episode number out of range");
        let mut conn = self.db.conn();
        let conn = conn.transaction()?;
        conn.execute(
            "INSERT INTO video_state(key, first_episode, updated) VALUES(?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET first_episode=?2, updated=?3",
            params![Self::skey(v), first, now()],
        )?;
        // Numbering from here on replaces numbers set for single titles
        // (titles marked as no episode stay so).
        conn.execute("DELETE FROM title_episode WHERE key = ?1 AND episode > 0", [Self::skey(v)])?;
        conn.commit()?;
        Ok(())
    }

    /// Set (or with `None` clear) the title played by default on a film disc.
    pub fn set_main_title(&self, v: &Video, title: Option<i64>) -> anyhow::Result<()> {
        anyhow::ensure!(title.is_none_or(|t| (0..100_000).contains(&t)), "title out of range");
        self.db.conn().execute(
            "INSERT INTO video_state(key, main_title, updated) VALUES(?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET main_title=?2, updated=?3",
            params![Self::skey(v), title, now()],
        )?;
        Ok(())
    }

    /// The titles of a disc as far as known: cached, or read from the
    /// image now (fast: a few sectors). Titles cached by an older reader
    /// are read again (since 0.6.12 with their segments, to tell "play
    /// all" titles by their content); titles mpv reported for a Blu-ray
    /// (before 0.6.9) are replaced by its playlists, and what was kept per
    /// title is moved to the playlist of the same length. Title ids stay
    /// the same otherwise, and so does what is kept per title.
    pub fn disc_titles(&self, v: &Video) -> Option<(TitleSource, Vec<super::dvd::Title>)> {
        if v.kind == Kind::File {
            return None;
        }
        let abs = self.absolute(v);
        let md = std::fs::metadata(&abs).ok()?;
        let (size, mt) = (md.len() as i64, mtime(&md));
        let to_titles = |t: Vec<TitleJson>| -> Vec<super::dvd::Title> { t.into_iter().map(Into::into).collect() };
        let mut old = None;
        match self.cached_titles(v, size, mt) {
            Some(Cached::Current(c)) => return Some((c.source, to_titles(c.titles))),
            Some(Cached::Old(c)) => old = Some((c.source, to_titles(c.titles))),
            // Format 1: read from a DVD, or reported by mpv.
            Some(Cached::Bare(t)) => {
                old = Some((if v.kind == Kind::Dvd { TitleSource::Ifo } else { TitleSource::Mpv }, to_titles(t)))
            }
            None => {}
        }
        if self.unreadable.lock().unwrap().get(&v.path) == Some(&(size, mt)) && old.is_none() {
            return None;
        }
        let read = if v.kind == Kind::Dvd {
            super::dvd::read_titles(&abs).map(|t| (TitleSource::Ifo, t))
        } else {
            super::bluray::read_titles(&abs).map(|t| (TitleSource::Playlists, t))
        };
        match (read, old) {
            (Some((source, t)), old) => {
                if let Some((TitleSource::Mpv, old)) = old.filter(|_| source == TitleSource::Playlists)
                    && let Err(e) = self.renumber(v, &old, &t)
                {
                    tracing::warn!("{}: keeping the state of its titles failed: {e}", v.path);
                }
                self.store_titles(v, source, &t);
                Some((source, t))
            }
            // Cannot be read (any more): keep what was known.
            (None, Some((source, old))) => {
                self.store_titles(v, source, &old);
                Some((source, old))
            }
            (None, None) => {
                self.unreadable.lock().unwrap().insert(v.path.clone(), (size, mt));
                None
            }
        }
    }

    /// The cached titles of a disc, for its image as it is now.
    fn cached_titles(&self, v: &Video, size: i64, mt: i64) -> Option<Cached> {
        let j: String = self
            .db
            .conn()
            .query_row(
                "SELECT json FROM disc_titles WHERE path = ?1 AND size = ?2 AND mtime = ?3",
                params![v.path, size, mt],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()?;
        if let Ok(c) = serde_json::from_str::<TitlesCache>(&j) {
            return Some(if c.reader >= super::bluray::READER { Cached::Current(c) } else { Cached::Old(c) });
        }
        serde_json::from_str::<Vec<TitleJson>>(&j).ok().map(Cached::Bare)
    }

    /// The titles of a disc are in the cache, read by the current readers.
    fn titles_cached(&self, v: &Video) -> bool {
        let Ok(md) = std::fs::metadata(self.absolute(v)) else { return false };
        matches!(self.cached_titles(v, md.len() as i64, mtime(&md)), Some(Cached::Current(_)))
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
        let _ = self.db.conn().execute(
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
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        for (table, cols) in TITLE_TABLES {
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
                    "UPDATE video_state SET resume_ms = NULL, resume_title = NULL, resume_length_ms = NULL, main_title = ?2
                     WHERE key = ?1",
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
    fn set_episodes(&self, v: &Video) -> anyhow::Result<SetEpisodes> {
        let conn = self.db.conn();
        let mut q = conn.prepare("SELECT title, episode, season, count FROM title_episode WHERE key = ?1")?;
        let m = q
            .query_map([Self::skey(v)], |r| {
                Ok((
                    r.get(0)?,
                    SetEpisode {
                        episode: r.get(1)?,
                        season: r.get(2)?,
                        count: r.get::<_, Option<i32>>(3)?.unwrap_or(1),
                    },
                ))
            })?
            .collect::<Result<_, _>>()?;
        Ok(m)
    }

    /// The first episode number set for the whole disc, and its main title.
    fn disc_settings(&self, v: &Video) -> anyhow::Result<(Option<i32>, Option<i64>)> {
        let conn = self.db.conn();
        Ok(conn
            .query_row("SELECT first_episode, main_title FROM video_state WHERE key = ?1", [Self::skey(v)], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?
            .unwrap_or((None, None)))
    }

    /// Set the episode number of one title (0: not an episode; `None`: as
    /// counted), optionally as an episode of another season.
    pub fn set_title_episode(
        &self,
        v: &Video,
        title: i64,
        episode: Option<i32>,
        season: Option<i32>,
    ) -> anyhow::Result<()> {
        self.set_title_episodes(v, title, episode, season, 1)
    }

    /// As [`VideoLibrary::set_title_episode`], for a title that holds
    /// `count` episodes from `episode` on (0.7.3).
    pub fn set_title_episodes(
        &self,
        v: &Video,
        title: i64,
        episode: Option<i32>,
        season: Option<i32>,
        count: i32,
    ) -> anyhow::Result<()> {
        anyhow::ensure!(episode.is_none_or(|n| (0..10_000).contains(&n)), "episode number out of range");
        anyhow::ensure!((1..=20).contains(&count), "a title holds 1 to 20 episodes");
        anyhow::ensure!(season.is_none_or(|n| (0..1000).contains(&n)), "season out of range");
        anyhow::ensure!((0..100_000).contains(&title), "title out of range");
        // The disc's own season is not stored: the title then follows the disc.
        let season = season.filter(|s| Some(*s) != v.season && episode.is_some_and(|e| e > 0));
        let conn = self.db.conn();
        match episode {
            Some(n) => conn.execute(
                "INSERT OR REPLACE INTO title_episode(key, title, episode, season, count) VALUES(?1, ?2, ?3, ?4, ?5)",
                params![Self::skey(v), title, n, season, (count > 1 && n > 0).then_some(count)],
            )?,
            None => {
                conn.execute("DELETE FROM title_episode WHERE key = ?1 AND title = ?2", params![Self::skey(v), title])?
            }
        };
        Ok(())
    }

    /// Name title `title` (e.g. a double episode the guide lists as two
    /// parts); `None` or empty: the name from the episode guide again.
    pub fn set_title_name(&self, v: &Video, title: i64, name: Option<&str>) -> anyhow::Result<()> {
        anyhow::ensure!((0..100_000).contains(&title), "title out of range");
        let name = name.map(str::trim).filter(|n| !n.is_empty());
        anyhow::ensure!(name.is_none_or(|n| n.chars().count() <= 200), "name too long");
        let conn = self.db.conn();
        match name {
            Some(n) => conn.execute(
                "INSERT OR REPLACE INTO title_name(key, title, name) VALUES(?1, ?2, ?3)",
                params![Self::skey(v), title, n],
            )?,
            None => {
                conn.execute("DELETE FROM title_name WHERE key = ?1 AND title = ?2", params![Self::skey(v), title])?
            }
        };
        Ok(())
    }

    /// Names given to titles.
    fn title_names(&self, v: &Video) -> anyhow::Result<HashMap<i64, String>> {
        let conn = self.db.conn();
        let mut q = conn.prepare("SELECT title, name FROM title_name WHERE key = ?1")?;
        let m = q.query_map([Self::skey(v)], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        Ok(m)
    }

    /// Other discs of the same series and season (or seasons).
    fn siblings(&self, v: &Video) -> anyhow::Result<Vec<Video>> {
        let all = self.list(VideoSort::Title)?;
        Ok(all
            .into_iter()
            .filter(|o| {
                o.id != v.id && o.series && o.season == v.season && o.last_season == v.last_season && same_series(o, v)
            })
            .collect())
    }

    /// What a disc holds for the numbering of the later discs of its
    /// season, its episodes as long as `length`.
    fn disc_summary(
        &self,
        v: &Video,
        (source, raw): &DiscTitles,
        length: Option<EpisodeLength>,
    ) -> Option<DiscSummary> {
        let mut roles = classify_titles(raw, true, *source != TitleSource::Playlists, length);
        let set = self.set_episodes(v).ok()?;
        apply_set_episodes(raw, &mut roles, &set);
        let count = season_count(raw, &roles, &set);
        let start = set_start(raw, &roles, &set).or(self.disc_settings(v).ok()?.0);
        let numbered = start.map(|first| {
            let last = number_titles(raw, &roles, &set, Some(first))
                .into_iter()
                .zip(raw.iter())
                .filter(|((_, season), _)| season.is_none())
                .filter_map(|((e, _), t)| Some(e? + span(&set, t.id) - 1))
                .max()
                .unwrap_or(first - 1);
            (first, last)
        });
        Some(DiscSummary { count, numbered })
    }

    /// The running time of the season's episodes in the episode guide (the
    /// median, in minutes) and how many it lists, from what the app looked
    /// up (not from metadata files, which only list their own episodes).
    fn guide_season(&self, v: &Video) -> (Option<u32>, Option<i32>) {
        let Some(d) = self.details(v).ok().flatten() else { return (None, None) };
        // A disc without a season: the length over the regular seasons;
        // of several: over those.
        let eps: Vec<&Value> = d["episodes"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter(|e| {
                        let es = e["season"].as_i64();
                        match (v.season, v.last_season) {
                            (Some(s), Some(l)) => es.is_some_and(|e| (s as i64..=l as i64).contains(&e)),
                            (Some(s), None) => es == Some(s as i64),
                            (None, _) => es.is_some_and(|s| s >= 1),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        if v.season.is_none() || v.last_season.is_some() {
            let mut runtimes: Vec<u64> =
                eps.iter().filter_map(|e| e["runtime_min"].as_u64()).filter(|r| (5..=300).contains(r)).collect();
            runtimes.sort_unstable();
            return (runtimes.get(runtimes.len() / 2).map(|r| *r as u32), None);
        }
        let mut runtimes: Vec<u64> =
            eps.iter().filter_map(|e| e["runtime_min"].as_u64()).filter(|r| (5..=300).contains(r)).collect();
        runtimes.sort_unstable();
        let runtime = runtimes.get(runtimes.len() / 2).map(|r| *r as u32);
        let count = (!eps.is_empty() && d["source"] != "file").then_some(eps.len() as i32);
        (runtime, count)
    }

    /// The other discs of a disc's season (`own`: its titles): the
    /// episodes' length over all of them, and what each holds.
    fn season(&self, v: &Video, own: &[super::dvd::Title]) -> anyhow::Result<Season> {
        let (runtime, guide_episodes) = self.guide_season(v);
        let guide = runtime.map(super::series::guide_range);
        // Discs of the same kind first: of a season as DVDs and as
        // Blu-rays, the numbering follows the disc's own set.
        let mut siblings = self.siblings(v)?;
        siblings.sort_by_key(|o| o.kind != v.kind);
        let others: Vec<(Video, Option<DiscTitles>)> = siblings
            .into_iter()
            .map(|o| {
                let t = self.disc_titles(&o);
                (o, t)
            })
            .collect();
        let typicals: Vec<u64> = std::iter::once(own)
            .chain(others.iter().filter_map(|(_, t)| t.as_ref().map(|t| t.1.as_slice())))
            .filter_map(|t| super::series::disc_length(t, guide))
            .collect();
        let length = super::series::season_length(&typicals, guide);
        let disc = v.disc.unwrap_or(1).clamp(1, 999);
        let mut discs = std::collections::BTreeMap::new();
        for (o, t) in &others {
            if let Some(d) = o.disc.filter(|d| (1..1000).contains(d) && *d != disc)
                && let std::collections::btree_map::Entry::Vacant(e) = discs.entry(d)
            {
                e.insert((o.id, t.as_ref().and_then(|t| self.disc_summary(o, t, length))));
            }
        }
        Ok(Season { length, discs, guide_episodes })
    }

    /// The first episode number of a disc without numbers of its own,
    /// counted over the earlier discs of the season (`own`: its episodes;
    /// `start`: where the season's first disc starts).
    fn season_start(
        &self,
        v: &Video,
        own: i32,
        season: &Season,
        start: Start<i32>,
    ) -> (i32, FirstEpisode, Vec<DiscEpisodes>) {
        let disc = v.disc.unwrap_or(1).clamp(1, 999);
        // A missing disc: as many episodes as the known discs hold on average.
        let guess = guess_episodes(season.discs.values().filter_map(|(_, s)| s.map(|s| s.count)), own);
        count_over_discs(disc, &season.discs, guess, start)
    }

    /// Where the discs of season `s` start (0.7.12): after the last disc
    /// of several seasons ending with it (`S4+5D2` before `S5D1`), if the
    /// library has one and its numbers are known; else at episode 1.
    fn season_offset(&self, v: &Video, s: i32) -> anyhow::Result<Start<i32>> {
        let none = (1, true, Vec::new());
        let Some(m) = self
            .list(VideoSort::Title)?
            .into_iter()
            .filter(|o| o.series && o.last_season == Some(s) && o.season.is_some_and(|f| f < s) && same_series(o, v))
            .max_by_key(|o| (o.season, o.disc, o.kind == v.kind))
        else {
            return Ok(none);
        };
        let t = self.numbered_titles(&m)?;
        let eps: Vec<&TitleInfo> = t.titles.iter().filter(|t| t.role == Role::Episode && t.episode.is_some()).collect();
        let (Some(first), Some(last)) = (eps.first(), eps.last()) else { return Ok(none) };
        let end = last.last_episode.or(last.episode).unwrap_or(0);
        let next = if last.season == Some(s) { end + 1 } else { 1 };
        let from = t.first_episode_from.unwrap_or(FirstEpisode::Guessed);
        let basis = DiscEpisodes {
            disc: m.disc.unwrap_or(1),
            video: Some(m.id),
            episodes: eps.iter().map(|t| t.last_episode.map_or(1, |l| l - t.episode.unwrap_or(l) + 1)).sum(),
            first: first.episode.unwrap_or(1),
            last: end,
            first_season: first.season,
            last_season: last.season,
            from,
            seasons: m.season.map(|f| [f, s]),
        };
        Ok((next, from != FirstEpisode::Guessed, vec![basis]))
    }

    /// Where the episodes after the discs of season `a` alone start (for a
    /// disc of seasons `a` and on, 0.7.12): counted over them as on a disc
    /// after their last one.
    fn after_season(&self, v: &Video, a: i32, length: Option<EpisodeLength>) -> anyhow::Result<Start<Pos>> {
        let pure: Vec<Video> = self
            .list(VideoSort::Title)?
            .into_iter()
            .filter(|o| o.series && o.season == Some(a) && o.last_season.is_none() && same_series(o, v))
            .collect();
        let start = self.season_offset(v, a)?;
        let Some(last) = pure.iter().filter(|o| o.disc.is_some_and(|d| (1..1000).contains(&d))).max_by_key(|o| o.disc)
        else {
            // No disc of the season alone: it starts here, counted if a
            // disc ends with it or one of the season before is there
            // (else the season's first discs may be missing).
            let before = self.list(VideoSort::Title)?.iter().any(|o| {
                o.series
                    && same_series(o, v)
                    && o.season.is_some_and(|f| f < a)
                    && o.last_season.or(o.season) >= Some(a - 1)
            });
            let exact = start.1 && (!start.2.is_empty() || before);
            return Ok((Pos { season: Some(a), episode: start.0 }, exact, start.2));
        };
        let d = last.disc.unwrap_or(1);
        let own = self.disc_titles(last);
        let mut season = self.season(last, own.as_ref().map_or(&[][..], |t| t.1.as_slice()))?;
        let length = season.length.or(length);
        season.discs.insert(d, (last.id, own.as_ref().and_then(|t| self.disc_summary(last, t, length))));
        let guess = guess_episodes(season.discs.values().filter_map(|(_, s)| s.map(|s| s.count)), 0);
        let (next, from, mut basis) = count_over_discs(d + 1, &season.discs, guess, start);
        // Seen from a disc of several seasons: the discs' season.
        for b in basis.iter_mut().filter(|b| b.seasons.is_none()) {
            (b.first_season, b.last_season, b.seasons) = (Some(a), Some(a), Some([a, a]));
        }
        Ok((Pos { season: Some(a), episode: next }, from != FirstEpisode::Guessed, basis))
    }

    /// Episode numbers on a series disc without a season (0.7.10): runs
    /// from each title set (see [`number_seasonless`]); with none set, the
    /// number set for the disc, else counted over the series' earlier discs
    /// without a season, if it has no discs with seasons (with them, such
    /// a disc holds pilots, extras or episodes of several seasons: it is
    /// numbered only from what is set). A disc of several seasons (0.7.12)
    /// is numbered so too, counted on from the discs of its first season
    /// and the earlier discs of the same seasons.
    fn seasonless_numbers(
        &self,
        v: &Video,
        raw: &[super::dvd::Title],
        roles: &[Role],
        set: &SetEpisodes,
        set_first: Option<i32>,
        length: Option<EpisodeLength>,
    ) -> anyhow::Result<SeasonlessNumbers> {
        let order = EpisodeOrder::from_details(self.details(v)?.as_ref());
        let episodes = || raw.iter().zip(roles).filter(|(_, r)| **r == Role::Episode).map(|(t, _)| t);
        let count: i32 = episodes().map(|t| span(set, t.id)).sum();
        let any_set = episodes().any(|t| set.get(&t.id).is_some_and(|s| s.episode > 0));
        let (start, from, basis) = if count == 0 {
            (None, None, Vec::new())
        } else if any_set {
            (None, Some(FirstEpisode::Set), Vec::new())
        } else if let Some(n) = set_first {
            (Some(first_pos(v, n, &order)), Some(FirstEpisode::Set), Vec::new())
        } else if let Some(a) = v.season {
            let start = self.after_season(v, a, length)?;
            let (p, from, basis) = self.seasonless_start(v, v.disc.unwrap_or(1), count, length, &order, start)?;
            (Some(p), Some(from), basis)
        } else if let Some(disc) = v.disc.filter(|_| !self.series_has_seasons(v).unwrap_or(true)) {
            let (p, from, basis) =
                self.seasonless_start(v, disc, count, length, &order, (order.nth(1), true, Vec::new()))?;
            (Some(p), Some(from), basis)
        } else {
            (None, None, Vec::new())
        };
        let pos = number_seasonless(raw, roles, set, start, v.season, &order);
        Ok(SeasonlessNumbers {
            first: pos.iter().flatten().next().map(|p| p.episode),
            from: from.filter(|_| pos.iter().any(Option::is_some)),
            basis,
            numbers: pos.iter().map(|p| (p.map(|p| p.episode), p.and_then(|p| p.season))).collect(),
        })
    }

    /// Whether another disc of `v`'s series has a season.
    fn series_has_seasons(&self, v: &Video) -> anyhow::Result<bool> {
        Ok(self.list(VideoSort::Title)?.iter().any(|o| o.series && o.season.is_some() && same_series(o, v)))
    }

    /// Where disc `disc` without a season (or of several) starts: counted
    /// from `start` over the earlier such discs (`own`: its episodes; discs
    /// of its kind first).
    fn seasonless_start(
        &self,
        v: &Video,
        disc: i32,
        own: i32,
        length: Option<EpisodeLength>,
        order: &EpisodeOrder,
        start: Start<Pos>,
    ) -> anyhow::Result<(Pos, FirstEpisode, Vec<DiscEpisodes>)> {
        let mut siblings = self.siblings(v)?;
        siblings.sort_by_key(|o| o.kind != v.kind);
        let mut discs = std::collections::BTreeMap::new();
        for o in &siblings {
            if let Some(d) = o.disc.filter(|d| (1..1000).contains(d) && *d != disc)
                && let std::collections::btree_map::Entry::Vacant(e) = discs.entry(d)
            {
                e.insert((o.id, self.disc_titles(o).and_then(|t| self.seasonless_disc(o, &t, length, order))));
            }
        }
        let guess = guess_episodes(discs.values().filter_map(|(_, s)| s.map(|s| s.0)), own);
        Ok(count_seasonless(disc.clamp(1, 999), &discs, guess, order, start))
    }

    /// What a disc without a season holds for the count of the later ones.
    fn seasonless_disc(
        &self,
        o: &Video,
        (source, raw): &DiscTitles,
        length: Option<EpisodeLength>,
        order: &EpisodeOrder,
    ) -> Option<SeasonlessDisc> {
        let mut roles = classify_titles(raw, true, *source != TitleSource::Playlists, length);
        let set = self.set_episodes(o).ok()?;
        apply_set_episodes(raw, &mut roles, &set);
        let eps: Vec<&super::dvd::Title> =
            raw.iter().zip(&roles).filter(|(_, r)| **r == Role::Episode).map(|(t, _)| t).collect();
        let count = eps.iter().map(|t| span(&set, t.id)).sum();
        let start = self.disc_settings(o).ok()?.0.map(|n| first_pos(o, n, order));
        let numbered = start.is_some() || eps.iter().any(|t| set.get(&t.id).is_some_and(|s| s.episode > 0));
        let last = numbered
            .then(|| last_seasonless(raw, &set, &number_seasonless(raw, &roles, &set, start, o.season, order), order))
            .flatten();
        Some((count, last))
    }

    /// Read the titles of the series discs not read yet (for numbering the
    /// episodes over the discs of a season). Blocking; a few sectors each.
    pub fn read_series_titles(&self) -> anyhow::Result<usize> {
        let mut read = 0;
        for v in self.list(VideoSort::Title)?.iter().filter(|v| v.series && v.kind != Kind::File) {
            if !self.titles_cached(v) && self.disc_titles(v).is_some() {
                read += 1;
            }
        }
        Ok(read)
    }

    /// The titles of a disc with their roles, episode numbers and state,
    /// and the series order if its guide numbers seasons otherwise.
    pub fn titles(&self, v: &Video) -> anyhow::Result<Titles> {
        let mut t = self.numbered_titles(v)?;
        if v.series && v.season.is_some() {
            t.series_order = self.series_order(v)?;
        }
        Ok(t)
    }

    /// The series order of `v`'s series (see [`SeriesOrder`]), kept while
    /// nothing changed.
    fn series_order(&self, v: &Video) -> anyhow::Result<Option<SeriesOrder>> {
        let Some(d) = self.details(v)?.filter(|d| d["source"] != "file") else { return Ok(None) };
        let fetched = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            d.to_string().hash(&mut h);
            h.finish() as i64
        };
        let changes: i64 = self.db.conn().query_row("SELECT total_changes()", [], |r| r.get(0))?;
        let key = Self::key(v);
        if let Some((c, f, o)) = self.series_orders.lock().unwrap().get(&key)
            && (*c, *f) == (changes, fetched)
        {
            return Ok(o.clone());
        }
        let order = self.lay_out_series(v, &d)?;
        let mut cache = self.series_orders.lock().unwrap();
        if cache.len() > 32 {
            cache.clear();
        }
        cache.insert(key, (changes, fetched, order.clone()));
        Ok(order)
    }

    /// Lay the guide's episodes over the seasons of the series' discs, if
    /// none of their seasons is one of the guide's.
    fn lay_out_series(&self, v: &Video, d: &Value) -> anyhow::Result<Option<SeriesOrder>> {
        let eps = guide_in_order(d);
        let guide_seasons: BTreeSet<i32> = eps.iter().filter_map(|e| e["season"].as_i64()).map(|s| s as i32).collect();
        let discs: Vec<Video> = self
            .list(VideoSort::Title)?
            .into_iter()
            .filter(|o| o.series && o.season.is_some() && same_series(o, v))
            .collect();
        let seasons: BTreeSet<i32> =
            discs.iter().flat_map(|o| o.season.map(|s| s..=o.last_season.unwrap_or(s)).into_iter().flatten()).collect();
        let (Some(&g0), Some(&g1), Some(&first)) = (guide_seasons.first(), guide_seasons.last(), seasons.first())
        else {
            return Ok(None);
        };
        if !seasons.is_disjoint(&guide_seasons) {
            return Ok(None);
        }
        let (mut laid, mut exact, mut next) = (Vec::new(), true, 1);
        for s in first..=*seasons.last().unwrap() {
            if !seasons.contains(&s) {
                break;
            }
            let Some((end, ok)) = self.season_end(v, s, &discs)? else { break };
            laid.push([s, next, next + end - 1]);
            exact &= ok;
            next += end;
        }
        Ok(Some(SeriesOrder { seasons: laid, exact, guide: eps.len() as i32, guide_seasons: [g0, g1] }))
    }

    /// The last episode number of season `s` on the discs (and whether it
    /// was counted or set): the highest of its episodes on the discs of
    /// several seasons that hold it and on its own discs. A season only on
    /// discs of several seasons whose episodes all count as an earlier one
    /// (nothing set: without the guide's seasons the count stays in the
    /// first) holds none of its own: 0. `None`: no disc holds the season.
    fn season_end(&self, v: &Video, s: i32, discs: &[Video]) -> anyhow::Result<Option<(i32, bool)>> {
        let covers =
            |o: &&Video| o.last_season.is_some() && o.season.is_some_and(|f| f <= s) && o.last_season >= Some(s);
        let (mut end, mut exact, mut found) = (0, true, false);
        for m in discs.iter().filter(covers) {
            found = true;
            let t = self.numbered_titles(m)?;
            let last = t
                .titles
                .iter()
                .filter(|t| t.role == Role::Episode && t.season.or(m.season) == Some(s))
                .filter_map(|t| t.last_episode.or(t.episode))
                .max();
            if let Some(l) = last {
                end = end.max(l);
                exact &= t.first_episode_from != Some(FirstEpisode::Guessed);
            }
        }
        if discs.iter().any(|o| o.season == Some(s) && o.last_season.is_none()) {
            found = true;
            let (p, ok, _) = self.after_season(v, s, None)?;
            if p.episode - 1 > end {
                (end, exact) = (p.episode - 1, exact && ok);
            }
        }
        Ok(found.then_some((end, exact)))
    }

    /// The titles of a disc with their roles, episode numbers and state.
    fn numbered_titles(&self, v: &Video) -> anyhow::Result<Titles> {
        let raw = self.disc_titles(v);
        let known = raw.is_some();
        let playlists = raw.as_ref().is_some_and(|r| r.0 == TitleSource::Playlists);
        let raw = raw.map(|r| r.1).unwrap_or_default();
        let lengths: Vec<_> = raw.iter().map(|t| t.length_ms).collect();
        // The other discs of the season: how long its episodes are.
        let season = if v.series && known { Some(self.season(v, &raw)?) } else { None };
        let episode_length = season.as_ref().and_then(|s| s.length);
        let mut roles = classify_titles(&raw, v.series, !playlists, episode_length);
        let key = Self::skey(v);
        let state: HashMap<i64, TitleState> = {
            let conn = self.db.conn();
            let mut q = conn.prepare("SELECT title, resume_ms, watched FROM title_state WHERE key = ?1")?;
            q.query_map([&key], |r| Ok((r.get(0)?, (r.get(1)?, r.get::<_, i64>(2)? != 0))))?
                .collect::<rusqlite::Result<_>>()?
        };
        let (set_first, set_main) = self.disc_settings(v)?;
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
        let count = season_count(&raw, &roles, &set_episodes);
        // Where the season starts after a disc of several seasons (0.7.12).
        let offset_cell = std::cell::OnceCell::new();
        let offset = || -> anyhow::Result<Start<i32>> {
            if let Some(o) = offset_cell.get() {
                return Ok(Clone::clone(o));
            }
            let o = match v.season {
                Some(s) if v.series => self.season_offset(v, s)?,
                _ => (1, true, Vec::new()),
            };
            Ok(offset_cell.get_or_init(|| o).clone())
        };
        // Without a season, or of several (0.7.12): runs over seasons.
        let seasonless = if v.series && (v.season.is_none() || v.last_season.is_some()) {
            Some(self.seasonless_numbers(v, &raw, &roles, &set_episodes, set_first, episode_length)?)
        } else {
            None
        };
        let (first, from, basis) = if let Some(n) = &seasonless {
            (n.first, n.from, n.basis.clone())
        } else if !v.series || count == 0 {
            (None, None, Vec::new())
        } else if let Some(n) = set_start(&raw, &roles, &set_episodes).or(set_first) {
            // The first title with a number set (the episodes before it
            // count up to it), else the number set for the disc.
            (Some(n), Some(FirstEpisode::Set), Vec::new())
        } else if let Some(season) = &season {
            let (n, from, basis) = self.season_start(v, count, season, offset()?);
            (Some(n), Some(from), basis)
        } else {
            (None, None, Vec::new())
        };
        // Episodes of the season on the discs in the library, against the
        // guide (with those on a disc of several seasons before them).
        let season_count = match season.as_ref().and_then(|s| s.guide_episodes.map(|g| (s, g))) {
            Some((s, guide)) if seasonless.is_none() => {
                let known: Vec<i32> = s.discs.values().filter_map(|(_, d)| d.map(|d| d.count)).collect();
                Some(SeasonCount {
                    guide,
                    discs: known.len() as i32 + 1,
                    episodes: count + known.iter().sum::<i32>() + offset()?.0 - 1,
                })
            }
            _ => None,
        };
        let numbers = match seasonless {
            Some(n) => n.numbers,
            None => number_titles(&raw, &roles, &set_episodes, first),
        };
        let mut names = self.title_names(v)?;
        let titles = raw
            .iter()
            .zip(&roles)
            .zip(numbers)
            .map(|((t, role), (episode, season))| {
                let (resume_ms, watched) = state.get(&t.id).copied().unwrap_or((None, false));
                TitleInfo {
                    id: t.id,
                    length_ms: t.length_ms,
                    chapters: t.chapters,
                    role: *role,
                    episode,
                    season,
                    last_episode: episode
                        .map(|e| e + span(&set_episodes, t.id) - 1)
                        .filter(|l| Some(*l) != episode && *role == Role::Episode),
                    name: names.remove(&t.id),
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
            episode_basis: basis,
            main_title,
            main_title_set: set_main.is_some(),
            main_ambiguous,
            playlists,
            episodes_set: !set_episodes.is_empty(),
            episode_length,
            season_count,
            series_order: None,
        })
    }

    /// Details looked up online (Wikidata/Wikipedia, by IMDb ID; see
    /// `lookup`).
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

    /// The poster: an image next to the video, else one looked up.
    pub fn poster(&self, v: &Video) -> Option<(Vec<u8>, std::time::SystemTime)> {
        let local: Option<String> = self
            .db
            .conn()
            .query_row("SELECT local_poster FROM videos WHERE id = ?1", [v.id], |r| r.get(0))
            .ok()
            .flatten();
        let file = local.map(|p| self.root.join(p)).or_else(|| self.meta.video_poster(&Self::key(v)))?;
        let md = std::fs::metadata(&file).ok()?;
        Some((std::fs::read(&file).ok()?, md.modified().unwrap_or(UNIX_EPOCH)))
    }

    /// Store a poster looked up online (JPEG or PNG).
    pub fn set_poster(&self, v: &Video, data: &[u8]) -> anyhow::Result<()> {
        self.meta.set_video_poster(&Self::key(v), data)
    }

    // ---- metadata files (0.6.11) ----

    /// What the metadata file of a video holds: its fields, the details
    /// looked up online, the episode of each title (numbers only where
    /// they are not guessed) and the main title chosen for a film disc.
    pub fn metadata_file(&self, v: &Video) -> anyhow::Result<MetaFile> {
        let details = self.details(v)?;
        let d = |k: &str| details.as_ref().and_then(|d| d.get(k));
        let mut f = MetaFile {
            format: super::metafile::FORMAT,
            kind: Some(if v.series { "series" } else { "film" }.into()),
            title: Some(v.title.clone()),
            original_title: v.original_title.clone(),
            year: v.year,
            imdb: v.imdb.clone().or_else(|| d("imdb")?.as_str().filter(|i| is_imdb(i)).map(str::to_string)),
            tvmaze: d("tvmaze").and_then(Value::as_i64),
            season: v.season,
            last_season: v.last_season,
            disc: v.disc,
            plot: v.plot.clone(),
            details: details.as_ref().and_then(super::metafile::details_table),
            titles: Vec::new(),
        };
        if v.kind == Kind::File {
            return Ok(f);
        }
        let episode_info = |season: Option<i32>, number: i32| {
            d("episodes")?
                .as_array()?
                .iter()
                .find(|e| e["season"].as_i64() == season.map(i64::from) && e["number"].as_i64() == Some(number as i64))
        };
        let text = |e: Option<&Value>, k: &str| e.and_then(|e| e[k].as_str()).map(str::to_string);
        if v.series {
            let t = self.titles(v)?;
            let guessed = t.first_episode_from == Some(FirstEpisode::Guessed);
            // A guide that numbers seasons otherwise: by the series order.
            let in_order = details.as_ref().map(guide_in_order).unwrap_or_default();
            let episode_info = |season: Option<i32>, n: i32| match &t.series_order {
                Some(o) => in_order.get(o.place(season?, n)? - 1).copied(),
                None => episode_info(season, n),
            };
            for ti in t.titles {
                // An episode of another season is set; on a disc without a
                // season or of several, every number has a season: guessed
                // ones are left out all the same.
                let other_season = ti.season.is_some() && v.season.is_some() && v.last_season.is_none();
                let episode = ti.episode.filter(|_| ti.role == Role::Episode && (!guessed || other_season));
                let info = episode.and_then(|n| episode_info(ti.season.or(v.season), n));
                f.titles.push(FileTitle {
                    id: Some(ti.id),
                    length_ms: ti.length_ms,
                    role: serde_json::to_value(ti.role).ok().and_then(|r| r.as_str().map(str::to_string)),
                    episode,
                    season: ti.season,
                    episode_count: ti.last_episode.zip(episode).map(|(l, e)| l - e + 1),
                    title_name: ti.name.clone(),
                    name: text(info, "name"),
                    airdate: text(info, "airdate"),
                    summary: text(info, "summary"),
                });
            }
        } else {
            // A film disc: the main title chosen, and titles named.
            let main = self.disc_settings(v)?.1;
            let mut names = self.title_names(v)?;
            let raw = self.raw_titles(v).unwrap_or_default();
            let ids: std::collections::BTreeSet<i64> = main.into_iter().chain(names.keys().copied()).collect();
            for id in ids {
                f.titles.push(FileTitle {
                    id: Some(id),
                    length_ms: raw.iter().find(|t| t.id == id).and_then(|t| t.length_ms),
                    role: (Some(id) == main).then(|| "main".into()),
                    title_name: names.remove(&id),
                    ..Default::default()
                });
            }
        }
        Ok(f)
    }

    /// Take in a metadata file read by the scan (the video's own fields are
    /// in already): episode numbers and the main title where none were set
    /// on the player, details where none were looked up (or where they came
    /// from such files too, which then add their episodes).
    fn import_file(&self, rel: &str, f: &MetaFile) -> anyhow::Result<()> {
        let id: Option<i64> =
            self.db.conn().query_row("SELECT id FROM videos WHERE path = ?1", [rel], |r| r.get(0)).optional()?;
        let Some(v) = id.map(|id| self.get(id)).transpose()?.flatten() else { return Ok(()) };
        if v.kind != Kind::File && !f.titles.is_empty() {
            let t = self.titles(&v)?;
            let disc: Vec<(i64, Option<u64>)> = t.titles.iter().map(|t| (t.id, t.length_ms)).collect();
            let auto_episode = |id: i64| t.titles.iter().any(|t| t.id == id && t.role == Role::Episode);
            let (first, main) = self.disc_settings(&v)?;
            if v.series && first.is_none() && !t.episodes_set {
                let mut taken = 0;
                for ft in &f.titles {
                    let Some(id) = super::metafile::match_title(ft, &disc) else { continue };
                    let n = match (ft.role.as_deref(), ft.episode) {
                        (Some("episode") | None, Some(n)) if n > 0 => n,
                        (Some("episode"), _) | (None, _) => continue,
                        _ if auto_episode(id) => 0,
                        _ => continue,
                    };
                    let count = ft.episode_count.filter(|c| (1..=20).contains(c)).unwrap_or(1);
                    self.set_title_episodes(&v, id, Some(n), ft.season.or(v.season), count)?;
                    taken += 1;
                }
                if taken > 0 {
                    tracing::info!("video library: {rel}: {taken} episode numbers from its metadata file");
                }
            }
            // Names given to titles, where none were given on the player.
            let named = self.title_names(&v)?;
            if named.is_empty() {
                for ft in f.titles.iter().filter(|t| t.title_name.is_some()) {
                    if let Some(id) = super::metafile::match_title(ft, &disc) {
                        self.set_title_name(&v, id, ft.title_name.as_deref())?;
                    }
                }
            }
            if !v.series && main.is_none() {
                let chosen = f.titles.iter().find(|t| t.role.as_deref() == Some("main"));
                if let Some(id) = chosen.and_then(|t| super::metafile::match_title(t, &disc)) {
                    self.set_main_title(&v, Some(id))?;
                }
            }
        }
        // Details: only where nothing was looked up online.
        let key = Self::key(&v);
        let stored = self.meta.video_details(&key)?;
        if stored.as_ref().is_some_and(|d| d["source"] != "file") {
            return Ok(());
        }
        let mut d = stored.and_then(|d| d.as_object().cloned()).unwrap_or_default();
        let mut changed = false;
        for (k, val) in f.details_json() {
            if d.get(&k) != Some(&val) {
                d.insert(k, val);
                changed = true;
            }
        }
        let mut episodes: Vec<Value> = d.get("episodes").and_then(|e| e.as_array().cloned()).unwrap_or_default();
        for t in &f.titles {
            let (Some(n), Some(season)) = (t.episode.filter(|n| *n > 0), t.season.or(f.season)) else { continue };
            if t.name.is_none() && t.summary.is_none() && t.airdate.is_none() {
                continue;
            }
            let mut e = serde_json::json!({"season": season, "number": n});
            for (k, val) in [("name", &t.name), ("summary", &t.summary), ("airdate", &t.airdate)] {
                if let Some(val) = val {
                    e[k] = val.clone().into();
                }
            }
            match episodes.iter_mut().find(|x| x["season"] == season && x["number"] == n) {
                Some(x) if *x == e => {}
                Some(x) => {
                    *x = e;
                    changed = true;
                }
                None => {
                    episodes.push(e);
                    changed = true;
                }
            }
        }
        if !changed {
            return Ok(());
        }
        episodes.sort_by_key(|e| (e["season"].as_i64(), e["number"].as_i64()));
        d.insert("episodes".into(), episodes.into());
        d.insert("source".into(), "file".into());
        if let Some(imdb) = f.imdb.as_ref().filter(|i| is_imdb(i)) {
            d.insert("imdb".into(), imdb.clone().into());
        }
        if let Some(id) = f.tvmaze {
            d.insert("tvmaze".into(), id.into());
        }
        d.remove("fetched");
        self.meta.set_video_details(&key, &Value::Object(d))
    }

    /// Write the metadata files of all videos (or of one) into the
    /// metadata folder's `export/`, mirroring the library: `ABC.iso` →
    /// `export/ABC.prmp.toml`. Files that did not change are left alone;
    /// exporting all removes files of videos no longer in the library.
    pub fn export_files(&self, only: Option<i64>) -> anyhow::Result<ExportReport> {
        let dir = self.meta.export_dir();
        let videos = match only {
            Some(id) => vec![self.get(id)?.ok_or_else(|| anyhow::anyhow!("no such video"))?],
            None => self.list(VideoSort::Title)?,
        };
        let mut report = ExportReport {
            folder: dir.display().to_string(),
            library: self.root.display().to_string(),
            ..Default::default()
        };
        let mut keep = std::collections::HashSet::new();
        for v in &videos {
            let file = Path::new(&v.path).with_extension("").display().to_string() + super::metafile::SUFFIX;
            keep.insert(dir.join(&file));
            let text = match self.metadata_file(v) {
                Ok(f) => f.render(),
                Err(e) => {
                    report.failed.push(ExportFailure { video: v.path.clone(), error: e.to_string() });
                    continue;
                }
            };
            let target = dir.join(&file);
            if std::fs::read_to_string(&target).ok().as_deref() == Some(text.as_str()) {
                report.unchanged += 1;
            } else if let Err(e) = crate::metadata::write(&target, text.as_bytes()) {
                report.failed.push(ExportFailure { video: v.path.clone(), error: e.to_string() });
                continue;
            } else {
                report.written += 1;
            }
            // The .nfo this file replaces (prmp's own file needs nothing done).
            let nfo = v.nfo.clone().filter(|n| !n.to_ascii_lowercase().ends_with(super::metafile::SUFFIX));
            report.files.push(ExportedFile { id: v.id, video: v.path.clone(), file, nfo });
        }
        if only.is_none() {
            report.removed = remove_stale(&dir, &dir, &keep);
        }
        Ok(report)
    }
}

/// Remove `.prmp.toml` files under `dir` not in `keep` (and folders left
/// empty); returns how many.
fn remove_stale(dir: &Path, root: &Path, keep: &std::collections::HashSet<PathBuf>) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    let mut n = 0;
    for e in rd.flatten() {
        let p = e.path();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            n += remove_stale(&p, root, keep);
            if p != root {
                let _ = std::fs::remove_dir(&p);
            }
        } else if p.to_string_lossy().ends_with(super::metafile::SUFFIX) && !keep.contains(&p) {
            n += std::fs::remove_file(&p).is_ok() as usize;
        }
    }
    n
}

/// What an export of metadata files did.
#[derive(Debug, Default, Serialize)]
pub struct ExportReport {
    /// The export folder (absolute).
    pub folder: String,
    /// The video library (absolute), where the files belong.
    pub library: String,
    pub written: usize,
    pub unchanged: usize,
    pub removed: usize,
    pub files: Vec<ExportedFile>,
    pub failed: Vec<ExportFailure>,
}

#[derive(Debug, Serialize)]
pub struct ExportedFile {
    pub id: i64,
    /// The video, relative to the library.
    pub video: String,
    /// The metadata file, relative to the export folder (and, copied
    /// there, to the library).
    pub file: String,
    /// The `.nfo` it replaces (relative to the library).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nfo: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ExportFailure {
    pub video: String,
    pub error: String,
}

/// The videos below `dir`, and the folders that could not be read.
fn walk(dir: &Path, out: &mut Vec<PathBuf>, unread: &mut Vec<PathBuf>) {
    let rd = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(e) => {
            tracing::warn!("cannot read {}: {e}", dir.display());
            unread.push(dir.to_path_buf());
            return;
        }
    };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            walk(&p, out, unread);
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
        // A disc of several seasons: a <season> for each (0.7.12).
        let n = parse_nfo("<tvshow><season>6</season><season>5</season><disc>2</disc></tvshow>").unwrap();
        assert_eq!((n.season, n.last_season, n.disc), (Some(5), Some(6), Some(2)));
        assert_eq!(parse_nfo("<tvshow><season>5</season></tvshow>").unwrap().last_season, None);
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
        let v = lib.list(VideoSort::Title).unwrap().remove(0);
        assert_eq!(v.imdb, None);
        lib.set_resume(&v, Some(StoppedAt { ms: 60_000, ..Default::default() })).unwrap();
        lib.set_title_episode(&v, 2, Some(5), None).unwrap();
        lib.set_title_name(&v, 3, Some("Making of")).unwrap();
        lib.set_details(&v, &serde_json::json!({"label": "Alien"})).unwrap();
        // Kodi's movie.nfo in the film's folder, with a <video> root.
        std::fs::write(
            r.join("Alien/MOVIE.NFO"),
            "<video><title>Alien</title><uniqueid type=\"imdb\">tt0078748</uniqueid></video>",
        )
        .unwrap();
        lib.scan().unwrap();
        let v = lib.list(VideoSort::Title).unwrap().remove(0);
        assert_eq!(v.imdb.as_deref(), Some("tt0078748"));
        assert_eq!(v.resume_ms, Some(60_000));
        assert_eq!(lib.title_names(&v).unwrap()[&3], "Making of");
        let c = lib.db.conn();
        let n: i64 = c
            .query_row("SELECT episode FROM title_episode WHERE key = ?1", [VideoLibrary::skey(&v)], |r| r.get(0))
            .unwrap();
        drop(c);
        assert_eq!(n, 5);
        assert!(lib.details(&v).unwrap().is_some());
    }

    #[test]
    fn copies_keep_their_own_state() {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let r = root.path();
        let nfo = "<movie><title>Alien</title><uniqueid type=\"imdb\">tt0078748</uniqueid></movie>";
        for name in ["Alien", "Alien (Director's Cut)", "Alien DVD"] {
            std::fs::write(r.join(format!("{name}.mkv")), b"x").unwrap();
            std::fs::write(r.join(format!("{name}.nfo")), nfo).unwrap();
        }
        let lib = VideoLibrary::open(r, state.path(), test_meta(state.path())).unwrap();
        lib.scan().unwrap();
        let by_path = |p: &str| lib.list(VideoSort::Title).unwrap().into_iter().find(|v| v.path == p).unwrap();
        let (a, b) = (by_path("Alien.mkv"), by_path("Alien (Director's Cut).mkv"));
        assert_eq!(a.imdb, b.imdb);
        assert_ne!(a.state_key, b.state_key);
        lib.set_resume(&a, Some(StoppedAt { ms: 60_000, ..Default::default() })).unwrap();
        lib.set_resume(&by_path("Alien DVD.mkv"), None).unwrap();
        assert_eq!(by_path("Alien.mkv").resume_ms, Some(60_000));
        assert_eq!(by_path("Alien (Director's Cut).mkv").resume_ms, None);
        assert!(!by_path("Alien (Director's Cut).mkv").watched);
        assert!(by_path("Alien DVD.mkv").watched);
        // Details and the poster are the film's: shared.
        lib.set_details(&a, &serde_json::json!({"label": "Alien"})).unwrap();
        assert!(by_path("Alien (Director's Cut).mkv").has_details);

        // Renamed: the state goes along.
        std::fs::rename(r.join("Alien.mkv"), r.join("Alien 1979.mkv")).unwrap();
        std::fs::rename(r.join("Alien.nfo"), r.join("Alien 1979.nfo")).unwrap();
        lib.scan().unwrap();
        assert_eq!(by_path("Alien 1979.mkv").resume_ms, Some(60_000));
        assert_eq!(by_path("Alien (Director's Cut).mkv").resume_ms, None);
        assert!(by_path("Alien DVD.mkv").watched);

        // A library from before 0.7.9: all three shared the IMDb ID's state.
        {
            let conn = lib.db.conn();
            conn.execute("UPDATE videos SET skey = 'tt0078748'", []).unwrap();
            conn.execute("DELETE FROM video_state", []).unwrap();
            conn.execute(
                "INSERT INTO video_state(key, resume_ms, watched, updated) VALUES('tt0078748', 5000, 0, 1)",
                [],
            )
            .unwrap();
        }
        lib.scan().unwrap();
        let all = lib.list(VideoSort::Title).unwrap();
        let keys: HashSet<&str> = all.iter().map(|v| v.state_key.as_str()).collect();
        assert_eq!(keys.len(), 3);
        // The first indexed keeps the position; the others start afresh.
        let first = all.iter().min_by_key(|v| v.id).unwrap();
        assert_eq!(first.state_key, "tt0078748");
        assert_eq!(all.iter().filter(|v| v.resume_ms == Some(5000)).count(), 1);
        assert_eq!(first.resume_ms, Some(5000));
        assert_eq!(base_state_key("tt0078748#3"), "tt0078748");
        assert_eq!(base_state_key("path:Film #2a.mkv"), "path:Film #2a.mkv");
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
        let v = lib.list(VideoSort::Title).unwrap().remove(0);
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
        let v = lib.list(VideoSort::Title).unwrap().remove(0);
        assert_eq!(v.nfo_problem.as_deref(), Some("no IMDb ID in the .nfo file"));
    }

    #[test]
    fn names() {
        let sd = |n: &str| season_disc_from_name(Path::new(n)).map(|n| (n.season, n.disc));
        assert_eq!(sd("/v/StarTrekVoyager-S2D3-tt0112178.iso"), Some((2, 3)));
        assert_eq!(sd("Show s02 d01.iso"), Some((2, 1)));
        assert_eq!(sd("Show_S1_D12.iso"), Some((1, 12)));
        assert_eq!(sd("Disc S2D3x.iso"), None);
        // Episodes of two seasons on one disc (0.7.12).
        let mixed = |n: &str| season_disc_from_name(Path::new(n));
        assert_eq!(mixed("Show-S5+6D2.iso"), Some(NameSeason { season: 5, last: Some(6), disc: 2 }));
        assert_eq!(mixed("Show s05+06 d01.iso"), Some(NameSeason { season: 5, last: Some(6), disc: 1 }));
        assert_eq!(mixed("Show-S5D3.iso"), Some(NameSeason { season: 5, last: None, disc: 3 }));
        assert_eq!(mixed("Show-S6+5D1.iso"), None);
        assert_eq!(series_from_name(Path::new("/v/Star_Trek-S5+6D2.iso")).as_deref(), Some("Star Trek"));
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
        let all = lib.list(VideoSort::Title).unwrap();
        let titles: Vec<_> = all.iter().map(|v| v.title.as_str()).collect();
        assert_eq!(titles, ["Das Boot", "clip", "Other Film"]);
        let boot = &all[0];
        assert_eq!((boot.kind, boot.year, boot.imdb.as_deref()), (Kind::Dvd, Some(1981), Some("tt0082096")));
        let other = &all[2];
        assert_eq!((other.kind, other.year, other.has_poster), (Kind::Bluray, Some(2010), true));
        assert!(!boot.has_poster && !boot.has_details);

        // Unchanged files are skipped; a changed .nfo is re-read.
        assert_eq!(lib.scan().unwrap().updated, 0);
        // The folder gone (a disk not mounted): an error, and nothing lost.
        let away = root.path().with_extension("away");
        std::fs::rename(r, &away).unwrap();
        assert!(lib.scan().unwrap_err().to_string().contains("does not exist"));
        // The same with an empty folder where the disk would be.
        std::fs::create_dir(r).unwrap();
        assert!(lib.scan().unwrap_err().to_string().contains("is empty (mounted?)"));
        assert_eq!(lib.list(VideoSort::Title).unwrap().len(), 3);
        std::fs::remove_dir(r).unwrap();
        std::fs::rename(&away, r).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(r.join("Boot.nfo"), NFO.replace("Das Boot", "Das Boot (Director's Cut)")).unwrap();
        assert_eq!(lib.scan().unwrap().updated, 1);
        let boot = lib.get(boot.id).unwrap().unwrap();
        assert_eq!(boot.title, "Das Boot (Director's Cut)");

        lib.set_resume(&boot, Some(StoppedAt { ms: 61_000, title: Some(2), length_ms: Some(90_000) })).unwrap();
        lib.set_details(&boot, &serde_json::json!({"directors": ["Wolfgang Petersen"]})).unwrap();
        lib.set_poster(&boot, &[0xff, 0xd8, 0xff, 0xe0]).unwrap();
        assert!(lib.set_poster(&boot, b"GIF89a").is_err());
        let boot = lib.get(boot.id).unwrap().unwrap();
        assert_eq!(
            (boot.resume_ms, boot.resume_title, boot.resume_length_ms, boot.has_details, boot.has_poster),
            (Some(61_000), Some(2), Some(90_000), true, true)
        );
        assert_eq!(lib.details(&boot).unwrap().unwrap()["directors"][0], "Wolfgang Petersen");
        lib.set_resume(&boot, None).unwrap();
        let boot = lib.get(boot.id).unwrap().unwrap();
        assert!(boot.watched && boot.resume_ms.is_none() && boot.resume_length_ms.is_none());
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
        let all = lib.list(VideoSort::Title).unwrap();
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
        lib.set_resume(d3, Some(StoppedAt { ms: 90_000, title: Some(2), length_ms: None })).unwrap();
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
        let v = lib.list(VideoSort::Title).unwrap().remove(0);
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
            let c = lib.db.conn();
            c.execute(
                "INSERT INTO disc_titles(path, size, mtime, json) VALUES(?1, ?2, ?3, ?4)",
                params![v.path, md.len() as i64, mtime(&md), old],
            )
            .unwrap();
        }
        lib.set_title_resume(&v, 2, None).unwrap();
        lib.set_title_resume(&v, 5, None).unwrap();
        lib.set_resume(&v, Some(StoppedAt { ms: 60_000, title: Some(3), length_ms: None })).unwrap();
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
        lib.set_title_episode(&v, 800, Some(13), None).unwrap();
        let got: Vec<_> = lib.titles(&v).unwrap().titles.iter().map(|t| t.episode).collect();
        assert_eq!(got, [None, Some(9), Some(10), Some(11), Some(12), Some(13)]);
        lib.set_title_episode(&v, 3, Some(0), None).unwrap();
        lib.set_title_episode(&v, 800, Some(15), None).unwrap();
        lib.set_title_episode(&v, 2, Some(13), None).unwrap();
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

    /// A DVD of a series: `episodes` titles of about 44 minutes (all of
    /// different lengths) and a trailer.
    fn series_dvd(episodes: usize) -> Vec<u8> {
        let times: Vec<[u8; 4]> =
            (0..episodes).map(|k| [0x00, 0x44, 0x10 + k as u8, 0x40]).chain([[0x00, 0x02, 0x00, 0x40]]).collect();
        let lists: Vec<Vec<u16>> = (1..=times.len() as u16).map(|i| vec![i]).collect();
        let refs: Vec<&[u16]> = lists.iter().map(|l| l.as_slice()).collect();
        crate::video::dvd::test_image(&refs, &times)
    }

    fn by_disc(lib: &VideoLibrary, disc: i32) -> Video {
        lib.list(VideoSort::Title).unwrap().into_iter().find(|v| v.disc == Some(disc)).unwrap()
    }

    /// Disc, first and last episode, and how they were found.
    type Basis = Vec<(i32, i32, i32, FirstEpisode)>;

    fn first(lib: &VideoLibrary, disc: i32) -> (Option<i32>, Option<FirstEpisode>, Basis) {
        let t = lib.titles(&by_disc(lib, disc)).unwrap();
        let basis = t.episode_basis.iter().map(|b| (b.disc, b.first, b.last, b.from)).collect();
        (t.first_episode, t.first_episode_from, basis)
    }

    #[test]
    fn numbering_across_discs() {
        use FirstEpisode::*;
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let r = root.path();
        // Named by the file only: the discs belong together by the name
        // before season and disc. Disc 4 is missing.
        for (disc, episodes) in [(1, 3), (2, 4), (3, 2), (5, 3)] {
            std::fs::write(r.join(format!("Some_Show - S1D{disc}.iso")), series_dvd(episodes)).unwrap();
        }
        let lib = VideoLibrary::open(r, state.path(), test_meta(state.path())).unwrap();
        lib.scan().unwrap();
        assert!(lib.list(VideoSort::Title).unwrap().iter().all(|v| v.title == "Some Show" && v.series));
        assert_eq!(lib.read_series_titles().unwrap(), 4);
        assert_eq!(lib.read_series_titles().unwrap(), 0);
        assert_eq!(first(&lib, 1), (Some(1), Some(Counted), vec![]));
        assert_eq!(first(&lib, 2), (Some(4), Some(Counted), vec![(1, 1, 3, Counted)]));
        assert_eq!(first(&lib, 3), (Some(8), Some(Counted), vec![(1, 1, 3, Counted), (2, 4, 7, Counted)]));
        // Disc 4 is assumed to hold the average of the others (3).
        let t = lib.titles(&by_disc(&lib, 5)).unwrap();
        assert_eq!((t.first_episode, t.first_episode_from), (Some(13), Some(Guessed)));
        assert_eq!(
            t.episode_basis[3],
            DiscEpisodes {
                disc: 4,
                video: None,
                episodes: 3,
                first: 10,
                last: 12,
                first_season: None,
                last_season: None,
                from: Guessed,
                seasons: None,
            }
        );
        assert_eq!(t.episodes().iter().map(|e| e.episode).collect::<Vec<_>>(), [Some(13), Some(14), Some(15)]);

        // Numbers set on disc 2 (its second episode is 11): the later discs
        // count on from its last episode.
        lib.set_title_episode(&by_disc(&lib, 2), 1, Some(11), None).unwrap();
        assert_eq!(first(&lib, 2).0, Some(10));
        assert_eq!(first(&lib, 3), (Some(14), Some(Counted), vec![(2, 10, 13, Set)]));
        assert_eq!(first(&lib, 5).2, [(2, 10, 13, Set), (3, 14, 15, Counted), (4, 16, 18, Guessed)]);

        // An episode of another season on disc 3: not counted for season 1.
        let d3 = by_disc(&lib, 3);
        lib.set_title_episode(&d3, 0, Some(5), Some(2)).unwrap();
        let t = lib.titles(&d3).unwrap();
        let got: Vec<_> = t.titles.iter().map(|t| (t.id, t.role, t.episode, t.season)).collect();
        assert_eq!(
            got,
            [(0, Role::Episode, Some(5), Some(2)), (1, Role::Episode, Some(14), None), (2, Role::Extra, None, None)]
        );
        assert_eq!(t.episodes().iter().map(|e| e.id).collect::<Vec<_>>(), [1, 0]);
        assert_eq!(first(&lib, 5).2[1], (3, 14, 14, Counted));
        // The disc's own season is stored as no season.
        lib.set_title_episode(&d3, 0, Some(13), Some(1)).unwrap();
        assert_eq!(lib.titles(&d3).unwrap().titles[0].season, None);
        lib.set_title_episode(&d3, 0, None, None).unwrap();

        // With disc 4 in the library everything is counted.
        std::fs::write(r.join("Some_Show - S1D4.iso"), series_dvd(4)).unwrap();
        lib.scan().unwrap();
        assert_eq!(
            first(&lib, 5),
            (Some(20), Some(Counted), vec![(2, 10, 13, Set), (3, 14, 15, Counted), (4, 16, 19, Counted)])
        );
        // A first number set for disc 3 anchors the count as well.
        lib.set_first_episode(&by_disc(&lib, 3), Some(30)).unwrap();
        assert_eq!(first(&lib, 3), (Some(30), Some(Set), vec![]));
        assert_eq!(first(&lib, 5), (Some(36), Some(Counted), vec![(3, 30, 31, Set), (4, 32, 35, Counted)]));
    }

    #[test]
    fn numbering_without_season() {
        use FirstEpisode::*;
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let r = root.path();
        // A series' discs with a disc number but no season.
        for (disc, episodes) in [(1, 3), (2, 2), (3, 4)] {
            std::fs::write(r.join(format!("Show D{disc}.iso")), series_dvd(episodes)).unwrap();
            std::fs::write(
                r.join(format!("Show D{disc}.nfo")),
                format!("<tvshow><title>Show</title><uniqueid type=\"imdb\">tt0000009</uniqueid><disc>{disc}</disc></tvshow>"),
            )
            .unwrap();
        }
        let lib = VideoLibrary::open(r, state.path(), test_meta(state.path())).unwrap();
        lib.scan().unwrap();
        assert!(lib.list(VideoSort::Title).unwrap().iter().all(|v| v.series && v.season.is_none()));
        lib.read_series_titles().unwrap();
        // (episode, season) of each episode title, in disc order.
        let numbers = |disc: i32| -> Vec<(Option<i32>, Option<i32>)> {
            let t = lib.titles(&by_disc(&lib, disc)).unwrap();
            t.titles.iter().filter(|t| t.role == Role::Episode).map(|t| (t.episode, t.season)).collect()
        };
        let seasons = |disc: i32| -> Vec<(i32, Option<i32>, i32, Option<i32>)> {
            let t = lib.titles(&by_disc(&lib, disc)).unwrap();
            t.episode_basis.iter().map(|b| (b.first, b.first_season, b.last, b.last_season)).collect()
        };

        // No guide: counted over the discs, without seasons.
        assert_eq!(numbers(1), [(Some(1), None), (Some(2), None), (Some(3), None)]);
        assert_eq!(first(&lib, 2), (Some(4), Some(Counted), vec![(1, 1, 3, Counted)]));
        assert_eq!(numbers(3)[0], (Some(6), None));

        // With the guide (season 1: 4 episodes, season 2: 5), the count goes
        // over the season's end.
        let eps: Vec<serde_json::Value> = [(1, 4), (2, 5)]
            .iter()
            .flat_map(|&(s, n)| (1..=n).map(move |e| serde_json::json!({"season": s, "number": e})))
            .collect();
        lib.set_details(&by_disc(&lib, 1), &serde_json::json!({"label": "Show", "episodes": eps})).unwrap();
        assert_eq!(numbers(1), [(Some(1), Some(1)), (Some(2), Some(1)), (Some(3), Some(1))]);
        assert_eq!(numbers(2), [(Some(4), Some(1)), (Some(1), Some(2))]);
        assert_eq!(seasons(2), [(1, Some(1), 3, Some(1))]);
        assert_eq!(numbers(3), [(Some(2), Some(2)), (Some(3), Some(2)), (Some(4), Some(2)), (Some(5), Some(2))]);
        assert_eq!(seasons(3), [(1, Some(1), 3, Some(1)), (4, Some(1), 1, Some(2))]);

        // A title set on disc 2 (an episode beyond the guide): the title
        // before it counts back, disc 3 counts on from it.
        lib.set_title_episode(&by_disc(&lib, 2), 1, Some(7), Some(3)).unwrap();
        assert_eq!(numbers(2), [(Some(6), Some(3)), (Some(7), Some(3))]);
        assert_eq!(first(&lib, 2).1, Some(Set));
        assert_eq!(numbers(3), [(Some(8), Some(3)), (Some(9), Some(3)), (Some(10), Some(3)), (Some(11), Some(3))]);
        assert_eq!(first(&lib, 3).2, [(2, 7, 7, Set)]);

        // Two titles set on disc 3: each starts a run; before the first,
        // back over the season's start.
        let d3 = by_disc(&lib, 3);
        lib.set_title_episode(&d3, 2, Some(1), Some(2)).unwrap();
        assert_eq!(numbers(3), [(Some(3), Some(1)), (Some(4), Some(1)), (Some(1), Some(2)), (Some(2), Some(2))]);
        lib.set_title_episode(&d3, 3, Some(1), Some(0)).unwrap();
        assert_eq!(numbers(3)[3], (Some(1), Some(0)));
        // A number without a season: a run without a season.
        lib.set_title_episode(&d3, 0, Some(1), None).unwrap();
        assert_eq!(numbers(3)[..2], [(Some(1), None), (Some(2), None)]);
        for t in 0..4 {
            lib.set_title_episode(&d3, t, None, None).unwrap();
        }

        // Next to discs with seasons, a disc without one (pilots, extras,
        // several seasons) is numbered only from what is set on it.
        std::fs::write(r.join("Show S1D1.iso"), series_dvd(3)).unwrap();
        std::fs::write(
            r.join("Show S1D1.nfo"),
            "<tvshow><title>Show</title><uniqueid type=\"imdb\">tt0000009</uniqueid><season>1</season><disc>1</disc></tvshow>",
        )
        .unwrap();
        lib.scan().unwrap();
        let seasonless = |disc: i32| -> Video {
            lib.list(VideoSort::Title)
                .unwrap()
                .into_iter()
                .find(|v| v.disc == Some(disc) && v.season.is_none())
                .unwrap()
        };
        let t = lib.titles(&seasonless(1)).unwrap();
        assert!(t.titles.iter().filter(|t| t.role == Role::Episode).all(|t| t.episode.is_none()));
        assert_eq!((t.first_episode, t.first_episode_from), (None, None));
        let t = lib.titles(&seasonless(2)).unwrap();
        assert_eq!(
            t.titles.iter().filter(|t| t.role == Role::Episode).map(|t| t.episode).collect::<Vec<_>>(),
            [Some(6), Some(7)]
        );
    }

    #[test]
    fn numbering_over_several_seasons() {
        use FirstEpisode::*;
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let r = root.path();
        // Season 5 alone on two discs, then a disc of seasons 5 and 6, then
        // season 6 alone: named S5D1, S5D2, S5+6D1, S6D1.
        for (name, episodes) in [("S5D1", 3), ("S5D2", 3), ("S5+6D1", 4), ("S6D1", 3)] {
            std::fs::write(r.join(format!("Show-{name}.iso")), series_dvd(episodes)).unwrap();
            std::fs::write(
                r.join(format!("Show-{name}.nfo")),
                "<tvshow><title>Show</title><uniqueid type=\"imdb\">tt0000010</uniqueid></tvshow>",
            )
            .unwrap();
        }
        let lib = VideoLibrary::open(r, state.path(), test_meta(state.path())).unwrap();
        lib.scan().unwrap();
        lib.read_series_titles().unwrap();
        let disc = |season: i32, last: Option<i32>| -> Video {
            lib.list(VideoSort::Title)
                .unwrap()
                .into_iter()
                .find(|v| v.season == Some(season) && v.last_season == last)
                .unwrap()
        };
        let mixed = disc(5, Some(6));
        assert_eq!((mixed.disc, mixed.series), (Some(1), true));
        assert_ne!(VideoLibrary::skey(&mixed), VideoLibrary::skey(&disc(5, None)));
        let numbers = |v: &Video| -> Vec<(Option<i32>, Option<i32>)> {
            let t = lib.titles(v).unwrap();
            t.titles.iter().filter(|t| t.role == Role::Episode).map(|t| (t.episode, t.season)).collect()
        };
        let basis = |v: &Video| -> Vec<(i32, i32, i32, FirstEpisode)> {
            let t = lib.titles(v).unwrap();
            t.episode_basis.iter().map(|b| (b.disc, b.first, b.last, b.from)).collect()
        };

        // No guide: on from season 5's discs, within season 5; season 6
        // then starts at 1.
        assert_eq!(numbers(&mixed), [(Some(7), Some(5)), (Some(8), Some(5)), (Some(9), Some(5)), (Some(10), Some(5))]);
        assert_eq!(basis(&mixed), [(1, 1, 3, Counted), (2, 4, 6, Counted)]);
        assert_eq!(lib.titles(&mixed).unwrap().episode_basis[1].seasons, Some([5, 5]));
        let s6 = disc(6, None);
        assert_eq!(numbers(&s6)[0], (Some(1), None));

        // With the guide (season 5: 8 episodes, season 6: 6), the disc goes
        // over the season's end, and season 6's disc counts on after it.
        let eps: Vec<serde_json::Value> = [(5, 8), (6, 6)]
            .iter()
            .flat_map(|&(s, n)| (1..=n).map(move |e| serde_json::json!({"season": s, "number": e})))
            .collect();
        lib.set_details(&mixed, &serde_json::json!({"label": "Show", "episodes": eps})).unwrap();
        assert_eq!(numbers(&mixed), [(Some(7), Some(5)), (Some(8), Some(5)), (Some(1), Some(6)), (Some(2), Some(6))]);
        let t = lib.titles(&s6).unwrap();
        assert_eq!((t.first_episode, t.first_episode_from), (Some(3), Some(Counted)));
        assert_eq!(basis(&s6), [(1, 7, 2, Counted)]);
        assert_eq!(t.episode_basis[0].first_season, Some(5));
        assert_eq!(t.episode_basis[0].last_season, Some(6));
        assert_eq!(t.episode_basis[0].seasons, Some([5, 6]));
        assert_eq!(t.season_count, Some(SeasonCount { guide: 6, discs: 1, episodes: 5 }));

        // A number set on the mixed disc without a season is of season 5;
        // the titles before count back, season 6 follows.
        lib.set_title_episode(&mixed, 1, Some(6), Some(5)).unwrap();
        assert_eq!(numbers(&mixed), [(Some(5), Some(5)), (Some(6), Some(5)), (Some(7), Some(5)), (Some(8), Some(5))]);
        assert_eq!(lib.titles(&s6).unwrap().first_episode, Some(1));
        lib.set_title_episode(&mixed, 2, Some(1), Some(6)).unwrap();
        assert_eq!(numbers(&mixed)[2..], [(Some(1), Some(6)), (Some(2), Some(6))]);
        let t = lib.titles(&s6).unwrap();
        assert_eq!((t.first_episode, t.first_episode_from, basis(&s6)), (Some(3), Some(Counted), vec![(1, 5, 2, Set)]));
        // A first number for the whole disc: of season 5.
        lib.set_title_episode(&mixed, 1, None, None).unwrap();
        lib.set_title_episode(&mixed, 2, None, None).unwrap();
        lib.set_first_episode(&mixed, Some(8)).unwrap();
        assert_eq!(numbers(&mixed), [(Some(8), Some(5)), (Some(1), Some(6)), (Some(2), Some(6)), (Some(3), Some(6))]);
        assert_eq!(lib.titles(&s6).unwrap().first_episode, Some(4));

        // A second disc of seasons 5 and 6 counts on from the first; season
        // 6 alone after the last of them.
        std::fs::write(r.join("Show-S5+6D2.iso"), series_dvd(2)).unwrap();
        std::fs::write(
            r.join("Show-S5+6D2.nfo"),
            "<tvshow><title>Show</title><uniqueid type=\"imdb\">tt0000010</uniqueid></tvshow>",
        )
        .unwrap();
        lib.scan().unwrap();
        lib.read_series_titles().unwrap();
        let d2 = lib
            .list(VideoSort::Title)
            .unwrap()
            .into_iter()
            .find(|v| v.last_season == Some(6) && v.disc == Some(2))
            .unwrap();
        assert_eq!(numbers(&d2), [(Some(4), Some(6)), (Some(5), Some(6))]);
        assert_eq!(basis(&d2), [(1, 3, 3, Set)]);
        assert_eq!(lib.titles(&s6).unwrap().first_episode, Some(6));
        assert_eq!(basis(&s6), [(2, 4, 5, Counted)]);
    }

    #[test]
    fn series_order_over_seasons_by_year() {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let r = root.path();
        // Season 0 with both pilots, then seasons 1 and 2; the guide
        // numbers its seasons by year (1968: 1, 1971: 4, 1972: 3, 1973: 2).
        for (name, episodes) in [("S0D1", 2), ("S1D1", 3), ("S1D2", 2), ("S2D1", 3)] {
            std::fs::write(r.join(format!("Show-{name}.iso")), series_dvd(episodes)).unwrap();
            std::fs::write(
                r.join(format!("Show-{name}.nfo")),
                "<tvshow><title>Show</title><uniqueid type=\"imdb\">tt0000011</uniqueid></tvshow>",
            )
            .unwrap();
        }
        let lib = VideoLibrary::open(r, state.path(), test_meta(state.path())).unwrap();
        lib.scan().unwrap();
        lib.read_series_titles().unwrap();
        let disc = |season: i32, d: i32| -> Video {
            lib.list(VideoSort::Title)
                .unwrap()
                .into_iter()
                .find(|v| v.season == Some(season) && v.disc == Some(d))
                .unwrap()
        };
        assert_eq!(lib.titles(&disc(1, 1)).unwrap().series_order, None);
        let eps: Vec<serde_json::Value> = [(1968, 1), (1971, 4), (1972, 3), (1973, 2)]
            .iter()
            .flat_map(|&(s, n)| {
                (1..=n).map(move |e| serde_json::json!({"season": s, "number": e, "name": format!("{s}/{e}")}))
            })
            .collect();
        lib.set_details(&disc(0, 1), &serde_json::json!({"label": "Show", "episodes": eps})).unwrap();
        let order = lib.titles(&disc(1, 2)).unwrap().series_order.unwrap();
        assert_eq!(
            order,
            SeriesOrder {
                seasons: vec![[0, 1, 2], [1, 3, 7], [2, 8, 10]],
                exact: true,
                guide: 10,
                guide_seasons: [1968, 1973]
            }
        );
        // The export names the episodes by it: season 1's first is the
        // guide's third (the first of 1971 after its pilot).
        let f = lib.metadata_file(&disc(1, 1)).unwrap();
        let names: Vec<_> = f.titles.iter().filter_map(|t| t.name.as_deref()).collect();
        assert_eq!(names, ["1971/2", "1971/3", "1971/4"]);

        // A number set changes the layout; a missing season ends it.
        lib.set_title_episode(&disc(1, 2), 1, Some(7), None).unwrap();
        let order = lib.titles(&disc(2, 1)).unwrap().series_order.unwrap();
        assert_eq!(order.seasons, [[0, 1, 2], [1, 3, 9], [2, 10, 12]]);
        std::fs::remove_file(r.join("Show-S1D1.iso")).unwrap();
        std::fs::remove_file(r.join("Show-S1D2.iso")).unwrap();
        lib.scan().unwrap();
        assert_eq!(lib.titles(&disc(2, 1)).unwrap().series_order.unwrap().seasons, [[0, 1, 2]]);

        // A guide with the discs' seasons: no series order.
        let eps: Vec<serde_json::Value> = (1..=3).map(|e| serde_json::json!({"season": 2, "number": e})).collect();
        lib.set_details(&disc(0, 1), &serde_json::json!({"label": "Show", "episodes": eps})).unwrap();
        assert_eq!(lib.titles(&disc(2, 1)).unwrap().series_order, None);
    }

    #[test]
    fn series_order_over_discs_of_several_seasons() {
        use FirstEpisode::*;
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let r = root.path();
        // Seasons 2 and 3 only on two discs of both (as some boxes have
        // them), the guide's seasons by year.
        for (name, episodes) in [("S0D1", 2), ("S1D1", 3), ("S2+3D1", 2), ("S2+3D2", 3), ("S4D1", 2)] {
            std::fs::write(r.join(format!("Show-{name}.iso")), series_dvd(episodes)).unwrap();
            std::fs::write(
                r.join(format!("Show-{name}.nfo")),
                "<tvshow><title>Show</title><uniqueid type=\"imdb\">tt0000012</uniqueid></tvshow>",
            )
            .unwrap();
        }
        let lib = VideoLibrary::open(r, state.path(), test_meta(state.path())).unwrap();
        lib.scan().unwrap();
        lib.read_series_titles().unwrap();
        let disc = |season: i32, d: i32| -> Video {
            lib.list(VideoSort::Title)
                .unwrap()
                .into_iter()
                .find(|v| v.season == Some(season) && v.disc == Some(d))
                .unwrap()
        };
        let eps: Vec<serde_json::Value> = [(1968, 2), (1971, 4), (1972, 4), (1973, 2)]
            .iter()
            .flat_map(|&(s, n)| (1..=n).map(move |e| serde_json::json!({"season": s, "number": e})))
            .collect();
        lib.set_details(&disc(0, 1), &serde_json::json!({"label": "Show", "episodes": eps})).unwrap();
        // The discs of seasons 2 and 3 count on after season 1 (exactly:
        // its disc is there), all in season 2 without a season 3 set.
        let t = lib.titles(&disc(2, 1)).unwrap();
        assert_eq!((t.first_episode, t.first_episode_from), (Some(1), Some(Counted)));
        let order = |d: Video| lib.titles(&d).unwrap().series_order.unwrap();
        let o = order(disc(4, 1));
        assert_eq!(o.seasons, [[0, 1, 2], [1, 3, 5], [2, 6, 10], [3, 11, 10], [4, 11, 12]]);
        assert!(o.exact);
        // Season 3 set to start on the second disc: both get their share.
        lib.set_title_episode(&disc(2, 2), 0, Some(1), Some(3)).unwrap();
        assert_eq!(order(disc(4, 1)).seasons, [[0, 1, 2], [1, 3, 5], [2, 6, 7], [3, 8, 10], [4, 11, 12]]);
    }

    #[test]
    fn episode_order() {
        let o = EpisodeOrder(vec![(1, 1), (1, 2), (2, 1), (2, 2)]);
        let p = |s: i32, e: i32| Pos { season: Some(s), episode: e };
        assert_eq!(o.fwd(p(1, 2), 1), p(2, 1));
        assert_eq!(o.fwd(p(2, 1), 3), p(2, 4));
        assert_eq!(o.back(p(2, 1), 2), Some(p(1, 1)));
        assert_eq!(o.back(p(1, 1), 1), None);
        assert_eq!(o.fwd(p(5, 3), 2), p(5, 5));
        assert_eq!(o.back(p(5, 1), 1), None);
        assert_eq!(o.nth(3), p(2, 1));
        assert_eq!(EpisodeOrder::default().nth(3), Pos { season: None, episode: 3 });
    }

    /// A Blu-ray of a series: episodes and extras of these lengths (in
    /// seconds), each a playlist of its own clip, and "play all" of the
    /// episodes.
    fn series_bluray(episodes: &[u32], extras: &[u32]) -> Vec<u8> {
        let names: Vec<String> = (1..=episodes.len() + extras.len()).map(|i| format!("{i:05}")).collect();
        let clip = |i: usize, secs: u32| (names[i].as_str(), 0, secs * 45_000);
        let mut lists: Vec<crate::video::bluray::image::List> =
            vec![(0, episodes.iter().enumerate().map(|(i, s)| clip(i, *s)).collect(), 0)];
        for (i, secs) in episodes.iter().chain(extras).enumerate() {
            lists.push((i as u32 + 1, vec![clip(i, *secs)], 0));
        }
        crate::video::bluray::image::bluray(&lists)
    }

    #[test]
    fn episode_length_over_the_season() {
        use crate::video::series::LengthFrom;
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let r = root.path();
        // Discs 1 and 2: four episodes of about 50 minutes. Disc 3: two
        // episodes and three extras of 22 to 24 minutes, which this disc
        // alone would take for episodes.
        std::fs::write(r.join("Trek - S1D1.iso"), series_bluray(&[3010, 3025, 2990, 3040], &[300])).unwrap();
        std::fs::write(r.join("Trek - S1D2.iso"), series_bluray(&[3000, 3030, 3015, 2995], &[])).unwrap();
        std::fs::write(r.join("Trek - S1D3.iso"), series_bluray(&[3020, 3005], &[1320, 1380, 1440])).unwrap();
        let lib = VideoLibrary::open(r, state.path(), test_meta(state.path())).unwrap();
        lib.scan().unwrap();
        let d3 = by_disc(&lib, 3);
        let (_, raw) = lib.disc_titles(&d3).unwrap();
        let alone: Vec<_> =
            classify_titles(&raw, true, false, None).into_iter().filter(|r| *r == Role::Episode).collect();
        assert_eq!(alone.len(), 5);
        let t = lib.titles(&d3).unwrap();
        let roles: Vec<_> = t.titles.iter().map(|t| (t.id, t.role, t.episode)).collect();
        assert_eq!(
            roles,
            [
                (0, Role::PlayAll, None),
                (1, Role::Episode, Some(9)),
                (2, Role::Episode, Some(10)),
                (3, Role::Extra, None),
                (4, Role::Extra, None),
                (5, Role::Extra, None),
            ]
        );
        let e = t.episode_length.unwrap();
        assert_eq!((e.typical_ms, e.from), (3_015_000, LengthFrom::Season));
        assert_eq!(t.season_count, None);

        // The episode guide (TVmaze: an hour per episode, 29 episodes).
        let episodes: Vec<Value> =
            (1..=29).map(|n| serde_json::json!({"season": 1, "number": n, "runtime_min": 60})).collect();
        lib.set_details(&d3, &serde_json::json!({ "episodes": episodes })).unwrap();
        let t = lib.titles(&d3).unwrap();
        assert_eq!(t.episode_length.unwrap().from, LengthFrom::Guide);
        assert_eq!(t.episode_length.unwrap().min_ms, 36 * 60_000);
        assert_eq!(t.season_count, Some(SeasonCount { guide: 29, discs: 3, episodes: 10 }));
        assert_eq!(t.episodes().len(), 2);

        // Titles cached by the reader of 0.6.11 (no segments) are read
        // again; numbers set per title stay.
        lib.set_title_episode(&d3, 4, Some(11), None).unwrap();
        let md = std::fs::metadata(r.join("Trek - S1D3.iso")).unwrap();
        let old: Vec<Value> = raw.iter().map(|t| serde_json::json!({"id": t.id, "length_ms": t.length_ms})).collect();
        let old = serde_json::json!({"v": 2, "source": "playlists", "reader": 1, "titles": old}).to_string();
        lib.db
            .conn()
            .execute(
                "UPDATE disc_titles SET json = ?2 WHERE path = ?1 AND size = ?3 AND mtime = ?4",
                params![d3.path, old, md.len() as i64, mtime(&md)],
            )
            .unwrap();
        assert!(!lib.titles_cached(&d3));
        assert!(lib.disc_titles(&d3).unwrap().1.iter().all(|t| !t.segments.is_empty()));
        assert!(lib.titles_cached(&d3));
        let got: Vec<_> = lib.titles(&d3).unwrap().titles.iter().map(|t| (t.id, t.episode)).collect();
        assert_eq!(got, [(0, None), (1, Some(9)), (2, Some(10)), (3, None), (4, Some(11)), (5, None)]);
    }

    #[test]
    fn title_episode_season_migrates() {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        {
            // The table as 0.6.9 created it.
            let c = Connection::open(state.path().join("videos.db")).unwrap();
            c.execute_batch(
                "CREATE TABLE title_episode(key TEXT NOT NULL, title INTEGER NOT NULL, episode INTEGER NOT NULL,
                   PRIMARY KEY(key, title));
                 INSERT INTO title_episode VALUES('tt1:s1:d2', 3, 7);",
            )
            .unwrap();
        }
        let lib = VideoLibrary::open(root.path(), state.path(), test_meta(state.path())).unwrap();
        let v = Video {
            imdb: Some("tt1".into()),
            season: Some(1),
            disc: Some(2),
            series: true,
            ..Video::for_stream("x", "p")
        };
        assert_eq!(lib.set_episodes(&v).unwrap()[&3], SetEpisode { episode: 7, season: None, count: 1 });
    }

    #[test]
    fn a_title_holds_two_episodes() {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let r = root.path();
        for (disc, episodes) in [(1, 3), (2, 2)] {
            std::fs::write(r.join(format!("Trek - S1D{disc}.iso")), series_dvd(episodes)).unwrap();
            std::fs::write(
                r.join(format!("Trek - S1D{disc}.nfo")),
                format!("<show><title>Trek</title><season>1</season><disc>{disc}</disc></show>"),
            )
            .unwrap();
        }
        let lib = VideoLibrary::open(r, state.path(), test_meta(state.path())).unwrap();
        lib.scan().unwrap();
        let (d1, d2) = (by_disc(&lib, 1), by_disc(&lib, 2));
        let numbers = |v: &Video| -> Vec<_> {
            lib.titles(v).unwrap().episodes().iter().map(|t| (t.id, t.episode, t.last_episode)).collect()
        };
        assert_eq!(numbers(&d1), [(0, Some(1), None), (1, Some(2), None), (2, Some(3), None)]);
        // The pilot, one title, is episodes 1 and 2 in the guide.
        lib.set_title_episodes(&d1, 0, Some(1), None, 2).unwrap();
        assert_eq!(numbers(&d1), [(0, Some(1), Some(2)), (1, Some(3), None), (2, Some(4), None)]);
        // The next disc counts on after it.
        assert_eq!(numbers(&d2), [(0, Some(5), None), (1, Some(6), None)]);
        // A number set on a later title counts the double episode too.
        lib.set_title_episode(&d1, 0, None, None).unwrap();
        lib.set_title_episodes(&d1, 0, Some(0), None, 2).unwrap();
        lib.set_title_episode(&d1, 0, None, None).unwrap();
        lib.set_title_episodes(&d1, 0, Some(1), None, 2).unwrap();
        lib.set_title_episode(&d1, 2, Some(4), None).unwrap();
        assert_eq!(numbers(&d1), [(0, Some(1), Some(2)), (1, Some(3), None), (2, Some(4), None)]);
        assert!(lib.set_title_episodes(&d1, 0, Some(1), None, 0).is_err());

        // Its name.
        lib.set_title_name(&d1, 0, Some("  Pilot ")).unwrap();
        let t = lib.titles(&d1).unwrap();
        assert_eq!(t.titles[0].name.as_deref(), Some("Pilot"));
        assert_eq!(t.titles[1].name, None);

        // Kept in the metadata file, and taken from it on a fresh install.
        lib.export_files(None).unwrap();
        let export = state.path().join("metadata/export");
        let text = std::fs::read_to_string(export.join("Trek - S1D1.prmp.toml")).unwrap();
        assert!(text.contains("episode = 1\nepisode_count = 2\ntitle_name = \"Pilot\"\n"), "{text}");
        std::fs::copy(export.join("Trek - S1D1.prmp.toml"), r.join("Trek - S1D1.prmp.toml")).unwrap();
        let state2 = tempfile::tempdir().unwrap();
        let lib2 = VideoLibrary::open(r, state2.path(), test_meta(state2.path())).unwrap();
        lib2.scan().unwrap();
        let d1 = by_disc(&lib2, 1);
        let t = lib2.titles(&d1).unwrap();
        assert_eq!((t.titles[0].episode, t.titles[0].last_episode), (Some(1), Some(2)));
        assert_eq!(t.titles[0].name.as_deref(), Some("Pilot"));

        // Named back to the guide's name.
        lib.set_title_name(&by_disc(&lib, 1), 0, Some("")).unwrap();
        assert_eq!(lib.titles(&by_disc(&lib, 1)).unwrap().titles[0].name, None);
    }

    #[test]
    fn metadata_files() {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let r = root.path();
        let show = |disc: i32| {
            format!(
                "<show><title>Trek</title><season>1</season><disc>{disc}</disc>\
                 <uniqueid type=\"imdb\">tt0060028</uniqueid></show>"
            )
        };
        std::fs::create_dir(r.join("Trek")).unwrap();
        for (disc, episodes) in [(1, 3), (2, 2)] {
            std::fs::write(r.join(format!("Trek/Trek-S1D{disc}.iso")), series_dvd(episodes)).unwrap();
            std::fs::write(r.join(format!("Trek/Trek-S1D{disc}.nfo")), show(disc)).unwrap();
        }
        std::fs::write(r.join("Boot.iso"), series_dvd(3)).unwrap();
        std::fs::write(r.join("Boot.nfo"), NFO).unwrap();
        std::fs::write(r.join("clip.mkv"), b"x").unwrap();
        let lib = VideoLibrary::open(r, state.path(), test_meta(state.path())).unwrap();
        lib.scan().unwrap();
        let d2 = by_disc(&lib, 2);
        // The episodes of disc 2 as the user set them: the first is an
        // extra, the trailer is episode 5.
        lib.set_title_episode(&d2, 0, Some(0), None).unwrap();
        lib.set_title_episode(&d2, 2, Some(5), None).unwrap();
        let details = serde_json::json!({"label": "Star Trek", "genres": ["science fiction"], "tvmaze": 490,
            "summary": "The crew of the Enterprise.\nIn space.",
            "episodes": [{"season": 1, "number": 4, "name": "The Naked Time", "summary": "A virus."},
                         {"season": 1, "number": 5, "name": "The Enemy Within"}]});
        lib.set_details(&d2, &details).unwrap();
        let boot = lib.list(VideoSort::Title).unwrap().into_iter().find(|v| v.title == "Das Boot").unwrap();
        lib.set_main_title(&boot, Some(2)).unwrap();
        let want: Vec<_> = lib.titles(&d2).unwrap().titles.iter().map(|t| (t.id, t.role, t.episode)).collect();
        assert_eq!(want, [(0, Role::Extra, None), (1, Role::Episode, Some(4)), (2, Role::Episode, Some(5))]);

        let report = lib.export_files(None).unwrap();
        assert_eq!((report.written, report.unchanged, report.failed.len()), (4, 0, 0));
        let export = state.path().join("metadata/export");
        let text = std::fs::read_to_string(export.join("Trek/Trek-S1D2.prmp.toml")).unwrap();
        let f = MetaFile::parse(&text).unwrap();
        assert_eq!(
            (f.kind.as_deref(), f.title.as_deref(), f.season, f.disc, f.tvmaze),
            (Some("series"), Some("Trek"), Some(1), Some(2), Some(490))
        );
        let eps: Vec<_> = f.titles.iter().map(|t| (t.id, t.role.as_deref(), t.episode, t.name.as_deref())).collect();
        assert_eq!(
            eps,
            [
                (Some(0), Some("extra"), None, None),
                (Some(1), Some("episode"), Some(4), Some("The Naked Time")),
                (Some(2), Some("episode"), Some(5), Some("The Enemy Within"))
            ]
        );
        assert!(text.contains("[details]\nlabel = \"Star Trek\"\n"), "{text}");
        let boot_file = MetaFile::parse(&std::fs::read_to_string(export.join("Boot.prmp.toml")).unwrap()).unwrap();
        assert_eq!(
            (boot_file.kind.as_deref(), boot_file.imdb.as_deref(), boot_file.titles.len()),
            (Some("film"), Some("tt0082096"), 1)
        );
        assert!(export.join("clip.prmp.toml").exists());
        let entry = report.files.iter().find(|f| f.video == "Trek/Trek-S1D2.iso").unwrap();
        assert_eq!(
            (entry.file.as_str(), entry.nfo.as_deref()),
            ("Trek/Trek-S1D2.prmp.toml", Some("Trek/Trek-S1D2.nfo"))
        );
        // Again: nothing changed; a stale file goes.
        std::fs::write(export.join("Gone.prmp.toml"), "format = 1").unwrap();
        let again = lib.export_files(None).unwrap();
        assert_eq!((again.written, again.unchanged, again.removed), (0, 4, 1));

        // A fresh install: the files next to the images (the .nfo files are
        // still there, but the metadata files win), a new state.
        for f in ["Trek/Trek-S1D1", "Trek/Trek-S1D2", "Boot"] {
            std::fs::copy(export.join(format!("{f}.prmp.toml")), r.join(format!("{f}.prmp.toml"))).unwrap();
        }
        std::fs::write(r.join("Trek/Trek-S1D1.nfo"), "<show><title>Other</title></show>").unwrap();
        let state2 = tempfile::tempdir().unwrap();
        let lib = VideoLibrary::open(r, state2.path(), test_meta(state2.path())).unwrap();
        lib.scan().unwrap();
        let d1 = by_disc(&lib, 1);
        assert_eq!(
            (d1.title.as_str(), d1.imdb.as_deref(), d1.nfo.as_deref()),
            ("Trek", Some("tt0060028"), Some("Trek/Trek-S1D1.prmp.toml"))
        );
        let d2 = by_disc(&lib, 2);
        let t = lib.titles(&d2).unwrap();
        assert_eq!(t.titles.iter().map(|t| (t.id, t.role, t.episode)).collect::<Vec<_>>(), want);
        assert_eq!(t.first_episode_from, Some(FirstEpisode::Set));
        let d = lib.details(&d2).unwrap().unwrap();
        assert_eq!(
            (d["source"].as_str(), d["label"].as_str(), d["tvmaze"].as_i64()),
            (Some("file"), Some("Star Trek"), Some(490))
        );
        assert_eq!(d["summary"], "The crew of the Enterprise.\nIn space.");
        assert_eq!(d["episodes"][1]["name"], "The Enemy Within");
        assert_eq!(d["episodes"].as_array().unwrap().len(), 2);
        let boot = lib.list(VideoSort::Title).unwrap().into_iter().find(|v| v.title == "Das Boot").unwrap();
        assert_eq!(lib.titles(&boot).unwrap().main_title, Some(2));
        // What was set on the player wins over the file at the next reading.
        lib.set_title_episode(&d2, 1, Some(40), None).unwrap();
        lib.reread_nfo().unwrap();
        lib.scan().unwrap();
        assert_eq!(lib.titles(&d2).unwrap().titles[1].episode, Some(40));
        // A broken file is reported.
        std::fs::write(r.join("Boot.prmp.toml"), "format = 1\ntitle = ").unwrap();
        lib.reread_nfo().unwrap();
        lib.scan().unwrap();
        let boot = lib.get(boot.id).unwrap().unwrap();
        assert!(
            boot.nfo_problem.as_deref().is_some_and(|p| p.starts_with("not a prmp metadata file")),
            "{:?}",
            boot.nfo_problem
        );
    }

    #[test]
    fn series_names_from_files() {
        let name = |p: &str| series_from_name(Path::new(p));
        assert_eq!(name("/v/Star_Trek-S2D3-tt0112178.iso").as_deref(), Some("Star Trek"));
        assert_eq!(name("/v/The.Wire.S01.D02.iso").as_deref(), Some("The Wire"));
        assert_eq!(name("/v/Lost (2004) s1 d2.iso").as_deref(), Some("Lost"));
        assert_eq!(name("/v/Lost/S1D2.iso").as_deref(), Some("Lost"));
        assert_eq!(name("/v/Lost.iso"), None);
    }
}
