//! Playlists and favourites, stored in the state DB and shared by all
//! clients (DESIGN.md §4.1).
//!
//! Playlist entries keep the MusicBrainz IDs and the library-relative path of
//! a track, plus title/artist/duration for display when the track is missing.
//! They are resolved against the library when read: release track, then
//! recording (preferring the same release), then path. So playlists survive
//! re-encodes, renames and rescans.
//!
//! Favourite keys: tracks by recording MBID (`path:<path>` without one),
//! albums by release-group MBID (`album:<album id>`), artists by artist MBID
//! (`name:<name>`).

use crate::clock::now;
use crate::state::StateDb;
use prmp_library::{Album, AlbumSort, Library, Track};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

/// Most entries a playlist may have.
pub const MAX_ENTRIES: usize = 50_000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub recording_mbid: Option<String>,
    pub release_track_mbid: Option<String>,
    pub release_mbid: Option<String>,
    pub path: Option<String>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub duration_ms: Option<i64>,
}

impl Entry {
    pub fn from_track(t: &Track) -> Self {
        Entry {
            recording_mbid: t.recording_mbid.clone(),
            release_track_mbid: t.release_track_mbid.clone(),
            release_mbid: t.release_mbid.clone(),
            path: Some(t.path.clone()),
            title: Some(t.title.clone()),
            artist: Some(t.artist.clone()),
            duration_ms: t.duration_ms,
        }
    }

