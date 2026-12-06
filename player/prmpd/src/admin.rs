//! Local administration over a Unix socket (mode 0600, owner = the daemon
//! user), used by `prmpctl`: pairing, device list/revocation, rescans,
//! playlist import/export (`/admin/api/...` = the API's playlist routes).

use crate::api::AppState;
use crate::auth::CODE_LEN;
use crate::netfilter::NetFilter;
use crate::tls::Identity;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use std::net::IpAddr;
use std::sync::Arc;

#[derive(Clone)]
pub struct AdminState {
    pub app: AppState,
    pub identity: Arc<Identity>,
    pub filter: Arc<NetFilter>,
    pub port: u16,
    pub pairing_minutes: u64,
}

type R = Result<Json<Value>, (StatusCode, String)>;

fn internal(e: impl std::fmt::Display) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

pub fn router(s: AdminState) -> Router {
    Router::new()
        .route("/admin/status", get(status))
        .route("/admin/pair", post(pair))
        .route("/admin/devices", get(devices))
        .route("/admin/devices/{id}", delete(revoke))
        .route("/admin/rescan", post(rescan))
        .nest("/admin/api", crate::api::playlist_routes().with_state(s.app.clone()))
        .with_state(s)
}

fn host_for_uri(ip: &IpAddr) -> String {
    match ip {
        IpAddr::V4(a) => a.to_string(),
        IpAddr::V6(a) => format!("[{a}]"),
    }
}

async fn status(State(s): State<AdminState>) -> R {
    let mut st = s.app.player.status();
    st["library"] = s.app.scan.status();
    st["fingerprint"] = json!(s.identity.fingerprint);
    st["addresses"] = json!(s.filter.local_addresses());
    st["port"] = json!(s.port);
    st["pairing_active"] = json!(s.app.auth.pairing_active());
    Ok(Json(st))
}

async fn pair(State(s): State<AdminState>) -> R {
    let (code, role) = s.app.auth.start_pairing(s.pairing_minutes).map_err(internal)?;
    debug_assert_eq!(code.len(), CODE_LEN);
    let addrs = s.filter.local_addresses();
    let host = addrs.first().map(host_for_uri).unwrap_or_else(|| "prmp.local".into());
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
        true => Ok(Json(json!({"ok": true}))),
        false => Err((StatusCode::NOT_FOUND, "no such device".into())),
    }
}

async fn rescan(State(s): State<AdminState>) -> R {
    if s.app.scan.start(s.app.player.clone()) {
        Ok(Json(json!({"ok": true})))
    } else {
        Err((StatusCode::CONFLICT, "a scan is already running".into()))
    }
}
