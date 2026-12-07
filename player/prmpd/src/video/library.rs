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

use super::series::{Role, classify};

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

pub const VIDEO_EXTENSIONS: &[&str] = &["iso", "mkv", "mp4", "m4v", "avi", "webm", "ts", "m2ts", "mov", "mpg"];
const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png"];
/// Largest poster the app may upload.
pub const MAX_POSTER: usize = 8 << 20;
/// Largest details document the app may upload (series carry episodes).
pub const MAX_DETAILS: usize = 768 << 10;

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

const NFO_ROOTS: &[&str] = &["movie", "show", "tvshow"];

/// Parse a Kodi movie `.nfo`, or a series one with season and disc. Kodi
/// allows a URL after the XML; anything after the closing root tag is
/// ignored.
pub fn parse_nfo(text: &str) -> Option<Nfo> {
    let text = text.trim_start_matches('\u{feff}');
    let end = NFO_ROOTS
        .iter()
        .filter_map(|r| text.find(&format!("</{r}>")).map(|i| i + r.len() + 3))
        .min()
        .unwrap_or(text.len());
    let doc = roxmltree::Document::parse(&text[..end]).ok()?;
    let root = doc.root_element();
    if !NFO_ROOTS.iter().any(|r| root.has_tag_name(*r)) {
        return None;
    }
    let child = |name: &str| {
        root.children()
            .find(|n| n.has_tag_name(name))
            .and_then(|n| n.text())
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
    };
    let is_imdb = |s: &str| s.len() >= 9 && s.starts_with("tt") && s[2..].bytes().all(|b| b.is_ascii_digit());
    let imdb = root
        .children()
        .filter(|n| n.has_tag_name("uniqueid"))
        .find(|n| n.attribute("type").is_some_and(|t| t.eq_ignore_ascii_case("imdb")))
        .and_then(|n| n.text())
        .map(|t| t.trim().to_string())
        .filter(|s| is_imdb(s))
        .or_else(|| child("imdbid").filter(|s| is_imdb(s)))
        .or_else(|| child("id").filter(|s| is_imdb(s)));
    let number = |name: &str| child(name).and_then(|s| s.parse::<i32>().ok()).filter(|n| (0..1000).contains(n));
    Some(Nfo {
        series: !root.has_tag_name("movie"),
        season: number("season"),
        disc: number("disc"),
        title: child("title"),
        original_title: child("originaltitle"),
        plot: child("plot").or_else(|| child("outline")),
        year: child("year")
            .and_then(|y| y.parse().ok())
            .or_else(|| child("premiered").and_then(|d| d.get(..4)?.parse().ok())),
        imdb,
    })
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
        }
    }
}

