//! Persistent daemon state (`state.db`): paired devices, queue, settings,
//! playlists and favourites.
//! Unlike the library index, this is not a cache and is never discarded.
//!
//! SQLite (WAL, `synchronous = FULL`) in the state directory. The schema
//! version is SQLite's `user_version`: [`StateDb::open`] applies the
//! missing steps of `MIGRATIONS` in order, each in a transaction, and
//! refuses a file from a newer prmpd. Steps are only ever appended:
//!
//! 1. `devices` (paired devices, token hashes) and `kv`;
//! 2. `playlists`, `playlist_entries`, `favorites` (see `playlists.rs`);
//! 3. `lyrics` (moved to the metadata folder since 0.6.0 and emptied, see
//!    `lyrics.rs`; the table stays for older files).
//!
//! `kv` holds JSON values by key ([`StateDb::get`], [`StateDb::put`]):
//! `player` (the queue and player settings, `player::PState`), `lights`
//! (following the music, `lights::Stored`), `info` (the information
//! pages, `info::Settings`) and `info_fuel_key` (the key for their fuel
//! prices). Fields added later carry serde defaults, so older values still read; a value that does not
//! read at all is taken as the default.
//!
//! One connection behind a mutex. The API's handlers use it from
//! `spawn_blocking`; the player's own small writes (saving the queue) run
//! where they are.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;

const MIGRATIONS: &[&str] = &[
    // v1
    r#"
    CREATE TABLE devices(
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        role TEXT NOT NULL,
        token_hash TEXT NOT NULL UNIQUE,
        created INTEGER NOT NULL,
        last_seen INTEGER
    );
    CREATE TABLE kv(key TEXT PRIMARY KEY, value TEXT NOT NULL);
    "#,
    // v2: playlists and favourites (see playlists.rs)
    r#"
    CREATE TABLE playlists(
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        created INTEGER NOT NULL,
        modified INTEGER NOT NULL,
        version INTEGER NOT NULL DEFAULT 1
    );
    CREATE TABLE playlist_entries(
        playlist INTEGER NOT NULL,
        pos INTEGER NOT NULL,
        recording_mbid TEXT,
        release_track_mbid TEXT,
        release_mbid TEXT,
        path TEXT,
        title TEXT,
        artist TEXT,
        duration_ms INTEGER,
        PRIMARY KEY(playlist, pos)
    ) WITHOUT ROWID;
    CREATE TABLE favorites(
        kind TEXT NOT NULL,
        key TEXT NOT NULL,
        title TEXT NOT NULL,
        subtitle TEXT,
        added INTEGER NOT NULL,
        PRIMARY KEY(kind, key)
    ) WITHOUT ROWID;
    "#,
    // v3: lyrics fetched by the apps (text NULL: looked up, none found).
    r#"
    CREATE TABLE lyrics(
        key TEXT PRIMARY KEY,
        text TEXT,
        synced INTEGER NOT NULL,
        instrumental INTEGER NOT NULL,
        source TEXT NOT NULL,
        fetched INTEGER NOT NULL
    ) WITHOUT ROWID;
    "#,
];

/// What a paired device may do (`admin`, `control` in JSON and in the
/// database).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Everything a control device may, and also: manage the paired
    /// devices, edit the TV channel list, set or remove the TV guide's
    /// source, and change the Zigbee setup (join, rename, remove devices;
    /// rooms and groups).
    Admin,
    /// Everything else: playback, queue, library, playlists, favourites,
    /// lights and the rest.
    Control,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Admin => "admin",
            Role::Control => "control",
        }
    }
    fn parse(s: &str) -> Role {
        if s == "admin" { Role::Admin } else { Role::Control }
    }
}

/// A paired device, as `GET /devices` lists it (the token hash is never
/// sent).
#[derive(Debug, Clone, Serialize)]
pub struct Device {
    pub id: i64,
    /// As the app named it when pairing (at most 64 characters).
    pub name: String,
    pub role: Role,
    /// Paired at (Unix seconds).
    pub created: i64,
    /// Last request (Unix seconds; updated at most every 5 minutes).
    pub last_seen: Option<i64>,
}

/// The time now in Unix seconds.
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

pub struct StateDb {
    conn: Mutex<Connection>,
}

