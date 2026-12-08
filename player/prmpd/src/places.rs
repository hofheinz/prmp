//! Where prmpd finds its configuration and keeps its state: as a system
//! service (`/etc/prmp/prmp.toml`, `/var/lib/prmp`, ...) or started by a
//! user (`$XDG_CONFIG_HOME/prmp/prmp.toml`, `$XDG_STATE_HOME/prmp`, ...).

use std::path::{Path, PathBuf};

pub const SYSTEM_CONFIG: &str = "/etc/prmp/prmp.toml";

/// A base directory from the environment (`XDG_*`), else `$HOME/<fallback>`.
fn xdg(var: &str, fallback: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(fallback)))
}

/// The user's configuration file: `$XDG_CONFIG_HOME/prmp/prmp.toml`.
pub fn user_config() -> Option<PathBuf> {
    xdg("XDG_CONFIG_HOME", ".config").map(|d| d.join("prmp/prmp.toml"))
}

pub fn is_root() -> bool {
    // SAFETY: geteuid has no preconditions.
    unsafe { libc::geteuid() == 0 }
}

/// The configuration file and whether prmpd runs for a user (not as the
/// system service). `--config` (or `PRMP_CONFIG`) wins; otherwise a user's
/// own file if it exists, else the system file; a user without either gets
/// the defaults with user directories.
pub fn config(explicit: Option<PathBuf>) -> (PathBuf, bool) {
    let explicit = explicit.or_else(|| std::env::var_os("PRMP_CONFIG").map(PathBuf::from));
    if let Some(p) = explicit {
        let user = !p.starts_with("/etc");
        return (p, user);
    }
    if !is_root() {
        if let Some(u) = user_config() {
            if u.exists() || !Path::new(SYSTEM_CONFIG).exists() {
                return (u, true);
            }
        }
    }
    (SYSTEM_CONFIG.into(), false)
}

/// User directories for state, cache and the admin socket.
pub struct UserDirs {
    pub state: PathBuf,
    pub cache: PathBuf,
    pub admin_socket: PathBuf,
}

pub fn user_dirs() -> Option<UserDirs> {
    let state = xdg("XDG_STATE_HOME", ".local/state")?.join("prmp");
    let cache = xdg("XDG_CACHE_HOME", ".cache")?.join("prmp");
    let admin_socket = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|d| d.join("prmp/admin.sock"))
        .unwrap_or_else(|| state.join("admin.sock"));
    Some(UserDirs { state, cache, admin_socket })
}
