//! Lyrics the apps fetched online (the player does not fetch any itself),
//! shared by all devices and kept in the metadata folder.

use crate::state::StateDb;
use serde::{Deserialize, Serialize};

/// Longest lyrics accepted (bytes).
pub const MAX_TEXT: usize = 256 * 1024;

/// Lyrics an app looked up for a track: the body of
/// `PUT /music/tracks/{id}/lyrics`, stored as it is in the metadata
/// folder (`music/<track path>.lrc`, `.txt` or `.none`, see `metadata.rs`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Cached {
    /// None: looked up, nothing found.
    pub text: Option<String>,
    /// `text` is LRC with time stamps.
    #[serde(default)]
    pub synced: bool,
    /// The track has no words.
    #[serde(default)]
    pub instrumental: bool,
    /// Where they came from, a short name such as `lrclib` (1 to 32
    /// printable ASCII characters).
    pub source: String,
    /// When they were looked up (Unix seconds).
    #[serde(default)]
    pub fetched: i64,
}

impl Cached {
    /// Refuse what is too long or has no sane `source`.
    pub fn check(&self) -> Result<(), &'static str> {
        if self.text.as_ref().is_some_and(|t| t.len() > MAX_TEXT) {
            return Err("lyrics too long");
        }
        if self.source.is_empty() || self.source.len() > 32 || !self.source.bytes().all(|c| c.is_ascii_graphic()) {
            return Err("source must be a short name");
        }
        Ok(())
    }
}

/// Before 0.6.0 lyrics lived in `state.db`, keyed by recording MBID or
/// path: move them to the metadata folder, next to the track's path (once).
pub fn move_to_metadata(
    db: &StateDb,
    lib: &prmp_library::Library,
    meta: &crate::metadata::MetaStore,
) -> anyhow::Result<()> {
    let conn = db.conn();
    let has: bool = conn.prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'lyrics'")?.exists([])?;
    if !has {
        return Ok(());
    }
    let mut old: std::collections::HashMap<String, Cached> = std::collections::HashMap::new();
    {
        let mut q = conn.prepare("SELECT key, text, synced, instrumental, source, fetched FROM lyrics")?;
        for r in q.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                Cached {
                    text: r.get(1)?,
                    synced: r.get(2)?,
                    instrumental: r.get(3)?,
                    source: r.get(4)?,
                    fetched: r.get(5)?,
                },
            ))
        })? {
            let (k, c) = r?;
            old.insert(k, c);
        }
    }
    if old.is_empty() {
        return Ok(());
    }
    let mut moved = 0;
    for (_, path, mbid) in lib.track_paths()? {
        let key = mbid.unwrap_or_else(|| format!("path:{path}"));
        if let Some(c) = old.get(&key)
            && meta.lyrics(&path).is_none()
            && meta.set_lyrics(&path, c).is_ok()
        {
            moved += 1;
        }
    }
    conn.execute("DELETE FROM lyrics", [])?;
    tracing::info!("lyrics: {moved} moved to {}", meta.root().display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check() {
        let c =
            Cached { text: Some("x".into()), synced: false, instrumental: false, source: "lrclib".into(), fetched: 0 };
        assert!(c.check().is_ok());
        assert!(Cached { source: "a b".into(), ..c.clone() }.check().is_err());
    }
}
