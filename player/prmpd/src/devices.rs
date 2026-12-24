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

/// The sound card and CEC adapter of the HDMI port the TV is on
/// (0.7.19). The defaults are the Pi's first port (`vc4hdmi0`,
/// `/dev/cec0`), the picture goes to whichever port is connected: with
/// the TV on the second (`HDMI-A-2`), the sound and CEC follow it, unless
/// set to something else in the configuration. The adapter is the one on
/// the same HDMI controller as the card (sysfs), else `/dev/cecN`.
pub fn follow_hdmi_port(connector: &str, audio: &mut String, cec: &mut PathBuf, defaults: (&str, &Path)) {
    let Some(i) = port_index(connector).filter(|&i| i > 0) else { return };
    let card = format!("vc4hdmi{i}");
    if audio == defaults.0 && Path::new("/proc/asound").join(&card).exists() {
        *audio = format!("hdmi:CARD={card},DEV=0");
        tracing::info!("the TV is on {connector}: sound to {audio}");
    }
    if cec == defaults.1 {
        let by_card = cec_of_card(&card);
        let dev = by_card.unwrap_or_else(|| PathBuf::from(format!("/dev/cec{i}")));
        if dev.exists() {
            tracing::info!("the TV is on {connector}: CEC on {}", dev.display());
            *cec = dev;
        }
    }
}

/// `HDMI-A-2` → 1 (the Pi's ports, from 0).
fn port_index(connector: &str) -> Option<u32> {
    connector.strip_prefix("HDMI-A-")?.parse::<u32>().ok()?.checked_sub(1)
}

/// The CEC adapter on the same device (HDMI controller) as sound card `card`.
fn cec_of_card(card: &str) -> Option<PathBuf> {
    let n = std::fs::read_link(Path::new("/proc/asound").join(card)).ok()?;
    let dev = std::fs::canonicalize(Path::new("/sys/class/sound").join(n).join("device")).ok()?;
    std::fs::read_dir("/sys/class/cec").ok()?.flatten().find_map(|e| {
        let same = std::fs::canonicalize(e.path().join("device")).ok()? == dev;
        same.then(|| Path::new("/dev").join(e.file_name()))
    })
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
        let hint = if meta.gid() == 0 { root_only_hint(p, Path::new(DEVICES_SERVICE)) } else { "" };
        Some(format!("no access (owner {}, group {group}, mode {:o}{hint})", meta.uid(), meta.mode() & 0o777))
    }
}

/// The package's service that gives the group `video` its devices (0.8.37).
const DEVICES_SERVICE: &str = "/etc/init.d/prmp-devices";

/// How to get at a CEC device that belongs to root alone, as a device
/// manager without a rule for it leaves it at each boot.
fn root_only_hint(p: &Path, service: &Path) -> &'static str {
    let cec = p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("cec"));
    if cec && service.exists() {
        "; as root, for each boot: rc-update add prmp-devices boot; for now: rc-service prmp-devices start, \
         then restart prmpd"
    } else {
        ""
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
    fn root_only_cec_names_the_service() {
        let here = Path::new("/");
        assert!(root_only_hint(Path::new("/dev/cec1"), here).contains("rc-update add prmp-devices boot"));
        assert_eq!(root_only_hint(Path::new("/dev/snd/pcmC0D0p"), here), "");
        assert_eq!(root_only_hint(Path::new("/dev/cec0"), Path::new("/does/not/exist")), "");
    }

    #[test]
    fn groups_by_id() {
        assert_eq!(group_name(0).as_deref(), Some("root"));
    }

    #[test]
    fn hdmi_ports() {
        assert_eq!(super::port_index("HDMI-A-1"), Some(0));
        assert_eq!(super::port_index("HDMI-A-2"), Some(1));
        assert_eq!(super::port_index("DSI-1"), None);
        // The first port, or no such card: nothing changes.
        let (mut audio, mut cec) = ("hdmi:CARD=vc4hdmi0,DEV=0".to_string(), PathBuf::from("/dev/cec0"));
        let defaults = ("hdmi:CARD=vc4hdmi0,DEV=0", Path::new("/dev/cec0"));
        super::follow_hdmi_port("HDMI-A-1", &mut audio, &mut cec, defaults);
        assert_eq!((audio.as_str(), cec.as_path()), defaults);
        let (mut audio, mut cec) = ("hw:CARD=Device".to_string(), PathBuf::from("/dev/cec7"));
        super::follow_hdmi_port("HDMI-A-2", &mut audio, &mut cec, defaults);
        assert_eq!((audio.as_str(), cec.as_path()), ("hw:CARD=Device", Path::new("/dev/cec7")), "set by hand: kept");
    }
}
