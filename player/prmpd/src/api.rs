//! HTTPS API (`/api/v1`). Every route except `POST /api/v1/pair` needs a
//! device token (`Authorization: Bearer …`). Clients outside the allowed
//! networks are dropped before the TLS handshake.

use crate::auth::{Auth, PairError};
use crate::netfilter::NetFilter;
use crate::player::{AddMode, Player, PlayerError, Repeat};
use crate::power::{PowerError, VolumeCmd};
use crate::state::{Device, Role};
use axum::body::Bytes;
use axum::extract::ws::{Message as WsMessage, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Extension, Json, Router};
use prmp_library::{AlbumSort, Covers};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

pub const API_VERSION: u32 = 1;

#[derive(Clone)]
pub struct AppState {
    pub player: Arc<Player>,
    pub auth: Arc<Auth>,
    pub covers: Arc<Covers>,
    pub scan: Arc<crate::ScanControl>,
}

/// API error: JSON body `{"error": code, "message": text}`.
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
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error": self.1, "message": self.2}))).into_response()
    }
}

impl From<PlayerError> for ApiError {
    fn from(e: PlayerError) -> Self {
        match e {
            PlayerError::EmptyQueue => Self::new(StatusCode::CONFLICT, "empty_queue", e.to_string()),
            PlayerError::NoSuchItem => Self::new(StatusCode::NOT_FOUND, "not_found", e.to_string()),
            PlayerError::Power(PowerError::TvInUse) => Self::new(StatusCode::CONFLICT, "tv_in_use", e.to_string()),
            PlayerError::Power(p) => Self::new(StatusCode::SERVICE_UNAVAILABLE, "cec_error", p.to_string()),
            PlayerError::BadRequest(m) => Self::bad(m),
        }
    }
}

impl From<prmp_library::Error> for ApiError {
    fn from(e: prmp_library::Error) -> Self {
        match e {
            prmp_library::Error::NotFound => Self::not_found(),
            e => Self::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", e.to_string()),
        }
    }
}

type ApiResult = Result<Json<Value>, ApiError>;

/// Parse a JSON request body; an empty body means "all defaults".
fn body<T: DeserializeOwned + Default>(b: &Bytes) -> Result<T, ApiError> {
    if b.iter().all(|c| c.is_ascii_whitespace()) {
        return Ok(T::default());
    }
    serde_json::from_slice(b).map_err(|e| ApiError::bad(format!("invalid request body: {e}")))
}

/// Parse a JSON request body that must be present.
fn body_req<T: DeserializeOwned>(b: &Bytes) -> Result<T, ApiError> {
    serde_json::from_slice(b).map_err(|e| ApiError::bad(format!("invalid request body: {e}")))
}

fn ok() -> ApiResult {
    Ok(Json(json!({"ok": true})))
}

fn client_ip(req: &Request) -> Option<std::net::IpAddr> {
    req.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| crate::netfilter::normalize(c.0.ip()))
}

/// Bearer-token authentication; attaches the [`Device`] to the request.
async fn require_auth(State(app): State<AppState>, mut req: Request, next: Next) -> Response {
    let ip = client_ip(&req);
    if ip.is_some_and(|ip| app.auth.blocked(ip)) {
        return ApiError::new(StatusCode::TOO_MANY_REQUESTS, "rate_limited", "too many failed attempts")
            .into_response();
    }
    let token = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim);
    match token.and_then(|t| app.auth.verify(t)) {
        Some(dev) => {
            req.extensions_mut().insert(dev);
            next.run(req).await
        }
        None => {
            if let Some(ip) = ip {
                app.auth.record_failure(ip);
            }
            ApiError::new(StatusCode::UNAUTHORIZED, "unauthorized", "missing or invalid token").into_response()
        }
    }
}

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

