//! Lyrics cache: lyrics the apps fetched online (the player itself stays
//! offline), shared by all devices and kept in `state.db`.

use crate::state::{StateDb, now};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

pub const MAX_TEXT: usize = 256 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Cached {
    /// None: looked up, nothing found.
    pub text: Option<String>,
    #[serde(default)]
    pub synced: bool,
    #[serde(default)]
    pub instrumental: bool,
    pub source: String,
    #[serde(default)]
    pub fetched: i64,
}

impl Cached {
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

impl StateDb {
    pub fn lyrics_get(&self, key: &str) -> anyhow::Result<Option<Cached>> {
        Ok(self
            .conn()
            .query_row("SELECT text, synced, instrumental, source, fetched FROM lyrics WHERE key = ?1", [key], |r| {
                Ok(Cached {
                    text: r.get(0)?,
                    synced: r.get(1)?,
                    instrumental: r.get(2)?,
                    source: r.get(3)?,
                    fetched: r.get(4)?,
                })
            })
            .optional()?)
    }

    pub fn lyrics_put(&self, key: &str, c: &Cached) -> anyhow::Result<()> {
        self.conn().execute(
            "INSERT OR REPLACE INTO lyrics(key, text, synced, instrumental, source, fetched) VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
            params![key, c.text, c.synced, c.instrumental, c.source, now()],
        )?;
        Ok(())
    }

    pub fn lyrics_delete(&self, key: &str) -> anyhow::Result<bool> {
        Ok(self.conn().execute("DELETE FROM lyrics WHERE key = ?1", [key])? > 0)
    }

    /// Forget all cached lyrics; returns how many.
    pub fn lyrics_clear(&self) -> anyhow::Result<usize> {
        Ok(self.conn().execute("DELETE FROM lyrics", [])?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let db = StateDb::open(&dir.path().join("state.db")).unwrap();
        assert_eq!(db.lyrics_get("k").unwrap(), None);
        let c = Cached {
            text: Some("[00:01.00]Hi".into()),
            synced: true,
            instrumental: false,
            source: "lrclib".into(),
            fetched: 0,
        };
        db.lyrics_put("k", &c).unwrap();
        let got = db.lyrics_get("k").unwrap().unwrap();
        assert_eq!((got.text.as_deref(), got.synced, got.source.as_str()), (Some("[00:01.00]Hi"), true, "lrclib"));
        assert!(got.fetched > 0);
        db.lyrics_put("none", &Cached { text: None, source: "lrclib".into(), ..c.clone() }).unwrap();
        assert_eq!(db.lyrics_get("none").unwrap().unwrap().text, None);
        assert!(db.lyrics_delete("k").unwrap());
        assert_eq!(db.lyrics_clear().unwrap(), 1);
        assert!(Cached { source: "bad source".into(), ..c.clone() }.check().is_err());
        assert!(Cached { text: Some("x".repeat(MAX_TEXT + 1)), ..c }.check().is_err());
    }
}
