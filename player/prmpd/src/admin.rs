//! Local administration over a Unix socket (mode 0600, owner = the daemon
//! user), used by `prmpctl`: pairing, device list/revocation and rescans,
//! and (`/admin/api/...`) a part of the app's API: playlists, transport,
//! live TV and its channel list, recordings, videos, online videos,
//! internet radio, web pages, light tests and atmospheres, pictures of
//! artists.
//!
//! Contract: plain HTTP/1.1 (no TLS, no token: whoever can open the
//! socket is trusted, which the file mode limits to root and the daemon's
//! user). Two kinds of routes:
//!
//! - `/admin/{status,pair,devices,rescan}`: this module's own, for what
//!   only the player's owner may do (start pairing, give or take the admin
//!   role, also from the last admin device). Errors are plain text with
//!   the HTTP status, not the API's JSON.
//! - `/admin/api/...`: route groups of `api.rs` (the `*_routes()`
//!   functions), the same handlers as `/api/v1/...` with the same JSON
//!   answers and errors. Requests carry [`crate::api::AdminSocket`]
//!   instead of a device; handlers mounted here therefore must not need
//!   one.
//!
//! The routes are listed in `docs/API.md`.

use crate::api::AppState;
use crate::auth::CODE_LEN;
use crate::netfilter::NetFilter;
use crate::tls::Identity;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use std::net::IpAddr;
use std::sync::Arc;

#[derive(Clone)]
pub struct AdminState {
    /// The API's state (the `/admin/api` routes share it).
    pub app: AppState,
    /// The TLS certificate, whose fingerprint pairing hands out.
    pub identity: Arc<Identity>,
    /// For the player's addresses in the pairing link.
    pub filter: Arc<NetFilter>,
    /// The API's port (of the first `[network] listen` address).
    pub port: u16,
    /// How long a pairing code stays valid (`[security] pairing_minutes`).
    pub pairing_minutes: u64,
}

/// This module's answers: JSON, or an error as plain text.
type R = Result<Json<Value>, (StatusCode, String)>;

fn internal(e: impl std::fmt::Display) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

pub fn router(s: AdminState) -> Router {
    Router::new()
        .route("/admin/status", get(status))
        .route("/admin/pair", post(pair))
        .route("/admin/devices", get(devices))
        .route("/admin/devices/{id}", axum::routing::put(set_role).delete(revoke))
        .route("/admin/rescan", post(rescan))
        .nest(
            "/admin/api",
            crate::api::playlist_routes()
                .merge(crate::api::keys_routes())
                .merge(crate::api::tv_admin_routes())
                .merge(crate::api::control_routes())
                .merge(crate::api::lights_test_routes())
                .merge(crate::api::video_admin_routes())
                .merge(crate::api::online_routes())
                .merge(crate::api::radio_routes())
                .merge(crate::api::web_routes())
                .merge(crate::api::info_routes())
                .merge(crate::api::lights_atmosphere_routes())
                .merge(crate::api::lights_routine_routes())
                .merge(crate::api::artist_image_routes())
                .layer(axum::Extension(crate::api::AdminSocket))
                .with_state(s.app.clone()),
        )
        .with_state(s)
}

fn host_for_uri(ip: &IpAddr) -> String {
    match ip {
        IpAddr::V4(a) => a.to_string(),
        IpAddr::V6(a) => format!("[{a}]"),
    }
}

/// The player's status (as `GET /api/v1/status`, without `server`) with
/// the scans, the certificate fingerprint, addresses, port and whether a
/// pairing window is open.
async fn status(State(s): State<AdminState>) -> R {
    let mut st = s.app.player.status();
    st["music_scan"] = s.app.scan.status();
    if let Some(v) = s.app.player.videos().filter(|v| v.has_library) {
        st["video_scan"] = json!({"running": v.scanning.load(std::sync::atomic::Ordering::SeqCst)});
    }
    st["fingerprint"] = json!(s.identity.fingerprint);
    st["addresses"] = json!(s.filter.local_addresses());
    st["port"] = json!(s.port);
    st["pairing_active"] = json!(s.app.auth.pairing_active());
    Ok(Json(st))
}

#[derive(serde::Deserialize)]
struct RoleQuery {
    role: Option<crate::state::Role>,
}

