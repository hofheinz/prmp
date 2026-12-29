//! Opening the databases of a service (SQLite), all in the same way: the format
//! has a version (`PRAGMA user_version`, the number of steps applied), a
//! newer one brings an older file up to date step by step, and an older
//! one refuses a newer file instead of damaging it.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

/// The step that makes the table of [`Db::get`] and [`Db::put`].
pub const VALUES: &str = "CREATE TABLE kv(key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;";

/// An open database.
pub struct Db(Mutex<Connection>);

impl Db {
    /// Open or create the file; `steps` lead from an empty one to today's
    /// format. Steps are only ever added.
    pub fn open(path: &Path, steps: &[&str]) -> anyhow::Result<Db> {
        let db = Db::plain(path)?;
        let conn = db.conn();
        let version = conn.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? as usize;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        anyhow::ensure!(version <= steps.len(), "{name} is from a newer prmp version");
        for (i, step) in steps.iter().enumerate().skip(version) {
            conn.execute_batch(&format!("BEGIN; {step}; PRAGMA user_version = {}; COMMIT;", i + 1))?;
        }
        drop(conn);
        Ok(db)
    }

    /// The same without the versions (videos.db counts its own).
    pub fn plain(path: &Path) -> anyhow::Result<Db> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.pragma_update(None, "temp_store", "MEMORY")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        Ok(Db(Mutex::new(conn)))
    }

    /// For one use at a time. A thread that ended in the middle of one left
    /// the file in order (a transaction not finished is taken back).
    pub fn conn(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The JSON value stored under `key` in the table [`VALUES`] makes;
    /// `None` if there is none or it does not read as `T`.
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

/// Whether a table has that column.
pub fn has_column(conn: &Connection, table: &str, column: &str) -> rusqlite::Result<bool> {
    conn.prepare("SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2")?.exists([table, column])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_and_versions() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.db");
        let version = |db: &Db| db.conn().pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap();
        let one = ["CREATE TABLE a(x INTEGER)"];
        let two = [one[0], "ALTER TABLE a ADD COLUMN y TEXT"];
        assert_eq!(version(&Db::open(&f, &one).unwrap()), 1);
        for _ in 0..2 {
            let db = Db::open(&f, &two).unwrap();
            assert_eq!(version(&db), 2);
            assert!(has_column(&db.conn(), "a", "y").unwrap() && !has_column(&db.conn(), "a", "z").unwrap());
        }
        let e = Db::open(&f, &one).err().unwrap().to_string();
        assert_eq!(e, "a.db is from a newer prmp version");
    }
}
