//! Small questions to the system: the time, chance, disks, programs.

use ring::rand::{SecureRandom, SystemRandom};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Bytes nobody can guess.
pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    SystemRandom::new().fill(&mut b).expect("system RNG");
    b
}

/// The SHA-256 of `data`, as 64 hex digits.
pub fn sha256_hex(data: &[u8]) -> String {
    hex(ring::digest::digest(&ring::digest::SHA256, data).as_ref())
}

/// The SHA-256 of a file.
pub fn sha256_of(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
    let mut part = vec![0; 1 << 20];
    loop {
        match file.read(&mut part)? {
            0 => return Ok(hex(hash.finish().as_ref())),
            n => hash.update(&part[..n]),
        }
    }
}

/// Bytes as hex digits.
pub fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

/// The time now in Unix seconds.
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Seconds the local time is ahead of UTC at a Unix time.
pub fn local_offset(t: i64) -> i32 {
    // SAFETY: a tm of zeros is valid, both pointers are, and localtime_r is
    // thread-safe.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        tm.tm_gmtoff as i32
    }
}

/// `2026-07-12T12:39:10` of the local clock as a Unix time.
pub fn unix(local: &str) -> Option<i64> {
    let n: Vec<i32> = local.trim_end_matches('Z').split(['-', 'T', ' ', ':']).map_while(|p| p.parse().ok()).collect();
    let (&[y, m, d], time) = n.split_first_chunk::<3>()?;
    if !((1..=12).contains(&m) && (1..=31).contains(&d)) {
        return None;
    }
    let at = |i: usize| time.get(i).copied().unwrap_or(0);
    // SAFETY: a tm of zeros is valid, and mktime only reads and corrects it.
    let t = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        (tm.tm_year, tm.tm_mon, tm.tm_mday) = (y - 1900, m - 1, d);
        (tm.tm_hour, tm.tm_min, tm.tm_sec, tm.tm_isdst) = (at(0), at(1), at(2), -1);
        libc::mktime(&mut tm)
    };
    (t != -1).then_some(t)
}

/// The local date at a Unix time: `2026-07-12`.
pub fn local_date(t: i64) -> String {
    local_time(t)[..10].to_string()
}

/// The local date and time at a Unix time: `2026-07-12T12:39:10`.
pub fn local_time(t: i64) -> String {
    // SAFETY: as in [`local_offset`].
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        tm
    };
    let (y, m, d) = (tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", tm.tm_hour, tm.tm_min, tm.tm_sec)
}

/// Free bytes on the file system holding `dir`.
pub fn free_bytes(dir: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    // SAFETY: zeros are a valid statvfs.
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: c is a valid C string and s a valid statvfs to fill.
    (unsafe { libc::statvfs(c.as_ptr(), &mut s) } == 0).then(|| s.f_bavail as u64 * s.f_frsize as u64)
}

/// A program on the PATH.
pub fn find_program(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_times() {
        let t = unix("2026-07-12T12:39:10").unwrap();
        assert_eq!((t + local_offset(t) as i64).rem_euclid(86_400), 12 * 3600 + 39 * 60 + 10);
        assert_eq!(local_date(t), "2026-07-12");
        assert_eq!(unix("2026-07-12"), Some(t - 12 * 3600 - 39 * 60 - 10));
        assert_eq!((unix("2026-13-01"), unix("yesterday"), unix("")), (None, None, None));
    }
}
