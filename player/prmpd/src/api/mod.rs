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
use axum::body::Bytes;
use axum::extract::ws::{Message as WsMessage, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequest, FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, delete, get, post, put};
use axum::{Extension, Json, Router};
use prmp_library::{AlbumSort, Covers};
use serde::Deserialize;
use serde::de::DeserializeOwned;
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
mod photos;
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

/// An error: HTTP status, a stable machine-readable code (snake_case,
/// listed in `docs/API.md`) and a message for people; sent as the JSON body
/// `{"error": code, "message": text}`. Server errors (5xx) are logged as
/// warnings, refusals other than 401 and 404 as information.
pub struct ApiError(StatusCode, &'static str, String);

impl ApiError {
    pub fn new(status: StatusCode, code: &'static str, msg: impl Into<String>) -> Self {
        ApiError(status, code, msg.into())
    }
    fn bad(msg: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "bad_request", msg)
    }
    fn not_found() -> Self {
        Self::new(StatusCode::NOT_FOUND, "not_found", "not found")
    }
    fn conflict(code: &'static str, msg: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, code, msg)
    }
}

pub fn internal(e: impl std::fmt::Display) -> ApiError {
    ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", e.to_string())
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        // What a client is told is logged too: a failed start that showed
        // only in the app left nothing to go by. Not "not found", which
        // lookups answer all the time.
        if self.0.is_server_error() {
            tracing::warn!("request failed: {} ({})", self.2, self.1);
        } else if self.0 != StatusCode::NOT_FOUND && self.0 != StatusCode::UNAUTHORIZED {
            tracing::info!("request refused: {} ({})", self.2, self.1);
        }
        (self.0, Json(json!({"error": self.1, "message": self.2}))).into_response()
    }
}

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

impl From<prmp_library::Error> for ApiError {
    fn from(e: prmp_library::Error) -> Self {
        match e {
            prmp_library::Error::NotFound => Self::not_found(),
            e => internal(e),
        }
    }
}

// ---- requests ----

/// The body of a request, as JSON; an empty one counts as `{}`.
struct Body<T>(T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequest<S> for Body<T> {
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self, ApiError> {
        read(&Raw::from_request(req, state).await?.0).map(Body)
    }
}

/// The body of a request that is not JSON: a picture, a playlist.
struct Raw(Bytes);

impl<S: Send + Sync> FromRequest<S> for Raw {
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self, ApiError> {
        Bytes::from_request(req, state).await.map(Raw).map_err(|e| {
            let code = if e.status() == StatusCode::PAYLOAD_TOO_LARGE { "too_large" } else { "bad_request" };
            ApiError::new(e.status(), code, e.body_text())
        })
    }
}

fn read<T: DeserializeOwned>(b: &[u8]) -> Result<T, ApiError> {
    let b = if b.trim_ascii().is_empty() { b"{}" } else { b };
    serde_json::from_slice(b).map_err(|e| ApiError::bad(format!("invalid request body: {e}")))
}

/// At the end of a request with a `#[serde(flatten)]` part, for which serde
/// has no `deny_unknown_fields`: refuses the fields left over.
struct NoMore;

impl<'de> Deserialize<'de> for NoMore {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let left = std::collections::BTreeMap::<String, serde::de::IgnoredAny>::deserialize(d)?;
        match left.keys().next() {
            None => Ok(NoMore),
            Some(k) => Err(serde::de::Error::custom(format!("unknown field `{k}`"))),
        }
    }
}

/// What follows `?` in the address.
struct Query<T>(T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequestParts<S> for Query<T> {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        let q = axum::extract::Query::<T>::from_request_parts(parts, state).await;
        q.map(|q| Query(q.0)).map_err(|e| ApiError::bad(e.body_text()))
    }
}

/// The variable parts of the address.
struct Path<T>(T);

impl<S: Send + Sync, T: DeserializeOwned + Send> FromRequestParts<S> for Path<T> {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        let p = axum::extract::Path::<T>::from_request_parts(parts, state).await;
        p.map(|p| Path(p.0)).map_err(|e| ApiError::bad(e.body_text()))
    }
}

/// Optional optimistic concurrency: `If-Match: "<version>"` (quotes and a
/// `W/` prefix are accepted). The edit then applies only to that version
/// of the playlist or photo album; otherwise 412 `version_conflict`. Without the header
/// the edit applies to whatever is there.
struct IfMatch(Option<i64>);

impl<S: Send + Sync> FromRequestParts<S> for IfMatch {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, ApiError> {
        let Some(v) = parts.headers.get(header::IF_MATCH) else { return Ok(IfMatch(None)) };
        let version = v.to_str().ok().map(|s| s.trim().trim_start_matches("W/").trim_matches('"'));
        match version.and_then(|s| s.parse().ok()) {
            Some(v) => Ok(IfMatch(Some(v))),
            None => Err(ApiError::bad("If-Match must be the version of a playlist or album")),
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

type ApiResult = Result<Json<Value>, ApiError>;

fn ok() -> ApiResult {
    Ok(Json(json!({"ok": true})))
}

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

/// Run blocking library/database work off the async worker.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, ApiError> + Send + 'static) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(f).await.map_err(internal)?
}

/// A picture as it is on the disk: the client may keep it for a day and then
/// ask whether it is still the same (a strong ETag, answered 304).
fn image_response(headers: &HeaderMap, data: Vec<u8>, modified: std::time::SystemTime) -> Response {
    let etag = format!("\"{}\"", &crate::auth::sha256_hex(format!("{modified:?}{}", data.len()).as_bytes())[..16]);
    if headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) == Some(etag.as_str()) {
        return StatusCode::NOT_MODIFIED.into_response();
    }
    let mime = crate::radio::image_mime(&data).unwrap_or("application/octet-stream");
    let cache = "private, max-age=86400".to_string();
    ([(header::CONTENT_TYPE, mime.to_string()), (header::ETAG, etag), (header::CACHE_CONTROL, cache)], data)
        .into_response()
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
fn routes() -> Router<AppState> {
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
        .merge(photos::routes())
        .merge(online::routes())
        .merge(radio::routes())
        .merge(web::routes())
        .merge(lights::routes())
        .fallback(no_route)
        .method_not_allowed_fallback(no_route)
        .layer(DefaultBodyLimit::max(1024 * 1024))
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
    let api = devices::pairing().merge(routes().layer(middleware::from_fn_with_state(app.clone(), require_auth)));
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
