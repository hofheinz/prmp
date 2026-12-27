//! SQLite schema and queries.

use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const SCHEMA_VERSION: i64 = 3;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS tracks(
    id INTEGER PRIMARY KEY,
    path TEXT NOT NULL UNIQUE,
    dir TEXT NOT NULL,
    size INTEGER NOT NULL,
    mtime INTEGER NOT NULL,
    title TEXT,
    artist TEXT,
    artist_sort TEXT,
    album TEXT,
    albumartist TEXT,
    albumartist_sort TEXT,
    track_no INTEGER,
    track_total INTEGER,
    disc_no INTEGER,
    disc_total INTEGER,
    date TEXT,
    original_date TEXT,
    genre TEXT,
    duration_ms INTEGER,
    channels INTEGER NOT NULL DEFAULT 2,
    recording_mbid TEXT,
    release_track_mbid TEXT,
    release_mbid TEXT,
    release_group_mbid TEXT,
    artist_mbid TEXT,
    albumartist_mbid TEXT,
    output_gain_db REAL NOT NULL DEFAULT 0,
    track_gain_db REAL,
    album_gain_db REAL,
    has_picture INTEGER NOT NULL DEFAULT 0,
    album_key TEXT NOT NULL,
    -- The audio file (relative); `path` adds `#n` for tracks that are a
    -- segment of it (CUE sheets, chapters).
    file TEXT NOT NULL,
    seg_start INTEGER,
    seg_end INTEGER,
    format TEXT,
    sample_rate INTEGER
);
CREATE INDEX IF NOT EXISTS tracks_file ON tracks(file);
CREATE INDEX IF NOT EXISTS tracks_album ON tracks(album_key, disc_no, track_no);
CREATE INDEX IF NOT EXISTS tracks_recording ON tracks(recording_mbid);
CREATE INDEX IF NOT EXISTS tracks_release_track ON tracks(release_track_mbid);
CREATE TABLE IF NOT EXISTS track_tags(
    track_id INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
    key TEXT NOT NULL,
    value TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS track_tags_track ON track_tags(track_id);
CREATE TABLE IF NOT EXISTS dirs(dir TEXT PRIMARY KEY, cover TEXT);
CREATE TABLE IF NOT EXISTS dir_images(dir TEXT PRIMARY KEY, artist TEXT, folder TEXT, fanart TEXT);
CREATE TABLE IF NOT EXISTS albums(
    id TEXT PRIMARY KEY,
    release_mbid TEXT,
    release_group_mbid TEXT,
    title TEXT NOT NULL,
    albumartist TEXT NOT NULL,
    albumartist_sort TEXT NOT NULL,
    albumartist_mbid TEXT,
    date TEXT,
    original_date TEXT,
    genre TEXT,
    track_count INTEGER NOT NULL,
    disc_count INTEGER NOT NULL,
    duration_ms INTEGER NOT NULL,
    dir TEXT NOT NULL,
    first_track INTEGER NOT NULL,
    added INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS albums_artist ON albums(albumartist_sort COLLATE NOCASE);
CREATE INDEX IF NOT EXISTS albums_group ON albums(release_group_mbid);
CREATE VIRTUAL TABLE IF NOT EXISTS tracks_fts USING fts5(
    title, artist, album, albumartist,
    content='tracks', content_rowid='id',
    tokenize='unicode61 remove_diacritics 2'
);
"#;

/// Rebuild the derived `albums` table and the full-text index.
pub(crate) const REBUILD_DERIVED: &str = r#"
DELETE FROM albums;
INSERT INTO albums(id, release_mbid, release_group_mbid, title, albumartist, albumartist_sort,
                   albumartist_mbid, date, original_date, genre, track_count, disc_count,
                   duration_ms, dir, first_track, added)
SELECT album_key,
       max(release_mbid),
       max(release_group_mbid),
       coalesce(max(album), ''),
       coalesce(max(albumartist), max(artist), ''),
       coalesce(max(albumartist_sort), max(albumartist), max(artist), ''),
       max(albumartist_mbid),
       min(date),
       min(original_date),
       max(genre),
       count(*),
       max(coalesce(disc_no, 1)),
       coalesce(sum(duration_ms), 0),
       min(dir),
       min(id),
       max(mtime)
FROM tracks GROUP BY album_key;
INSERT INTO tracks_fts(tracks_fts) VALUES('rebuild');
"#;

/// A track as exposed by the API.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Track {
    /// Track ID in the index. Stable while the track's file is unchanged; a
    /// rescan of a changed file keeps it, a rebuilt index does not.
    pub id: i64,
    /// Path relative to the library root.
    pub path: String,
    /// `TITLE`; empty if untagged.
    pub title: String,
    /// `ARTIST`; empty if untagged.
    pub artist: String,
    /// `ALBUM`; empty if untagged.
    pub album: String,
    /// [`Album::id`] of the album the track belongs to.
    pub album_id: String,
    /// `ALBUMARTIST`, else the track artist; empty if neither is tagged.
    pub albumartist: String,
    /// Track number on its disc (`TRACKNUMBER`, also as `n/total`).
    pub track_no: Option<i64>,
    /// Disc number (`DISCNUMBER`, also as `n/total`).
    pub disc_no: Option<i64>,
    /// Length in milliseconds, if known.
    pub duration_ms: Option<i64>,
    /// `DATE` as tagged (`1999`, `1999-04-01`, …).
    pub date: Option<String>,
    /// `ORIGINALDATE` (or `ORIGINALYEAR`): when it first came out.
    pub original_date: Option<String>,
    /// `GENRE`; several values are joined with `; `.
    pub genre: Option<String>,
    /// `MUSICBRAINZ_TRACKID` (despite the name, the recording ID).
    pub recording_mbid: Option<String>,
    /// `MUSICBRAINZ_RELEASETRACKID`.
    pub release_track_mbid: Option<String>,
    /// `MUSICBRAINZ_ALBUMID`.
    pub release_mbid: Option<String>,
    /// `MUSICBRAINZ_RELEASEGROUPID`.
    pub release_group_mbid: Option<String>,
    /// `MUSICBRAINZ_ARTISTID` (the first track artist).
    pub artist_mbid: Option<String>,
    /// "opus", "flac", "vorbis", "mp3", "aac" or "aax".
    pub format: Option<String>,
}

/// Where a track's audio is: a file, or a segment of it in samples.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackSource {
    /// Absolute path of the audio file.
    pub file: PathBuf,
    /// First sample of the track in the file (0 for a whole file).
    pub seg_start: u64,
    /// End of the track in samples (exclusive); `None` = to the end of the file.
    pub seg_end: Option<u64>,
}