pub fn router(app: AppState) -> Router {
    let authed = Router::new()
        .route("/status", get(status))
        .route("/events", get(events))
        .route("/player/play", post(play))
        .route("/player/pause", post(pause))
        .route("/player/toggle", post(toggle))
        .route("/player/stop", post(stop))
        .route("/player/next", post(next))
        .route("/player/previous", post(previous))
        .route("/player/seek", post(seek))
        .route("/player/options", put(options))
        .route("/volume/{cmd}", post(volume))
        .route("/queue", get(queue).post(queue_add).delete(queue_clear))
        .route("/queue/move", post(queue_move))
        .route("/queue/{item}", delete(queue_remove))
        .route("/library/stats", get(lib_stats))
        .route("/library/artists", get(lib_artists))
        .route("/library/albums", get(lib_albums))
        .route("/library/albums/{id}", get(lib_album))
        .route("/library/tracks/{id}", get(lib_track))
        .route("/library/search", get(lib_search))
        .route("/library/rescan", post(lib_rescan))
        .route("/covers/{album_id}", get(cover))
        .route("/devices", get(devices))
        .route("/devices/me", get(device_me))
        .route("/devices/{id}", delete(device_delete))
        .layer(middleware::from_fn_with_state(app.clone(), require_auth));
    let api = Router::new().route("/pair", post(pair)).merge(authed);
    Router::new()
        .nest("/api/v1", api)
        .layer(middleware::from_fn(security_headers))
        .layer(axum::extract::DefaultBodyLimit::max(1024 * 1024))
        .with_state(app)
}

// ---- pairing and devices ----

#[derive(Deserialize)]
struct PairReq {
    code: String,
    device_name: String,
}

async fn pair(State(app): State<AppState>, ConnectInfo(addr): ConnectInfo<SocketAddr>, b: Bytes) -> ApiResult {
    let r: PairReq = body_req(&b)?;
    let ip = crate::netfilter::normalize(addr.ip());
    if app.auth.blocked(ip) {
        return Err(ApiError::new(StatusCode::TOO_MANY_REQUESTS, "rate_limited", "too many failed attempts"));
    }
    // Slow down guessing a little more.
    tokio::time::sleep(Duration::from_millis(300)).await;
    match app.auth.pair(&r.code, &r.device_name) {
        Ok((dev, token)) => Ok(Json(json!({"token": token, "device": dev, "api_version": API_VERSION}))),
        Err(e) => {
            app.auth.record_failure(ip);
            let (code, msg) = match e {
                PairError::NoPairing => ("no_pairing", "no pairing in progress; run `prmpctl pair` on the player"),
                PairError::WrongCode => ("wrong_code", "wrong pairing code"),
                PairError::Locked => ("pairing_locked", "too many wrong codes; start pairing again"),
            };
            Err(ApiError::new(StatusCode::FORBIDDEN, code, msg))
        }
    }
}

async fn devices(State(app): State<AppState>) -> ApiResult {
    let d =
        app.auth.devices().map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", e.to_string()))?;
    Ok(Json(json!({"devices": d})))
}

async fn device_me(Extension(dev): Extension<Device>) -> ApiResult {
    Ok(Json(json!(dev)))
}

