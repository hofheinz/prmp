//! Incremental library scanner.

use crate::artists::{ARTIST_NAMES, DirImages, FANART_NAMES, FOLDER_NAMES};
use crate::db::{REBUILD_DERIVED, open_conn};
use crate::{Library, Result};
use prmp_media::{CueSheet, MediaInfo, Tags};
use rusqlite::{Connection, params};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Instant, UNIX_EPOCH};

/// Cover file names, in order of preference (case-insensitive).
const COVER_NAMES: &[&str] =
    &["cover.jpg", "cover.jpeg", "cover.png", "folder.jpg", "folder.png", "front.jpg", "front.png"];
const MAX_DEPTH: usize = 32;
const BATCH: usize = 500;

/// What [`Library::scan`] did.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ScanStats {
    /// Audio files found, changed or not.
    pub files_seen: u64,
    /// Tracks added to the index.
    pub added: u64,
    /// Tracks read again because their file changed.
    pub updated: u64,
    /// Tracks removed because their file (or its CUE sheet entry) is gone.
    pub removed: u64,
    /// Folders, audio files and CUE sheets that could not be read (and were
    /// skipped).
    pub errors: u64,
    /// How long the scan took, in milliseconds.
    pub duration_ms: u64,
}

/// Counts so far, passed to the `progress` callback of [`Library::scan`]
/// after every 500 tracks written (so not at all if nothing changed).
#[derive(Debug, Clone, Serialize)]
pub struct ScanProgress {
    /// Audio files found so far.
    pub files_seen: u64,
    /// Tracks added or updated so far.
    pub changed: u64,
}

struct Existing {
    id: i64,
    size: i64,
    mtime: i64,
}

/// Tags that belong to one track, not to a whole disc image or book.
const PER_TRACK: &[&str] = &[
    "TITLE",
    "TRACKNUMBER",
    "TRACKTOTAL",
    "TOTALTRACKS",
    "MUSICBRAINZ_TRACKID",
    "MUSICBRAINZ_RELEASETRACKID",
    "ISRC",
    "LYRICS",
    "CUESHEET",
    "R128_TRACK_GAIN",
    "REPLAYGAIN_TRACK_GAIN",
    "REPLAYGAIN_TRACK_PEAK",
];

/// Largest `.cue` file read.
const MAX_CUE: u64 = 1024 * 1024;

/// Album-level tags of `base`, then `layers` in order (later ones replace
/// earlier values of the same key).
fn merge_tags(base: &Tags, layers: &[&[(String, String)]]) -> Tags {
    let mut entries: Vec<(String, String)> =
        base.entries.iter().filter(|(k, _)| !PER_TRACK.contains(&k.as_str())).cloned().collect();
    for layer in layers {
        for (k, _) in layer.iter() {
            entries.retain(|(e, _)| e != k);
        }
        entries.extend(layer.iter().cloned());
    }
    Tags { vendor: String::new(), entries }
}

/// One library track to write.
struct Row<'a> {
    path: String,
    file: &'a str,
    rel_dir: &'a str,
    size: i64,
    mtime: i64,
    tags: Tags,
    info: &'a MediaInfo,
    seg: Option<(u64, Option<u64>)>,
    duration_ms: Option<i64>,
}

