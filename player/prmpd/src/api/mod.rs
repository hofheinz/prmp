//! The player's interface (`/api/v2`): HTTPS for the apps, plain HTTP on the
//! local admin socket for `prmpctl` ([`admin`]). The reference for
//! clients is `docs/API.md`; keep it in step with [`routes`].
//!
//! Contracts:
//!
//! - **One set of routes** ([`routes`]), one file per part of the player.
//!   [`router`] serves it on the network, with pairing, [`local`] on the
//!   admin socket.
//! - **Who asks** is a [`Caller`]: a paired device, attached by
//!   [`require_auth`] from its token (`Authorization: Bearer …`), or
//!   `prmpctl`, which may do everything. Clients outside the allowed networks
//!   are dropped before the TLS handshake ([`serve`]).
//! - **Roles**: a paired device is `control` or `admin`
//!   ([`crate::state::Role`]). Most routes are open to any paired device; a
//!   handler for admin devices only takes an [`Admin`]. Refusal: 403
//!   `forbidden`.
//! - **Errors**: every failure is an [`ApiError`], sent as JSON
//!   `{"error": code, "message": text}` with a fixed code per cause (see
//!   the `From` impls); codes are part of the interface, messages are for
//!   people. That includes requests that cannot be read ([`Body`], [`Query`],
//!   [`Path`]) and addresses that do not exist (`no_route`).
//! - **Bodies**: JSON. An empty body counts as `{}`, a field that does not
//!   exist is refused. At most 1 MiB, except where a route sets its own limit
//!   (M3U playlists, posters, MusicBrainz pages, photos).
//! - **Answers**: commands answer the full status ([`Player::status`]);
//!   edits answer the changed object or `{"ok": true}`. Changes are also
//!   announced on the events WebSocket (`GET /events`) through
//!   [`Player::emit`], so other apps follow.
//! - **Threads**: handlers run on the tokio runtime; database and file
//!   work goes through [`blocking`], never directly.
//! - **Versions**: [`API_VERSION`] changes when an app of another version
//!   could no longer work with the player; the app then says which of the two
//!   to update. The parts of this player that are switched on are its
//!   `capabilities` ([`status`]).

use crate::auth::Auth;
use crate::net::NetError;
use crate::netfilter::NetFilter;
use crate::parts::{Off, Part};
use crate::player::{AddMode, Player, PlayerError};
use crate::power::PowerError;
use crate::state::{Device, Role};
use crate::words::Lang;
use axum::extract::ws::{Message as WsMessage, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, delete, get, post, put};
use axum::{Extension, Json, Router};
use prmp_library::{AlbumSort, Covers};
use prmp_serve::api::{
    ApiError, ApiResult, Body, IfMatch, NoMore, Path, Query, Raw, blocking, image_response, internal, ok,
};
use prmp_serve::photos::api::Who;
use serde::Deserialize;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

mod admin;
mod devices;
mod info;
mod keys;
mod lights;
mod music;
mod online;
mod player;
mod playlists;
mod radio;
mod serve;
mod status;
mod tv;
mod videos;
mod web;

#[cfg(test)]
mod tests;

pub use admin::{AdminState, local};
pub use serve::serve_tls;

/// The version of the interface, in the path (`/api/v2`) and in the status.
/// A change that an app or a `prmpctl` of the version before could not cope
/// with needs a new one. (1: until 0.8.58.)
pub const API_VERSION: u32 = 2;

/// Where the routes are, on the network and on the admin socket.
const BASE: &str = "/api/v2";

/// What every handler shares (cheap to clone: all `Arc`s).
#[derive(Clone)]
pub struct AppState {
    /// Everything that plays, and the events sender.
    pub player: Arc<Player>,
    /// Paired devices, tokens and pairing.
    pub auth: Arc<Auth>,
    /// Cover and artist picture thumbnails (cache directory).
    pub covers: Arc<Covers>,
    /// The music library's scans.
    pub scan: Arc<crate::ScanControl>,
    /// What the apps fetched online (the metadata folder).
    pub meta: Arc<crate::metadata::MetaStore>,
    /// Downloads the player makes when asked (TV guide, film details).
    pub net: crate::net::Net,
    /// Pictures of artists the player downloaded when asked.
    pub artist_images: Arc<crate::artist_images::ArtistImages>,
    /// Small pictures for the TV guide.
    pub guide_images: Arc<crate::guide_images::GuideImages>,
}

