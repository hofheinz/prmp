//! Device tokens, pairing codes and brute-force protection.

use crate::state::{Device, Role, StateDb};
use base64::Engine as _;
use ring::rand::{SecureRandom, SystemRandom};
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Crockford base32 (no I, L, O, U): unambiguous when typed by hand.
const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
pub const CODE_LEN: usize = 10;
const MAX_PAIR_ATTEMPTS: u32 = 5;
const FAILS_BEFORE_BLOCK: u32 = 20;
const BLOCK_FOR: Duration = Duration::from_secs(300);

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    SystemRandom::new().fill(&mut b).expect("system RNG");
    b
}

pub fn sha256_hex(data: &[u8]) -> String {
    let d = ring::digest::digest(&ring::digest::SHA256, data);
    d.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// A new 256-bit device token (URL-safe base64, no padding).
pub fn new_token() -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(random_bytes::<32>())
}

/// A new pairing code: 10 Crockford base32 characters (50 bits).
pub fn new_code() -> String {
    random_bytes::<CODE_LEN>().iter().map(|b| CROCKFORD[(b & 31) as usize] as char).collect()
}

/// Normalise a typed code: upper case, drop separators, map look-alikes.
pub fn normalize_code(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        })
        .collect()
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

struct Pending {
    code: String,
    role: Role,
    expires: Instant,
    attempts: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PairError {
    NoPairing,
    WrongCode,
    Locked,
}

pub struct Auth {
    db: Arc<StateDb>,
    pending: Mutex<Option<Pending>>,
    /// Failed authentications per client IP: (count, window start / block start).
    failures: Mutex<HashMap<IpAddr, (u32, Instant)>>,
    /// Token-hash → device, to avoid a DB lookup per request.
    cache: Mutex<HashMap<String, (Device, Instant)>>,
}

impl Auth {
    pub fn new(db: Arc<StateDb>) -> Self {
        Auth { db, pending: Mutex::new(None), failures: Mutex::new(HashMap::new()), cache: Mutex::new(HashMap::new()) }
    }

    /// Start a pairing window; replaces any earlier one. Without a `role`,
    /// the first device ever paired becomes admin, later ones control.
    pub fn start_pairing(&self, minutes: u64, role: Option<Role>) -> anyhow::Result<(String, Role)> {
        let role = match role {
            Some(r) => r,
            None if self.db.device_count()? == 0 => Role::Admin,
            None => Role::Control,
        };
        let code = new_code();
        *self.pending.lock().unwrap() = Some(Pending {
            code: code.clone(),
            role,
            expires: Instant::now() + Duration::from_secs(minutes * 60),
            attempts: 0,
        });
        Ok((code, role))
    }

    /// Complete pairing with `code`; on success returns the device and its
    /// token (shown once, stored only as a hash).
    pub fn pair(&self, code: &str, name: &str) -> Result<(Device, String), PairError> {
        let mut guard = self.pending.lock().unwrap();
        let Some(p) = guard.as_mut() else { return Err(PairError::NoPairing) };
        if p.expires < Instant::now() {
            *guard = None;
            return Err(PairError::NoPairing);
        }
        if !ct_eq(normalize_code(code).as_bytes(), p.code.as_bytes()) {
            p.attempts += 1;
            if p.attempts >= MAX_PAIR_ATTEMPTS {
                tracing::warn!("too many wrong pairing codes; pairing cancelled");
                *guard = None;
                return Err(PairError::Locked);
            }
            return Err(PairError::WrongCode);
        }
        let role = p.role;
        *guard = None;
        drop(guard);
        let token = new_token();
        let name: String = name.chars().filter(|c| !c.is_control()).take(64).collect();
        let name = if name.trim().is_empty() { "Unnamed device".to_string() } else { name };
        let dev = self.db.add_device(&name, role, &sha256_hex(token.as_bytes())).map_err(|e| {
            tracing::error!("cannot store device: {e}");
            PairError::NoPairing
        })?;
        tracing::info!("paired device {} \"{}\" ({:?})", dev.id, dev.name, dev.role);
        Ok((dev, token))
    }

    pub fn pairing_active(&self) -> bool {
        self.pending.lock().unwrap().as_ref().is_some_and(|p| p.expires > Instant::now())
    }

    /// Is this client currently blocked for too many failures?
    pub fn blocked(&self, ip: IpAddr) -> bool {
        let mut f = self.failures.lock().unwrap();
        match f.get(&ip) {
            Some(&(n, t)) if n >= FAILS_BEFORE_BLOCK => {
                if t.elapsed() < BLOCK_FOR {
                    true
                } else {
                    f.remove(&ip);
                    false
                }
            }
            _ => false,
        }
    }