/// An album as exposed by the API: the tracks that share an album ID.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Album {
    /// Stable ID: the release MBID if tagged, else a hash of artist/title/folder.
    pub id: String,
    /// `ALBUM`; empty if untagged.
    pub title: String,
    /// `ALBUMARTIST`, else `ARTIST`; empty if neither is tagged.
    pub albumartist: String,
    /// `MUSICBRAINZ_ALBUMARTISTID`.
    pub albumartist_mbid: Option<String>,
    /// `MUSICBRAINZ_ALBUMID`.
    pub release_mbid: Option<String>,
    /// `MUSICBRAINZ_RELEASEGROUPID`.
    pub release_group_mbid: Option<String>,
    /// Earliest `DATE` of its tracks.
    pub date: Option<String>,
    /// Earliest `ORIGINALDATE` (or `ORIGINALYEAR`) of its tracks.
    pub original_date: Option<String>,
    /// A `GENRE` of its tracks (one of them, if they differ).
    pub genre: Option<String>,
    /// Number of tracks.
    pub track_count: i64,
    /// Highest disc number (1 if untagged).
    pub disc_count: i64,
    /// Total length in milliseconds (tracks of unknown length count as 0).
    pub duration_ms: i64,
}

/// An album artist as exposed by the API.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Artist {
    /// Name exactly as tagged; the key for [`Library::artist`] and
    /// [`Library::albums`].
    pub name: String,
    /// `ALBUMARTISTSORT`, else the name.
    pub sort_name: String,
    /// `MUSICBRAINZ_ALBUMARTISTID`, if any of the albums has it.
    pub mbid: Option<String>,
    /// Number of albums.
    pub album_count: i64,
    /// A picture of the artist: from the artist's folder (or one the player
    /// downloaded when asked; prmpd adds those).
    pub has_image: bool,
    /// A wide backdrop (`fanart.jpg` in the artist's folder).
    pub has_fanart: bool,
    /// Changes when the picture does (for caches); 0 without one.
    pub image_version: i64,
    /// Up to four of the artist's albums with a cover, newest first: what
    /// to show without a picture.
    pub covers: Vec<String>,
}

