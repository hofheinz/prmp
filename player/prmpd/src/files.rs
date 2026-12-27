//! Writing a file as a whole: whoever reads it finds the old contents or
//! the new ones, never half of them (a temporary file beside it, then a
//! rename).

use std::fs::{File, OpenOptions};
use std::io::{Result, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// What a file holds, which says how careful the writing is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// Something only the user can give again: on the disk before the old
    /// contents go, so that a power cut leaves one of the two.
    Settings,
    /// The same, for the player's user alone.
    Secret,
    /// Something the player can make or fetch again.
    Again,
}

/// Write `data` to `path`, making the folder if there is none.
pub fn write(path: &Path, data: &[u8], keep: Keep) -> Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    // Two may write the same file at the same time, each its own.
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}-{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let tmp = Path::new(&tmp);
    let made = (|| {
        let mode = if keep == Keep::Secret { 0o600 } else { 0o644 };
        let mut f = OpenOptions::new().write(true).create_new(true).mode(mode).open(tmp)?;
        f.write_all(data)?;
        if keep != Keep::Again {
            f.sync_all()?;
        }
        std::fs::rename(tmp, path)
    })();
    if made.is_err() {
        let _ = std::fs::remove_file(tmp);
    } else if keep != Keep::Again {
        // The new name too; not every file system can do that.
        let _ = File::open(dir).and_then(|d| d.sync_all());
    }
    made
}

/// [`write()`] as readable JSON.
pub fn write_json(path: &Path, data: &impl serde::Serialize, keep: Keep) -> Result<()> {
    write(path, &serde_json::to_vec_pretty(data)?, keep)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn replaces_and_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("a/b.json");
        for (n, keep) in [(1, Keep::Settings), (2, Keep::Again), (3, Keep::Secret)] {
            write_json(&f, &n, keep).unwrap();
            assert_eq!(std::fs::read_to_string(&f).unwrap(), n.to_string());
        }
        assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
        // A folder in its place: refused, and nothing stays beside it.
        let taken = dir.path().join("a/c");
        std::fs::create_dir_all(taken.join("d")).unwrap();
        assert!(write(&taken, b"x", Keep::Again).is_err());
        let mut names: Vec<_> =
            std::fs::read_dir(dir.path().join("a")).unwrap().map(|e| e.unwrap().file_name()).collect();
        names.sort();
        assert_eq!(names, ["b.json", "c"]);
    }
}
