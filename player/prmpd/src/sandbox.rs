//! Self-sandboxing with Landlock (Linux ≥ 5.13; network rules ≥ 6.7).
//!
//! At start-up, before the runtime starts any thread (`main.rs`), the
//! daemon restricts itself to: read-only access to the music and video
//! libraries and system files, read-write access to its state, cache and
//! metadata directories and the audio, DRM, video-decoder and CEC device
//! nodes, TCP listeners only on the API's ports, and outgoing TCP
//! connections only to the given ports (the MQTT broker for the lights,
//! and the `tcp_ports` of `[live_tv]`, `[online_video]`, `[radio]`,
//! `[downloads]` and `[web]` when they are on).
//!
//! Landlock confines the thread that applies the rules and everything it
//! starts later (threads and programs). That is why [`restrict`] runs
//! while prmpd has only its main thread: applied later, it would leave the
//! runtime's threads free. Programs prmpd starts (mpv, yt-dlp, ffmpeg)
//! inherit the rules; the web browser and its compositor get a narrower
//! set of their own on top ([`ChildRules`], `web::browser_paths`).
//!
//! The rules are applied best effort: an older kernel enforces what it
//! knows, and a failure is logged, not fatal. `[security] sandbox = false`
//! switches all of it off.

use landlock::{
    ABI, Access, AccessFs, AccessNet, CompatLevel, Compatible, NetPort, PathBeneath, PathFd, Ruleset, RulesetAttr,
    RulesetCreated, RulesetCreatedAttr, RulesetStatus,
};
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::path::{Path, PathBuf};

/// What a sandboxed process may still reach.
#[derive(Debug, Default, Clone)]
pub struct Paths {
    /// Read (and execute) only; a missing path is left out.
    pub read_only: Vec<PathBuf>,
    /// Read and write; a missing path is left out.
    pub read_write: Vec<PathBuf>,
    /// TCP ports outgoing connections may go to.
    pub connect_tcp: Vec<u16>,
    /// TCP ports listeners may be bound to.
    pub bind_tcp: Vec<u16>,
}

/// Font caches (Alpine and Debian keep them in /var/cache, some systems in
/// /var/lib); without them fontconfig rescans every font at each start.
pub const FONT_CACHES: [&str; 2] = ["/var/cache/fontconfig", "/var/lib/fontconfig"];

/// The rule set for `paths` (not applied yet).
fn ruleset(paths: &Paths) -> anyhow::Result<RulesetCreated> {
    let abi = ABI::V5;
    let mut rs = Ruleset::default()
        .set_compatibility(CompatLevel::BestEffort)
        .handle_access(AccessFs::from_all(abi))?
        .handle_access(AccessNet::from_all(abi))?
        .create()?;
    let rule = |p: &Path, write: bool| -> Option<PathBeneath<PathFd>> {
        let md = std::fs::metadata(p).ok()?;
        let access = match (md.is_dir(), write) {
            (true, false) => AccessFs::from_read(abi),
            (true, true) => AccessFs::from_all(abi),
            (false, false) => AccessFs::from_read(abi) & AccessFs::from_file(abi),
            (false, true) => AccessFs::from_file(abi),
        };
        Some(PathBeneath::new(PathFd::new(p).ok()?, access))
    };
    for p in &paths.read_only {
        if let Some(r) = rule(p, false) {
            rs = rs.add_rule(r)?;
        }
    }
    for p in &paths.read_write {
        if let Some(r) = rule(p, true) {
            rs = rs.add_rule(r)?;
        }
    }
    for &port in &paths.connect_tcp {
        rs = rs.add_rule(NetPort::new(port, AccessNet::ConnectTcp))?;
    }
    for &port in &paths.bind_tcp {
        rs = rs.add_rule(NetPort::new(port, AccessNet::BindTcp))?;
    }
    Ok(rs)
}

/// Restrict this process (and all it starts) to `paths`, for good. Call it
/// while the process has a single thread: other threads that already run
/// stay unrestricted.
pub fn restrict(paths: &Paths) -> anyhow::Result<()> {
    let status = ruleset(paths)?.restrict_self()?;
    match status.ruleset {
        RulesetStatus::FullyEnforced => tracing::info!("Landlock sandbox fully enforced"),
        RulesetStatus::PartiallyEnforced => tracing::info!("Landlock sandbox partially enforced (older kernel)"),
        RulesetStatus::NotEnforced => {
            tracing::warn!("Landlock not available: running without sandbox ({})", why_unavailable())
        }
    }
    Ok(())
}

/// A rule set prepared for a program prmpd starts: made in prmpd (which
/// may allocate and open files), applied in the child between fork and
/// exec with [`restrict_child`] (which only makes system calls). Empty
/// when the kernel has no Landlock or the rules could not be made.
pub struct ChildRules(Option<OwnedFd>);

impl ChildRules {
    /// The rules for `paths`; on failure, none (logged).
    pub fn new(paths: &Paths) -> ChildRules {
        match ruleset(paths) {
            Ok(rs) => ChildRules(rs.into()),
            Err(e) => {
                tracing::warn!("sandbox for a child process: {e}");
                ChildRules(None)
            }
        }
    }