pub struct VideoLibrary {
    root: PathBuf,
    conn: Mutex<Connection>,
    posters: PathBuf,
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
";

/// Columns added after the first release: (table, column, type).
const ADDED_COLUMNS: &[(&str, &str, &str)] = &[
    ("videos", "series", "INTEGER NOT NULL DEFAULT 0"),
    ("videos", "season", "INTEGER"),
    ("videos", "disc", "INTEGER"),
    ("videos", "skey", "TEXT"),
    ("video_state", "first_episode", "INTEGER"),
    ("video_state", "main_title", "INTEGER"),
];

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
    if reread {
        // Series .nfo files were ignored before: read every .nfo again.
        conn.execute_batch("UPDATE videos SET nfo_mtime = -1")?;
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
}

impl Titles {
    /// Episode titles in order.
    pub fn episodes(&self) -> Vec<&TitleInfo> {
        self.titles.iter().filter(|t| t.role == Role::Episode).collect()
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
    pub fn open(root: impl Into<PathBuf>, state_dir: &Path) -> anyhow::Result<Self> {
        let conn = Connection::open(state_dir.join("videos.db"))?;
        conn.execute_batch("PRAGMA journal_mode=WAL;")?;
        conn.execute_batch(SCHEMA)?;
        migrate(&conn)?;
        let posters = state_dir.join("posters");
        std::fs::create_dir_all(&posters)?;
        Ok(VideoLibrary { root: root.into(), conn: Mutex::new(conn), posters })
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
            let nfo_path = abs.with_extension("nfo");
            let nfo_md = std::fs::metadata(&nfo_path).ok();
            let (size, mt, nfo_mt) = (md.len() as i64, mtime(&md), nfo_md.as_ref().map(mtime).unwrap_or(0));
            let previous = known.remove(rel);
            if previous == Some((size, mt, nfo_mt)) {
                continue;
            }
            let nfo = nfo_md
                .and_then(|_| std::fs::read(&nfo_path).ok())
                .and_then(|b| parse_nfo(&String::from_utf8_lossy(&b)));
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
            let single = per_dir.get(abs.parent().unwrap_or(Path::new(""))).copied() == Some(1);
            let poster =
                local_poster(abs, single).and_then(|p| p.strip_prefix(&self.root).ok()?.to_str().map(str::to_string));
            tx.execute(
                "INSERT INTO videos(path, size, mtime, nfo_mtime, kind, title, sort_title, original_title, year, plot, imdb,
                   local_poster, added, series, season, disc, skey)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
                 ON CONFLICT(path) DO UPDATE SET size=?2, mtime=?3, nfo_mtime=?4, kind=?5, title=?6, sort_title=?7,
                   original_title=?8, year=?9, plot=?10, imdb=?11, local_poster=?12, series=?14, season=?15, disc=?16,
                   skey=?17",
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
                    skey
                ],
            )?;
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
            (SELECT 1 FROM video_details d WHERE d.key = coalesce(v.imdb, 'path:' || v.path)),
            v.series, v.season, v.disc
         FROM videos v LEFT JOIN video_state s ON s.key = coalesce(v.skey, v.imdb, 'path:' || v.path)";

    fn row(&self, r: &rusqlite::Row) -> rusqlite::Result<Video> {
        let path: String = r.get(1)?;
        let imdb: Option<String> = r.get(7)?;
        let local: Option<String> = r.get(13)?;
        let has_poster = local.is_some() || self.poster_file(&key_of(&path, imdb.as_deref())).exists();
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
            has_details: r.get::<_, Option<i64>>(14)?.is_some(),
            series: r.get::<_, i64>(15)? != 0,
            season: r.get(16)?,
            disc: r.get(17)?,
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
        self.conn.lock().unwrap().execute(
            "INSERT INTO video_state(key, first_episode, updated) VALUES(?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET first_episode=?2, updated=?3",
            params![Self::skey(v), first, now()],
        )?;
        Ok(())
    }

    /// Set (or with `None` clear) the title played by default on a film disc.
    pub fn set_main_title(&self, v: &Video, title: Option<i64>) -> anyhow::Result<()> {
        anyhow::ensure!(title.is_none_or(|t| (0..10_000).contains(&t)), "title out of range");
        self.conn.lock().unwrap().execute(
            "INSERT INTO video_state(key, main_title, updated) VALUES(?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET main_title=?2, updated=?3",
            params![Self::skey(v), title, now()],
        )?;
        Ok(())
    }

    /// The titles of a disc as far as known: cached, or read from a DVD
    /// image now (fast: a few sectors).
    pub fn raw_titles(&self, v: &Video) -> Option<Vec<super::dvd::Title>> {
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
        if let Some(t) = cached.and_then(|j| serde_json::from_str::<Vec<TitleJson>>(&j).ok()) {
            return Some(t.into_iter().map(Into::into).collect());
        }
        if v.kind != Kind::Dvd {
            return None;
        }
        let t = super::dvd::read_titles(&abs)?;
        self.store_titles(v, &t);
        Some(t)
    }

