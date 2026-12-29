//! The local admin socket (mode 0600, owner = the daemon user), for
//! `prmpctl`: the same interface as on the network, and [`pairing`], which
//! starts pairing and is there alone.
//!
//! Contract: plain HTTP/1.1, no TLS and no token. Whoever can open the
//! socket is trusted, which the file mode limits to root and the daemon's
//! user; the [`Caller`] of every request is [`Caller::Local`], who may do
//! what admin devices may, and take the admin role from the last of them:
//! the socket is the way back in.

use super::*;
use crate::auth::CODE_LEN;
use prmp_serve::tls::Identity;
use std::net::IpAddr;

#[derive(Clone)]
pub struct AdminState {
    pub app: AppState,
    /// The TLS certificate, whose fingerprint pairing hands out.
    pub identity: Arc<Identity>,
    /// For the player's addresses in the pairing link.
    pub filter: Arc<NetFilter>,
    /// The port of the first `[network] listen` address.
    pub port: u16,
    /// How long a pairing code stays valid (`[security] pairing_minutes`).
    pub pairing_minutes: u64,
}

/// The interface on the admin socket.
pub fn local(s: AdminState) -> Router {
    let api = routes(&s.app).with_state(s.app.clone());
    let own = Router::new().route("/pairing", get(pairing).post(pairing_start)).with_state(s);
    Router::new().nest(BASE, api.merge(own)).layer(Extension(Caller::Local)).layer(Extension(Who("prmpctl".into())))
}

/// How apps reach this player, and whether a pairing code is open.
async fn pairing(State(s): State<AdminState>) -> ApiResult {
    Ok(Json(json!({
        "active": s.app.auth.pairing_active(),
        "addresses": s.filter.local_addresses(),
        "port": s.port,
        "fingerprint": s.identity.fingerprint,
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PairingReq {
    /// The new device's role (default: admin for the first device, else
    /// control).
    role: Option<Role>,
}

/// Open a pairing code (replacing an earlier one). Answers it with the link
/// `prmp://pair?h=HOST&p=PORT&fp=SHA256&c=CODE` that the app's QR scanner
/// reads.
async fn pairing_start(State(s): State<AdminState>, Body(r): Body<PairingReq>) -> ApiResult {
    if let Some(why) = s.filter.trouble() {
        return Err(ApiError::conflict("no_address", why));
    }
    let (code, role) = s.app.auth.start_pairing(s.pairing_minutes, r.role).map_err(internal)?;
    debug_assert_eq!(code.len(), CODE_LEN);
    let addresses = s.filter.local_addresses();
    let host = match addresses.first() {
        Some(IpAddr::V6(a)) => format!("[{a}]"),
        Some(a) => a.to_string(),
        None => String::new(),
    };
    let uri = format!("prmp://pair?h={host}&p={}&fp={}&c={code}", s.port, s.identity.fingerprint);
    Ok(Json(json!({
        "code": code,
        "role": role,
        "uri": uri,
        "addresses": addresses,
        "port": s.port,
        "fingerprint": s.identity.fingerprint,
        "fingerprint_short": s.identity.fingerprint_short(),
        "expires_minutes": s.pairing_minutes,
    })))
}