impl AppState {
    /// Refuse what needs the internet while downloads are switched off.
    fn downloads(&self) -> Result<(), ApiError> {
        if self.net.enabled() { Ok(()) } else { Err(NetError::Disabled.into()) }
    }
}

// ---- errors ----

impl From<PlayerError> for ApiError {
    fn from(e: PlayerError) -> Self {
        let unavailable = |code, m| Self::new(StatusCode::SERVICE_UNAVAILABLE, code, m);
        match e {
            PlayerError::EmptyQueue => Self::conflict("empty_queue", e.to_string()),
            PlayerError::NoSuchItem => Self::new(StatusCode::NOT_FOUND, "not_found", e.to_string()),
            PlayerError::Power(PowerError::TvInUse) => Self::conflict("tv_in_use", e.to_string()),
            PlayerError::Power(p) => unavailable("cec_error", p.to_string()),
            PlayerError::BadRequest(m) => Self::bad(m),
            PlayerError::Off(o) => o.into(),
            PlayerError::Video(m) => unavailable("video_error", m),
            PlayerError::Online(_, ref o) => Self::new(StatusCode::BAD_GATEWAY, o.code(), e.to_string()),
            PlayerError::Radio(m) => unavailable("radio_error", m),
            PlayerError::Web(m) => unavailable("web_error", m),
        }
    }
}

impl From<Off> for ApiError {
    fn from(o: Off) -> Self {
        Self::new(StatusCode::NOT_FOUND, o.code(), o.to_string())
    }
}

/// A download the player was asked for did not work, or downloads are
/// switched off.
impl From<NetError> for ApiError {
    fn from(e: NetError) -> Self {
        match e {
            NetError::Disabled => Self::new(StatusCode::SERVICE_UNAVAILABLE, "downloads_off", e.to_string()),
            e => Self::new(StatusCode::BAD_GATEWAY, "download_failed", e.to_string()),
        }
    }
}

// ---- who asks ----

/// Who a request comes from. Attached to each by [`require_auth`] or
/// [`local`]; as an argument of a handler it refuses one without (401).
#[derive(Clone, Debug)]
pub enum Caller {
    /// A paired device, over the network.
    Device(Device),
    /// `prmpctl` on the player itself: whoever may open the admin socket.
    Local,
}

impl Caller {
    fn is_admin(&self) -> bool {
        match self {
            Caller::Device(d) => d.role == Role::Admin,
            Caller::Local => true,
        }
    }
}

/// For the log.
impl std::fmt::Display for Caller {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Caller::Device(d) => write!(f, "the device {:?}", d.name),
            Caller::Local => f.write_str("prmpctl"),
        }
    }
}

fn unauthorized() -> ApiError {
    ApiError::new(StatusCode::UNAUTHORIZED, "unauthorized", "missing or invalid token")
}

fn forbidden(what: &str) -> ApiError {
    ApiError::new(StatusCode::FORBIDDEN, "forbidden", format!("only admin devices may {what}"))
}

impl<S: Send + Sync> FromRequestParts<S> for Caller {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, ApiError> {
        parts.extensions.get::<Caller>().cloned().ok_or_else(unauthorized)
    }
}

/// An admin device, or `prmpctl`: as an argument of a handler it refuses
/// everyone else with 403 `forbidden`.
struct Admin;

impl<S: Send + Sync> FromRequestParts<S> for Admin {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        if Caller::from_request_parts(parts, state).await?.is_admin() { Ok(Admin) } else { Err(forbidden("do this")) }
    }
}

