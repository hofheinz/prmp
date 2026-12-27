//! Live TV (IPTV): one channel list, put together from M3U playlists (a
//! provider's, a FRITZ!Box Cable's, the broadcasters' own streams) and
//! single channels, and edited in the apps (0.7.17: added to, reordered,
//! renamed, removed); played by mpv like a video. Channels are numbered in
//! list order, hidden ones skipped, as on a TV.
//!
//! Stored in `state_dir/tv.db` (SQLite; the schema is created if missing
//! and newer columns, such as `epg_id`, are added in place). The guide
//! lives in the metadata folder ([`crate::tv_guide`]), where it comes from
//! in `state_dir/tv-guide-source.json` ([`crate::tv_guide_update`]).

use crate::db::{Db, has_column};
use crate::util::clip_opt;
use rusqlite::{OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// At most this many channels are imported.
pub const MAX_CHANNELS: usize = 3000;
/// Largest playlist accepted.
pub const MAX_PLAYLIST_BYTES: usize = 4 << 20;

/// A channel as the playlist describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub url: String,
    pub logo: Option<String>,
    pub group: Option<String>,
    /// The programme guide's id for the channel (`tvg-id`).
    pub epg_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Channel {
    pub id: i64,
    /// Position among the visible channels, from 1; 0 for hidden ones.
    pub number: u32,
    pub name: String,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub epg_id: Option<String>,
    pub hidden: bool,
}

/// Stream URLs mpv may open: multicast (udp/rtp) and network streams.
pub fn allowed_url(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else { return false };
    matches!(scheme.to_ascii_lowercase().as_str(), "udp" | "rtp" | "rtsp" | "http" | "https")
        && !rest.is_empty()
        && url.len() <= 2048
        && !url.chars().any(|c| c.is_control() || c.is_whitespace())
}

/// `key="value"` attributes of an `#EXTINF` line, and its title (after
/// the first comma outside quotes).
fn extinf(line: &str) -> (Vec<(String, String)>, String) {
    let body = line.trim_start_matches("#EXTINF:");
    let mut in_quote = false;
    let mut split = body.len();
    for (i, c) in body.char_indices() {
        match c {
            '"' => in_quote = !in_quote,
            ',' if !in_quote => {
                split = i;
                break;
            }
            _ => {}
        }
    }
    let (head, title) = (&body[..split], body.get(split + 1..).unwrap_or(""));
    let mut attrs = Vec::new();
    let mut rest = head;
    while let Some(eq) = rest.find("=\"") {
        let key = rest[..eq].rsplit(|c: char| c.is_whitespace()).next().unwrap_or("").to_ascii_lowercase();
        let after = &rest[eq + 2..];
        let Some(end) = after.find('"') else { break };
        attrs.push((key, after[..end].to_string()));
        rest = &after[end + 1..];
    }
    (attrs, title.trim().to_string())
}

/// The channels of an M3U/M3U8 playlist, and how many entries were left
/// out (not a stream URL we play, or over the limit).
pub fn parse_m3u(text: &str) -> (Vec<Entry>, usize) {
    let mut out = Vec::new();
    let mut skipped = 0;
    let (mut name, mut logo, mut group, mut grp_line, mut epg_id) = (None, None, None, None, None);
    for line in text.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() {
            continue;
        }
        if line.starts_with("#EXTINF:") {
            let (attrs, title) = extinf(line);
            let attr = |k: &str| attrs.iter().find(|(a, _)| a == k).and_then(|(_, v)| clip_opt(Some(v), 2048));
            name = clip_opt(Some(&title), 200).or_else(|| attr("tvg-name"));
            logo = attr("tvg-logo").filter(|l| l.starts_with("https://") || l.starts_with("http://"));
            group = attr("group-title");
            epg_id = attr("tvg-id").and_then(|i| clip_opt(Some(&i), 200));
        } else if let Some(g) = line.strip_prefix("#EXTGRP:") {
            grp_line = clip_opt(Some(g), 200);
        } else if line.starts_with('#') {
            // #EXTM3U, #EXTVLCOPT and the like.
        } else {
            if allowed_url(line) && out.len() < MAX_CHANNELS {
                let n = out.len() + 1;
                out.push(Entry {
                    name: name.take().unwrap_or_else(|| format!("Channel {n}")),
                    url: line.to_string(),
                    logo: logo.take(),
                    group: group.take().or_else(|| grp_line.take()).and_then(|g| clip_opt(Some(&g), 200)),
                    epg_id: epg_id.take(),
                });
            } else {
                skipped += 1;
            }
            (name, logo, group, grp_line, epg_id) = (None, None, None, None, None);
        }
    }
    (out, skipped)
}

