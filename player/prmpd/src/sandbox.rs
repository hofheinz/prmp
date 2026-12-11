//! Self-sandboxing with Landlock (Linux ≥ 5.13; network rules ≥ 6.7).
//!
//! After start-up (sockets bound, devices opened), the daemon restricts
//! itself to: read-only access to the music library and system files,
//! read-write access to its state/cache directories and the audio, DRM and
//! CEC device nodes, and no new TCP binds or outgoing TCP connections
//! except to the given ports (the MQTT broker for the lights, and those of
//! live TV and online videos when they are on).

use landlock::{
    ABI, Access, AccessFs, AccessNet, CompatLevel, Compatible, NetPort, PathBeneath, PathFd, Ruleset, RulesetAttr,
    RulesetCreatedAttr, RulesetStatus,
};
use std::path::{Path, PathBuf};

pub struct Paths {
    pub read_only: Vec<PathBuf>,
    pub read_write: Vec<PathBuf>,
    pub connect_tcp: Vec<u16>,
}

pub fn restrict(paths: &Paths) -> anyhow::Result<()> {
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
    let status = rs.restrict_self()?;
    match status.ruleset {
        RulesetStatus::FullyEnforced => tracing::info!("Landlock sandbox fully enforced"),
        RulesetStatus::PartiallyEnforced => tracing::info!("Landlock sandbox partially enforced (older kernel)"),
        RulesetStatus::NotEnforced => {
            tracing::warn!("Landlock not available: running without sandbox ({})", why_unavailable())
        }
    }
    Ok(())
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

    #[test]
    fn explains_why() {
        assert!(explain(Err(libc::ENOSYS)).contains("built without"));
        assert!(explain(Err(libc::EOPNOTSUPP)).contains("lsm="));
        // Whatever this machine says, it is an explanation.
        assert!(!why_unavailable().is_empty());
    }
}