    /// No rules (the sandbox is switched off).
    pub fn none() -> ChildRules {
        ChildRules(None)
    }

    /// The rule set's file descriptor, to pass to [`restrict_child`]. It
    /// is closed on exec; keep `self` until the child has started.
    pub fn fd(&self) -> Option<RawFd> {
        self.0.as_ref().map(|f| f.as_raw_fd())
    }
}

/// Confine the calling process to the rule set `fd` (from
/// [`ChildRules::fd`]), on top of any rules it has. Meant for
/// `Command::pre_exec`: it only makes async-signal-safe system calls.
pub fn restrict_child(fd: RawFd) -> std::io::Result<()> {
    // SAFETY: plain system calls without pointers; Landlock needs
    // no_new_privs (or CAP_SYS_ADMIN) to accept the rules.
    unsafe {
        if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
            return Err(std::io::Error::last_os_error());
        }
        if libc::syscall(libc::SYS_landlock_restrict_self, fd, 0u32) != 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

/// The V4L2 video and media controller devices (hardware decoders).
pub fn hw_decoder_devices() -> Vec<PathBuf> {
    let Ok(dir) = std::fs::read_dir("/dev") else { return vec![] };
    let mut v: Vec<PathBuf> = dir
        .flatten()
        .filter(|e| {
            let n = e.file_name();
            let n = n.to_string_lossy();
            let num =
                |p: &str| n.strip_prefix(p).is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()));
            num("video") || num("media")
        })
        .map(|e| e.path())
        .collect();
    v.sort();
    v
}

/// Why the kernel offers no Landlock: asked directly, since the library only
/// says "not enforced". Landlock needs no privileges, packages or groups; it
/// is a kernel feature that must be built in and switched on at boot.
fn why_unavailable() -> String {
    explain(landlock_abi())
}

/// The kernel's Landlock ABI version, or the error number.
fn landlock_abi() -> Result<i64, i32> {
    const LANDLOCK_CREATE_RULESET_VERSION: libc::c_ulong = 1;
    // SAFETY: with this flag and no attributes the call only returns the
    // ABI version (or an error); it creates nothing.
    let r = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            std::ptr::null::<libc::c_void>(),
            0usize,
            LANDLOCK_CREATE_RULESET_VERSION,
        )
    };
    if r < 0 { Err(std::io::Error::last_os_error().raw_os_error().unwrap_or(0)) } else { Ok(r) }
}

fn explain(abi: Result<i64, i32>) -> String {
    match abi {
        Err(libc::ENOSYS) => {
            "this kernel is built without Landlock (CONFIG_SECURITY_LANDLOCK); only another kernel can add it".into()
        }
        Err(libc::EOPNOTSUPP) => {
            "the kernel has Landlock but it is off: add \"landlock\" to the lsm= list on the kernel \
             command line (see /sys/kernel/security/lsm for the current list) and reboot"
                .into()
        }
        Err(e) => format!("the kernel refused it (error {e})"),
        Ok(v) => format!("the kernel offers Landlock ABI {v}, but it could not be applied"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program started with [`ChildRules`] reads what its rules allow
    /// and nothing else (skipped where the kernel has no Landlock).
    #[test]
    fn child_rules_confine_a_program() {
        use std::os::unix::process::CommandExt;
        if landlock_abi().is_err() {
            eprintln!("no Landlock here: {}", why_unavailable());
            return;
        }
        let allowed = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        std::fs::write(allowed.path().join("a"), "yes").unwrap();
        std::fs::write(other.path().join("b"), "no").unwrap();
        let mut paths = Paths::default();
        paths.read_only.extend(["/usr", "/bin", "/lib", "/lib64", "/etc"].map(PathBuf::from));
        paths.read_only.push(allowed.path().to_path_buf());
        let rules = ChildRules::new(&paths);
        let fd = rules.fd().expect("rules");
        let run = |file: PathBuf| {
            let mut cmd = std::process::Command::new("cat");
            cmd.arg(file);
            // SAFETY: restrict_child only makes system calls.
            unsafe { cmd.pre_exec(move || restrict_child(fd)) };
            cmd.output().unwrap()
        };
        let ok = run(allowed.path().join("a"));
        assert!(ok.status.success(), "{}", String::from_utf8_lossy(&ok.stderr));
        assert_eq!(ok.stdout, b"yes");
        let denied = run(other.path().join("b"));
        assert!(!denied.status.success(), "read outside the rules");
        assert!(denied.stdout.is_empty());
        // prmpd itself is not confined by preparing the rules.
        assert_eq!(std::fs::read_to_string(other.path().join("b")).unwrap(), "no");
    }

    #[test]
    fn explains_why() {
        assert!(explain(Err(libc::ENOSYS)).contains("built without"));
        assert!(explain(Err(libc::EOPNOTSUPP)).contains("lsm="));
        // Whatever this machine says, it is an explanation.
        assert!(!why_unavailable().is_empty());
    }
}
