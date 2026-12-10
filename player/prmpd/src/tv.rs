//! Live TV (IPTV): a channel list imported from an M3U playlist (as
//! providers publish them), played by mpv like a video. Channels are
//! numbered in list order, hidden ones skipped, as on a TV.

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::path::Path;
use std::sync::Mutex;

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

fn clean(s: &str, max: usize) -> Option<String> {
    let s: String = s.chars().filter(|c| !c.is_control()).take(max).collect();
    let s = s.trim().to_string();
    (!s.is_empty()).then_some(s)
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
            let attr = |k: &str| attrs.iter().find(|(a, _)| a == k).and_then(|(_, v)| clean(v, 2048));
            name = clean(&title, 200).or_else(|| attr("tvg-name"));
            logo = attr("tvg-logo").filter(|l| l.starts_with("https://") || l.starts_with("http://"));
            group = attr("group-title");
            epg_id = attr("tvg-id").and_then(|i| clean(&i, 200));
        } else if let Some(g) = line.strip_prefix("#EXTGRP:") {
            grp_line = clean(g, 200);
        } else if line.starts_with('#') {
            // #EXTM3U, #EXTVLCOPT and the like.
        } else {
            if allowed_url(line) && out.len() < MAX_CHANNELS {
                let n = out.len() + 1;
                out.push(Entry {
                    name: name.take().unwrap_or_else(|| format!("Channel {n}")),
                    url: line.to_string(),
                    logo: logo.take(),
                    group: group.take().or_else(|| grp_line.take()).and_then(|g| clean(&g, 200)),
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
    pub channels: usize,
    /// Of these, known before (kept their id and hidden flag).
    pub kept: usize,
    pub removed: usize,
    pub skipped: usize,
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

pub struct Channels {
    conn: Mutex<Connection>,
    pub guide: crate::tv_guide::GuideStore,
    /// Where the guide comes from (an address the player fetches).
    pub source: crate::tv_guide_update::SourceStore,
}

impl Channels {
    pub fn open(state_dir: &Path, guide_dir: &Path) -> anyhow::Result<Self> {
        let conn = Connection::open(state_dir.join("tv.db"))?;
        conn.execute_batch("PRAGMA journal_mode=WAL;")?;
        conn.execute_batch(SCHEMA)?;
        let has: bool = conn.prepare("SELECT 1 FROM pragma_table_info('channels') WHERE name = 'epg_id'")?.exists([])?;
        if !has {
            conn.execute_batch("ALTER TABLE channels ADD COLUMN epg_id TEXT")?;
        }
        Ok(Channels {
            conn: Mutex::new(conn),
            guide: crate::tv_guide::GuideStore::open(guide_dir, state_dir),
            source: crate::tv_guide_update::SourceStore::open(state_dir),
        })
    }

    /// All channels in list order, with their numbers.
    pub fn list(&self) -> anyhow::Result<Vec<Channel>> {
        let conn = self.conn.lock().unwrap();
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

    /// Replace the list with a playlist's channels. Channels with the same
    /// URL as before keep their id (and so their hidden flag).
    pub fn import(&self, entries: &[Entry], skipped: usize) -> anyhow::Result<ImportStats> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let old: Vec<(i64, String)> = {
            let mut q = tx.prepare("SELECT id, url FROM channels")?;
            q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?
        };
        let mut stats = ImportStats { channels: entries.len(), skipped, ..Default::default() };
        let mut keep: Vec<i64> = Vec::new();
        for (pos, e) in entries.iter().enumerate() {
            match old.iter().find(|(id, u)| *u == e.url && !keep.contains(id)) {
                Some((id, _)) => {
                    tx.execute(
                        "UPDATE channels SET position = ?2, name = ?3, logo = ?4, grp = ?5, epg_id = ?6 WHERE id = ?1",
                        params![id, pos as i64, e.name, e.logo, e.group, e.epg_id],
                    )?;
                    keep.push(*id);
                    stats.kept += 1;
                }
                None => {
                    tx.execute(
                        "INSERT INTO channels(position, name, url, logo, grp, epg_id) VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
                        params![pos as i64, e.name, e.url, e.logo, e.group, e.epg_id],
                    )?;
                    keep.push(tx.last_insert_rowid());
                }
            }
        }
        for (id, _) in &old {
            if !keep.contains(id) {
                tx.execute("DELETE FROM channels WHERE id = ?1", [id])?;
                stats.removed += 1;
            }
        }
        tx.commit()?;
        Ok(stats)
    }

    /// Returns false if there is no such channel.
    pub fn set_hidden(&self, id: i64, hidden: bool) -> anyhow::Result<bool> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.execute("UPDATE channels SET hidden = ?2 WHERE id = ?1", params![id, hidden as i64])? > 0)
    }

    /// The channel watched last.
    pub fn last(&self) -> Option<i64> {
        let conn = self.conn.lock().unwrap();
        conn.query_row("SELECT value FROM kv WHERE key = 'last'", [], |r| r.get::<_, String>(0))
            .optional()
            .ok()
            .flatten()
            .and_then(|v| v.parse().ok())
    }

    pub fn set_last(&self, id: i64) {
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute("INSERT OR REPLACE INTO kv(key, value) VALUES('last', ?1)", [id.to_string()]);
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
        let s = ch.import(&e, skipped).unwrap();
        assert_eq!(s, ImportStats { channels: 3, kept: 0, removed: 0, skipped: 1 });
        let l = ch.list().unwrap();
        assert_eq!(l.iter().map(|c| c.number).collect::<Vec<_>>(), [1, 2, 3]);
        // Hide the second: numbers close up, stepping skips it.
        assert!(ch.set_hidden(l[1].id, true).unwrap());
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
        let s = ch.import(&e2, 0).unwrap();
        assert_eq!((s.kept, s.removed), (2, 1));
        let l2 = ch.list().unwrap();
        assert_eq!(l2[0].id, l[1].id);
        assert!(l2[0].hidden);
        assert_eq!(l2.iter().map(|c| c.number).collect::<Vec<_>>(), [0, 1, 2]);
        ch.set_last(l2[1].id);
        assert_eq!(ch.last(), Some(l2[1].id));
    }
}