/// FNV-1a 64-bit: a stable hash for album keys of untagged albums.
pub(crate) fn fnv1a(parts: &[&str]) -> u64 {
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
        has_picture: false,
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
    /// Library paths of the tracks of each file.
    by_file: HashMap<String, Vec<String>>,
    seen: HashSet<String>,
    /// Folders that could not be read: what is known of them stays.
    unread: Vec<PathBuf>,
    stats: ScanStats,
    in_batch: usize,
    progress: &'a (dyn Fn(ScanProgress) + Sync),
    /// Pictures of artists (and backdrops) found in the folders.
    images: Vec<(String, DirImages)>,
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
                self.unread.push(dir.to_path_buf());
                return Ok(());
            }
        };
        let mut subdirs = Vec::new();
        let mut files = Vec::new();
        let mut cues = Vec::new();
        let mut covers: Vec<(usize, String)> = Vec::new();
        let mut pics: [Vec<(usize, String)>; 3] = Default::default();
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
                if prmp_media::is_audio_name(&lower) {
                    files.push((name.to_string(), path, md));
                } else if lower.ends_with(".cue") {
                    cues.push((path, md));
                } else if let Some(rank) = COVER_NAMES.iter().position(|c| *c == lower) {
                    covers.push((rank, name.to_string()));
                }
                for (i, names) in [ARTIST_NAMES, FOLDER_NAMES, FANART_NAMES].iter().enumerate() {
                    if let Some(rank) = names.iter().position(|c| *c == lower) {
                        pics[i].push((rank, name.to_string()));
                    }
                }
            }
        }
        covers.sort();
        files.sort_by(|a, b| a.0.cmp(&b.0));
        cues.sort_by(|a, b| a.0.cmp(&b.0));
        if let Some(rel_dir) = rel_string(self.root, dir) {
            let [artist, folder, fanart] = pics.map(|mut p| {
                p.sort();
                p.into_iter().next().map(|(_, n)| n)
            });
            // folder.jpg next to audio files is the album's cover.
            let folder = folder.filter(|_| files.is_empty() && cues.is_empty());
            let found = DirImages { artist, folder, fanart };
            if !rel_dir.is_empty() && !found.is_empty() {
                self.images.push((rel_dir.clone(), found));
            }
            if !files.is_empty() {
                self.conn.execute(
                    "INSERT INTO dirs(dir, cover) VALUES(?1, ?2) ON CONFLICT(dir) DO UPDATE SET cover = excluded.cover",
                    params![rel_dir, covers.first().map(|c| c.1.clone())],
                )?;
            }
            // CUE sheets claim the audio files they describe.
            let mut claimed = HashSet::new();
            for (cue_path, cue_md) in &cues {
                let Some(sheet) = read_cue(cue_path) else {
                    self.stats.errors += 1;
                    continue;
                };
                for cf in &sheet.files {
                    let Some(i) = find_audio(&files, &cf.name) else {
                        tracing::debug!("{}: {} not found", cue_path.display(), cf.name);
                        continue;
                    };
                    if !claimed.insert(i) {
                        continue;
                    }
                    let (_, path, md) = &files[i];
                    let size = md.len() as i64 + cue_md.len() as i64;
                    let mtime = mtime_secs(md).max(mtime_secs(cue_md));
                    self.unit(path, size, mtime, &rel_dir, Some((&sheet, cf)))?;
                }
            }
            for (i, (_, path, md)) in files.iter().enumerate() {
                if !claimed.contains(&i) {
                    self.unit(path, md.len() as i64, mtime_secs(md), &rel_dir, None)?;
                }
            }
        }
        subdirs.sort();
        for d in subdirs {
            self.walk(&d, depth + 1)?;
        }
        Ok(())
    }

    /// Index one audio file: as one track, as the tracks of a CUE sheet
    /// (external, or embedded as a `CUESHEET` tag), or as its chapters.
    fn unit(
        &mut self,
        path: &Path,
        size: i64,
        mtime: i64,
        rel_dir: &str,
        cue: Option<(&CueSheet, &prmp_media::CueFile)>,
    ) -> Result<()> {
        let Some(rel) = rel_string(self.root, path) else { return Ok(()) };
        self.stats.files_seen += 1;
        if let Some(paths) = self.by_file.get(&rel) {
            let unchanged = !paths.is_empty()
                && paths.iter().all(|p| self.existing.get(p).is_some_and(|e| e.size == size && e.mtime == mtime));
            if unchanged {
                for p in paths.clone() {
                    self.seen.insert(p);
                }
                return Ok(());
            }
        }
        let info = match prmp_media::probe(path) {
            Ok(i) => i,
            Err(e) => {
                tracing::debug!("skipping {}: {e}", path.display());
                self.stats.errors += 1;
                return Ok(());
            }
        };
        let embedded = match cue {
            Some(_) => None,
            None => info.tags.get("CUESHEET").map(CueSheet::parse).filter(|s| s.files.len() == 1),
        };
        let row = |path: String, tags: Tags, seg, duration_ms| Row {
            path,
            file: &rel,
            rel_dir,
            size,
            mtime,
            tags,
            info: &info,
            seg,
            duration_ms,
        };
        let rate = info.sample_rate.max(1) as u64;
        let ms = |frames: u64| (frames * 1000 / rate) as i64;
        let mut rows = Vec::new();
        if let Some((sheet, cf)) = cue.or(embedded.as_ref().map(|s| (s, &s.files[0]))) {
            let n = cf.tracks.len();
            for (i, t) in cf.tracks.iter().enumerate() {
                let start = t.start_sample(info.sample_rate);
                let end = cf.tracks.get(i + 1).map(|nt| nt.start_sample(info.sample_rate));
                let numbers = [("TRACKNUMBER".to_string(), t.number.to_string()), ("TRACKTOTAL".into(), n.to_string())];
                let mut tags = merge_tags(&info.tags, &[&sheet.tags, &t.tags, &numbers]);
                if tags.get("ARTIST").is_none()
                    && let Some(a) = tags.get("ALBUMARTIST").map(str::to_string)
                {
                    tags.entries.push(("ARTIST".into(), a));
                }
                let len = end.or(info.frames).map(|e| ms(e.saturating_sub(start)));
                if n == 1 && start == 0 {
                    rows.push(row(rel.clone(), tags, None, len));
                } else {
                    rows.push(row(format!("{rel}#{}", t.number), tags, Some((start, end)), len));
                }
            }
        } else if info.chapters.len() > 1 {
            let book = [(
                "ALBUM".to_string(),
                info.tags.get("ALBUM").or(info.tags.get("TITLE")).unwrap_or_default().to_string(),
            )];
            let genre = [("GENRE".to_string(), "Audiobook".to_string())];
            let n = info.chapters.len();
            for (i, c) in info.chapters.iter().enumerate() {
                let own = [
                    ("TITLE".to_string(), c.title.clone()),
                    ("TRACKNUMBER".into(), (i + 1).to_string()),
                    ("TRACKTOTAL".into(), n.to_string()),
                ];
                let base = merge_tags(&info.tags, &[&book]);
                let tags = if base.get("GENRE").is_some() {
                    merge_tags(&base, &[&own])
                } else {
                    merge_tags(&base, &[&genre, &own])
                };
                let end = if i + 1 == n { None } else { Some(c.end) };
                rows.push(row(format!("{rel}#{}", i + 1), tags, Some((c.start, end)), Some(ms(c.end - c.start))));
            }
        } else {
            let mut tags = info.tags.clone();
            if tags.get("ALBUM").is_none()
                && matches!(info.format, prmp_media::Format::Aax)
                && let Some(t) = tags.get("TITLE").map(str::to_string)
            {
                tags.entries.push(("ALBUM".into(), t));
            }
            rows.push(row(rel.clone(), tags, None, info.duration_ms().map(|d| d as i64)));
        }
        for r in rows {
            self.insert(r)?;
        }
        Ok(())
    }

    fn insert(&mut self, r: Row) -> Result<()> {
        self.begin_if_needed()?;
        let mut p = parse_tags(&r.tags);
        p.has_picture = r.info.has_picture;
        let key = album_key(&p, r.rel_dir);
        let (seg_start, seg_end) = match r.seg {
            Some((a, b)) => (Some(a as i64), b.map(|b| b as i64)),
            None => (None, None),
        };
        let id: i64 = self.conn.query_row(
            "INSERT INTO tracks(path, dir, size, mtime, title, artist, artist_sort, album, albumartist,
                albumartist_sort, track_no, track_total, disc_no, disc_total, date, original_date, genre,
                duration_ms, channels, recording_mbid, release_track_mbid, release_mbid, release_group_mbid,
                artist_mbid, albumartist_mbid, output_gain_db, track_gain_db, album_gain_db, has_picture, album_key,
                file, seg_start, seg_end, format, sample_rate)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29,?30,
                ?31,?32,?33,?34,?35)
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
                album_gain_db=excluded.album_gain_db, has_picture=excluded.has_picture, album_key=excluded.album_key,
                file=excluded.file, seg_start=excluded.seg_start, seg_end=excluded.seg_end, format=excluded.format,
                sample_rate=excluded.sample_rate
             RETURNING id",
            params![
                r.path, r.rel_dir, r.size, r.mtime, p.title, p.artist, p.artist_sort, p.album, p.albumartist,
                p.albumartist_sort, p.track.0, p.track.1, p.disc.0, p.disc.1, p.date, p.original_date, p.genre,
                r.duration_ms, r.info.channels, p.recording_mbid, p.release_track_mbid, p.release_mbid,
                p.release_group_mbid, p.artist_mbid, p.albumartist_mbid, r.info.output_gain_db, p.track_gain,
                p.album_gain, p.has_picture, key, r.file, seg_start, seg_end, r.info.format.as_str(),
                r.info.sample_rate
            ],
            |row| row.get(0),
        )?;
        self.conn.execute("DELETE FROM track_tags WHERE track_id = ?1", [id])?;
        {
            let mut stmt =
                self.conn.prepare_cached("INSERT INTO track_tags(track_id, key, value) VALUES(?1, ?2, ?3)")?;
            for (k, v) in &r.tags.entries {
                if k == "METADATA_BLOCK_PICTURE" || k == "CUESHEET" || v.len() > 4096 {
                    continue;
                }
                stmt.execute(params![id, k, v])?;
            }
        }
        if self.existing.contains_key(&r.path) {
            self.stats.updated += 1;
        } else {
            self.stats.added += 1;
        }
        self.seen.insert(r.path);
        Ok(())
    }
}