/// Library entries tagged with one MusicBrainz ID.
#[derive(Debug, Clone, Serialize, Default, PartialEq)]
pub struct MbidMatches {
    /// Albums whose release or release group has the ID.
    pub albums: Vec<Album>,
    /// Tracks of the recording with the ID.
    pub tracks: Vec<Track>,
    /// The (album) artist name with the ID, as used for artist pages.
    pub artist: Option<String>,
}

/// What a search of the library found ([`Library::search`]).
#[derive(Debug, Clone, Serialize, Default, PartialEq)]
pub struct Found {
    /// The album artists whose name matches.
    pub artists: Vec<Artist>,
    /// The albums with matching tracks.
    pub albums: Vec<Album>,
    /// The matching tracks, best first.
    pub tracks: Vec<Track>,
}

/// One page of a list result.
#[derive(Debug, Clone, Serialize)]
pub struct Page<T> {
    /// The entries of this page.
    pub items: Vec<T>,
    /// Number of entries in the whole list.
    pub total: i64,
    /// Position of the first entry of this page in the whole list.
    pub offset: i64,
}

/// Loudness information for playback.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TrackGains {
    /// OpusHead output gain, always applied.
    pub output_gain_db: f32,
    /// R128 track gain relative to −23 LUFS, if tagged.
    pub track_gain_db: Option<f32>,
    /// R128 album gain relative to −23 LUFS, if tagged.
    pub album_gain_db: Option<f32>,
}

/// The index of one library folder, in one SQLite database.
///
/// Shareable between threads: queries take turns on one connection, and
/// [`scan`](Self::scan) writes through a connection of its own, so the
/// library can be browsed while it is scanned. Every method blocks on the
/// database (some also on the files); call them off the async runtime.
pub struct Library {
    root: PathBuf,
    db_path: PathBuf,
    pub(crate) conn: Mutex<Connection>,
    /// Pictures of the artists, worked out once after each scan.
    pub(crate) art: Mutex<Option<std::sync::Arc<crate::artists::ArtMap>>>,
}