/// Bearer-token authentication; attaches the [`Caller`] to the request.
/// A missing or unknown token is 401 `unauthorized` and counts as a
/// failure of the client's address (20 of them block it for 5 minutes, see
/// [`crate::auth`]); a blocked address gets 429 `rate_limited` before its
/// token is looked at.
async fn require_auth(State(app): State<AppState>, mut req: Request, next: Next) -> Response {
    let ip = req.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| crate::netfilter::normalize(c.0.ip()));
    if ip.is_some_and(|ip| app.auth.blocked(ip)) {
        return rate_limited().into_response();
    }
    let token = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim);
    match token.and_then(|t| app.auth.verify(t)) {
        Some(dev) => {
            req.extensions_mut().insert(Who(dev.name.clone()));
            req.extensions_mut().insert(Caller::Device(dev));
            next.run(req).await
        }
        None => {
            if let Some(ip) = ip {
                app.auth.record_failure(ip);
            }
            unauthorized().into_response()
        }
    }
}

fn rate_limited() -> ApiError {
    ApiError::new(StatusCode::TOO_MANY_REQUESTS, "rate_limited", "too many failed attempts")
}

// ---- answers ----

/// The status, as every command answers it.
fn status_now(app: &AppState) -> ApiResult {
    Ok(Json(app.player.status()))
}

/// The language an app asks for its texts in, else the one on the TV.
fn lang(app: &AppState, asked: Option<&str>) -> Lang {
    match asked {
        Some(l) if l.starts_with("de") => Lang::De,
        Some(_) => Lang::En,
        None => app.player.lang(),
    }
}

/// The size of a cover, poster or picture of an artist that is asked for.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SizeQ {
    size: Option<u32>,
}

fn size_offered(size: Option<u32>) -> Result<(), ApiError> {
    if size.is_some_and(|s| !prmp_library::COVER_SIZES.contains(&s)) {
        return Err(ApiError::bad(format!("size must be one of {:?}", prmp_library::COVER_SIZES)));
    }
    Ok(())
}

/// On every answer: `nosniff`, no referrer, and `no-store` unless the
/// handler set its own caching (images: `private, max-age=86400`).
async fn security_headers(req: Request, next: Next) -> Response {
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    h.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    if !h.contains_key(header::CACHE_CONTROL) {
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    res
}

// ---- routes ----

/// Where a place in a list goes: the index in the list without what moves.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MoveReq {
    to: usize,
}

/// Everything a paired device or `prmpctl` can ask for.
fn routes(app: &AppState) -> Router<AppState> {
    let photos = match app.player.photos() {
        Ok(ph) => prmp_serve::photos::api::routes().with_state(ph),
        // Without photos, each of their addresses says so.
        Err(_) => Router::new().route("/photos", any(no_photos)).route("/photos/{*rest}", any(no_photos)),
    };
    Router::new()
        .merge(devices::routes())
        .merge(status::routes())
        .merge(player::routes())
        .merge(keys::routes())
        .merge(music::routes())
        .merge(playlists::routes())
        .merge(videos::routes())
        .merge(tv::routes())
        .merge(info::routes())
        .merge(photos)
        .merge(online::routes())
        .merge(radio::routes())
        .merge(web::routes())
        .merge(lights::routes())
        .fallback(no_route)
        .method_not_allowed_fallback(no_route)
        .layer(DefaultBodyLimit::max(1024 * 1024))
}

async fn no_photos() -> ApiError {
    Off(Part::Photos).into()
}

/// An address the player does not know: a client of another version.
async fn no_route(req: Request) -> ApiError {
    let what =
        format!("{} {} does not exist here (prmpd {})", req.method(), req.uri().path(), env!("CARGO_PKG_VERSION"));
    ApiError::new(StatusCode::NOT_FOUND, "no_route", what)
}

/// The interface on the network: all but `POST /pair` behind
/// [`require_auth`], with the security headers.
pub fn router(app: AppState) -> Router {
    let api = devices::pairing().merge(routes(&app).layer(middleware::from_fn_with_state(app.clone(), require_auth)));
    Router::new()
        .nest(BASE, api)
        .route("/api/v1/{*rest}", any(old_app))
        .layer(middleware::from_fn(security_headers))
        .with_state(app)
}

/// An app from before 0.8.59, which shows this message.
async fn old_app() -> ApiError {
    let what = format!("The player (prmpd {}) needs a newer app: please update it", env!("CARGO_PKG_VERSION"));
    ApiError::new(StatusCode::GONE, "old_app", what)
}