fn read_cue(path: &Path) -> Option<CueSheet> {
    use std::io::Read;
    let mut b = Vec::new();
    fs::File::open(path).ok()?.take(MAX_CUE).read_to_end(&mut b).ok()?;
    let sheet = CueSheet::parse(&prmp_media::decode_cue_text(&b));
    (!sheet.files.is_empty()).then_some(sheet)
}

/// The audio file a sheet's `FILE` line means: the same name, else the same
/// name with another extension (sheets often still say `.wav`).
fn find_audio(files: &[(String, std::path::PathBuf, fs::Metadata)], name: &str) -> Option<usize> {
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    if let Some(i) = files.iter().position(|f| f.0.eq_ignore_ascii_case(name)) {
        return Some(i);
    }
    let stem = |n: &str| n.rsplit_once('.').map(|(s, _)| s.to_string()).unwrap_or_else(|| n.to_string());
    let want = stem(name);
    files.iter().position(|f| stem(&f.0).eq_ignore_ascii_case(&want))
}

impl Library {
    /// Scan the library directory and update the index. Unchanged files (same
    /// size and modification time) are not read. Safe to call while the
    /// library is being queried (uses its own connection).
    pub fn scan(&self, progress: &(dyn Fn(ScanProgress) + Sync)) -> Result<ScanStats> {
        let start = Instant::now();
        let conn = open_conn(self.db_path())?;
        let mut existing = HashMap::new();
        let mut by_file: HashMap<String, Vec<String>> = HashMap::new();
        {
            let mut stmt = conn.prepare("SELECT id, path, size, mtime, file FROM tracks")?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(4)?,
                    Existing { id: r.get(0)?, size: r.get(2)?, mtime: r.get(3)? },
                ))
            })?;
            for row in rows {
                let (p, f, e) = row?;
                by_file.entry(f).or_default().push(p.clone());
                existing.insert(p, e);
            }
        }
        let mut sc = Scanner {
            root: self.root(),
            conn,
            existing,
            by_file,
            seen: HashSet::new(),
            unread: Vec::new(),
            stats: ScanStats::default(),
            in_batch: 0,
            progress,
            images: Vec::new(),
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
        let unread = |p: &str| sc.unread.iter().any(|d| root.join(p).starts_with(d));
        let gone = |p: &str| !sc.seen.contains(p) && !unread(p);
        let removed: Vec<i64> = sc.existing.iter().filter(|(p, _)| gone(p)).map(|(_, e)| e.id).collect();
        sc.conn.execute_batch("BEGIN")?;
        for id in &removed {
            sc.conn.execute("DELETE FROM tracks WHERE id = ?1", [id])?;
        }
        sc.conn.execute_batch("DELETE FROM dirs WHERE dir NOT IN (SELECT DISTINCT dir FROM tracks)")?;
        sc.conn.execute_batch("DELETE FROM dir_images")?;
        {
            let mut stmt =
                sc.conn.prepare("INSERT INTO dir_images(dir, artist, folder, fanart) VALUES(?1, ?2, ?3, ?4)")?;
            for (dir, i) in &sc.images {
                stmt.execute(params![dir, i.artist, i.folder, i.fanart])?;
            }
        }
        sc.stats.removed = removed.len() as u64;
        if sc.stats.added + sc.stats.updated + sc.stats.removed > 0 || is_empty_derived(&sc.conn)? {
            sc.conn.execute_batch(REBUILD_DERIVED)?;
        }
        sc.conn.execute_batch("COMMIT")?;
        self.forget_art();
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