pub(crate) fn open_conn(db_path: &Path) -> Result<Connection> {
    let conn = Connection::open(db_path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.pragma_update(None, "temp_store", "MEMORY")?;
    conn.busy_timeout(std::time::Duration::from_secs(10))?;
    Ok(conn)
}

/// Track columns; queries must alias the tracks table as `t`.
const TRACK_COLS: &str = "t.id, t.path, coalesce(t.title, ''), coalesce(t.artist, ''), coalesce(t.album, ''), \
     t.album_key, coalesce(t.albumartist, t.artist, ''), t.track_no, t.disc_no, t.duration_ms, t.date, t.genre, \
     t.recording_mbid, t.release_track_mbid, t.release_mbid, t.release_group_mbid, t.artist_mbid, t.format, \
     t.original_date";

fn track_from_row(r: &Row) -> rusqlite::Result<Track> {
    Ok(Track {
        id: r.get(0)?,
        path: r.get(1)?,
        title: r.get(2)?,
        artist: r.get(3)?,
        album: r.get(4)?,
        album_id: r.get(5)?,
        albumartist: r.get(6)?,
        track_no: r.get(7)?,
        disc_no: r.get(8)?,
        duration_ms: r.get(9)?,
        date: r.get(10)?,
        genre: r.get(11)?,
        recording_mbid: r.get(12)?,
        release_track_mbid: r.get(13)?,
        release_mbid: r.get(14)?,
        release_group_mbid: r.get(15)?,
        artist_mbid: r.get(16)?,
        format: r.get(17)?,
        original_date: r.get(18)?,
    })
}

fn artist_from_row(r: &Row) -> rusqlite::Result<Artist> {
    Ok(Artist {
        name: r.get(0)?,
        sort_name: r.get(1)?,
        mbid: r.get(2)?,
        album_count: r.get(3)?,
        has_image: false,
        has_fanart: false,
        image_version: 0,
        covers: vec![],
    })
}

const ALBUM_COLS: &str = "id, title, albumartist, albumartist_mbid, release_mbid, release_group_mbid, date, \
     original_date, genre, track_count, disc_count, duration_ms";

fn album_from_row(r: &Row) -> rusqlite::Result<Album> {
    Ok(Album {
        id: r.get(0)?,
        title: r.get(1)?,
        albumartist: r.get(2)?,
        albumartist_mbid: r.get(3)?,
        release_mbid: r.get(4)?,
        release_group_mbid: r.get(5)?,
        date: r.get(6)?,
        original_date: r.get(7)?,
        genre: r.get(8)?,
        track_count: r.get(9)?,
        disc_count: r.get(10)?,
        duration_ms: r.get(11)?,
    })
}

/// Turn free text into a safe FTS5 query: every word becomes a quoted prefix
/// term, all terms must match.
fn fts_query(q: &str) -> Option<String> {
    let terms: Vec<String> = q
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(16)
        .map(|w| format!("\"{w}\"*"))
        .collect();
    if terms.is_empty() { None } else { Some(terms.join(" ")) }
}

/// Album sort orders.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlbumSort {
    /// By album artist (sort name), then year, then title (`artist`).
    #[default]
    Artist,
    /// By title, then album artist (`title`).
    Title,
    /// Newest first, by original release date, else release date (`year`).
    Year,
    /// Most recent first, by the newest file modification time of the album's
    /// tracks (`added`).
    Added,
}

