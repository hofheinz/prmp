//! The trash of the user's desktop, as freedesktop.org describes it (Trash
//! specification 1.0): the file as it was in `files`, and in `info` where it was
//! and since when it is there. What the user finds there they can put back, or
//! delete for good, with their file manager.

use prmp_photos::change::copy;
use prmp_serve::system;
use std::fs;
use std::io::{Error, ErrorKind, Result, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

/// A file that is in the trash.
#[derive(Debug)]
pub struct Trashed {
    file: PathBuf,
    info: PathBuf,
}

/// Put a file into the trash, and leave it where it is, too: another is about
/// to take its place.
pub fn put(trash: &Path, path: &Path) -> Result<Trashed> {
    let (files, infos) = (trash.join("files"), trash.join("info"));
    for dir in [&files, &infos] {
        fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let (stem, end) = match name.rsplit_once('.') {
        Some((s, e)) => (s, format!(".{e}")),
        None => (&*name, String::new()),
    };
    let was = escaped(path.as_os_str().as_bytes());
    let say = format!("[Trash Info]\nPath={was}\nDeletionDate={}\n", system::local_time(system::now()));
    for n in 0..10_000 {
        let name = if n == 0 { name.to_string() } else { format!("{stem} ({n}){end}") };
        let t = Trashed { file: files.join(&name), info: infos.join(format!("{name}.trashinfo")) };
        // It is made first, and says that the name is taken.
        let mut info = match fs::File::options().write(true).create_new(true).open(&t.info) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let done = info.write_all(say.as_bytes()).and_then(|()| {
            // The same file under another name, if both are on the same disk.
            fs::hard_link(path, &t.file).or_else(|_| copy(path, &t.file))
        });
        match done {
            Ok(()) => return Ok(t),
            Err(e) => {
                let _ = fs::remove_file(&t.info);
                if e.kind() != ErrorKind::AlreadyExists {
                    return Err(e);
                }
            }
        }
    }
    Err(Error::other("the trash is full of files with this name"))
}

/// The path of a file as it is written there.
fn escaped(path: &[u8]) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"/-_.~!*'()".contains(&b);
    path.iter().map(|b| if plain(*b) { (*b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

impl Trashed {
    /// Put it in the place of the file `to`.
    pub fn back(&self, to: &Path) -> Result<()> {
        match fs::rename(&self.file, to) {
            Err(e) if e.kind() == ErrorKind::CrossesDevices => {
                let new = to.with_file_name(format!(".prmp-new-{}-back", std::process::id()));
                copy(&self.file, &new)?;
                fs::rename(&new, to)?;
                fs::remove_file(&self.file)?;
            }
            r => r?,
        }
        fs::remove_file(&self.info)
    }

    /// It does not belong there after all: its file stays what it is.
    pub fn forget(self) {
        let _ = fs::remove_file(&self.file);
        let _ = fs::remove_file(&self.info);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_goes_there_and_comes_back() {
        let d = tempfile::tempdir().unwrap();
        let trash = d.path().join("share/Trash");
        let path = d.path().join("On the beach ü.jpg");
        fs::write(&path, "as it was").unwrap();
        let first = put(&trash, &path).unwrap();
        // (It is replaced, not written over.)
        let changed = d.path().join("new");
        fs::write(&changed, "changed").unwrap();
        fs::rename(&changed, &path).unwrap();
        let second = put(&trash, &path).unwrap();
        let read = |f: &str| fs::read_to_string(trash.join(f)).unwrap();
        assert_eq!(read("files/On the beach ü.jpg"), "as it was");
        assert_eq!(read("files/On the beach ü (1).jpg"), "changed");
        let info = read("info/On the beach ü.jpg.trashinfo");
        let lines: Vec<_> = info.lines().collect();
        assert_eq!(lines[0], "[Trash Info]");
        assert!(lines[1].starts_with("Path=/") && lines[1].ends_with("/On%20the%20beach%20%C3%BC.jpg"), "{info}");
        assert!(lines[2].starts_with("DeletionDate=20") && lines[2].len() == "DeletionDate=".len() + 19);
        second.forget();
        first.back(&path).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "as it was");
        assert!(first.back(&path).is_err());
        for dir in ["files", "info"] {
            assert_eq!(fs::read_dir(trash.join(dir)).unwrap().count(), 0);
        }
    }
}
