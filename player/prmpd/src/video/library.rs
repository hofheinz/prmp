//! The video library: a separate folder of disc images (`.iso`, Blu-ray or
//! DVD) and video files, each optionally with a Kodi-style `.nfo` file next
//! to it (`<movie>` with `<title>`, `<plot>`, `<year>`, `<uniqueid
//! type="imdb">`). Indexed in `videos.db` in the state directory, together
//! with resume positions and the details and posters the app fetched.

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

pub const VIDEO_EXTENSIONS: &[&str] = &["iso", "mkv", "mp4", "m4v", "avi", "webm", "ts", "m2ts", "mov", "mpg"];
const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png"];
/// Largest poster the app may upload.
pub const MAX_POSTER: usize = 8 << 20;
/// Largest details document the app may upload.
pub const MAX_DETAILS: usize = 256 << 10;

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
}

/// Parse a Kodi movie `.nfo`. Kodi allows a URL after the XML; anything
/// after the closing root tag is ignored.
pub fn parse_nfo(text: &str) -> Option<Nfo> {
    let text = text.trim_start_matches('\u{feff}');
    let end = text.find("</movie>").map(|i| i + "</movie>".len()).unwrap_or(text.len());
    let doc = roxmltree::Document::parse(&text[..end]).ok()?;
    let root = doc.root_element();
    if !root.has_tag_name("movie") {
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
    Some(Nfo {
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
";

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn mtime(md: &std::fs::Metadata) -> i64 {
    md.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Key for state, details and posters: the IMDb ID if known (survives
/// renaming and re-ripping), else the path.
fn key_of(path: &str, imdb: Option<&str>) -> String {
    imdb.map(str::to_string).unwrap_or_else(|| format!("path:{path}"))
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
            let ext = abs.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            let kind = if ext == "iso" { disc_kind(abs) } else { Kind::File };
            let single = per_dir.get(abs.parent().unwrap_or(Path::new(""))).copied() == Some(1);
            let poster =
                local_poster(abs, single).and_then(|p| p.strip_prefix(&self.root).ok()?.to_str().map(str::to_string));
            tx.execute(
                "INSERT INTO videos(path, size, mtime, nfo_mtime, kind, title, sort_title, original_title, year, plot, imdb, local_poster, added)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                 ON CONFLICT(path) DO UPDATE SET size=?2, mtime=?3, nfo_mtime=?4, kind=?5, title=?6, sort_title=?7,
                   original_title=?8, year=?9, plot=?10, imdb=?11, local_poster=?12",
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
                    now()
                ],
            )?;
            if previous.is_some() { stats.updated += 1 } else { stats.added += 1 }
        }
        for gone in known.keys() {
            tx.execute("DELETE FROM videos WHERE path = ?1", [gone])?;
            stats.removed += 1;
        }
        stats.total = tx.query_row("SELECT count(*) FROM videos", [], |r| r.get::<_, i64>(0))? as usize;
        tx.commit()?;
        Ok(stats)
    }

    const SELECT: &'static str =
        "SELECT v.id, v.path, v.kind, v.title, v.original_title, v.year, v.plot, v.imdb, v.size, v.added,
            s.resume_ms, s.resume_title, coalesce(s.watched, 0), v.local_poster,
            (SELECT 1 FROM video_details d WHERE d.key = coalesce(v.imdb, 'path:' || v.path))
         FROM videos v LEFT JOIN video_state s ON s.key = coalesce(v.imdb, 'path:' || v.path)";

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
            path,
        })
    }

    /// All videos, by title (`sort = "title"`), newest first (`"added"`) or
    /// by year (`"year"`).
    pub fn list(&self, sort: &str) -> anyhow::Result<Vec<Video>> {
        let order = match sort {
            "added" => "v.added DESC, v.sort_title",
            "year" => "v.year DESC, v.sort_title",
            _ => "v.sort_title, v.year",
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
            params![Self::key(v), ms, title, watched, now()],
        )?;
        Ok(())
    }

    /// Forget the resume position and the watched mark.
    pub fn reset_state(&self, v: &Video) -> anyhow::Result<()> {
        self.conn.lock().unwrap().execute("DELETE FROM video_state WHERE key = ?1", [Self::key(v)])?;
        Ok(())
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
        assert!(parse_nfo("<tvshow><title>x</title></tvshow>").is_none());
        assert!(parse_nfo("not xml").is_none());
        let old = parse_nfo("<movie><title>Old</title><id>tt1234567</id></movie>").unwrap();
        assert_eq!(old.imdb.as_deref(), Some("tt1234567"));
        let bad = parse_nfo("<movie><uniqueid type=\"imdb\">12</uniqueid></movie>").unwrap();
        assert_eq!(bad.imdb, None);
    }

    #[test]
    fn names() {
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
}