    /// Keep the titles of a disc (read, or reported by mpv while playing).
    pub fn store_titles(&self, v: &Video, titles: &[super::dvd::Title]) {
        let Ok(md) = std::fs::metadata(self.absolute(v)) else { return };
        let json: Vec<TitleJson> = titles.iter().cloned().map(Into::into).collect();
        let Ok(text) = serde_json::to_string(&json) else { return };
        let _ = self.conn.lock().unwrap().execute(
            "INSERT OR REPLACE INTO disc_titles(path, size, mtime, json) VALUES(?1, ?2, ?3, ?4)",
            params![v.path, md.len() as i64, mtime(&md), text],
        );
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
        let t = self.raw_titles(v)?;
        let lengths: Vec<_> = t.iter().map(|t| t.length_ms).collect();
        Some(classify(&lengths, true).iter().filter(|r| **r == Role::Episode).count())
    }

    /// The titles of a disc with their roles, episode numbers and state.
    pub fn titles(&self, v: &Video) -> anyhow::Result<Titles> {
        let raw = self.raw_titles(v);
        let known = raw.is_some();
        let raw = raw.unwrap_or_default();
        let lengths: Vec<_> = raw.iter().map(|t| t.length_ms).collect();
        let mut roles = classify(&lengths, v.series);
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
        let count = roles.iter().filter(|r| **r == Role::Episode).count();
        let (first, from) = if !v.series || count == 0 {
            (None, None)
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
                    let e = next;
                    next = next.map(|n| n + 1);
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
        })
    }

    /// Details fetched by the app (from Wikidata/Wikipedia, by IMDb ID).
    pub fn details(&self, v: &Video) -> anyhow::Result<Option<Value>> {
        let conn = self.conn.lock().unwrap();
        let s: Option<(String, i64)> = conn
            .query_row("SELECT json, fetched FROM video_details WHERE key = ?1", [Self::key(v)], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        Ok(s.and_then(|(j, fetched)| {
            let mut v: Value = serde_json::from_str(&j).ok()?;
            v.as_object_mut()?.insert("fetched".into(), fetched.into());
            Some(v)
        }))
    }

    pub fn set_details(&self, v: &Video, details: &Value) -> anyhow::Result<()> {
        anyhow::ensure!(details.is_object(), "details must be a JSON object");
        let text = serde_json::to_string(details)?;
        anyhow::ensure!(text.len() <= MAX_DETAILS, "details too large");
        self.conn.lock().unwrap().execute(
            "INSERT OR REPLACE INTO video_details(key, json, fetched) VALUES(?1, ?2, ?3)",
            params![Self::key(v), text, now()],
        )?;
        Ok(())
    }

    /// Drop cached details and the fetched poster of one video.
    pub fn clear_details(&self, v: &Video) -> anyhow::Result<()> {
        let key = Self::key(v);
        self.conn.lock().unwrap().execute("DELETE FROM video_details WHERE key = ?1", [&key])?;
        let _ = std::fs::remove_file(self.poster_file(&key));
        Ok(())
    }

    fn poster_file(&self, key: &str) -> PathBuf {
        let name: String = key.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        let hash = &crate::auth::sha256_hex(key.as_bytes())[..12];
        self.posters.join(format!("{name:.40}-{hash}.img"))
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
        let file = local.map(|p| self.root.join(p)).unwrap_or_else(|| self.poster_file(&Self::key(v)));
        let md = std::fs::metadata(&file).ok()?;
        Some((std::fs::read(&file).ok()?, md.modified().unwrap_or(UNIX_EPOCH)))
    }

    /// Store a poster fetched by the app (JPEG or PNG).
    pub fn set_poster(&self, v: &Video, data: &[u8]) -> anyhow::Result<()> {
        anyhow::ensure!(data.len() <= MAX_POSTER, "poster too large");
        anyhow::ensure!(data.starts_with(&[0xff, 0xd8]) || data.starts_with(b"\x89PNG"), "poster must be JPEG or PNG");
        let file = self.poster_file(&Self::key(v));
        let tmp = file.with_extension("tmp");
        std::fs::write(&tmp, data)?;
        std::fs::rename(tmp, file)?;
        Ok(())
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
        assert!(parse_nfo("<episodedetails><title>x</title></episodedetails>").is_none());
        assert!(parse_nfo("not xml").is_none());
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

        let lib = VideoLibrary::open(r, state.path()).unwrap();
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
        let lib = VideoLibrary::open(r, state.path()).unwrap();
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
}
