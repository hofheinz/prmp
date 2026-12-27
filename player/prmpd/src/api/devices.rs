//! Pairing, and the paired devices.

use super::*;
use crate::auth::PairError;

/// The one route without a token.
pub fn pairing() -> Router<AppState> {
    Router::new().route("/pair", post(pair)).layer(DefaultBodyLimit::max(4096))
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/devices", get(devices))
        .route("/devices/me", get(device_me))
        .route("/devices/{id}", put(device_put).delete(device_delete))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PairReq {
    code: String,
    device_name: String,
}

async fn pair(
    State(app): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Body(r): Body<PairReq>,
) -> ApiResult {
    let ip = crate::netfilter::normalize(addr.ip());
    if app.auth.blocked(ip) {
        return Err(rate_limited());
    }
    // Slow down guessing a little more.
    tokio::time::sleep(Duration::from_millis(300)).await;
    let (code, msg) = match app.auth.pair(&r.code, &r.device_name) {
        Ok((dev, token)) => {
            app.player.emit(json!({"type": "devices"}));
            return Ok(Json(json!({"token": token, "device": dev, "api_version": API_VERSION})));
        }
        // The right code: not a failed attempt of this client.
        Err(PairError::Storage(e)) => {
            return Err(internal(format!("the player could not store the device ({e}); start pairing again")));
        }
        Err(PairError::NoPairing) => ("no_pairing", "no pairing in progress; run `prmpctl pair` on the player"),
        Err(PairError::WrongCode) => ("wrong_code", "wrong pairing code"),
        Err(PairError::Locked) => ("pairing_locked", "too many wrong codes; start pairing again"),
    };
    app.auth.record_failure(ip);
    Err(ApiError::new(StatusCode::FORBIDDEN, code, msg))
}

async fn devices(State(app): State<AppState>) -> ApiResult {
    Ok(Json(json!({"devices": app.auth.devices().map_err(internal)?})))
}

/// The device that asks (for `prmpctl`, which is none, only its rights).
async fn device_me(who: Caller) -> ApiResult {
    Ok(Json(match who {
        Caller::Device(d) => json!(d),
        Caller::Local => json!({"name": "prmpctl", "role": Role::Admin}),
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeviceReq {
    role: Role,
}

/// Change a device's role. The last admin device cannot give it up over the
/// network; `prmpctl` may take it, being the way back in.
async fn device_put(
    State(app): State<AppState>,
    _: Admin,
    who: Caller,
    Path(id): Path<i64>,
    Body(r): Body<DeviceReq>,
) -> ApiResult {
    let devices = app.auth.devices().map_err(internal)?;
    let target = devices.iter().find(|d| d.id == id).ok_or_else(ApiError::not_found)?;
    let others = devices.iter().any(|d| d.role == Role::Admin && d.id != id);
    if matches!(who, Caller::Device(_)) && r.role == Role::Control && target.role == Role::Admin && !others {
        return Err(ApiError::conflict("last_admin", "at least one device must stay admin"));
    }
    app.auth.set_role(id, r.role).map_err(internal)?;
    app.player.emit(json!({"type": "devices"}));
    ok()
}

/// Remove a device; those that are not admins only themselves.
async fn device_delete(State(app): State<AppState>, who: Caller, Path(id): Path<i64>) -> ApiResult {
    if !who.is_admin() && !matches!(&who, Caller::Device(d) if d.id == id) {
        return Err(forbidden("remove other devices"));
    }
    if !app.auth.revoke(id).map_err(internal)? {
        return Err(ApiError::not_found());
    }
    app.player.emit(json!({"type": "devices"}));
    ok()
}