    /// The library track this entry stands for, if any.
    pub fn resolve(&self, lib: &Library) -> Option<i64> {
        lib.resolve(
            self.release_track_mbid.as_deref(),
            self.recording_mbid.as_deref(),
            self.release_mbid.as_deref(),
            self.path.as_deref(),
        )
        .ok()
        .flatten()
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Summary {
    pub id: i64,
    pub name: String,
    pub created: i64,
    pub modified: i64,
    pub version: i64,
    pub length: i64,
    pub duration_ms: i64,
}

#[derive(Debug, thiserror::Error)]
pub enum PlError {
    #[error("no such playlist")]
    NotFound,
    #[error("the playlist was changed by someone else (now version {0})")]
    Conflict(i64),
    #[error("{0}")]
    BadRequest(String),
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
}

pub fn check_name(name: &str) -> Result<String, PlError> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > 200 || n.chars().any(char::is_control) {
        return Err(PlError::BadRequest("a playlist name has 1 to 200 characters, without control characters".into()));
    }
    Ok(n.to_string())
}

const SUMMARY: &str = "SELECT p.id, p.name, p.created, p.modified, p.version,
    (SELECT count(*) FROM playlist_entries e WHERE e.playlist = p.id),
    (SELECT coalesce(sum(e.duration_ms), 0) FROM playlist_entries e WHERE e.playlist = p.id)
    FROM playlists p";

fn summary_row(r: &rusqlite::Row) -> rusqlite::Result<Summary> {
    Ok(Summary {
        id: r.get(0)?,
        name: r.get(1)?,
        created: r.get(2)?,
        modified: r.get(3)?,
        version: r.get(4)?,
        length: r.get(5)?,
        duration_ms: r.get(6)?,
    })
}

fn write_entries(tx: &rusqlite::Transaction, id: i64, entries: &[Entry]) -> rusqlite::Result<()> {
    tx.execute("DELETE FROM playlist_entries WHERE playlist = ?1", [id])?;
    let mut stmt = tx.prepare_cached(
        "INSERT INTO playlist_entries(playlist, pos, recording_mbid, release_track_mbid, release_mbid, path,
         title, artist, duration_ms) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
    )?;
    for (i, e) in entries.iter().enumerate() {
        stmt.execute(params![
            id,
            i as i64,
            e.recording_mbid,
            e.release_track_mbid,
            e.release_mbid,
            e.path,
            e.title,
            e.artist,
            e.duration_ms
        ])?;
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FavKind {
    Track,
    Album,
    Artist,
}

impl FavKind {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "track" | "tracks" => Some(FavKind::Track),
            "album" | "albums" => Some(FavKind::Album),
            "artist" | "artists" => Some(FavKind::Artist),
            _ => None,
        }
    }
    fn as_str(self) -> &'static str {
        match self {
            FavKind::Track => "track",
            FavKind::Album => "album",
            FavKind::Artist => "artist",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Favorite {
    pub kind: FavKind,
    pub key: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub added: i64,
}

pub fn track_key(t: &Track) -> String {
    t.recording_mbid.clone().unwrap_or_else(|| format!("path:{}", t.path))
}

pub fn album_key(a: &Album) -> String {
    a.release_group_mbid.clone().unwrap_or_else(|| format!("album:{}", a.id))
}

pub fn artist_key(name: &str, mbid: Option<&str>) -> String {
    mbid.map(str::to_string).unwrap_or_else(|| format!("name:{name}"))
}

/// The entries of playlist `id`, in order.
fn read_entries(conn: &rusqlite::Connection, id: i64) -> Result<Vec<Entry>, PlError> {
    let mut stmt = conn.prepare_cached(
        "SELECT recording_mbid, release_track_mbid, release_mbid, path, title, artist, duration_ms
         FROM playlist_entries WHERE playlist = ?1 ORDER BY pos",
    )?;
    let rows = stmt.query_map([id], |r| {
        Ok(Entry {
            recording_mbid: r.get(0)?,
            release_track_mbid: r.get(1)?,
            release_mbid: r.get(2)?,
            path: r.get(3)?,
            title: r.get(4)?,
            artist: r.get(5)?,
            duration_ms: r.get(6)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

impl StateDb {
    pub fn playlists(&self) -> Result<Vec<Summary>, PlError> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!("{SUMMARY} ORDER BY p.name COLLATE NOCASE, p.id"))?;
        Ok(stmt.query_map([], summary_row)?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn playlist_summary(&self, id: i64) -> Result<Summary, PlError> {
        self.conn()
            .query_row(&format!("{SUMMARY} WHERE p.id = ?1"), [id], summary_row)
            .optional()?
            .ok_or(PlError::NotFound)
    }

    pub fn playlist_entries(&self, id: i64) -> Result<Vec<Entry>, PlError> {
        read_entries(&self.conn(), id)
    }

    pub fn playlist_create(&self, name: &str, entries: &[Entry]) -> Result<Summary, PlError> {
        let name = check_name(name)?;
        if entries.len() > MAX_ENTRIES {
            return Err(PlError::BadRequest(format!("a playlist has at most {MAX_ENTRIES} entries")));
        }
        let id = {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let t = now();
            tx.execute("INSERT INTO playlists(name, created, modified) VALUES(?1, ?2, ?2)", params![name, t])?;
            let id = tx.last_insert_rowid();
            write_entries(&tx, id, entries)?;
            tx.commit()?;
            id
        };
        self.playlist_summary(id)
    }

    fn check_version(conn: &rusqlite::Connection, id: i64, expect: Option<i64>) -> Result<(), PlError> {
        let v: i64 = conn
            .query_row("SELECT version FROM playlists WHERE id = ?1", [id], |r| r.get(0))
            .optional()?
            .ok_or(PlError::NotFound)?;
        match expect {
            Some(e) if e != v => Err(PlError::Conflict(v)),
            _ => Ok(()),
        }
    }

    pub fn playlist_rename(&self, id: i64, name: &str, expect: Option<i64>) -> Result<Summary, PlError> {
        let name = check_name(name)?;
        {
            let conn = self.conn();
            Self::check_version(&conn, id, expect)?;
            conn.execute(
                "UPDATE playlists SET name = ?1, modified = ?2, version = version + 1 WHERE id = ?3",
                params![name, now(), id],
            )?;
        }
        self.playlist_summary(id)
    }

    pub fn playlist_delete(&self, id: i64) -> Result<(), PlError> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM playlist_entries WHERE playlist = ?1", [id])?;
        let n = tx.execute("DELETE FROM playlists WHERE id = ?1", [id])?;
        tx.commit()?;
        if n == 0 { Err(PlError::NotFound) } else { Ok(()) }
    }

    /// Change a playlist's entries atomically, optionally only if it is still
    /// at version `expect`.
    pub fn playlist_edit(
        &self,
        id: i64,
        expect: Option<i64>,
        f: impl FnOnce(&mut Vec<Entry>) -> Result<(), PlError>,
    ) -> Result<Summary, PlError> {
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            Self::check_version(&tx, id, expect)?;
            let mut entries = read_entries(&tx, id)?;
            f(&mut entries)?;
            if entries.len() > MAX_ENTRIES {
                return Err(PlError::BadRequest(format!("a playlist has at most {MAX_ENTRIES} entries")));
            }
            write_entries(&tx, id, &entries)?;
            tx.execute("UPDATE playlists SET modified = ?1, version = version + 1 WHERE id = ?2", params![now(), id])?;
            tx.commit()?;
        }
        self.playlist_summary(id)
    }

    pub fn favorites(&self) -> Result<Vec<Favorite>, PlError> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT kind, key, title, subtitle, added FROM favorites ORDER BY added DESC")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
        let mut out = Vec::new();
        for row in rows {
            let (kind, key, title, subtitle, added) = row?;
            if let Some(kind) = FavKind::parse(&kind) {
                out.push(Favorite { kind, key, title, subtitle, added });
            }
        }
        Ok(out)
    }

    pub fn favorite_set(&self, kind: FavKind, key: &str, title: &str, subtitle: Option<&str>) -> Result<(), PlError> {
        self.conn().execute(
            "INSERT INTO favorites(kind, key, title, subtitle, added) VALUES(?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(kind, key) DO UPDATE SET title = excluded.title, subtitle = excluded.subtitle",
            params![kind.as_str(), key, title, subtitle, now()],
        )?;
        Ok(())
    }

    /// Returns false if there was no such favourite.
    pub fn favorite_remove(&self, kind: FavKind, key: &str) -> Result<bool, PlError> {
        Ok(self.conn().execute("DELETE FROM favorites WHERE kind = ?1 AND key = ?2", params![kind.as_str(), key])? > 0)
    }
}

/// The library track for a track favourite.
pub fn resolve_track_key(lib: &Library, key: &str) -> Option<i64> {
    match key.strip_prefix("path:") {
        Some(p) => lib.resolve(None, None, None, Some(p)),
        None => lib.resolve(None, Some(key), None, None),
    }
    .ok()
    .flatten()
}

/// An album for an album favourite (any release of the release group).
pub fn resolve_album_key(lib: &Library, key: &str) -> Option<Album> {
    match key.strip_prefix("album:") {
        Some(id) => lib.album(id).ok(),
        None => lib.albums(None, Some(key), AlbumSort::Year, 0, 1).ok()?.items.into_iter().next(),
    }
}

// ---- M3U8 ----

/// Export as extended M3U (UTF-8) with paths relative to the library root.
/// MusicBrainz IDs go into `#EXT-X-PRMP` lines, which other players ignore.
pub fn to_m3u8(name: &str, entries: &[Entry]) -> String {
    let mut s = String::from("#EXTM3U\n");
    s.push_str(&format!("#PLAYLIST:{}\n", one_line(name)));
    for e in entries {
        let Some(path) = &e.path else { continue };
        let secs = e.duration_ms.map(|d| (d + 500) / 1000).unwrap_or(-1);
        let label = match (&e.artist, &e.title) {
            (Some(a), Some(t)) if !a.is_empty() => format!("{a} - {t}"),
            (_, Some(t)) => t.clone(),
            _ => String::new(),
        };
        s.push_str(&format!("#EXTINF:{secs},{}\n", one_line(&label)));
        let mut ids = Vec::new();
        if let Some(v) = &e.release_track_mbid {
            ids.push(format!("release_track={v}"));
        }
        if let Some(v) = &e.recording_mbid {
            ids.push(format!("recording={v}"));
        }
        if let Some(v) = &e.release_mbid {
            ids.push(format!("release={v}"));
        }
        if !ids.is_empty() {
            s.push_str(&format!("#EXT-X-PRMP:{}\n", ids.join(";")));
        }
        s.push_str(&one_line(path));
        s.push('\n');
    }
    s
}

fn one_line(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

fn mbid(v: &str) -> Option<String> {
    let v = v.trim().to_ascii_lowercase();
    crate::util::is_mbid(&v).then_some(v)
}

/// Parsed M3U/M3U8: playlist name (from `#PLAYLIST`) and entries, not yet
/// resolved against the library.
pub fn parse_m3u8(text: &str) -> (Option<String>, Vec<Entry>) {
    let mut name = None;
    let mut out = Vec::new();
    let mut cur = Entry::default();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("#PLAYLIST:") {
            name = Some(rest.trim().to_string()).filter(|n| !n.is_empty());
        } else if let Some(rest) = line.strip_prefix("#EXTINF:") {
            let (dur, label) = rest.split_once(',').unwrap_or((rest, ""));
            let dur = dur.split_whitespace().next().and_then(|d| d.parse::<f64>().ok());
            cur.duration_ms = dur.filter(|d| *d >= 0.0).map(|d| (d * 1000.0) as i64);
            let label = label.trim();
            match label.split_once(" - ") {
                Some((a, t)) => {
                    cur.artist = Some(a.trim().to_string());
                    cur.title = Some(t.trim().to_string());
                }
                None if !label.is_empty() => cur.title = Some(label.to_string()),
                None => {}
            }
        } else if let Some(rest) = line.strip_prefix("#EXT-X-PRMP:") {
            for kv in rest.split(';') {
                let Some((k, v)) = kv.split_once('=') else { continue };
                match k.trim() {
                    "release_track" => cur.release_track_mbid = mbid(v),
                    "recording" => cur.recording_mbid = mbid(v),
                    "release" => cur.release_mbid = mbid(v),
                    _ => {}
                }
            }
        } else if line.starts_with('#') {
            continue;
        } else {
            let p = line.strip_prefix("file://").unwrap_or(line).replace('\\', "/");
            cur.path = Some(p);
            out.push(std::mem::take(&mut cur));
        }
    }
    (name, out)
}

/// Resolve imported entries against the library and fill in what the library
/// knows. Paths may be absolute (under the library root or elsewhere: then
/// the last two components, `Artist_Album/file.opus`, are tried). Returns the
/// number of entries that were not found; they are kept, so that a later scan
/// can still find them.
pub fn resolve_import(lib: &Library, entries: &mut [Entry]) -> usize {
    let root = lib.root().to_string_lossy().trim_end_matches('/').to_string();
    let mut missing = 0;
    for e in entries.iter_mut() {
        let mut found = None;
        if let Some(p) = e.path.clone() {
            let rel = p.strip_prefix(&format!("{root}/")).unwrap_or(&p).trim_start_matches("./").to_string();
            let tail: Vec<&str> = rel.rsplitn(3, '/').collect();
            let mut candidates = vec![rel.clone()];
            if tail.len() >= 2 {
                candidates.push(format!("{}/{}", tail[1], tail[0]));
            }
            for c in candidates {
                let probe = Entry { path: Some(c), ..e.clone() };
                if let Some(id) = probe.resolve(lib) {
                    found = Some(id);
                    break;
                }
            }
        } else {
            found = e.resolve(lib);
        }
        match found.and_then(|id| lib.track(id).ok()) {
            Some(t) => *e = Entry::from_track(&t),
            None => missing += 1,
        }
    }
    missing
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(n: u32) -> Entry {
        Entry {
            recording_mbid: Some(format!("00000000-0000-0000-0000-{n:012}")),
            path: Some(format!("A_B/{n:02} T.opus")),
            title: Some(format!("T{n}")),
            artist: Some("A".into()),
            duration_ms: Some(1000 * n as i64),
            ..Default::default()
        }
    }

    /// Two devices add to one playlist at the same time: nothing is lost.
    #[test]
    fn edits_at_the_same_time() {
        let dir = tempfile::tempdir().unwrap();
        let db = StateDb::open(&dir.path().join("s.db")).unwrap();
        let id = db.playlist_create("Both", &[]).unwrap().id;
        std::thread::scope(|s| {
            for from in [0, 100] {
                let db = &db;
                s.spawn(move || {
                    for n in 0..40 {
                        db.playlist_edit(id, None, |e| {
                            e.push(entry(from + n));
                            Ok(())
                        })
                        .unwrap();
                    }
                });
            }
        });
        assert_eq!(db.playlist_entries(id).unwrap().len(), 80);
    }

    #[test]
    fn playlists_crud_and_versions() {
        let dir = tempfile::tempdir().unwrap();
        let db = StateDb::open(&dir.path().join("s.db")).unwrap();
        assert!(db.playlist_create("  ", &[]).is_err());
        let p = db.playlist_create(" Evening ", &[entry(1), entry(2)]).unwrap();
        assert_eq!((p.name.as_str(), p.length, p.duration_ms, p.version), ("Evening", 2, 3000, 1));
        let p2 = db.playlist_edit(p.id, Some(1), |e| {
            e.push(entry(3));
            e.swap(0, 2);
            Ok(())
        });
        let p2 = p2.unwrap();
        assert_eq!((p2.length, p2.version), (3, 2));
        assert_eq!(db.playlist_entries(p.id).unwrap()[0], entry(3));
        assert!(matches!(db.playlist_edit(p.id, Some(1), |_| Ok(())), Err(PlError::Conflict(2))));
        assert!(matches!(db.playlist_rename(p.id, "Night", Some(1)), Err(PlError::Conflict(2))));
        assert_eq!(db.playlist_rename(p.id, "Night", None).unwrap().version, 3);
        db.playlist_create("Abc", &[]).unwrap();
        let names: Vec<String> = db.playlists().unwrap().into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["Abc", "Night"]);
        db.playlist_delete(p.id).unwrap();
        assert!(matches!(db.playlist_summary(p.id), Err(PlError::NotFound)));
        assert!(db.playlist_entries(p.id).unwrap().is_empty());
        assert!(matches!(db.playlist_delete(p.id), Err(PlError::NotFound)));
    }

    #[test]
    fn favorites() {
        let dir = tempfile::tempdir().unwrap();
        let db = StateDb::open(&dir.path().join("s.db")).unwrap();
        db.favorite_set(FavKind::Track, "k1", "Song", Some("Artist")).unwrap();
        db.favorite_set(FavKind::Track, "k1", "Song 2", None).unwrap();
        db.favorite_set(FavKind::Album, "k2", "Album", None).unwrap();
        let f = db.favorites().unwrap();
        assert_eq!(f.len(), 2);
        assert!(f.iter().any(|f| f.kind == FavKind::Track && f.title == "Song 2"));
        assert!(db.favorite_remove(FavKind::Track, "k1").unwrap());
        assert!(!db.favorite_remove(FavKind::Track, "k1").unwrap());
        assert!(!db.favorite_remove(FavKind::Artist, "k2").unwrap());
    }

    #[test]
    fn m3u8_round_trip() {
        let mut e = entry(7);
        e.release_track_mbid = Some("11111111-2222-3333-4444-555555555555".into());
        let text = to_m3u8("My list", &[e.clone(), Entry { path: None, ..entry(1) }]);
        assert!(text.starts_with("#EXTM3U\n#PLAYLIST:My list\n#EXTINF:7,A - T7\n#EXT-X-PRMP:release_track="));
        let (name, parsed) = parse_m3u8(&text);
        assert_eq!(name.as_deref(), Some("My list"));
        assert_eq!(parsed, vec![e]);
    }

    #[test]
    fn m3u8_foreign() {
        let text = "\u{feff}#EXTM3U\r\n#EXTINF:123.4 tvg-x=1,Just a title\r\n/music/X_Y/01.opus\r\n\r\n# comment\r\nfile://C:\\m\\Z_W\\02.opus\r\n#EXT-X-PRMP:recording=bad;release=AAAAAAAA-0000-0000-0000-000000000000\r\nrel/03.opus\n";
        let (name, p) = parse_m3u8(text);
        assert_eq!(name, None);
        assert_eq!(p.len(), 3);
        assert_eq!((p[0].title.as_deref(), p[0].duration_ms), (Some("Just a title"), Some(123_400)));
        assert_eq!(p[0].path.as_deref(), Some("/music/X_Y/01.opus"));
        assert_eq!(p[1].path.as_deref(), Some("C:/m/Z_W/02.opus"));
        assert_eq!(p[2].recording_mbid, None);
        assert_eq!(p[2].release_mbid.as_deref(), Some("aaaaaaaa-0000-0000-0000-000000000000"));
    }
}