impl Library {
    /// Open (or create) the index at `db_path` for the library at `root`.
    pub fn open(root: impl Into<PathBuf>, db_path: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        let db_path = db_path.into();
        let conn = open_conn(&db_path)?;
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version == 2 {
            // 2 → 3: pictures in the folders (artist.jpg, …), filled by the next scan.
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS dir_images(dir TEXT PRIMARY KEY, artist TEXT, folder TEXT, fanart TEXT);",
            )?;
            conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        } else if version != SCHEMA_VERSION {
            // The index is a cache: on schema change, start over.
            conn.execute_batch(
                "DROP TABLE IF EXISTS tracks_fts; DROP TABLE IF EXISTS track_tags; DROP TABLE IF EXISTS albums;
                 DROP TABLE IF EXISTS dirs; DROP TABLE IF EXISTS dir_images; DROP TABLE IF EXISTS tracks;
                 DROP TABLE IF EXISTS meta;",
            )?;
            conn.execute_batch(SCHEMA)?;
            conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        }
        Ok(Library { root, db_path, conn: Mutex::new(conn), art: Mutex::new(None) })
    }

    /// The library folder; track paths are relative to it.
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn db_path(&self) -> &Path {
        &self.db_path
    }

    pub(crate) fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The file (absolute) and segment of a track.
    pub fn track_source(&self, track_id: i64) -> Result<TrackSource> {
        let (rel, a, b): (String, Option<i64>, Option<i64>) = self
            .conn()
            .query_row("SELECT file, seg_start, seg_end FROM tracks WHERE id = ?1", [track_id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()?
            .ok_or(Error::NotFound)?;
        Ok(TrackSource { file: self.root.join(rel), seg_start: a.unwrap_or(0) as u64, seg_end: b.map(|b| b as u64) })
    }

    /// One track; [`Error::NotFound`] for an unknown ID.
    pub fn track(&self, id: i64) -> Result<Track> {
        self.conn()
            .query_row(&format!("SELECT {TRACK_COLS} FROM tracks t WHERE t.id = ?1"), [id], track_from_row)
            .optional()?
            .ok_or(Error::NotFound)
    }

    /// Every track's ID, path and recording MBID.
    pub fn track_paths(&self) -> Result<Vec<(i64, String, Option<String>)>> {
        let conn = self.conn();
        let mut q = conn.prepare("SELECT id, path, recording_mbid FROM tracks ORDER BY id")?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Tracks for the given IDs, in the same order; unknown IDs are skipped.
    pub fn tracks(&self, ids: &[i64]) -> Result<Vec<Track>> {
        let conn = self.conn();
        let mut stmt = conn.prepare_cached(&format!("SELECT {TRACK_COLS} FROM tracks t WHERE t.id = ?1"))?;
        let mut out = Vec::with_capacity(ids.len());
        for &id in ids {
            if let Some(t) = stmt.query_row([id], track_from_row).optional()? {
                out.push(t);
            }
        }
        Ok(out)
    }

    /// Loudness information of a track for playback; [`Error::NotFound`] for an
    /// unknown ID.
    pub fn gains(&self, track_id: i64) -> Result<TrackGains> {
        self.conn()
            .query_row(
                "SELECT output_gain_db, track_gain_db, album_gain_db FROM tracks WHERE id = ?1",
                [track_id],
                |r| {
                    Ok(TrackGains {
                        output_gain_db: r.get::<_, f64>(0)? as f32,
                        track_gain_db: r.get::<_, Option<f64>>(1)?.map(|v| v as f32),
                        album_gain_db: r.get::<_, Option<f64>>(2)?.map(|v| v as f32),
                    })
                },
            )
            .optional()?
            .ok_or(Error::NotFound)
    }

    /// All raw tags of a track (except embedded pictures).
    pub fn track_tags(&self, id: i64) -> Result<Vec<(String, String)>> {
        let conn = self.conn();
        let mut stmt = conn.prepare_cached("SELECT key, value FROM track_tags WHERE track_id = ?1 ORDER BY rowid")?;
        let rows = stmt.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// One page of album artists, by sort name (case-insensitive), with their
    /// pictures filled in.
    pub fn artists(&self, offset: i64, limit: i64) -> Result<Page<Artist>> {
        let (total, mut items) = {
            let conn = self.conn();
            let total: i64 = conn.query_row("SELECT count(DISTINCT albumartist) FROM albums", [], |r| r.get(0))?;
            let mut stmt = conn.prepare_cached(
                "SELECT albumartist, max(albumartist_sort), max(albumartist_mbid), count(*) FROM albums
                 GROUP BY albumartist ORDER BY max(albumartist_sort) COLLATE NOCASE, albumartist LIMIT ?1 OFFSET ?2",
            )?;
            let items: Vec<Artist> =
                stmt.query_map(params![limit, offset], artist_from_row)?.collect::<rusqlite::Result<_>>()?;
            (total, items)
        };
        let art = self.artist_art()?;
        for a in &mut items {
            art.fill(a);
        }
        Ok(Page { items, total, offset })
    }

    /// One album artist, by exact name.
    pub fn artist(&self, name: &str) -> Result<Artist> {
        let mut a = self
            .conn()
            .query_row(
                "SELECT albumartist, max(albumartist_sort), max(albumartist_mbid), count(*) FROM albums
                 WHERE albumartist = ?1 GROUP BY albumartist",
                [name],
                artist_from_row,
            )
            .optional()?
            .ok_or(Error::NotFound)?;
        self.artist_art()?.fill(&mut a);
        Ok(a)
    }

    /// Albums, optionally restricted to one album artist (exact name) or one
    /// release group.
    pub fn albums(
        &self,
        artist: Option<&str>,
        release_group: Option<&str>,
        sort: AlbumSort,
        offset: i64,
        limit: i64,
    ) -> Result<Page<Album>> {
        let order = match sort {
            AlbumSort::Artist => "albumartist_sort COLLATE NOCASE, coalesce(original_date, date), title COLLATE NOCASE",
            AlbumSort::Title => "title COLLATE NOCASE, albumartist_sort COLLATE NOCASE",
            AlbumSort::Year => "coalesce(original_date, date) DESC, albumartist_sort COLLATE NOCASE",
            AlbumSort::Added => "added DESC, id",
        };
        let filter = "(?1 IS NULL OR albumartist = ?1) AND (?2 IS NULL OR release_group_mbid = ?2)";
        let conn = self.conn();
        let total: i64 = conn.query_row(
            &format!("SELECT count(*) FROM albums WHERE {filter}"),
            params![artist, release_group],
            |r| r.get(0),
        )?;
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT {ALBUM_COLS} FROM albums WHERE {filter} ORDER BY {order} LIMIT ?3 OFFSET ?4"
        ))?;
        let items = stmt
            .query_map(params![artist, release_group, limit, offset], album_from_row)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Page { items, total, offset })
    }

    /// One album by [`Album::id`]; [`Error::NotFound`] if there is none.
    pub fn album(&self, id: &str) -> Result<Album> {
        self.conn()
            .query_row(&format!("SELECT {ALBUM_COLS} FROM albums WHERE id = ?1"), [id], album_from_row)
            .optional()?
            .ok_or(Error::NotFound)
    }

    /// Find what the library has for a MusicBrainz ID (release, release
    /// group, recording or artist).
    pub fn by_mbid(&self, mbid: &str) -> Result<MbidMatches> {
        let conn = self.conn();
        let albums = conn
            .prepare_cached(&format!(
                "SELECT {ALBUM_COLS} FROM albums WHERE release_mbid = ?1 OR release_group_mbid = ?1
                 ORDER BY coalesce(original_date, date), title LIMIT 50"
            ))?
            .query_map([mbid], album_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let tracks = conn
            .prepare_cached(&format!(
                "SELECT {TRACK_COLS} FROM tracks t WHERE t.recording_mbid = ?1 ORDER BY t.path LIMIT 50"
            ))?
            .query_map([mbid], track_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let artist = conn
            .query_row("SELECT albumartist FROM albums WHERE albumartist_mbid = ?1 LIMIT 1", [mbid], |r| r.get(0))
            .optional()?;
        let artist = match artist {
            Some(a) => Some(a),
            None => conn
                .query_row(
                    "SELECT coalesce(albumartist, artist) FROM tracks WHERE artist_mbid = ?1 LIMIT 1",
                    [mbid],
                    |r| r.get::<_, Option<String>>(0),
                )
                .optional()?
                .flatten(),
        };
        Ok(MbidMatches { albums, tracks, artist })
    }

    /// The tracks of an album, by disc, track number and path;
    /// [`Error::NotFound`] if there are none.
    pub fn album_tracks(&self, id: &str) -> Result<Vec<Track>> {
        let conn = self.conn();
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT {TRACK_COLS} FROM tracks t WHERE t.album_key = ?1
             ORDER BY coalesce(t.disc_no, 1), coalesce(t.track_no, 0), t.path"
        ))?;
        let rows = stmt.query_map([id], track_from_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        if rows.is_empty() {
            return Err(Error::NotFound);
        }
        Ok(rows)
    }

    /// Full-text search over title/artist/album: the matching tracks, the
    /// albums they belong to, and the album artists whose name matches; at
    /// most `limit` of each.
    pub fn search(&self, q: &str, limit: i64) -> Result<Found> {
        let Some(fts) = fts_query(q) else { return Ok(Found::default()) };
        let mut artists: Vec<Artist> = {
            let conn = self.conn();
            let mut stmt = conn.prepare_cached(
                "SELECT albumartist, max(albumartist_sort), max(albumartist_mbid), count(*) FROM albums
                 WHERE albumartist IN (
                    SELECT a.albumartist FROM tracks_fts f JOIN tracks t ON t.id = f.rowid JOIN albums a ON a.id = t.album_key
                    WHERE tracks_fts MATCH ?1
                 ) GROUP BY albumartist ORDER BY max(albumartist_sort) COLLATE NOCASE, albumartist LIMIT ?2",
            )?;
            stmt.query_map(params![format!("albumartist : ({fts})"), limit], artist_from_row)?
                .collect::<rusqlite::Result<_>>()?
        };
        if !artists.is_empty() {
            let art = self.artist_art()?;
            artists.iter_mut().for_each(|a| art.fill(a));
        }
        let conn = self.conn();
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT {TRACK_COLS} FROM tracks_fts f JOIN tracks t ON t.id = f.rowid WHERE tracks_fts MATCH ?1
             ORDER BY bm25(tracks_fts, 4.0, 2.0, 2.0, 1.0) LIMIT ?2"
        ))?;
        let tracks: Vec<Track> =
            stmt.query_map(params![fts, limit], track_from_row)?.collect::<rusqlite::Result<_>>()?;
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT {ALBUM_COLS} FROM albums WHERE id IN (
                SELECT DISTINCT t.album_key FROM tracks_fts f JOIN tracks t ON t.id = f.rowid
                WHERE tracks_fts MATCH ?1
             ) ORDER BY albumartist_sort COLLATE NOCASE, title COLLATE NOCASE LIMIT ?2"
        ))?;
        let albums = stmt.query_map(params![fts, limit], album_from_row)?.collect::<rusqlite::Result<_>>()?;
        Ok(Found { artists, albums, tracks })
    }

    /// Find a track by MusicBrainz IDs, preferring the release track, then the
    /// recording (on the given release if possible), then the relative path.
    pub fn resolve(
        &self,
        release_track_mbid: Option<&str>,
        recording_mbid: Option<&str>,
        release_mbid: Option<&str>,
        path: Option<&str>,
    ) -> Result<Option<i64>> {
        let conn = self.conn();
        if let Some(rt) = release_track_mbid
            && let Some(id) = conn
                .query_row("SELECT id FROM tracks WHERE release_track_mbid = ?1 LIMIT 1", [rt], |r| r.get(0))
                .optional()?
        {
            return Ok(Some(id));
        }
        if let Some(rec) = recording_mbid
            && let Some(id) = conn
                .query_row(
                    "SELECT id FROM tracks WHERE recording_mbid = ?1 ORDER BY (release_mbid IS ?2) DESC, id LIMIT 1",
                    params![rec, release_mbid],
                    |r| r.get(0),
                )
                .optional()?
        {
            return Ok(Some(id));
        }
        if let Some(p) = path {
            return Ok(conn.query_row("SELECT id FROM tracks WHERE path = ?1", [p], |r| r.get(0)).optional()?);
        }
        Ok(None)
    }

    /// Cover source of an album: (directory, cover file name, first track's
    /// relative path, whether that track has an embedded picture).
    pub(crate) fn cover_source(&self, album_id: &str) -> Result<(String, Option<String>, String, bool)> {
        self.conn()
            .query_row(
                "SELECT a.dir, d.cover, t.file, t.has_picture FROM albums a
                 JOIN tracks t ON t.id = a.first_track LEFT JOIN dirs d ON d.dir = a.dir WHERE a.id = ?1",
                [album_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? != 0)),
            )
            .optional()?
            .ok_or(Error::NotFound)
    }

    /// Whether the index knows any track.
    pub fn has_tracks(&self) -> Result<bool> {
        Ok(self.conn().query_row("SELECT EXISTS(SELECT 1 FROM tracks)", [], |r| r.get(0))?)
    }

    /// Numbers of tracks, albums and album artists, in that order.
    pub fn counts(&self) -> Result<(i64, i64, i64)> {
        let conn = self.conn();
        let t = conn.query_row("SELECT count(*) FROM tracks", [], |r| r.get(0))?;
        let a = conn.query_row("SELECT count(*) FROM albums", [], |r| r.get(0))?;
        let ar = conn.query_row("SELECT count(DISTINCT albumartist) FROM albums", [], |r| r.get(0))?;
        Ok((t, a, ar))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fts_query_is_sanitised() {
        assert_eq!(fts_query("Hello wor"), Some("\"Hello\"* \"wor\"*".into()));
        assert_eq!(fts_query("a\" OR 1=1 --"), Some("\"a\"* \"OR\"* \"1\"* \"1\"*".into()));
        assert_eq!(fts_query("  -- "), None);
    }
}