impl StateDb {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.pragma_update(None, "temp_store", "MEMORY")?;
        let version = conn.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? as usize;
        anyhow::ensure!(version <= MIGRATIONS.len(), "state.db is from a newer prmp version");
        for (i, m) in MIGRATIONS.iter().enumerate().skip(version) {
            conn.execute_batch(&format!("BEGIN; {m}; PRAGMA user_version = {}; COMMIT;", i + 1))?;
        }
        Ok(StateDb { conn: Mutex::new(conn) })
    }

    pub(crate) fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn add_device(&self, name: &str, role: Role, token_hash: &str) -> anyhow::Result<Device> {
        let created = now();
        let conn = self.conn();
        conn.execute(
            "INSERT INTO devices(name, role, token_hash, created) VALUES(?1, ?2, ?3, ?4)",
            params![name, role.as_str(), token_hash, created],
        )?;
        Ok(Device { id: conn.last_insert_rowid(), name: name.into(), role, created, last_seen: None })
    }

    pub fn device_by_token_hash(&self, hash: &str) -> anyhow::Result<Option<Device>> {
        Ok(self
            .conn()
            .query_row("SELECT id, name, role, created, last_seen FROM devices WHERE token_hash = ?1", [hash], |r| {
                Ok(Device {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    role: Role::parse(&r.get::<_, String>(2)?),
                    created: r.get(3)?,
                    last_seen: r.get(4)?,
                })
            })
            .optional()?)
    }

    pub fn touch_device(&self, id: i64) -> anyhow::Result<()> {
        self.conn().execute("UPDATE devices SET last_seen = ?1 WHERE id = ?2", params![now(), id])?;
        Ok(())
    }

    pub fn devices(&self) -> anyhow::Result<Vec<Device>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT id, name, role, created, last_seen FROM devices ORDER BY id")?;
        let rows = stmt.query_map([], |r| {
            Ok(Device {
                id: r.get(0)?,
                name: r.get(1)?,
                role: Role::parse(&r.get::<_, String>(2)?),
                created: r.get(3)?,
                last_seen: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn device_count(&self) -> anyhow::Result<i64> {
        Ok(self.conn().query_row("SELECT count(*) FROM devices", [], |r| r.get(0))?)
    }

    /// Returns false if there was no such device.
    pub fn set_device_role(&self, id: i64, role: Role) -> anyhow::Result<bool> {
        Ok(self.conn().execute("UPDATE devices SET role = ?2 WHERE id = ?1", params![id, role.as_str()])? > 0)
    }

    /// Returns false if there was no such device.
    pub fn remove_device(&self, id: i64) -> anyhow::Result<bool> {
        Ok(self.conn().execute("DELETE FROM devices WHERE id = ?1", [id])? > 0)
    }

    /// The JSON value stored under `key`; `None` if there is none or it
    /// does not read as `T`.
    pub fn get<T: for<'de> Deserialize<'de>>(&self, key: &str) -> Option<T> {
        let v: Option<String> =
            self.conn().query_row("SELECT value FROM kv WHERE key = ?1", [key], |r| r.get(0)).optional().ok()?;
        serde_json::from_str(&v?).ok()
    }

    /// Store `value` as JSON under `key`, replacing what was there.
    pub fn put<T: Serialize>(&self, key: &str, value: &T) -> anyhow::Result<()> {
        let v = serde_json::to_string(value)?;
        self.conn().execute(
            "INSERT INTO kv(key, value) VALUES(?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, v],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_and_kv() {
        let dir = tempfile::tempdir().unwrap();
        let db = StateDb::open(&dir.path().join("s.db")).unwrap();
        let d = db.add_device("Phone", Role::Admin, "h1").unwrap();
        assert_eq!(db.device_by_token_hash("h1").unwrap().unwrap().id, d.id);
        assert!(db.device_by_token_hash("h2").unwrap().is_none());
        assert!(db.add_device("Dup", Role::Control, "h1").is_err());
        db.put("x", &vec![1, 2, 3]).unwrap();
        assert_eq!(db.get::<Vec<i32>>("x"), Some(vec![1, 2, 3]));
        assert!(db.remove_device(d.id).unwrap());
        assert_eq!(db.device_count().unwrap(), 0);
        drop(db);
        // Re-open: migrations are not re-applied.
        let db = StateDb::open(&dir.path().join("s.db")).unwrap();
        assert_eq!(db.get::<Vec<i32>>("x"), Some(vec![1, 2, 3]));
    }
}
