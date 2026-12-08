//! Can prmpd reach its devices? Checked once at start, so that a missing
//! group membership (mostly when running as a user) shows in the log
//! instead of as a video that never starts or a TV that stays off.

use std::path::{Path, PathBuf};

/// The devices `what` needs, each with what it is for.
pub fn check(paths: &[(PathBuf, &str)]) {
    for (p, what) in paths {
        if let Some(msg) = problem(p) {
            tracing::warn!("{}: {msg}; {what} will not work", p.display());
        }
    }
}

/// The DRM nodes (display and GPU), sound devices and, if given, the CEC
/// device and Zigbee stick.
pub fn wanted(video: bool, cec: Option<&Path>, zigbee: Option<&Path>) -> Vec<(PathBuf, &'static str)> {
    let mut v = Vec::new();
    if video {
        for e in list("/dev/dri") {
            let name = e.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if name.starts_with("card") {
                v.push((e, "video output"));
            } else if name.starts_with("renderD") {
                v.push((e, "video output (GPU)"));
            }
        }
    }
    for e in list("/dev/snd") {
        let name = e.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if name.starts_with("pcm") || name.starts_with("control") {
            v.push((e, "sound"));
        }
    }
    if let Some(c) = cec {
        v.push((c.to_path_buf(), "switching the TV on and off (CEC)"));
    }
    if let Some(z) = zigbee {
        v.push((z.to_path_buf(), "Zigbee"));
    }
    v
}

fn list(dir: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> =
        std::fs::read_dir(dir).map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).collect()).unwrap_or_default();
    v.sort();
    v
}

/// Why `p` cannot be opened for reading and writing, if it cannot.
fn problem(p: &Path) -> Option<String> {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    let meta = match std::fs::metadata(p) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => return Some(e.to_string()),
    };
    let c = std::ffi::CString::new(p.as_os_str().as_bytes()).ok()?;
    // SAFETY: a valid C string; access(2) only reads it.
    if unsafe { libc::access(c.as_ptr(), libc::R_OK | libc::W_OK) } == 0 {
        return None;
    }
    let group = group_name(meta.gid()).unwrap_or_else(|| meta.gid().to_string());
    if meta.mode() & 0o060 == 0o060 && meta.gid() != 0 {
        Some(format!("no access; add the user to the group {group} (adduser $USER {group}) and log in again"))
    } else {
        Some(format!("no access (owner {}, group {group}, mode {:o})", meta.uid(), meta.mode() & 0o777))
    }
}

fn group_name(gid: u32) -> Option<String> {
    let text = std::fs::read_to_string("/etc/group").ok()?;
    text.lines().find_map(|l| {
        let mut f = l.split(':');
        let name = f.next()?;
        f.next()?;
        (f.next()?.parse::<u32>().ok()? == gid).then(|| name.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_devices_are_no_problem() {
        assert_eq!(problem(Path::new("/dev/does-not-exist")), None);
        assert_eq!(problem(Path::new("/dev/null")), None);
    }

    #[test]
    fn groups_by_id() {
        assert_eq!(group_name(0).as_deref(), Some("root"));
    }
}
