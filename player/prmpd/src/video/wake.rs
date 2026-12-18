//! Waking a sleeping hard disk before mpv gets the display (0.7.28).
//!
//! mpv takes the display only once it has opened the file and found the
//! video; until then the kernel shows its console. A USB hard disk that
//! has spun down takes 10–15 s to answer, so the console would show that
//! long. prmpd reads a little of the file first, past the page cache,
//! while its black screen is still up.

use std::fs::File;
use std::io;
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Bytes read (one aligned block, as `O_DIRECT` needs).
const BLOCK: usize = 64 * 1024;

/// A file of `path` to read: the file itself, or for a disc folder the
/// first file found in it.
fn some_file(path: &Path) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    let mut dirs = vec![(path.to_path_buf(), 0)];
    while let Some((dir, depth)) = dirs.pop() {
        let mut entries: Vec<_> = std::fs::read_dir(&dir).ok()?.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.is_file() {
                return Some(p);
            } else if p.is_dir() && depth < 3 {
                dirs.push((p, depth + 1));
            }
        }
    }
    None
}

/// Read one block from the middle of `file` from the disk itself: with
/// `O_DIRECT` where the file system allows it, else after dropping the
/// block from the page cache.
fn read_from_disk(file: &Path) -> io::Result<()> {
    let len = std::fs::metadata(file)?.len();
    let offset = (len / 2) & !(BLOCK as u64 - 1);
    // O_DIRECT wants an aligned buffer: one 4 KiB-aligned block in a
    // larger allocation.
    let mut raw = vec![0u8; BLOCK + 4096];
    let start = raw.as_ptr().align_offset(4096);
    let buf = &mut raw[start..start + BLOCK];
    if let Ok(f) = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_DIRECT).open(file) {
        match f.read_at(buf, offset) {
            Ok(_) => return Ok(()),
            Err(e) if e.raw_os_error() == Some(libc::EINVAL) => {} // not supported here
            Err(e) => return Err(e),
        }
    }
    let f = File::open(file)?;
    // SAFETY: a valid descriptor; the advice only drops cached pages.
    unsafe {
        use std::os::fd::AsRawFd;
        libc::posix_fadvise(f.as_raw_fd(), offset as i64, BLOCK as i64, libc::POSIX_FADV_DONTNEED);
    }
    f.read_at(buf, offset).map(|_| ())
}

/// Make sure the disk holding `path` answers; blocks (at most as long as
/// the disk takes). Logs a slow wake-up.
pub fn wake(path: &Path) {
    let start = Instant::now();
    let Some(file) = some_file(path) else { return };
    if let Err(e) = read_from_disk(&file) {
        tracing::debug!("waking the disk of {}: {e}", file.display());
    }
    let took = start.elapsed();
    if took >= Duration::from_secs(1) {
        tracing::info!("the disk of {} took {took:.1?} to answer", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_file_and_a_disc_folder() {
        let dir = std::env::temp_dir().join(format!("prmp-wake-{}", std::process::id()));
        let ts = dir.join("VIDEO_TS");
        std::fs::create_dir_all(&ts).unwrap();
        let f = ts.join("VTS_01_1.VOB");
        std::fs::write(&f, vec![7u8; 300 * 1024]).unwrap();
        assert_eq!(some_file(&dir), Some(f.clone()));
        assert_eq!(some_file(&f), Some(f.clone()));
        read_from_disk(&f).unwrap();
        wake(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