/// Open a pairing window (replacing an earlier one). `?role=admin|control`
/// chooses the new device's role (default: admin for the first device,
/// else control). Answers the code and the pairing link
/// `prmp://pair?h=HOST&p=PORT&fp=SHA256&c=CODE` that the app's QR scanner
/// reads.
async fn pair(State(s): State<AdminState>, Query(q): Query<RoleQuery>) -> R {
    if let Some(why) = s.filter.trouble() {
        return Err((StatusCode::CONFLICT, why));
    }
    let (code, role) = s.app.auth.start_pairing(s.pairing_minutes, q.role).map_err(internal)?;
    debug_assert_eq!(code.len(), CODE_LEN);
    let addrs = s.filter.local_addresses();
    let host = addrs.first().map(host_for_uri).unwrap_or_default();
    let uri = format!("prmp://pair?h={host}&p={}&fp={}&c={code}", s.port, s.identity.fingerprint);
    Ok(Json(json!({
        "code": code,
        "role": role,
        "uri": uri,
        "addresses": addrs,
        "port": s.port,
        "fingerprint": s.identity.fingerprint,
        "fingerprint_short": s.identity.fingerprint_short(),
        "expires_minutes": s.pairing_minutes,
    })))
}

async fn devices(State(s): State<AdminState>) -> R {
    Ok(Json(json!({"devices": s.app.auth.devices().map_err(internal)?})))
}

async fn revoke(State(s): State<AdminState>, Path(id): Path<i64>) -> R {
    match s.app.auth.revoke(id).map_err(internal)? {
        true => {
            s.app.player.emit(json!({"type": "devices"}));
            Ok(Json(json!({"ok": true})))
        }
        false => Err((StatusCode::NOT_FOUND, "no such device".into())),
    }
}

/// `?role=admin|control`. Unlike the API, this may also take the admin
/// role from the last admin device: the socket is the way back in.
async fn set_role(State(s): State<AdminState>, Path(id): Path<i64>, Query(q): Query<RoleQuery>) -> R {
    let role = q.role.ok_or((StatusCode::BAD_REQUEST, "role=admin or role=control".to_string()))?;
    match s.app.auth.set_role(id, role).map_err(internal)? {
        true => {
            s.app.player.emit(json!({"type": "devices"}));
            Ok(Json(json!({"ok": true})))
        }
        false => Err((StatusCode::NOT_FOUND, "no such device".into())),
    }
}

#[derive(serde::Deserialize)]
struct RescanQuery {
    /// "music", "video" or (default) both.
    what: Option<String>,
}

/// Rescan the music and/or video library; says which scans started.
async fn rescan(State(s): State<AdminState>, Query(q): Query<RescanQuery>) -> R {
    let what = q.what.as_deref().unwrap_or("all");
    let (music, video) = match what {
        "all" => (true, true),
        "music" => (true, false),
        "video" => (false, true),
        _ => return Err((StatusCode::BAD_REQUEST, "what=music, video or all".into())),
    };
    let mut started = Vec::new();
    let mut busy = Vec::new();
    if music && !s.app.player.music_enabled() {
        if what == "music" {
            return Err((StatusCode::NOT_FOUND, "the music library is off ([music] enabled)".into()));
        }
    } else if music {
        if s.app.scan.start(s.app.player.clone()) {
            started.push("music");
        } else {
            busy.push("music");
        }
    }
    if video {
        match s.app.player.videos().filter(|v| v.has_library).cloned() {
            Some(v) if v.scanning.load(std::sync::atomic::Ordering::SeqCst) => busy.push("video"),
            Some(v) => {
                let p = s.app.player.clone();
                tokio::spawn(async move { crate::video::rescan(&p, &v, true).await });
                started.push("video");
            }
            None if what == "video" => {
                return Err((StatusCode::NOT_FOUND, "the video library is off ([video] enabled)".into()));
            }
            None => {}
        }
    }
    if started.is_empty() && busy.is_empty() {
        return Err((StatusCode::NOT_FOUND, "no library is on ([music] enabled, [video] enabled)".into()));
    }
    if started.is_empty() {
        return Err((StatusCode::CONFLICT, format!("already scanning: {}", busy.join(", "))));
    }
    Ok(Json(json!({"started": started, "busy": busy})))
}
