//! Incremental library scanner.

use crate::db::{REBUILD_DERIVED, open_conn};
use crate::{Library, Result};
use prmp_ogg::Tags;
use rusqlite::{Connection, params};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::time::{Instant, UNIX_EPOCH};

/// Cover file names, in order of preference (case-insensitive).
const COVER_NAMES: &[&str] =
    &["cover.jpg", "cover.jpeg", "cover.png", "folder.jpg", "folder.png", "front.jpg", "front.png"];
const MAX_DEPTH: usize = 32;
const BATCH: usize = 500;

#[derive(Debug, Clone, Default, Serialize)]
pub struct ScanStats {
    pub files_seen: u64,
    pub added: u64,
    pub updated: u64,
    pub removed: u64,
    pub errors: u64,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanProgress {
    pub files_seen: u64,
    pub changed: u64,
}

struct Existing {
    id: i64,
    size: i64,
    mtime: i64,
}

/// FNV-1a 64-bit: a stable hash for album keys of untagged albums.
fn fnv1a(parts: &[&str]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for p in parts {
        for &b in p.as_bytes().iter().chain(std::iter::once(&0u8)) {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

fn parse_num_pair(v: Option<&str>) -> (Option<i64>, Option<i64>) {
    let Some(v) = v else { return (None, None) };
    let mut it = v.splitn(2, '/');
    let a = it.next().and_then(|s| s.trim().parse().ok());
    let b = it.next().and_then(|s| s.trim().parse().ok());
    (a, b)
}

/// ReplayGain-style "−6.5 dB" (reference −18 LUFS) as an R128 gain (−23 LUFS).
fn replaygain_as_r128(v: Option<&str>) -> Option<f32> {
    let v = v?.trim();
    let num = v.trim_end_matches(|c: char| c.is_alphabetic() || c.is_whitespace());
    num.parse::<f32>().ok().map(|g| g - 5.0)
}

fn non_empty(v: Option<&str>) -> Option<String> {
    v.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

fn mbid(v: Option<&str>) -> Option<String> {
    non_empty(v).map(|s| s.to_ascii_lowercase())
}

pub(crate) struct Parsed {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub artist_sort: Option<String>,
    pub album: Option<String>,
    pub albumartist: Option<String>,
    pub albumartist_sort: Option<String>,
    pub track: (Option<i64>, Option<i64>),
    pub disc: (Option<i64>, Option<i64>),
    pub date: Option<String>,
    pub original_date: Option<String>,
    pub genre: Option<String>,
    pub recording_mbid: Option<String>,
    pub release_track_mbid: Option<String>,
    pub release_mbid: Option<String>,
    pub release_group_mbid: Option<String>,
    pub artist_mbid: Option<String>,
    pub albumartist_mbid: Option<String>,
    pub track_gain: Option<f32>,
    pub album_gain: Option<f32>,
    pub has_picture: bool,
}

pub(crate) fn parse_tags(t: &Tags) -> Parsed {
    let (track_no, track_total_inline) = parse_num_pair(t.get("TRACKNUMBER"));
    let (disc_no, disc_total_inline) = parse_num_pair(t.get("DISCNUMBER"));
    let genres: Vec<&str> = t.get_all("GENRE").collect();
    Parsed {
        title: non_empty(t.get("TITLE")),
        artist: non_empty(t.get("ARTIST")),
        artist_sort: non_empty(t.get("ARTISTSORT")),
        album: non_empty(t.get("ALBUM")),
        albumartist: non_empty(t.get("ALBUMARTIST")),
        albumartist_sort: non_empty(t.get("ALBUMARTISTSORT")),
        track: (
            track_no,
            track_total_inline
                .or_else(|| t.get("TRACKTOTAL").or(t.get("TOTALTRACKS")).and_then(|v| v.trim().parse().ok())),
        ),
        disc: (
            disc_no,
            disc_total_inline
                .or_else(|| t.get("DISCTOTAL").or(t.get("TOTALDISCS")).and_then(|v| v.trim().parse().ok())),
        ),
        date: non_empty(t.get("DATE")),
        original_date: non_empty(t.get("ORIGINALDATE").or(t.get("ORIGINALYEAR"))),
        genre: if genres.is_empty() { None } else { Some(genres.join("; ")) },
        recording_mbid: mbid(t.get("MUSICBRAINZ_TRACKID")),
        release_track_mbid: mbid(t.get("MUSICBRAINZ_RELEASETRACKID")),
        release_mbid: mbid(t.get("MUSICBRAINZ_ALBUMID")),
        release_group_mbid: mbid(t.get("MUSICBRAINZ_RELEASEGROUPID")),
        artist_mbid: mbid(t.get("MUSICBRAINZ_ARTISTID")),
        albumartist_mbid: mbid(t.get("MUSICBRAINZ_ALBUMARTISTID")),
        track_gain: t.r128_db("R128_TRACK_GAIN").or_else(|| replaygain_as_r128(t.get("REPLAYGAIN_TRACK_GAIN"))),
        album_gain: t.r128_db("R128_ALBUM_GAIN").or_else(|| replaygain_as_r128(t.get("REPLAYGAIN_ALBUM_GAIN"))),
        has_picture: t.get("METADATA_BLOCK_PICTURE").is_some(),
    }
}

fn album_key(p: &Parsed, dir: &str) -> String {
    match &p.release_mbid {
        Some(m) => m.clone(),
        None => {
            let artist = p.albumartist.as_deref().or(p.artist.as_deref()).unwrap_or("");
            let album = p.album.as_deref().unwrap_or("");
            format!("h{:016x}", fnv1a(&[artist, album, dir]))
        }
    }
}

fn mtime_secs(md: &fs::Metadata) -> i64 {
    md.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn rel_string(root: &Path, p: &Path) -> Option<String> {
    p.strip_prefix(root).ok()?.to_str().map(str::to_string)
}

struct Scanner<'a> {
    root: &'a Path,
    conn: Connection,
    existing: HashMap<String, Existing>,
    seen: HashSet<String>,
    stats: ScanStats,
    in_batch: usize,
    progress: &'a (dyn Fn(ScanProgress) + Sync),
}

impl Scanner<'_> {
    fn begin_if_needed(&mut self) -> Result<()> {
        if self.in_batch == 0 {
            self.conn.execute_batch("BEGIN")?;
        }
        self.in_batch += 1;
        if self.in_batch >= BATCH {
            self.conn.execute_batch("COMMIT")?;
            self.in_batch = 0;
            (self.progress)(ScanProgress {
                files_seen: self.stats.files_seen,
                changed: self.stats.added + self.stats.updated,
            });
        }
        Ok(())
    }

    fn walk(&mut self, dir: &Path, depth: usize) -> Result<()> {
        if depth > MAX_DEPTH {
            return Ok(());
        }
        let entries = match fs::read_dir(dir) {
            Ok(e) => e,
            Err(e) => {
                tracing::warn!("cannot read {}: {e}", dir.display());
                self.stats.errors += 1;
                return Ok(());
            }
        };
        let mut subdirs = Vec::new();
        let mut files = Vec::new();
        let mut covers: Vec<(usize, String)> = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            let Ok(md) = fs::metadata(&path) else { continue };
            if md.is_dir() {
                subdirs.push(path);
            } else if md.is_file() {
                let lower = name.to_ascii_lowercase();
                if lower.ends_with(".opus") || lower.ends_with(".ogg") || lower.ends_with(".oga") {
                    files.push((path, md));
                } else if let Some(rank) = COVER_NAMES.iter().position(|c| *c == lower) {
                    covers.push((rank, name.to_string()));
                }
            }
        }
        covers.sort();
        if let Some(rel_dir) = rel_string(self.root, dir) {
            if !files.is_empty() {
                self.conn.execute(
                    "INSERT INTO dirs(dir, cover) VALUES(?1, ?2) ON CONFLICT(dir) DO UPDATE SET cover = excluded.cover",
                    params![rel_dir, covers.first().map(|c| c.1.clone())],
                )?;
            }
            for (path, md) in files {
                self.file(&path, &md, &rel_dir)?;
            }
        }
        subdirs.sort();
        for d in subdirs {
            self.walk(&d, depth + 1)?;
        }
        Ok(())
    }

    fn file(&mut self, path: &Path, md: &fs::Metadata, rel_dir: &str) -> Result<()> {
        let Some(rel) = rel_string(self.root, path) else { return Ok(()) };
        self.stats.files_seen += 1;
        let size = md.len() as i64;
        let mtime = mtime_secs(md);
        let existing_id = match self.existing.get(&rel) {
            Some(e) if e.size == size && e.mtime == mtime => {
                self.seen.insert(rel);
                return Ok(());
            }
            Some(e) => Some(e.id),
            None => None,
        };
        let info = match fs::File::open(path).map_err(prmp_ogg::opus::Error::from).and_then(prmp_ogg::probe) {
            Ok(i) => i,
            Err(e) => {
                tracing::debug!("skipping {}: {e}", path.display());
                self.stats.errors += 1;
                return Ok(());
            }
        };
        self.begin_if_needed()?;
        let p = parse_tags(&info.tags);
        let key = album_key(&p, rel_dir);
        let output_gain_db = info.head.output_gain as f64 / 256.0;
        let duration_ms = info.duration_ms().map(|d| d as i64);
        let id: i64 = self.conn.query_row(
            "INSERT INTO tracks(path, dir, size, mtime, title, artist, artist_sort, album, albumartist,
                albumartist_sort, track_no, track_total, disc_no, disc_total, date, original_date, genre,
                duration_ms, channels, recording_mbid, release_track_mbid, release_mbid, release_group_mbid,
                artist_mbid, albumartist_mbid, output_gain_db, track_gain_db, album_gain_db, has_picture, album_key)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29,?30)
             ON CONFLICT(path) DO UPDATE SET dir=excluded.dir, size=excluded.size, mtime=excluded.mtime,
                title=excluded.title, artist=excluded.artist, artist_sort=excluded.artist_sort, album=excluded.album,
                albumartist=excluded.albumartist, albumartist_sort=excluded.albumartist_sort,
                track_no=excluded.track_no, track_total=excluded.track_total, disc_no=excluded.disc_no,
                disc_total=excluded.disc_total, date=excluded.date, original_date=excluded.original_date,
                genre=excluded.genre, duration_ms=excluded.duration_ms, channels=excluded.channels,
                recording_mbid=excluded.recording_mbid, release_track_mbid=excluded.release_track_mbid,
                release_mbid=excluded.release_mbid, release_group_mbid=excluded.release_group_mbid,
                artist_mbid=excluded.artist_mbid, albumartist_mbid=excluded.albumartist_mbid,
                output_gain_db=excluded.output_gain_db, track_gain_db=excluded.track_gain_db,
                album_gain_db=excluded.album_gain_db, has_picture=excluded.has_picture, album_key=excluded.album_key
             RETURNING id",
            params![
                rel, rel_dir, size, mtime, p.title, p.artist, p.artist_sort, p.album, p.albumartist,
                p.albumartist_sort, p.track.0, p.track.1, p.disc.0, p.disc.1, p.date, p.original_date, p.genre,
                duration_ms, info.head.channels, p.recording_mbid, p.release_track_mbid, p.release_mbid,
                p.release_group_mbid, p.artist_mbid, p.albumartist_mbid, output_gain_db, p.track_gain, p.album_gain,
                p.has_picture, key
            ],
            |r| r.get(0),
        )?;
        self.conn.execute("DELETE FROM track_tags WHERE track_id = ?1", [id])?;
        {
            let mut stmt =
                self.conn.prepare_cached("INSERT INTO track_tags(track_id, key, value) VALUES(?1, ?2, ?3)")?;
            for (k, v) in &info.tags.entries {
                if k == "METADATA_BLOCK_PICTURE" || v.len() > 4096 {
                    continue;
                }
                stmt.execute(params![id, k, v])?;
            }
        }
        if existing_id.is_some() {
            self.stats.updated += 1;
        } else {
            self.stats.added += 1;
        }
        self.seen.insert(rel);
        Ok(())
    }
}

impl Library {
    /// Scan the library directory and update the index. Unchanged files (same
    /// size and modification time) are not read. Safe to call while the
    /// library is being queried (uses its own connection).
    pub fn scan(&self, progress: &(dyn Fn(ScanProgress) + Sync)) -> Result<ScanStats> {
        let start = Instant::now();
        let conn = open_conn(self.db_path())?;
        let mut existing = HashMap::new();
        {
            let mut stmt = conn.prepare("SELECT id, path, size, mtime FROM tracks")?;
            let rows = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(1)?, Existing { id: r.get(0)?, size: r.get(2)?, mtime: r.get(3)? }))
            })?;
            for row in rows {
                let (p, e) = row?;
                existing.insert(p, e);
            }
        }
        let mut sc = Scanner {
            root: self.root(),
            conn,
            existing,
            seen: HashSet::new(),
            stats: ScanStats::default(),
            in_batch: 0,
            progress,
        };
        let root = self.root().to_path_buf();
        if !root.is_dir() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("library {} not found", root.display()),
            )
            .into());
        }
        sc.walk(&root, 0)?;
        if sc.in_batch > 0 {
            sc.conn.execute_batch("COMMIT")?;
        }
        let removed: Vec<i64> = sc.existing.iter().filter(|(p, _)| !sc.seen.contains(*p)).map(|(_, e)| e.id).collect();
        sc.conn.execute_batch("BEGIN")?;
        for id in &removed {
            sc.conn.execute("DELETE FROM tracks WHERE id = ?1", [id])?;
        }
        sc.conn.execute_batch("DELETE FROM dirs WHERE dir NOT IN (SELECT DISTINCT dir FROM tracks)")?;
        sc.stats.removed = removed.len() as u64;
        if sc.stats.added + sc.stats.updated + sc.stats.removed > 0 || is_empty_derived(&sc.conn)? {
            sc.conn.execute_batch(REBUILD_DERIVED)?;
        }
        sc.conn.execute_batch("COMMIT")?;
        sc.stats.duration_ms = start.elapsed().as_millis() as u64;
        Ok(sc.stats)
    }
}

fn is_empty_derived(conn: &Connection) -> Result<bool> {
    let tracks: i64 = conn.query_row("SELECT count(*) FROM tracks", [], |r| r.get(0))?;
    let albums: i64 = conn.query_row("SELECT count(*) FROM albums", [], |r| r.get(0))?;
    Ok(tracks > 0 && albums == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        assert_eq!(parse_num_pair(Some("3/12")), (Some(3), Some(12)));
        assert_eq!(parse_num_pair(Some(" 7 ")), (Some(7), None));
        assert_eq!(replaygain_as_r128(Some("-6.50 dB")), Some(-11.5));
        assert_ne!(fnv1a(&["a", "bc"]), fnv1a(&["ab", "c"]));
    }
}