#[derive(Debug, Default, Serialize, PartialEq, Eq)]
pub struct ImportStats {
    /// Channels in the playlist.
    pub channels: usize,
    /// Of these, known before: kept their id, place (when added) and hidden flag.
    pub kept: usize,
    /// New in the list.
    pub added: usize,
    pub removed: usize,
    /// Entries of the playlist that are no stream we play (or over the limit).
    pub skipped: usize,
}

/// What an import does with the list.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImportMode {
    /// The playlist becomes the list (channels known by their URL keep
    /// their id and hidden flag; the others go).
    #[default]
    Replace,
    /// The playlist's channels not in the list yet are added at its end;
    /// the others stay as they are.
    Add,
}

/// A change to one channel; unset fields stay. An empty logo, group or
/// guide id removes it.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Edit {
    pub name: Option<String>,
    pub url: Option<String>,
    pub logo: Option<String>,
    pub group: Option<String>,
    pub epg_id: Option<String>,
    pub hidden: Option<bool>,
}

/// A request the list cannot take (shown to the user as it is).
#[derive(Debug, thiserror::Error)]
pub enum ListError {
    #[error("{0}")]
    Bad(String),
    #[error("no such channel")]
    NotFound,
    #[error(transparent)]
    Db(#[from] rusqlite::Error),
}

fn bad<T>(msg: impl Into<String>) -> Result<T, ListError> {
    Err(ListError::Bad(msg.into()))
}

/// A channel given by hand (name and stream address, the rest optional).
pub fn entry(
    name: &str,
    url: &str,
    logo: Option<&str>,
    group: Option<&str>,
    epg_id: Option<&str>,
) -> Result<Entry, ListError> {
    let Some(name) = clip_opt(Some(name), 200) else { return bad("a channel needs a name") };
    let url = url.trim();
    if !allowed_url(url) {
        return bad("not a stream address (udp://, rtp://, rtsp://, http:// or https://)");
    }
    let logo = match logo.map(str::trim).filter(|l| !l.is_empty()) {
        Some(l) if (l.starts_with("https://") || l.starts_with("http://")) && allowed_url(l) => Some(l.to_string()),
        Some(_) => return bad("a logo is an http(s) address"),
        None => None,
    };
    Ok(Entry {
        name,
        url: url.to_string(),
        logo,
        group: group.and_then(|g| clip_opt(Some(g), 200)),
        epg_id: epg_id.and_then(|e| clip_opt(Some(e), 200)),
    })
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS channels (
    id INTEGER PRIMARY KEY,
    position INTEGER NOT NULL,
    name TEXT NOT NULL,
    url TEXT NOT NULL,
    logo TEXT,
    grp TEXT,
    hidden INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);
";

/// Give the channels positions 0, 1, … in this order.
fn renumber(tx: &Transaction, order: &[i64]) -> rusqlite::Result<()> {
    let mut q = tx.prepare("UPDATE channels SET position = ?2 WHERE id = ?1")?;
    for (pos, id) in order.iter().enumerate() {
        q.execute(params![id, pos as i64])?;
    }
    Ok(())
}

fn order(tx: &Transaction) -> rusqlite::Result<Vec<(i64, String)>> {
    let mut q = tx.prepare("SELECT id, url FROM channels ORDER BY position, id")?;
    q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
}

/// Add a channel at `position`: its id. An id is never given twice (0.8.57;
/// before, a new channel could get a removed one's, and with it its
/// programmes, planned recordings and remote keys).
fn insert(tx: &Transaction, position: i64, e: &Entry) -> rusqlite::Result<i64> {
    let id: i64 = tx.query_row("SELECT CAST(value AS INTEGER) FROM kv WHERE key = 'next_id'", [], |r| r.get(0))?;
    tx.execute("UPDATE kv SET value = ?1 WHERE key = 'next_id'", [(id + 1).to_string()])?;
    tx.execute(
        "INSERT INTO channels(id, position, name, url, logo, grp, epg_id) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![id, position, e.name, e.url, e.logo, e.group, e.epg_id],
    )?;
    Ok(id)
}

/// Note that names or guide ids changed (the guide is matched again).
fn touch(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute("INSERT OR REPLACE INTO kv(key, value) VALUES('changed', ?1)", [crate::clock::now().to_string()])?;
    Ok(())
}

/// A channel reached and left again by channel up or down within this time
/// was only passed through on the way to another: it does not count as the
/// previous channel (0.8.33).
const PASSING: Duration = Duration::from_secs(10);

pub struct Channels {
    db: Db,
    /// When the channel playing was switched to, and whether by channel up
    /// or down (see [`PASSING`]).
    arrived: Mutex<Option<(Instant, bool)>>,
    pub guide: crate::tv_guide::GuideStore,
    /// Where the guide comes from (an address the player fetches).
    pub source: crate::tv_guide_update::SourceStore,
    /// Who uses the box the channels come from.
    pub tuner: std::sync::Arc<crate::dvb_guide::Tuner>,
}

impl Channels {
    pub fn open(state_dir: &Path, guide_dir: &Path) -> anyhow::Result<Self> {
        let db = Db::open(&state_dir.join("tv.db"), &[SCHEMA])?;
        let conn = db.conn();
        // A list from before the guide (0.7.0).
        if !has_column(&conn, "channels", "epg_id")? {
            conn.execute_batch("ALTER TABLE channels ADD COLUMN epg_id TEXT")?;
        }
        conn.execute(
            "INSERT OR IGNORE INTO kv(key, value) SELECT 'next_id', COALESCE(MAX(id), 0) + 1 FROM channels",
            [],
        )?;
        drop(conn);
        Ok(Channels {
            db,
            arrived: Mutex::new(None),
            guide: crate::tv_guide::GuideStore::open(guide_dir, state_dir),
            source: crate::tv_guide_update::SourceStore::open(state_dir),
            tuner: Default::default(),
        })
    }

    /// All channels in list order, with their numbers.
    pub fn list(&self) -> anyhow::Result<Vec<Channel>> {
        let conn = self.db.conn();
        let mut q = conn.prepare("SELECT id, name, url, logo, grp, hidden, epg_id FROM channels ORDER BY position")?;
        let mut n = 0;
        let rows = q.query_map([], |r| {
            Ok(Channel {
                id: r.get(0)?,
                number: 0,
                name: r.get(1)?,
                url: r.get(2)?,
                logo: r.get(3)?,
                group: r.get(4)?,
                hidden: r.get::<_, i64>(5)? != 0,
                epg_id: r.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for c in rows {
            let mut c = c?;
            if !c.hidden {
                n += 1;
                c.number = n;
            }
            out.push(c);
        }
        Ok(out)
    }

    pub fn get(&self, id: i64) -> anyhow::Result<Option<Channel>> {
        Ok(self.list()?.into_iter().find(|c| c.id == id))
    }

    pub fn by_number(&self, number: u32) -> anyhow::Result<Option<Channel>> {
        Ok(self.list()?.into_iter().find(|c| c.number == number && number > 0))
    }

    /// The visible channel `delta` places from `from` (wrapping around);
    /// without `from` the first (or last) one.
    pub fn step(&self, from: Option<i64>, delta: i32) -> anyhow::Result<Option<Channel>> {
        let visible: Vec<Channel> = self.list()?.into_iter().filter(|c| !c.hidden).collect();
        if visible.is_empty() {
            return Ok(None);
        }
        let n = visible.len() as i64;
        let i = match from.and_then(|id| visible.iter().position(|c| c.id == id)) {
            Some(i) => (i as i64 + delta as i64).rem_euclid(n),
            None if delta < 0 => n - 1,
            None => 0,
        };
        Ok(visible.into_iter().nth(i as usize))
    }

    /// Take a playlist's channels: as the list, or added to it (`mode`).
    pub fn import(&self, entries: &[Entry], skipped: usize, mode: ImportMode) -> anyhow::Result<ImportStats> {
        if mode == ImportMode::Add {
            return self.add_all(entries, skipped);
        }
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        let old = order(&tx)?;
        let mut stats = ImportStats { channels: entries.len(), skipped, ..Default::default() };
        let mut keep: Vec<i64> = Vec::new();
        for (pos, e) in entries.iter().enumerate() {
            match old.iter().find(|(id, u)| *u == e.url && !keep.contains(id)) {
                Some((id, _)) => {
                    tx.execute(
                        // A guide ID paired by hand stays when the playlist has none.
                        "UPDATE channels SET position = ?2, name = ?3, logo = ?4, grp = ?5, epg_id = COALESCE(?6, epg_id) WHERE id = ?1",
                        params![id, pos as i64, e.name, e.logo, e.group, e.epg_id],
                    )?;
                    keep.push(*id);
                    stats.kept += 1;
                }
                None => {
                    keep.push(insert(&tx, pos as i64, e)?);
                    stats.added += 1;
                }
            }
        }
        for (id, _) in &old {
            if !keep.contains(id) {
                tx.execute("DELETE FROM channels WHERE id = ?1", [id])?;
                stats.removed += 1;
            }
        }
        touch(&tx)?;
        tx.commit()?;
        drop(conn);
        self.guide.keep_only(&keep)?;
        self.source.list_changed();
        Ok(stats)
    }

    /// Add a playlist's channels that are not in the list yet (by URL) at
    /// its end, up to [`MAX_CHANNELS`] in all.
    fn add_all(&self, entries: &[Entry], skipped: usize) -> anyhow::Result<ImportStats> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        let mut urls: Vec<String> = order(&tx)?.into_iter().map(|(_, u)| u).collect();
        let mut stats = ImportStats { channels: entries.len(), skipped, ..Default::default() };
        for e in entries {
            if urls.contains(&e.url) {
                stats.kept += 1;
            } else if urls.len() >= MAX_CHANNELS {
                stats.skipped += 1;
            } else {
                insert(&tx, urls.len() as i64, e)?;
                urls.push(e.url.clone());
                stats.added += 1;
            }
        }
        let ids: Vec<i64> = order(&tx)?.into_iter().map(|(id, _)| id).collect();
        renumber(&tx, &ids)?;
        touch(&tx)?;
        tx.commit()?;
        self.source.list_changed();
        Ok(stats)
    }

    /// Add one channel, at list place `at` (from 0; none: at the end).
    pub fn add(&self, e: &Entry, at: Option<usize>) -> Result<i64, ListError> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        let old = order(&tx)?;
        if let Some(n) = old.iter().position(|(_, u)| *u == e.url) {
            return bad(format!("this stream is in the list already (place {})", n + 1));
        }
        if old.len() >= MAX_CHANNELS {
            return bad(format!("the list has {MAX_CHANNELS} channels, the most it can have"));
        }
        let id = insert(&tx, 0, e)?;
        let mut ids: Vec<i64> = old.into_iter().map(|(id, _)| id).collect();
        ids.insert(at.unwrap_or(ids.len()).min(ids.len()), id);
        renumber(&tx, &ids)?;
        touch(&tx)?;
        tx.commit()?;
        self.source.list_changed();
        Ok(id)
    }

    /// Change one channel.
    pub fn edit(&self, id: i64, e: Edit) -> Result<(), ListError> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        let old = order(&tx)?;
        let Some((_, url)) = old.iter().find(|(i, _)| *i == id) else { return Err(ListError::NotFound) };
        let cur: (String, Option<String>, Option<String>, Option<String>) =
            tx.query_row("SELECT name, logo, grp, epg_id FROM channels WHERE id = ?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })?;
        let new_url = e.url.as_deref().map(str::trim).unwrap_or(url);
        if new_url != url && old.iter().any(|(i, u)| *i != id && u == new_url) {
            return bad("this stream is in the list already");
        }
        let checked = entry(
            e.name.as_deref().unwrap_or(&cur.0),
            new_url,
            e.logo.as_deref().or(cur.1.as_deref()),
            e.group.as_deref().or(cur.2.as_deref()),
            e.epg_id.as_deref().or(cur.3.as_deref()),
        )?;
        tx.execute(
            "UPDATE channels SET name = ?2, url = ?3, logo = ?4, grp = ?5, epg_id = ?6 WHERE id = ?1",
            params![id, checked.name, checked.url, checked.logo, checked.group, checked.epg_id],
        )?;
        if let Some(h) = e.hidden {
            tx.execute("UPDATE channels SET hidden = ?2 WHERE id = ?1", params![id, h as i64])?;
        }
        let renamed = checked.name != cur.0 || checked.epg_id != cur.3;
        if renamed {
            touch(&tx)?;
        }
        tx.commit()?;
        if renamed {
            self.source.list_changed();
        }
        Ok(())
    }

    /// Take a channel out of the list, and its programmes out of the
    /// guide; returns false if there is none.
    pub fn remove(&self, id: i64) -> anyhow::Result<bool> {
        if self.db.conn().execute("DELETE FROM channels WHERE id = ?1", [id])? == 0 {
            return Ok(false);
        }
        self.guide.keep_only(&self.ids()?)?;
        Ok(true)
    }

    /// The ids of all channels.
    pub fn ids(&self) -> anyhow::Result<Vec<i64>> {
        Ok(self.list()?.into_iter().map(|c| c.id).collect())
    }

    /// Move a channel to list place `to` (from 0, counted without it; past
    /// the end: last), as the radio favourites.
    pub fn move_to(&self, id: i64, to: usize) -> Result<(), ListError> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        let mut ids: Vec<i64> = order(&tx)?.into_iter().map(|(id, _)| id).collect();
        let Some(from) = ids.iter().position(|i| *i == id) else { return Err(ListError::NotFound) };
        ids.remove(from);
        ids.insert(to.min(ids.len()), id);
        renumber(&tx, &ids)?;
        tx.commit()?;
        Ok(())
    }

    /// When channel names or guide ids last changed (unix seconds; 0: not
    /// since 0.7.17).
    pub fn changed(&self) -> i64 {
        let conn = self.db.conn();
        conn.query_row("SELECT value FROM kv WHERE key = 'changed'", [], |r| r.get::<_, String>(0))
            .optional()
            .ok()
            .flatten()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    }

    /// The channel watched last (while one plays: that one).
    pub fn last(&self) -> Option<i64> {
        self.kept("last")
    }

    /// The channel watched before [`last`](Self::last) (0.8.33).
    pub fn previous(&self) -> Option<i64> {
        self.kept("previous")
    }

    fn kept(&self, key: &str) -> Option<i64> {
        let conn = self.db.conn();
        conn.query_row("SELECT value FROM kv WHERE key = ?1", [key], |r| r.get::<_, String>(0))
            .optional()
            .ok()
            .flatten()
            .and_then(|v| v.parse().ok())
    }

    /// Channel `id` plays now, chosen by channel up or down (`stepped`) or
    /// otherwise. The one before is the previous channel, unless it was
    /// only passed through ([`PASSING`]): then the one before that stays.
    pub fn switched(&self, id: i64, stepped: bool) {
        self.switched_at(id, stepped, Instant::now());
    }

    fn switched_at(&self, id: i64, stepped: bool, now: Instant) {
        let last = self.last();
        if last == Some(id) {
            return;
        }
        let arrived = self.arrived.lock().unwrap().replace((now, stepped));
        let passed = stepped && arrived.is_some_and(|(at, s)| s && now.duration_since(at) < PASSING);
        // Never the channel playing itself: stepping there and back again.
        let previous = last.filter(|_| !passed || self.previous() == Some(id));
        let conn = self.db.conn();
        for (key, value) in [("previous", previous), ("last", Some(id))] {
            if let Some(v) = value {
                let _ =
                    conn.execute("INSERT OR REPLACE INTO kv(key, value) VALUES(?1, ?2)", [key.into(), v.to_string()]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAYLIST: &str = "\u{feff}#EXTM3U
#EXTINF:-1 tvg-id=\"srf1.ch\" tvg-logo=\"https://logos.example/srf1.png\" group-title=\"Schweiz, DE\",SRF 1 HD
udp://@239.77.0.1:5000
#EXTINF:0 tvg-name=\"Fallback Name\",
#EXTVLCOPT:network-caching=1000
rtp://@239.77.0.2:5000
#EXTINF:-1,Local File
file:///etc/passwd
#EXTGRP:News
#EXTINF:-1 tvg-logo=\"javascript:x\",News 24
http://192.168.1.5:8001/1:0:19:1
";

    /// Until 0.8.57 the file had no version; its first one is the same
    /// tables.
    #[test]
    fn a_file_without_a_version() {
        let d = tempfile::tempdir().unwrap();
        let open = || Channels::open(d.path(), d.path()).unwrap();
        let (e, _) = parse_m3u(PLAYLIST);
        open().import(&e, 0, ImportMode::Replace).unwrap();
        let version = |to: Option<i64>| {
            let c = rusqlite::Connection::open(d.path().join("tv.db")).unwrap();
            if let Some(v) = to {
                c.pragma_update(None, "user_version", v).unwrap();
            }
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap()
        };
        assert_eq!(version(Some(0)), 0);
        assert_eq!(open().list().unwrap().len(), 3);
        assert_eq!(version(None), 1);
    }

    #[test]
    fn m3u() {
        let (e, skipped) = parse_m3u(PLAYLIST);
        assert_eq!(skipped, 1, "file:// is not a stream");
        assert_eq!(e.len(), 3);
        assert_eq!(e[0].name, "SRF 1 HD");
        assert_eq!(e[0].url, "udp://@239.77.0.1:5000");
        assert_eq!(e[0].logo.as_deref(), Some("https://logos.example/srf1.png"));
        assert_eq!(e[0].group.as_deref(), Some("Schweiz, DE"), "a comma inside quotes");
        assert_eq!(e[1].name, "Fallback Name");
        assert_eq!(e[2].group.as_deref(), Some("News"));
        assert_eq!(e[2].logo, None, "only http(s) logos");
        assert!(!allowed_url("udp://"));
        assert!(!allowed_url("http://a b"));
        assert!(allowed_url("RTSP://cam.local/live"));
    }

    #[test]
    fn store() {
        let dir = tempfile::tempdir().unwrap();
        let ch = Channels::open(dir.path(), &dir.path().join("tv")).unwrap();
        let (e, skipped) = parse_m3u(PLAYLIST);
        let s = ch.import(&e, skipped, ImportMode::Replace).unwrap();
        assert_eq!(s, ImportStats { channels: 3, kept: 0, added: 3, removed: 0, skipped: 1 });
        let l = ch.list().unwrap();
        assert_eq!(l.iter().map(|c| c.number).collect::<Vec<_>>(), [1, 2, 3]);
        // Hide the second: numbers close up, stepping skips it.
        assert!(ch.edit(l[1].id, Edit { hidden: Some(true), ..Edit::default() }).is_ok());
        let l = ch.list().unwrap();
        assert_eq!(l.iter().map(|c| c.number).collect::<Vec<_>>(), [1, 0, 2]);
        assert_eq!(ch.by_number(2).unwrap().unwrap().name, "News 24");
        assert_eq!(ch.step(Some(l[0].id), 1).unwrap().unwrap().id, l[2].id);
        assert_eq!(ch.step(Some(l[0].id), -1).unwrap().unwrap().id, l[2].id, "wraps around");
        assert_eq!(ch.step(None, -1).unwrap().unwrap().id, l[2].id);
        // A new playlist: same URLs keep id and hidden flag, others go.
        let (mut e2, _) = parse_m3u(PLAYLIST);
        e2.remove(0);
        e2.push(Entry {
            name: "New".into(),
            url: "udp://@239.77.0.9:5000".into(),
            logo: None,
            group: None,
            epg_id: None,
        });
        let s = ch.import(&e2, 0, ImportMode::Replace).unwrap();
        assert_eq!((s.kept, s.removed), (2, 1));
        let l2 = ch.list().unwrap();
        assert_eq!(l2[0].id, l[1].id);
        assert!(l2[0].hidden);
        assert_eq!(l2.iter().map(|c| c.number).collect::<Vec<_>>(), [0, 1, 2]);
        ch.switched(l2[1].id, false);
        assert_eq!(ch.last(), Some(l2[1].id));
    }

    #[test]
    fn previous_channel() {
        let dir = tempfile::tempdir().unwrap();
        let ch = Channels::open(dir.path(), dir.path()).unwrap();
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        let now = |ch: &Channels| (ch.previous(), ch.last());
        ch.switched_at(1, false, at(0));
        assert_eq!(now(&ch), (None, Some(1)));
        // Back and forth, however quickly.
        ch.switched_at(5, false, at(1));
        assert_eq!(now(&ch), (Some(1), Some(5)));
        ch.switched_at(1, false, at(2));
        assert_eq!(now(&ch), (Some(5), Some(1)));
        // The same channel again (from live) changes nothing.
        ch.switched_at(1, false, at(3));
        assert_eq!(now(&ch), (Some(5), Some(1)));
        // Channel up to 4: those passed on the way do not count.
        for (id, s) in [(2, 60), (3, 62), (4, 65)] {
            ch.switched_at(id, true, at(s));
            assert_eq!(now(&ch), (Some(1), Some(id)));
        }
        // Watched for a while, 4 counts.
        ch.switched_at(5, true, at(90));
        assert_eq!(now(&ch), (Some(4), Some(5)));
        // One up and down again: the one looked at, not the one playing.
        ch.switched_at(4, true, at(93));
        assert_eq!(now(&ch), (Some(5), Some(4)));
        // Kept over a restart.
        drop(ch);
        assert_eq!(now(&Channels::open(dir.path(), dir.path()).unwrap()), (Some(5), Some(4)));
    }

    #[test]
    fn shipped_public_channels() {
        // deploy/channels/de-public.m3u: every entry a channel, https only,
        // each with a guide id and a group.
        let (e, skipped) = parse_m3u(include_str!("../../../deploy/channels/de-public.m3u"));
        assert_eq!((e.len(), skipped), (37, 0));
        assert!(e.iter().all(|c| c.url.starts_with("https://") && c.epg_id.is_some() && c.group.is_some()), "{e:?}");
        assert_eq!((e[0].name.as_str(), e[1].name.as_str()), ("Das Erste", "ZDF"));
        let mut urls: Vec<&str> = e.iter().map(|c| c.url.as_str()).collect();
        urls.sort();
        urls.dedup();
        assert_eq!(urls.len(), 37);
    }

    /// A FRITZ!Box Cable's playlist as it sends it (tvhd.m3u).
    const FRITZBOX: &str = "#EXTM3U
#EXTINF:0,Das Erste HD
#EXTVLCOPT:network-caching=1000
rtsp://192.168.178.1:554/?avm=1&freq=330&bw=8&msys=dvbc&mtype=256qam&sr=6900&specinv=1&pids=0,16,17,18,20,5100,5101,5102
#EXTINF:0,ZDF HD
#EXTVLCOPT:network-caching=1000
rtsp://192.168.178.1:554/?avm=1&freq=450&bw=8&msys=dvbc&mtype=256qam&sr=6900&specinv=1&pids=0,16,17,18,20,6100,6110,6120
";

    #[test]
    fn one_list_from_several_sources() {
        let dir = tempfile::tempdir().unwrap();
        let ch = Channels::open(dir.path(), &dir.path().join("tv")).unwrap();
        assert_eq!(ch.changed(), 0);
        let (e, skipped) = parse_m3u(PLAYLIST);
        ch.import(&e, skipped, ImportMode::Replace).unwrap();
        let names = |ch: &Channels| ch.list().unwrap().into_iter().map(|c| c.name).collect::<Vec<_>>();
        // The FRITZ!Box's channels added: at the end, the others stay.
        let (f, skipped) = parse_m3u(FRITZBOX);
        assert_eq!((f.len(), skipped), (2, 0));
        assert!(f[0].url.starts_with("rtsp://192.168.178.1:554/?avm=1&freq=330"), "{}", f[0].url);
        let s = ch.import(&f, 0, ImportMode::Add).unwrap();
        assert_eq!((s.added, s.kept, s.removed), (2, 0, 0));
        assert_eq!(names(&ch), ["SRF 1 HD", "Fallback Name", "News 24", "Das Erste HD", "ZDF HD"]);
        assert!(ch.changed() > 0);
        // Again: nothing twice.
        let s = ch.import(&f, 0, ImportMode::Add).unwrap();
        assert_eq!((s.added, s.kept), (0, 2));
        assert_eq!(ch.list().unwrap().len(), 5);
        // One by hand, at place 2; the same stream again is refused.
        let one = entry(
            " 3sat ",
            "https://zdf-hls-18.akamaized.net/hls/live/2016501/dach/high/master.m3u8",
            None,
            Some("ZDF"),
            Some("3sat.de"),
        )
        .unwrap();
        let id = ch.add(&one, Some(1)).unwrap();
        assert_eq!(names(&ch)[..3], ["SRF 1 HD", "3sat", "Fallback Name"]);
        assert!(matches!(ch.add(&one, None), Err(ListError::Bad(_))));
        assert!(entry("x", "file:///etc/passwd", None, None, None).is_err());
        assert!(entry("", "udp://@239.0.0.1:1234", None, None, None).is_err());
        assert!(entry("x", "udp://@239.0.0.1:1234", Some("javascript:x"), None, None).is_err());
        // Moved to the end, then to the top.
        ch.move_to(id, 99).unwrap();
        assert_eq!(names(&ch).last().unwrap(), "3sat");
        ch.move_to(id, 0).unwrap();
        assert_eq!(ch.list().unwrap()[0].id, id);
        assert_eq!(ch.by_number(1).unwrap().unwrap().id, id);
        assert!(matches!(ch.move_to(12345, 0), Err(ListError::NotFound)));
        // Renamed, given a guide id, a group removed, hidden.
        ch.edit(
            id,
            Edit {
                name: Some("3sat HD".into()),
                epg_id: Some("3sat.de@HD".into()),
                group: Some("".into()),
                hidden: Some(true),
                ..Edit::default()
            },
        )
        .unwrap();
        let c = ch.get(id).unwrap().unwrap();
        assert_eq!(
            (c.name.as_str(), c.epg_id.as_deref(), c.group.as_deref(), c.hidden, c.number),
            ("3sat HD", Some("3sat.de@HD"), None, true, 0)
        );
        assert_eq!(c.url, one.url, "unchanged");
        let taken = ch.list().unwrap()[1].url.clone();
        assert!(matches!(ch.edit(id, Edit { url: Some(taken), ..Edit::default() }), Err(ListError::Bad(_))));
        assert!(matches!(ch.edit(id, Edit { name: Some(" ".into()), ..Edit::default() }), Err(ListError::Bad(_))));
        assert!(matches!(ch.edit(777, Edit::default()), Err(ListError::NotFound)));
        // Removed.
        assert!(ch.remove(id).unwrap());
        assert!(!ch.remove(id).unwrap());
        // Its id is not given again.
        let last = ch.ids().unwrap().into_iter().max().unwrap();
        let new = ch.add(&entry("New", "http://192.0.2.7/new", None, None, None).unwrap(), None).unwrap();
        assert!(new > last && new > id);
        assert!(ch.remove(new).unwrap());
        assert_eq!(ch.add(&entry("New", "http://192.0.2.7/new", None, None, None).unwrap(), None).unwrap(), new + 1);
        assert!(ch.remove(new + 1).unwrap());
        assert_eq!(names(&ch), ["SRF 1 HD", "Fallback Name", "News 24", "Das Erste HD", "ZDF HD"]);
        // Replaced by the FRITZ!Box's list alone: its channels keep their ids,
        // and a guide ID paired by hand (the playlist has none).
        let before: Vec<i64> = ch.list().unwrap()[3..].iter().map(|c| c.id).collect();
        ch.edit(before[1], Edit { epg_id: Some("ZDF.de".into()), ..Edit::default() }).unwrap();
        let s = ch.import(&f, 0, ImportMode::Replace).unwrap();
        assert_eq!((s.kept, s.added, s.removed), (2, 0, 3));
        let list = ch.list().unwrap();
        assert_eq!(list.iter().map(|c| c.id).collect::<Vec<_>>(), before);
        assert_eq!(list[1].epg_id.as_deref(), Some("ZDF.de"));
    }
}