    pub fn record_failure(&self, ip: IpAddr) {
        let mut f = self.failures.lock().unwrap();
        if f.len() > 10_000 {
            f.retain(|_, (_, t)| t.elapsed() < BLOCK_FOR);
        }
        let e = f.entry(ip).or_insert((0, Instant::now()));
        if e.1.elapsed() > Duration::from_secs(60) && e.0 < FAILS_BEFORE_BLOCK {
            *e = (0, Instant::now());
        }
        e.0 += 1;
        if e.0 == FAILS_BEFORE_BLOCK {
            e.1 = Instant::now();
            tracing::warn!("blocking {ip} for {} s after repeated authentication failures", BLOCK_FOR.as_secs());
        }
    }

    /// Look up the device for a bearer token.
    pub fn verify(&self, token: &str) -> Option<Device> {
        if token.len() > 128 {
            return None;
        }
        let hash = sha256_hex(token.as_bytes());
        {
            let c = self.cache.lock().unwrap();
            if let Some((d, t)) = c.get(&hash) {
                if t.elapsed() < Duration::from_secs(60) {
                    return Some(d.clone());
                }
            }
        }
        let dev = self.db.device_by_token_hash(&hash).ok().flatten()?;
        let stale = dev.last_seen.is_none_or(|t| crate::state::now() - t > 300);
        if stale {
            let _ = self.db.touch_device(dev.id);
        }
        self.cache.lock().unwrap().insert(hash, (dev.clone(), Instant::now()));
        Some(dev)
    }

    /// Revoke a device; takes effect immediately.
    pub fn revoke(&self, id: i64) -> anyhow::Result<bool> {
        let removed = self.db.remove_device(id)?;
        self.cache.lock().unwrap().retain(|_, (d, _)| d.id != id);
        Ok(removed)
    }

    /// Change a device's role; takes effect immediately. Returns false if
    /// there is no such device.
    pub fn set_role(&self, id: i64, role: Role) -> anyhow::Result<bool> {
        let changed = self.db.set_device_role(id, role)?;
        self.cache.lock().unwrap().retain(|_, (d, _)| d.id != id);
        if changed {
            tracing::info!("device {id} is now {}", role.as_str());
        }
        Ok(changed)
    }

    pub fn devices(&self) -> anyhow::Result<Vec<Device>> {
        self.db.devices()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn auth() -> (tempfile::TempDir, Auth) {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(StateDb::open(&dir.path().join("s.db")).unwrap());
        (dir, Auth::new(db))
    }

    #[test]
    fn codes() {
        let c = new_code();
        assert_eq!(c.len(), CODE_LEN);
        assert!(c.bytes().all(|b| CROCKFORD.contains(&b)));
        assert_eq!(normalize_code("ab-cd o1 il"), "ABCD0111");
        assert_eq!(new_token().len(), 43);
    }

    #[test]
    fn pairing_flow() {
        let (_d, a) = auth();
        assert_eq!(a.pair("X", "p").unwrap_err(), PairError::NoPairing);
        let (code, role) = a.start_pairing(5, None).unwrap();
        assert_eq!(role, Role::Admin);
        assert_eq!(a.pair("WRONGCODE0", "p").unwrap_err(), PairError::WrongCode);
        let lower = code.to_lowercase();
        let (dev, token) = a.pair(&lower, "My\u{7}Phone").unwrap();
        assert_eq!(dev.name, "MyPhone");
        assert_eq!(a.verify(&token).unwrap().id, dev.id);
        assert!(a.verify("nope").is_none());
        assert_eq!(a.pair(&code, "again").unwrap_err(), PairError::NoPairing, "code is single-use");
        let (_, role2) = a.start_pairing(5, None).unwrap();
        assert_eq!(role2, Role::Control);
        // A role given explicitly; a role changed later bypasses the cache.
        let (code, role3) = a.start_pairing(5, Some(Role::Admin)).unwrap();
        assert_eq!(role3, Role::Admin);
        let (dev2, token2) = a.pair(&code, "Tablet").unwrap();
        assert_eq!(dev2.role, Role::Admin);
        assert!(a.set_role(dev2.id, Role::Control).unwrap());
        assert_eq!(a.verify(&token2).unwrap().role, Role::Control);
        assert!(!a.set_role(999, Role::Admin).unwrap());
        assert!(a.revoke(dev.id).unwrap());
        assert!(a.verify(&token).is_none(), "revocation bypasses the cache");
    }

    #[test]
    fn pairing_locks_after_attempts() {
        let (_d, a) = auth();
        let (code, _) = a.start_pairing(5, None).unwrap();
        for _ in 0..4 {
            assert_eq!(a.pair("0000000000", "x").unwrap_err(), PairError::WrongCode);
        }
        assert_eq!(a.pair("0000000000", "x").unwrap_err(), PairError::Locked);
        assert_eq!(a.pair(&code, "x").unwrap_err(), PairError::NoPairing);
    }

    #[test]
    fn ip_blocking() {
        let (_d, a) = auth();
        let ip: IpAddr = "192.168.1.9".parse().unwrap();
        for _ in 0..19 {
            a.record_failure(ip);
        }
        assert!(!a.blocked(ip));
        a.record_failure(ip);
        assert!(a.blocked(ip));
    }
}