async fn device_delete(
    State(app): State<AppState>,
    Extension(dev): Extension<Device>,
    Path(id): Path<i64>,
) -> ApiResult {
    if dev.role != Role::Admin && dev.id != id {
        return Err(ApiError::new(StatusCode::FORBIDDEN, "forbidden", "only admin devices may remove other devices"));
    }
    match app.auth.revoke(id) {
        Ok(true) => ok(),
        Ok(false) => Err(ApiError::not_found()),
        Err(e) => Err(ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", e.to_string())),
    }
}

// ---- status and events ----

fn server_info() -> Value {
    json!({"name": "prmp", "version": env!("CARGO_PKG_VERSION"), "api_version": API_VERSION,
           "capabilities": ["queue", "library", "covers", "cec_power", "cec_volume", "events", "layout"]})
}

async fn status(State(app): State<AppState>) -> ApiResult {
    let mut s = app.player.status();
    s["server"] = server_info();
    s["library"] = app.scan.status();
    Ok(Json(s))
}

async fn events(State(app): State<AppState>, ws: WebSocketUpgrade) -> Response {
    ws.max_message_size(64 * 1024).on_upgrade(move |socket| ws_loop(app, socket))
}

async fn ws_loop(app: AppState, mut socket: WebSocket) {
    let mut rx = app.player.events.subscribe();
    let mut hello = app.player.status();
    hello["server"] = server_info();
    if socket.send(WsMessage::Text(hello.to_string().into())).await.is_err() {
        return;
    }
    let mut ping = tokio::time::interval(Duration::from_secs(25));
    loop {
        tokio::select! {
            ev = rx.recv() => match ev {
                Ok(v) => {
                    if socket.send(WsMessage::Text(v.to_string().into())).await.is_err() {
                        return;
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                    // Too slow: resend the full status instead of the missed events.
                    if socket.send(WsMessage::Text(app.player.status().to_string().into())).await.is_err() {
                        return;
                    }
                }
                Err(_) => return,
            },
            msg = socket.recv() => match msg {
                Some(Ok(WsMessage::Close(_))) | None | Some(Err(_)) => return,
                _ => {}
            },
            _ = ping.tick() => {
                if socket.send(WsMessage::Ping(Vec::new().into())).await.is_err() {
                    return;
                }
            }
        }
    }
}

// ---- transport ----

#[derive(Deserialize, Default)]
struct PlayReq {
    item_id: Option<u64>,
    #[serde(default)]
    force: bool,
}

async fn play(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: PlayReq = body(&b)?;
    app.player.play(r.item_id, r.force).await?;
    Ok(Json(app.player.status()))
}

async fn pause(State(app): State<AppState>) -> ApiResult {
    app.player.pause().await;
    Ok(Json(app.player.status()))
}

#[derive(Deserialize, Default)]
struct ForceReq {
    #[serde(default)]
    force: bool,
}

async fn toggle(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: ForceReq = body(&b)?;
    app.player.toggle(r.force).await?;
    Ok(Json(app.player.status()))
}

async fn stop(State(app): State<AppState>) -> ApiResult {
    app.player.stop().await;
    Ok(Json(app.player.status()))
}

async fn next(State(app): State<AppState>) -> ApiResult {
    app.player.next().await?;
    Ok(Json(app.player.status()))
}

async fn previous(State(app): State<AppState>) -> ApiResult {
    app.player.previous().await?;
    Ok(Json(app.player.status()))
}

#[derive(Deserialize)]
struct SeekReq {
    position_ms: u64,
}

async fn seek(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: SeekReq = body_req(&b)?;
    app.player.seek(r.position_ms).await?;
    Ok(Json(app.player.status()))
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct OptionsReq {
    shuffle: Option<bool>,
    repeat: Option<Repeat>,
    replaygain: Option<String>,
    layout: Option<String>,
}

async fn options(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: OptionsReq = body(&b)?;
    app.player.set_options(r.shuffle, r.repeat, r.replaygain, r.layout).await?;
    Ok(Json(app.player.status()))
}

async fn volume(State(app): State<AppState>, Path(cmd): Path<String>) -> ApiResult {
    let cmd = match cmd.as_str() {
        "up" => VolumeCmd::Up,
        "down" => VolumeCmd::Down,
        "mute" => VolumeCmd::Mute,
        _ => return Err(ApiError::not_found()),
    };
    let power = app.player.power.clone();
    tokio::task::spawn_blocking(move || power.volume_blocking(cmd))
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", e.to_string()))?
        .map_err(|e| ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "cec_error", e.to_string()))?;
    ok()
}

// ---- queue ----

async fn queue(State(app): State<AppState>) -> ApiResult {
    Ok(Json(app.player.queue()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddReq {
    #[serde(default)]
    tracks: Vec<i64>,
    album: Option<String>,
    #[serde(default = "default_mode")]
    mode: AddMode,
    #[serde(default)]
    play: bool,
    #[serde(default)]
    force: bool,
}

fn default_mode() -> AddMode {
    AddMode::End
}

async fn queue_add(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: AddReq = body_req(&b)?;
    let mut tracks = r.tracks;
    if tracks.len() > 50_000 {
        return Err(ApiError::bad("too many tracks"));
    }
    if let Some(a) = &r.album {
        tracks.extend(app.player.lib.album_tracks(a)?.into_iter().map(|t| t.id));
    }
    let (version, first_item) = app.player.queue_add(tracks, r.mode, r.play, r.force).await?;
    Ok(Json(json!({"version": version, "first_item": first_item})))
}

#[derive(Deserialize)]
struct MoveReq {
    item_id: u64,
    to_index: usize,
}

async fn queue_move(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: MoveReq = body_req(&b)?;
    app.player.queue_move(r.item_id, r.to_index).await?;
    ok()
}

async fn queue_remove(State(app): State<AppState>, Path(item): Path<u64>) -> ApiResult {
    app.player.queue_remove(item).await?;
    ok()
}

async fn queue_clear(State(app): State<AppState>) -> ApiResult {
    app.player.queue_clear().await;
    ok()
}

// ---- library ----

#[derive(Deserialize)]
struct PageQ {
    offset: Option<i64>,
    limit: Option<i64>,
    artist: Option<String>,
    release_group: Option<String>,
    sort: Option<String>,
}

fn page(q: &PageQ) -> (i64, i64) {
    (q.offset.unwrap_or(0).max(0), q.limit.unwrap_or(100).clamp(1, 500))
}

async fn lib_stats(State(app): State<AppState>) -> ApiResult {
    let lib = app.player.lib.clone();
    let (t, a, ar) = tokio::task::spawn_blocking(move || lib.counts())
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", e.to_string()))??;
    Ok(Json(json!({"tracks": t, "albums": a, "artists": ar, "scan": app.scan.status()})))
}

async fn lib_artists(State(app): State<AppState>, Query(q): Query<PageQ>) -> ApiResult {
    let (offset, limit) = page(&q);
    let lib = app.player.lib.clone();
    let p = tokio::task::spawn_blocking(move || lib.artists(offset, limit))
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", e.to_string()))??;
    Ok(Json(json!(p)))
}

async fn lib_albums(State(app): State<AppState>, Query(q): Query<PageQ>) -> ApiResult {
    let (offset, limit) = page(&q);
    let sort: AlbumSort = match q.sort.as_deref() {
        None => AlbumSort::default(),
        Some(s) => s.parse().map_err(|_| ApiError::bad("sort must be artist, title, year or added"))?,
    };
    let lib = app.player.lib.clone();
    let p = tokio::task::spawn_blocking(move || {
        lib.albums(q.artist.as_deref(), q.release_group.as_deref(), sort, offset, limit)
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", e.to_string()))??;
    Ok(Json(json!(p)))
}

async fn lib_album(State(app): State<AppState>, Path(id): Path<String>) -> ApiResult {
    let lib = app.player.lib.clone();
    let (album, tracks) =
        tokio::task::spawn_blocking(move || Ok::<_, prmp_library::Error>((lib.album(&id)?, lib.album_tracks(&id)?)))
            .await
            .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", e.to_string()))??;
    Ok(Json(json!({"album": album, "tracks": tracks})))
}

async fn lib_track(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let lib = app.player.lib.clone();
    let (track, tags) =
        tokio::task::spawn_blocking(move || Ok::<_, prmp_library::Error>((lib.track(id)?, lib.track_tags(id)?)))
            .await
            .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", e.to_string()))??;
    let tags: Vec<Value> = tags.into_iter().map(|(k, v)| json!([k, v])).collect();
    Ok(Json(json!({"track": track, "tags": tags})))
}

#[derive(Deserialize)]
struct SearchQ {
    q: String,
    limit: Option<i64>,
}

async fn lib_search(State(app): State<AppState>, Query(q): Query<SearchQ>) -> ApiResult {
    if q.q.len() > 200 {
        return Err(ApiError::bad("query too long"));
    }
    let limit = q.limit.unwrap_or(50).clamp(1, 200);
    let lib = app.player.lib.clone();
    let (albums, tracks) = tokio::task::spawn_blocking(move || lib.search(&q.q, limit))
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", e.to_string()))??;
    Ok(Json(json!({"albums": albums, "tracks": tracks})))
}

async fn lib_rescan(State(app): State<AppState>) -> ApiResult {
    if app.scan.start(app.player.clone()) {
        ok()
    } else {
        Err(ApiError::new(StatusCode::CONFLICT, "busy", "a scan is already running"))
    }
}

#[derive(Deserialize)]
struct CoverQ {
    size: Option<u32>,
}

async fn cover(
    State(app): State<AppState>,
    Path(album_id): Path<String>,
    Query(q): Query<CoverQ>,
    headers: HeaderMap,
) -> Response {
    let lib = app.player.lib.clone();
    let covers = app.covers.clone();
    let res = tokio::task::spawn_blocking(move || covers.get(&lib, &album_id, q.size)).await;
    let img = match res {
        Ok(Ok(img)) => img,
        Ok(Err(prmp_library::CoverError::BadSize)) => {
            return ApiError::bad(format!("size must be one of {:?}", prmp_library::COVER_SIZES)).into_response();
        }
        _ => return ApiError::not_found().into_response(),
    };
    let etag =
        format!("\"{}\"", &crate::auth::sha256_hex(format!("{:?}{}", img.modified, img.data.len()).as_bytes())[..16]);
    if headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) == Some(etag.as_str()) {
        return StatusCode::NOT_MODIFIED.into_response();
    }
    let mime = if img.mime == "image/png" { "image/png" } else { "image/jpeg" };
    (
        [
            (header::CONTENT_TYPE, mime.to_string()),
            (header::ETAG, etag),
            (header::CACHE_CONTROL, "private, max-age=86400".to_string()),
        ],
        img.data,
    )
        .into_response()
}

// ---- server ----

/// Accept TCP connections, filter by source network, then serve TLS.
pub async fn serve_tls(
    listener: tokio::net::TcpListener,
    filter: Arc<NetFilter>,
    tls: Arc<rustls::ServerConfig>,
    app: Router,
) {
    use hyper_util::rt::{TokioExecutor, TokioIo};
    use tower::ServiceExt;
    let acceptor = tokio_rustls::TlsAcceptor::from(tls);
    let conns = Arc::new(tokio::sync::Semaphore::new(64));
    loop {
        let (tcp, peer) = match listener.accept().await {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!("accept failed: {e}");
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let local = match tcp.local_addr() {
            Ok(a) => a,
            Err(_) => continue,
        };
        if !filter.allowed(peer.ip(), local.ip()) {
            tracing::info!("refused connection from {peer} (not on an allowed network)");
            continue;
        }
        let Ok(permit) = conns.clone().try_acquire_owned() else {
            tracing::warn!("too many connections; refusing {peer}");
            continue;
        };
        let acceptor = acceptor.clone();
        let app = app.clone();
        tokio::spawn(async move {
            let _permit = permit;
            let _ = tcp.set_nodelay(true);
            let tls = match tokio::time::timeout(Duration::from_secs(10), acceptor.accept(tcp)).await {
                Ok(Ok(s)) => s,
                Ok(Err(e)) => {
                    tracing::debug!("TLS handshake with {peer} failed: {e}");
                    return;
                }
                Err(_) => return,
            };
            let svc = hyper::service::service_fn(move |mut req: hyper::Request<hyper::body::Incoming>| {
                req.extensions_mut().insert(ConnectInfo(peer));
                app.clone().oneshot(req)
            });
            let builder = hyper_util::server::conn::auto::Builder::new(TokioExecutor::new());
            if let Err(e) = builder.serve_connection_with_upgrades(TokioIo::new(tls), svc).await {
                tracing::debug!("connection {peer}: {e}");
            }
        });
    }
}
