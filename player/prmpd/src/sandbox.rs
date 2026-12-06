//! Self-sandboxing with Landlock (Linux ≥ 5.13; network rules ≥ 6.7).
//!
//! After start-up (sockets bound, devices opened), the daemon restricts
//! itself to: read-only access to the music library and system files,
//! read-write access to its state/cache directories and the audio, DRM and
//! CEC device nodes, and no new TCP binds or outgoing TCP connections.

use landlock::{
    ABI, Access, AccessFs, AccessNet, CompatLevel, Compatible, PathBeneath, PathFd, Ruleset, RulesetAttr,
    RulesetCreatedAttr, RulesetStatus,
};
use std::path::{Path, PathBuf};

pub struct Paths {
    pub read_only: Vec<PathBuf>,
    pub read_write: Vec<PathBuf>,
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
    let status = rs.restrict_self()?;
    match status.ruleset {
        RulesetStatus::FullyEnforced => tracing::info!("Landlock sandbox fully enforced"),
        RulesetStatus::PartiallyEnforced => tracing::info!("Landlock sandbox partially enforced (older kernel)"),
        RulesetStatus::NotEnforced => tracing::warn!("Landlock not available: running without sandbox"),
    }
    Ok(())
}
