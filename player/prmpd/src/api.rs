//! HTTPS API (`/api/v1`). Every route except `POST /api/v1/pair` needs a
//! device token (`Authorization: Bearer …`). Clients outside the allowed
//! networks are dropped before the TLS handshake. The reference for
//! clients is `docs/API.md`; keep it in step with [`router`].
//!
//! Contracts:
//!
//! - **Entry points**: [`router`] builds the app's API, [`serve_tls`]
//!   serves it. The `*_routes()` functions return route groups that
//!   `admin.rs` also mounts under `/admin/api` on the local admin socket
//!   (for prmpctl); handlers in those groups must not extract
//!   `Extension<Device>`, which only [`require_auth`] attaches.
//! - **Roles**: a paired device is `control` or `admin`
//!   ([`crate::state::Role`]). Most routes are open to any paired device;
//!   the few admin-only ones check in the handler with [`ListAdmin`] (the
//!   channel list; also passes on the admin socket, marked by
//!   [`AdminSocket`]), `admin_only` (the TV guide) or `require_admin`
//!   (the Zigbee setup), and `device_put`/`device_delete` check
//!   themselves. Refusal: 403 `forbidden`.
//! - **Errors**: every failure is an [`ApiError`], sent as JSON
//!   `{"error": code, "message": text}` with a fixed code per cause (see
//!   the `From` impls); codes are part of the API, messages are for
//!   people. 401 `unauthorized` and 429 `rate_limited` come from
//!   [`require_auth`] (20 failed attempts from one address block it for
//!   5 minutes, see [`crate::auth`]).
//! - **Bodies**: JSON; `body` treats an empty body as all defaults,
//!   `body_req` requires one. Bodies are limited to 1 MiB, except where a
//!   route sets its own limit (M3U playlists, TV guide, posters,
//!   MusicBrainz pages).
//! - **Answers**: transport commands answer the full status
//!   ([`Player::status`]); edits answer the changed object or
//!   `{"ok": true}`. Changes are also announced on the events WebSocket
//!   (`GET /events`) through [`Player::emit`], so other apps follow.
//! - **Threads**: handlers run on the tokio runtime; database and file
//!   work goes through `blocking` (`spawn_blocking`), never directly.
//! - **Versioning**: [`API_VERSION`] is the path's `v1`; features that
//!   came later are announced as `capabilities` in `server_info` (part of
//!   `GET /status` and the first event), which apps check instead of the
//!   version number.

use crate::auth::{Auth, PairError};
use crate::netfilter::NetFilter;
use crate::player::{AddMode, Player, PlayerError, Repeat};
use crate::playlists::{self, Entry, FavKind, PlError};
use crate::power::PowerError;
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

/// The API's major version (`/api/v1`); also sent as `api_version` in
/// `server` of the status and in the answer to `POST /pair`. Changes that
/// old apps could not read need a new version; additions are announced as
/// capabilities instead.
pub const API_VERSION: u32 = 1;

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

/// API error: HTTP status, a stable machine-readable code (snake_case,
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
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        // What a client is told is logged too: a failed start that showed
        // only in the app left nothing to go by (0.7.6). Not "not found",
        // which lookups answer all the time.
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
        match e {
            PlayerError::EmptyQueue => Self::new(StatusCode::CONFLICT, "empty_queue", e.to_string()),
            PlayerError::NoSuchItem => Self::new(StatusCode::NOT_FOUND, "not_found", e.to_string()),
            PlayerError::Power(PowerError::TvInUse) => Self::new(StatusCode::CONFLICT, "tv_in_use", e.to_string()),
            PlayerError::Power(p) => Self::new(StatusCode::SERVICE_UNAVAILABLE, "cec_error", p.to_string()),
            PlayerError::BadRequest(m) => Self::bad(m),
            PlayerError::Video(m) => Self::new(StatusCode::SERVICE_UNAVAILABLE, "video_error", m),
            PlayerError::Radio(m) => Self::new(StatusCode::SERVICE_UNAVAILABLE, "radio_error", m),
            PlayerError::Web(m) => Self::new(StatusCode::SERVICE_UNAVAILABLE, "web_error", m),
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
/// A missing or unknown token is 401 `unauthorized` and counts as a
/// failure of the client's address; a blocked address gets 429
/// `rate_limited` before its token is looked at.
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

/// Playlists and favourites (also served on the admin socket for prmpctl).
pub fn playlist_routes() -> Router<AppState> {
    Router::new()
        .route("/playlists", get(pl_list).post(pl_create))
        .route("/playlists/import", post(pl_import))
        .route("/playlists/{id}", get(pl_get).put(pl_rename).delete(pl_delete))
        .route("/playlists/{id}/entries", post(pl_add).put(pl_replace))
        .route("/playlists/{id}/entries/{index}", delete(pl_remove))
        .route("/playlists/{id}/move", post(pl_move))
        .route("/playlists/{id}/queue", post(pl_queue))
        .route("/playlists/{id}/m3u8", get(pl_export))
        .route("/favorites", get(fav_list))
        .route("/favorites/{kind}/{id}", put(fav_put).delete(fav_delete))
}

#[path = "api_keys.rs"]
mod keys;
/// Keys of remote controls (also on the admin socket, for prmpctl).
pub use keys::routes as keys_routes;

/// Tests and diagnostics of the lights (also on the admin socket, for prmpctl).
pub fn lights_test_routes() -> Router<AppState> {
    Router::new()
        .route("/lights/test", post(lights_test))
        .route("/lights/diagnostics", get(lights_diagnostics))
        .route("/lights/diagnostics/reset", post(lights_diagnostics_reset))
        .route("/lights/debug", post(lights_debug))
}

/// Video routes without a device check, for the admin socket (prmpctl).
pub fn video_admin_routes() -> Router<AppState> {
    Router::new()
        .route("/videos/export_metadata", post(videos_export))
        .route("/video/select", post(video_select))
        .route("/video/modes", get(video_modes))
        // For `prmpctl video subtitles` and `prmpctl video mode`.
        .route("/player/options", put(options))
        .merge(video_lookup_routes())
}

/// Details of films and series, downloaded by the player when asked
/// (0.6.14; also on the admin socket, for prmpctl).
pub fn video_lookup_routes() -> Router<AppState> {
    Router::new()
        .route("/videos/lookup/search", get(video_lookup_search))
        .route("/videos/{id}/lookup", post(video_lookup))
        .route(
            "/videos/lookup_missing",
            get(lookup_missing_get).post(lookup_missing_start).delete(lookup_missing_cancel),
        )
}

/// Pictures of artists the player downloads when asked (also on the admin
/// socket, for prmpctl).
pub fn artist_image_routes() -> Router<AppState> {
    Router::new()
        .route("/library/artist", get(lib_artist_get))
        .route("/library/artists/image", get(artist_image).delete(artist_image_delete))
        .route("/library/artists/image/lookup", post(artist_image_lookup))
        .route("/library/artists/image/candidates", get(artist_image_candidates))
        .route("/library/artists/image/preview", get(artist_image_preview))
        .route(
            "/library/artists/images_missing",
            get(artist_images_missing_get).post(artist_images_missing_start).delete(artist_images_missing_cancel),
        )
}

/// Online videos (also on the admin socket, for prmpctl): any paired device.
pub fn online_routes() -> Router<AppState> {
    Router::new()
        .route("/online/search", get(online_search))
        .route("/online/picture", get(online_picture))
        .route("/online/resolve", get(online_resolve))
        .route("/online/play", post(online_play))
        .route("/online/favorites", get(online_favorites).post(online_favorite_add))
        .route("/online/favorites/{id}", delete(online_favorite_delete))
        .route("/online/playlists", get(online_playlists).post(online_playlist_create))
        .route(
            "/online/playlists/{id}",
            get(online_playlist).put(online_playlist_rename).delete(online_playlist_delete),
        )
        .route("/online/playlists/{id}/entries", post(online_playlist_add))
        .route("/online/playlists/{id}/entries/{index}", delete(online_playlist_remove))
        .route("/online/playlists/{id}/move", post(online_playlist_move))
        .route("/online/playlists/{id}/update", post(online_playlist_update))
        .route("/online/history", get(online_history).delete(online_history_clear))
}

/// Internet radio (also on the admin socket, for prmpctl): any paired device.
pub fn radio_routes() -> Router<AppState> {
    Router::new()
        .route("/radio/search", get(radio_search))
        .route("/radio/stations", get(radio_stations).post(radio_station_add))
        .route("/radio/stations/{id}", put(radio_station_put).delete(radio_station_delete))
        .route("/radio/stations/{id}/move", post(radio_station_move))
        .route("/radio/stations/{id}/logo", get(radio_logo))
        .route("/radio/recent", get(radio_recent).delete(radio_recent_clear))
        .route("/radio/play", post(radio_play))
        .route("/radio/stop", post(radio_stop))
}

/// Web pages on the TV (§8.13zd).
pub fn web_routes() -> Router<AppState> {
    Router::new()
        .route("/web/bookmarks", get(web_bookmarks).post(web_bookmark_add))
        .route("/web/bookmarks/{id}", put(web_bookmark_put).delete(web_bookmark_delete))
        .route("/web/bookmarks/{id}/move", post(web_bookmark_move))
        .route("/web/play", post(web_play))
        .route("/web/input", post(web_input))
        .route("/web/pad", get(web_pad))
        .route("/web/fullscreen", post(web_fullscreen))
        .route("/web/watch", post(web_watch))
}

/// Information pages (0.8.40; also on the admin socket, for prmpctl).
pub fn info_routes() -> Router<AppState> {
    Router::new()
        .route("/info", get(info_get).put(info_put))
        .route("/info/show", post(info_show))
        .route("/info/hide", post(info_hide))
        .route("/info/key", post(info_key))
        .route("/info/views", get(info_views))
        .route("/info/image", get(info_image))
        .route("/info/places", get(info_places))
        .route("/info/leagues", get(info_leagues))
        .route("/info/leagues/{key}/teams", get(info_teams))
}

/// Atmospheres (also on the admin socket, for prmpctl).
pub fn lights_atmosphere_routes() -> Router<AppState> {
    Router::new()
        .route("/lights/atmospheres", get(lights_atmospheres))
        .route("/lights/groups/{id}/atmosphere", post(lights_atmosphere_start).delete(lights_atmosphere_stop))
        .route("/lights/palettes/restore", post(lights_palettes_restore))
}

/// Routines (also on the admin socket, for prmpctl; §8.13zq).
pub fn lights_routine_routes() -> Router<AppState> {
    Router::new()
        .route("/lights/routines", get(lights_routines).post(lights_routine_add))
        .route("/lights/routines/{id}", put(lights_routine_put).delete(lights_routine_delete))
        .route("/lights/routines/{id}/start", post(lights_routine_start))
        .route("/lights/routines/{id}/stop", post(lights_routine_stop))
        .route("/lights/routines/{id}/skip", post(lights_routine_skip))
}

/// Playing and recording from the player itself (`prmpctl play`,
/// `prmpctl recordings`, …; 0.7.6): the admin socket's counterparts of
/// the app's routes, which need no device.
pub fn control_routes() -> Router<AppState> {
    Router::new()
        .route("/player/play", post(play))
        .route("/player/pause", post(pause))
        .route("/player/toggle", post(toggle))
        .route("/player/stop", post(stop))
        .route("/player/next", post(next))
        .route("/player/previous", post(previous))
        .route("/player/seek", post(seek))
        .route("/volume/{cmd}", post(volume))
        .route("/tv-power/{cmd}", post(tv_power))
        .route("/tv/play", post(tv_play))
        .route("/tv/screen-guide", post(tv_screen_guide))
        .route("/tv/teletext", get(tv_teletext))
        .route("/tv/teletext/page/{n}", get(tv_teletext_page))
        .route("/tv/teletext/step", get(tv_teletext_step))
        .route("/tv/teletext/show", post(tv_teletext_show))
        .route("/tv/teletext/hide", post(tv_teletext_hide))
        .route("/tv/guide", get(tv_guide_get))
        .route("/recordings", get(rec_list).post(rec_add))
        .route("/recordings/{id}", delete(rec_delete))
        .route("/recordings/{id}/stop", post(rec_stop))
        .route("/recordings/{id}/play", post(rec_play))
        .route("/videos", get(videos_list))
        .route("/videos/{id}/play", post(video_play))
}

/// The channel list and the guide's source for the admin socket: the
/// handlers without the device checks that the app's routes
/// (`guide_source_put_api`, `guide_update_api`) make.
pub fn tv_admin_routes() -> Router<AppState> {
    Router::new()
        .merge(tv_list_routes())
        .route("/tv/guide/source", get(guide_source_get).put(guide_source_put))
        .route("/tv/guide/update", post(guide_update))
        .route("/tv/guide/dvb", get(guide_dvb_test))
}

/// The channel list, and editing it (admin devices and prmpctl only).
pub fn tv_list_routes() -> Router<AppState> {
    Router::new()
        .route("/tv/channels", get(tv_channels).post(tv_channel_add))
        .route(
            "/tv/channels/import",
            post(tv_import).layer(axum::extract::DefaultBodyLimit::max(crate::tv::MAX_PLAYLIST_BYTES)),
        )
        .route("/tv/channels/{id}", put(tv_channel_put).delete(tv_channel_delete))
        .route("/tv/channels/{id}/move", post(tv_channel_move))
        .route("/tv/guide/channels", get(tv_guide_channels))
        .route("/tv/guide/day", get(tv_guide_day))
        .route("/tv/guide/search", get(tv_guide_search))
        .route("/tv/guide/images/{id}", get(guide_image))
}

/// Marks requests over the local admin socket (prmpctl on the player),
/// which may do what an admin device may. Set as a request extension by
/// `admin.rs`; only [`ListAdmin`] looks at it.
#[derive(Clone, Copy)]
pub struct AdminSocket;

/// Whether the request comes from an admin device or from prmpctl on the
/// player (the admin socket).
pub struct IsAdmin(pub bool);

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for IsAdmin {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut axum::http::request::Parts, _: &S) -> Result<Self, Self::Rejection> {
        Ok(IsAdmin(
            parts.extensions.get::<AdminSocket>().is_some()
                || parts.extensions.get::<Device>().is_some_and(|d| d.role == Role::Admin),
        ))
    }
}

/// Who asks, for the log: the paired device by its name, or `prmpctl`.
struct By(String);

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for By {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut axum::http::request::Parts, _: &S) -> Result<Self, Self::Rejection> {
        Ok(By(match parts.extensions.get::<Device>() {
            Some(d) => format!("the device {:?}", d.name),
            None => "prmpctl".into(),
        }))
    }
}

/// Pages on the player itself ([`crate::web::on_this_player`]) are for
/// admins: the browser there could reach services meant for the player
/// alone. 403 `forbidden` for other devices.
fn local_page(admin: bool, url: Option<&str>) -> Result<(), ApiError> {
    match !admin && url.is_some_and(crate::web::on_this_player) {
        true => Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "forbidden",
            "only admin devices may open pages on the player itself",
        )),
        false => Ok(()),
    }
}

/// An admin device, or prmpctl on the player: may change the channel list.
/// As an extractor it refuses everyone else with 403 `forbidden`.
pub struct ListAdmin;

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for ListAdmin {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut axum::http::request::Parts, _: &S) -> Result<Self, ApiError> {
        if parts.extensions.get::<AdminSocket>().is_some()
            || parts.extensions.get::<Device>().is_some_and(|d| d.role == Role::Admin)
        {
            Ok(ListAdmin)
        } else {
            Err(ApiError::new(StatusCode::FORBIDDEN, "forbidden", "only admin devices may change the channel list"))
        }
    }
}

/// The app's API: every route under `/api/v1`, all but `POST /pair` behind
/// [`require_auth`], with the security headers and the 1 MiB body limit.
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
        .route("/player/upmix", get(upmix_info))
        .route("/player/speaker-test", post(speaker_test))
        .route("/volume/{cmd}", post(volume))
        .route("/tv-power/{cmd}", post(tv_power))
        .route("/queue", get(queue).post(queue_add).delete(queue_clear))
        .route("/queue/move", post(queue_move))
        .route("/queue/{item}", delete(queue_remove))
        .route("/library/stats", get(lib_stats))
        .route("/library/artists", get(lib_artists))
        .merge(artist_image_routes())
        .route("/library/albums", get(lib_albums))
        .route("/library/albums/{id}", get(lib_album))
        .route("/library/tracks/{id}", get(lib_track))
        .route("/library/search", get(lib_search))
        .route("/library/mbid/{mbid}", get(lib_mbid))
        .route("/library/catalog", get(lib_catalog))
        .route("/library/tracks/{id}/lyrics", get(lyrics_get).put(lyrics_put).delete(lyrics_delete))
        .route("/lyrics", delete(lyrics_clear))
        .route("/lyrics/missing", get(lyrics_missing))
        .route(
            "/metadata/musicbrainz/{kind}/{id}",
            get(mb_get).put(mb_put).layer(axum::extract::DefaultBodyLimit::max(crate::metadata::MAX_MB_PAGE)),
        )
        .route("/library/rescan", post(lib_rescan))
        .route("/videos", get(videos_list))
        .route("/videos/rescan", post(videos_rescan))
        .route("/videos/export_metadata", post(videos_export))
        .merge(video_lookup_routes())
        .route("/videos/{id}", get(video_get))
        .route("/videos/{id}/play", post(video_play))
        .route("/videos/{id}/state", delete(video_reset))
        .route("/videos/{id}/titles", get(video_titles))
        .route("/videos/{id}/main_title", put(video_main_title))
        .route("/videos/{id}/episodes", put(video_episodes))
        .route("/videos/{id}/titles/{title}/episode", put(video_title_episode))
        .route("/videos/{id}/titles/{title}/name", put(video_title_name))
        .route("/videos/{id}/details", put(video_details_put).delete(video_details_delete))
        .route(
            "/videos/{id}/poster",
            get(video_poster)
                .put(video_poster_put)
                .layer(axum::extract::DefaultBodyLimit::max(crate::metadata::MAX_POSTER + 1024)),
        )
        .route("/video/select", post(video_select))
        .route("/video/modes", get(video_modes))
        .merge(tv_list_routes())
        .route(
            "/tv/guide",
            get(tv_guide_get)
                .put(tv_guide_put)
                .delete(tv_guide_delete)
                .layer(axum::extract::DefaultBodyLimit::max(crate::tv_guide::MAX_GUIDE_BYTES)),
        )
        .route("/tv/guide/source", get(guide_source_get).put(guide_source_put_api))
        .route("/tv/guide/update", post(guide_update_api))
        .route("/tv/guide/mediathek", get(guide_mediathek))
        .route("/tv/play", post(tv_play))
        .route("/tv/screen-guide", post(tv_screen_guide))
        .route("/tv/teletext", get(tv_teletext))
        .route("/tv/teletext/page/{n}", get(tv_teletext_page))
        .route("/tv/teletext/step", get(tv_teletext_step))
        .route("/tv/teletext/show", post(tv_teletext_show))
        .route("/tv/teletext/hide", post(tv_teletext_hide))
        .route("/recordings", get(rec_list).post(rec_add))
        .route("/recordings/{id}", delete(rec_delete))
        .route("/recordings/{id}/stop", post(rec_stop))
        .route("/recordings/{id}/play", post(rec_play))
        .route("/lights", get(lights_get).put(lights_put))
        .route("/lights/identify", post(lights_identify))
        .merge(lights_test_routes())
        .route("/lights/permit-join", post(lights_permit_join))
        .route("/lights/control", post(lights_control))
        .route("/lights/devices/{ieee}", put(lights_device_put).delete(lights_device_delete))
        .route("/lights/devices/{ieee}/bind", post(lights_device_bind))
        .route("/lights/groups", post(lights_group_add))
        .route("/lights/groups/{id}", put(lights_group_put).delete(lights_group_delete))
        .route("/lights/groups/{id}/scenes", post(lights_scene_add))
        .route("/lights/groups/{id}/scenes/{sid}", put(lights_scene_put).delete(lights_scene_delete))
        .route("/lights/groups/{id}/scenes/{sid}/recall", post(lights_scene_recall))
        .route("/lights/groups/{id}/next-scene", post(lights_scene_step))
        .merge(lights_atmosphere_routes())
        .merge(lights_routine_routes())
        .route("/lights/palettes", post(lights_palette_add))
        .route("/lights/palettes/{id}", put(lights_palette_put).delete(lights_palette_delete))
        .route("/lights/palettes/{id}/restore", post(lights_palette_restore))
        .route("/lights/groups/{id}/shortcuts", put(lights_shortcuts_put))
        .route("/covers/{album_id}", get(cover))
        .merge(playlist_routes())
        .merge(keys_routes())
        .merge(online_routes())
        .merge(radio_routes())
        .merge(web_routes())
        .merge(info_routes())
        .route("/devices", get(devices))
        .route("/devices/me", get(device_me))
        .route("/devices/{id}", put(device_put).delete(device_delete))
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
        Ok((dev, token)) => {
            app.player.emit(json!({"type": "devices"}));
            Ok(Json(json!({"token": token, "device": dev, "api_version": API_VERSION})))
        }
        // The right code: not a failed attempt of this client.
        Err(PairError::Storage(e)) => Err(ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            format!("the player could not store the device ({e}); start pairing again"),
        )),
        Err(e) => {
            app.auth.record_failure(ip);
            let (code, msg) = match e {
                PairError::NoPairing => ("no_pairing", "no pairing in progress; run `prmpctl pair` on the player"),
                PairError::WrongCode => ("wrong_code", "wrong pairing code"),
                PairError::Locked => ("pairing_locked", "too many wrong codes; start pairing again"),
                PairError::Storage(_) => unreachable!("answered above"),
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeviceReq {
    role: Role,
}

/// Change a device's role (admin devices only). The last admin device
/// cannot give up the role here; `prmpctl role` can.
async fn device_put(
    State(app): State<AppState>,
    Extension(dev): Extension<Device>,
    Path(id): Path<i64>,
    b: Bytes,
) -> ApiResult {
    if dev.role != Role::Admin {
        return Err(ApiError::new(StatusCode::FORBIDDEN, "forbidden", "only admin devices may change roles"));
    }
    let r: DeviceReq = body_req(&b)?;
    let internal = |e: anyhow::Error| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", e.to_string());
    let devices = app.auth.devices().map_err(internal)?;
    let Some(target) = devices.iter().find(|d| d.id == id) else { return Err(ApiError::not_found()) };
    let admins = devices.iter().filter(|d| d.role == Role::Admin).count();
    if r.role == Role::Control && target.role == Role::Admin && admins <= 1 {
        return Err(ApiError::new(StatusCode::CONFLICT, "last_admin", "at least one device must stay admin"));
    }
    app.auth.set_role(id, r.role).map_err(internal)?;
    app.player.emit(json!({"type": "devices"}));
    ok()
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
        Ok(true) => {
            app.player.emit(json!({"type": "devices"}));
            ok()
        }
        Ok(false) => Err(ApiError::not_found()),
        Err(e) => Err(ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", e.to_string())),
    }
}

// ---- status and events ----

/// The `server` object of the status: name, version, [`API_VERSION`] and
/// `capabilities`, the features this player has (by build and by what is
/// switched on in the configuration). Apps show a feature only when its
/// capability is listed; a new feature adds a capability rather than a new
/// API version.
/// The player's name for its apps: the machine's host name (read once),
/// "prmp" if it has none. An app paired with several players tells them
/// apart by it (0.8.9; "prmp" before).
fn player_name() -> &'static str {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| {
        std::fs::read_to_string("/proc/sys/kernel/hostname")
            .or_else(|_| std::fs::read_to_string("/etc/hostname"))
            .ok()
            .map(|h| h.trim().chars().filter(|c| !c.is_control()).take(64).collect::<String>())
            .filter(|h| !h.is_empty() && h != "localhost")
            .unwrap_or_else(|| "prmp".into())
    })
}

fn server_info(app: &AppState) -> Value {
    let mut v = json!({"name": player_name(), "version": env!("CARGO_PKG_VERSION"), "api_version": API_VERSION,
           "capabilities": ["cec_power", "cec_volume", "events", "layout", "upmix", "tv_standby", "tv_on", "tv_on_idle", "tv_power", "volume_on_tv", "upmix_custom", "speaker_test",
                            "software_volume"]});
    // The music library and what goes with it (`[music] enabled`, 0.7.17):
    // without "library" the apps show no Music tab.
    if app.player.music_enabled() {
        let caps = v["capabilities"].as_array_mut().unwrap();
        for c in [
            "queue",
            "library",
            "covers",
            "mbid_lookup",
            "lyrics",
            "catalog",
            "playlists",
            "favorites",
            "formats",
            "artist_images",
        ] {
            caps.push(c.into());
        }
    }
    if app.player.videos().is_some_and(|v| v.has_library) {
        v["capabilities"].as_array_mut().unwrap().push("video".into());
        v["capabilities"].as_array_mut().unwrap().push("title_episodes".into());
        // Episodes of other seasons, numbering over discs, .prmp.toml files (0.6.11).
        v["capabilities"].as_array_mut().unwrap().push("metadata_files".into());
        // Titles named in the app, titles holding several episodes (0.7.3).
        v["capabilities"].as_array_mut().unwrap().push("title_names".into());
    }
    // The player fetches the TV guide and film details itself when asked (0.6.14).
    if app.net.enabled() {
        v["capabilities"].as_array_mut().unwrap().push("downloads".into());
    }
    if app.player.lights.is_some() {
        v["capabilities"].as_array_mut().unwrap().push("lights".into());
        v["capabilities"].as_array_mut().unwrap().push("lights_test".into());
    }
    if app.player.tv_enabled() {
        v["capabilities"].as_array_mut().unwrap().push("tv".into());
        v["capabilities"].as_array_mut().unwrap().push("tv_previous".into());
        // The player fetches the guide from an address set by an admin (0.6.14).
        v["capabilities"].as_array_mut().unwrap().push("tv_guide_source".into());
        // One list from several playlists and single channels, edited (0.7.17).
        v["capabilities"].as_array_mut().unwrap().push("tv_edit".into());
        // The guide on the TV screen, driven by the remote (0.7.18).
        v["capabilities"].as_array_mut().unwrap().push("tv_screen_guide".into());
        // The illustrated one too (0.8.53).
        v["capabilities"].as_array_mut().unwrap().push("tv_guide_page".into());
        // The programmes of all channels side by side, and a search in them (0.8.51).
        v["capabilities"].as_array_mut().unwrap().push("tv_guide_day".into());
        // Teletext of the channel playing, in the app and on the TV (0.8.16).
        if app.player.teletext.enabled() {
            v["capabilities"].as_array_mut().unwrap().push("teletext".into());
        }
    }
    if app.player.videos().is_some_and(|v| v.recorder.is_some()) {
        v["capabilities"].as_array_mut().unwrap().push("recordings".into());
    }
    if let Some(o) = app.player.online() {
        v["capabilities"].as_array_mut().unwrap().push("online_video".into());
        // Search in the Mediatheken (0.8.25).
        if o.mediathek.is_some() {
            v["capabilities"].as_array_mut().unwrap().push("mediathek".into());
        }
        // Programmes of the ARD guide played from the Mediathek (0.8.29).
        if app.player.tv_enabled() && app.net.enabled() {
            v["capabilities"].as_array_mut().unwrap().push("guide_mediathek".into());
        }
    }
    // What the keys of remote controls do (`/keys`, 0.8.47).
    if app.player.cfg_remote_keys() {
        v["capabilities"].as_array_mut().unwrap().push("keys".into());
    }
    // Internet radio, played by the music engine (0.6.17).
    if app.player.radio().is_some() {
        v["capabilities"].as_array_mut().unwrap().push("radio".into());
    }
    // Pages with the weather, football and the like (0.8.40).
    if app.player.info().is_some() {
        v["capabilities"].as_array_mut().unwrap().extend(["info_pages".into(), "info_teams".into()]);
    }
    // Web pages on the TV (0.8.0).
    if app.player.web().is_some() {
        v["capabilities"].as_array_mut().unwrap().push("web".into());
    }
    // Picture off, sound on, while a video plays (`POST /video/select {picture}`).
    if app.player.videos().is_some() {
        v["capabilities"].as_array_mut().unwrap().push("video_picture".into());
        // Subtitles at the start of a video (`PUT /player/options {subtitles}`,
        // `status.subtitles`), and `video.decoder` in the status (0.7.1).
        v["capabilities"].as_array_mut().unwrap().push("subtitle_default".into());
        // The display mode for videos (`GET /video/modes`, `PUT /player/options
        // {video_mode}`, `status.video_mode`), and `video.output` (0.7.2).
        v["capabilities"].as_array_mut().unwrap().push("video_mode".into());
        // Picture settings while a video plays (`POST /video/select
        // {deinterlace, aspect, zoom, quality, audio_delay_ms, info}`,
        // `video.view`), black bars (`{black_bars}` option) (0.7.3).
        v["capabilities"].as_array_mut().unwrap().push("video_view".into());
    }
    v
}

async fn status(State(app): State<AppState>) -> ApiResult {
    let mut s = app.player.status();
    s["server"] = server_info(&app);
    s["library"] = app.scan.status();
    Ok(Json(s))
}

/// The events WebSocket. Server to client only: text frames, each one JSON
/// object with a `type` (see `docs/API.md` for the types). The first is
/// the full status with `server`; whatever the client sends is ignored
/// (but a close ends it). The connection ends when the device is revoked
/// or given another role (a new one then sees the change).
async fn events(State(app): State<AppState>, Extension(dev): Extension<Device>, ws: WebSocketUpgrade) -> Response {
    ws.max_message_size(64 * 1024).on_upgrade(move |socket| ws_loop(app, socket, dev.id))
}

/// Whether a change of access (from [`crate::auth::Auth::changes`]) ends
/// the connection of device `id`.
fn access_changed(change: Result<i64, tokio::sync::broadcast::error::RecvError>, id: i64) -> bool {
    use tokio::sync::broadcast::error::RecvError;
    match change {
        Ok(changed) => changed == id,
        // Missed changes might have been this device's.
        Err(RecvError::Lagged(_)) => true,
        Err(RecvError::Closed) => false,
    }
}

/// One events connection: the player's broadcast (256 events deep) passed
/// on; a client too slow to keep up gets the full status instead of what
/// it missed. A ping every 25 s keeps an idle connection alive and finds a
/// dead one.
async fn ws_loop(app: AppState, mut socket: WebSocket, device: i64) {
    let mut rx = app.player.events.subscribe();
    let mut access = app.auth.changes();
    let mut hello = app.player.status();
    hello["server"] = server_info(&app);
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
            change = access.recv() => if access_changed(change, device) {
                let _ = socket.send(WsMessage::Close(None)).await;
                return;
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

async fn pause(State(app): State<AppState>, By(by): By) -> ApiResult {
    tracing::info!("pause, asked for by {by}");
    app.player.pause().await;
    Ok(Json(app.player.status()))
}

#[derive(Deserialize, Default)]
struct ForceReq {
    #[serde(default)]
    force: bool,
}

async fn toggle(State(app): State<AppState>, By(by): By, b: Bytes) -> ApiResult {
    let r: ForceReq = body(&b)?;
    tracing::info!("play or pause, asked for by {by}");
    app.player.toggle(r.force).await?;
    Ok(Json(app.player.status()))
}

async fn stop(State(app): State<AppState>, By(by): By) -> ApiResult {
    app.player.stop(&by).await;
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
    upmix: Option<String>,
    /// Individual upmix values (field → value); makes the upmix "custom".
    upmix_params: Option<std::collections::BTreeMap<String, f32>>,
    tv_standby: Option<crate::config::OnTvStandby>,
    tv_on: Option<crate::config::TvOn>,
    tv_on_idle: Option<crate::config::TvOnIdle>,
    /// The volume shown on the TV when it changes.
    volume_on_tv: Option<bool>,
    /// Subtitles at the start of a video: off, forced or on.
    subtitles: Option<crate::video::SubtitleMode>,
    /// Display mode for videos: "auto" or one of `GET /video/modes`.
    video_mode: Option<String>,
    /// When black bars are removed by themselves: never, always or dvd.
    black_bars: Option<crate::video::view::BlackBars>,
    /// Whether a playlist of online videos goes on by itself.
    online_autoplay: Option<bool>,
}

async fn options(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: OptionsReq = body(&b)?;
    app.player
        .set_options(crate::player::Options {
            shuffle: r.shuffle,
            repeat: r.repeat,
            replaygain: r.replaygain,
            layout: r.layout,
            upmix: r.upmix,
            upmix_params: r.upmix_params,
            tv_standby: r.tv_standby,
            tv_on: r.tv_on,
            tv_on_idle: r.tv_on_idle,
            volume_on_tv: r.volume_on_tv,
            subtitles: r.subtitles,
            video_mode: r.video_mode,
            black_bars: r.black_bars,
            online_autoplay: r.online_autoplay,
        })
        .await?;
    Ok(Json(app.player.status()))
}

/// The upmix presets and adjustable fields, for building a settings screen.
async fn upmix_info(State(app): State<AppState>) -> ApiResult {
    use prmp_audio::UpmixParams;
    let st = app.player.upmix_state();
    let presets: Vec<Value> = UpmixParams::PRESETS
        .iter()
        .map(|n| json!({"name": n, "params": crate::player::upmix_json(&UpmixParams::preset(n).unwrap())}))
        .collect();
    let fields: Vec<Value> = UpmixParams::FIELDS
        .iter()
        .map(|f| json!({"name": f.name, "min": f.min, "max": f.max, "step": f.step, "unit": f.unit}))
        .collect();
    Ok(Json(json!({
        "presets": presets,
        "fields": fields,
        "current": st.0,
        "params": crate::player::upmix_json(&st.1),
        "custom": st.2,
    })))
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct SpeakerTestReq {
    channel: String,
    #[serde(default)]
    force: bool,
}

async fn speaker_test(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: SpeakerTestReq = body(&b)?;
    app.player.speaker_test(&r.channel, r.force).await?;
    Ok(Json(app.player.status()))
}

#[derive(Deserialize)]
struct VolumeQuery {
    target: Option<String>,
}

async fn volume(State(app): State<AppState>, Path(cmd): Path<String>, Query(q): Query<VolumeQuery>) -> ApiResult {
    app.player.volume(&cmd, q.target.as_deref()).await?;
    ok()
}

/// The TV itself: `on` (showing the player), `off` (standby) or `toggle`,
/// by HDMI-CEC (0.8.33).
async fn tv_power(State(app): State<AppState>, By(by): By, Path(cmd): Path<String>) -> ApiResult {
    let on = match cmd.as_str() {
        "on" => Some(true),
        "off" => Some(false),
        "toggle" => None,
        _ => return Err(ApiError::bad("on, off or toggle")),
    };
    tracing::info!("TV {cmd}, asked for by {by}");
    app.player.tv_power(on).await?;
    Ok(Json(app.player.status()))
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
    let images = app.artist_images.clone();
    let p = tokio::task::spawn_blocking(move || {
        let mut p = lib.artists(offset, limit)?;
        for a in &mut p.items {
            with_download(&images, a);
        }
        Ok::<_, prmp_library::Error>(p)
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", e.to_string()))??;
    Ok(Json(json!(p)))
}

// ---- pictures of artists ----

/// A downloaded picture is shown instead of one from the folders (it was
/// asked for).
fn with_download(images: &crate::artist_images::ArtistImages, a: &mut prmp_library::Artist) {
    let mbid = crate::artist_images::single_mbid(a.mbid.as_deref());
    if let Some((_, version)) = images.image(&a.name, mbid.as_deref()) {
        a.has_image = true;
        a.image_version = version;
    }
}

#[derive(Deserialize)]
struct ArtistQ {
    #[serde(default)]
    name: String,
    size: Option<u32>,
    /// The wide backdrop instead of the picture.
    #[serde(default)]
    fanart: bool,
    /// A MusicBrainz artist (pictures to choose from).
    mbid: Option<String>,
}

/// The library's artist by name (404 if there is none), with its MBID.
fn lib_artist(app: &AppState, name: &str) -> Result<(prmp_library::Artist, Option<String>), ApiError> {
    let a = app.player.lib.artist(name)?;
    let mbid = crate::artist_images::single_mbid(a.mbid.as_deref());
    Ok((a, mbid))
}

/// An artist with where its picture comes from and, if it was
/// downloaded, its source, author and licence (or that nothing was found).
async fn lib_artist_get(State(app): State<AppState>, Query(q): Query<ArtistQ>) -> ApiResult {
    blocking(move || {
        let (mut a, mbid) = lib_artist(&app, &q.name)?;
        let local = a.has_image;
        with_download(&app.artist_images, &mut a);
        let download = app.artist_images.find(&a.name, mbid.as_deref()).map(|e| e.info.clone());
        let downloaded = download.as_ref().is_some_and(|d| d.state == crate::artist_images::State::Image);
        let source = if downloaded {
            Some("download")
        } else if local {
            Some("folder")
        } else {
            None
        };
        Ok(Json(json!({"artist": a, "source": source, "download": download})))
    })
    .await
}

async fn artist_image(
    State(app): State<AppState>,
    Query(q): Query<ArtistQ>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    if q.size.is_some_and(|s| !prmp_library::COVER_SIZES.contains(&s)) {
        return Err(ApiError::bad(format!("size must be one of {:?}", prmp_library::COVER_SIZES)));
    }
    let img = blocking(move || {
        let (a, mbid) = lib_artist(&app, &q.name)?;
        let downloaded = if q.fanart { None } else { app.artist_images.image(&a.name, mbid.as_deref()) };
        let path = match downloaded {
            Some((p, _)) => p,
            None => app.player.lib.artist_image(&a.name, q.fanart)?.ok_or_else(ApiError::not_found)?,
        };
        app.covers.file(&path, q.size).map_err(|_| ApiError::not_found())
    })
    .await?;
    Ok(image_response(&headers, img.data, img.modified, &img.mime))
}

/// An image with a strong ETag (answered 304 when the client has it).
fn image_response(headers: &HeaderMap, data: Vec<u8>, modified: std::time::SystemTime, mime: &str) -> Response {
    let etag = format!("\"{}\"", &crate::auth::sha256_hex(format!("{modified:?}{}", data.len()).as_bytes())[..16]);
    if headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) == Some(etag.as_str()) {
        return StatusCode::NOT_MODIFIED.into_response();
    }
    let mime = if mime == "image/png" { "image/png" } else { "image/jpeg" };
    (
        [
            (header::CONTENT_TYPE, mime.to_string()),
            (header::ETAG, etag),
            (header::CACHE_CONTROL, "private, max-age=86400".to_string()),
        ],
        data,
    )
        .into_response()
}

fn artist_error(e: crate::artist_images::ArtistError) -> ApiError {
    use crate::artist_images::ArtistError;
    use crate::net::NetError;
    match e {
        ArtistError::NotFound(m) => ApiError::new(StatusCode::NOT_FOUND, "no_picture", m),
        ArtistError::Ambiguous(_) => ApiError::new(StatusCode::CONFLICT, "ambiguous", e.to_string()),
        ArtistError::Net(NetError::Disabled) => downloads_off(),
        ArtistError::Net(e) => ApiError::new(StatusCode::BAD_GATEWAY, "download_failed", e.to_string()),
        ArtistError::Store(m) => internal(m),
    }
}

#[derive(Deserialize, Default)]
struct ArtistLookupReq {
    name: String,
    /// The MusicBrainz artist (picked by the user; default: the one in the
    /// tags, else the only one of the name).
    mbid: Option<String>,
    /// A picture picked from the candidates (`File:…` on Commons).
    file: Option<String>,
}

/// Download a picture of the artist and keep it in the metadata folder;
/// answers what was stored. 404 `no_picture`: none found (remembered);
/// 409 `ambiguous`: several artists of the name, choose one.
async fn artist_image_lookup(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: ArtistLookupReq = body_req(&b)?;
    let pick = match r.mbid.as_deref() {
        Some(m) => {
            Some(crate::artist_images::single_mbid(Some(m)).ok_or_else(|| ApiError::bad("not a MusicBrainz ID"))?)
        }
        None => None,
    };
    let file = match r.file.as_deref() {
        Some(f) => Some(crate::artist_images::file_title(f).ok_or_else(|| ApiError::bad("not a file name"))?),
        None => None,
    };
    if !app.net.enabled() {
        return Err(downloads_off());
    }
    let a = app.clone();
    let name = r.name.clone();
    let res = blocking(move || {
        let (artist, mbid) = lib_artist(&a, &r.name)?;
        Ok(crate::artist_images::fetch(
            &a.net,
            Default::default(),
            &a.artist_images,
            &artist.name,
            mbid.as_deref(),
            pick.as_deref(),
            file.as_deref(),
        ))
    })
    .await?;
    app.player.emit(json!({"type": "artist_image", "name": name}));
    Ok(Json(json!({"download": res.map_err(artist_error)?})))
}

/// Pictures to choose from (of the MusicBrainz artist `mbid`, else of the
/// artists called like this one).
async fn artist_image_candidates(State(app): State<AppState>, Query(q): Query<ArtistQ>) -> ApiResult {
    let pick = match q.mbid.as_deref() {
        Some(m) => {
            Some(crate::artist_images::single_mbid(Some(m)).ok_or_else(|| ApiError::bad("not a MusicBrainz ID"))?)
        }
        None => None,
    };
    if !app.net.enabled() {
        return Err(downloads_off());
    }
    blocking(move || {
        let (a, mbid) = lib_artist(&app, &q.name)?;
        let f = crate::artist_images::Finder::new(&app.net, Default::default());
        let c = f.candidates(&a.name, pick.or(mbid).as_deref(), &app.artist_images).map_err(artist_error)?;
        Ok(Json(json!({"candidates": c})))
    })
    .await
}

#[derive(Deserialize)]
struct PreviewQ {
    #[serde(default)]
    file: String,
}

/// A small copy of a picture to choose from (after `candidates`).
async fn artist_image_preview(
    State(app): State<AppState>,
    Query(q): Query<PreviewQ>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let file = crate::artist_images::file_title(&q.file).ok_or_else(|| ApiError::bad("not a file name"))?;
    let img = blocking(move || {
        let p = app.artist_images.preview(&file).ok_or_else(ApiError::not_found)?;
        app.covers.file(&p, None).map_err(|_| ApiError::not_found())
    })
    .await?;
    Ok(image_response(&headers, img.data, img.modified, &img.mime))
}

/// Remove the downloaded picture (the folder's, if any, shows again); it
/// is not fetched again unless asked.
async fn artist_image_delete(State(app): State<AppState>, Query(q): Query<ArtistQ>) -> ApiResult {
    let (a, name) = (app.clone(), q.name.clone());
    let removed = blocking(move || {
        let (artist, mbid) = lib_artist(&a, &q.name)?;
        a.artist_images.remove(&artist.name, mbid.as_deref()).map_err(internal)
    })
    .await?;
    app.player.emit(json!({"type": "artist_image", "name": name}));
    Ok(Json(json!({"removed": removed})))
}

fn artist_job_state(app: &AppState) -> Value {
    serde_json::to_value(app.artist_images.job.state()).unwrap_or_default()
}

async fn artist_images_missing_get(State(app): State<AppState>) -> ApiResult {
    Ok(Json(artist_job_state(&app)))
}

/// Look up pictures of all artists without one (in the folders or
/// downloaded) that were never looked up, one after the other in the
/// background; answers the job's state.
async fn artist_images_missing_start(State(app): State<AppState>) -> ApiResult {
    if !app.net.enabled() {
        return Err(downloads_off());
    }
    if app.artist_images.job.begin() {
        tokio::spawn(artist_images_job(app.clone()));
    }
    Ok(Json(artist_job_state(&app)))
}

async fn artist_images_missing_cancel(State(app): State<AppState>) -> ApiResult {
    app.artist_images.job.cancel();
    Ok(Json(artist_job_state(&app)))
}

async fn artist_images_job(app: AppState) {
    use crate::artist_images::{ArtistError, JobFailure, JobState, is_various, single_mbid};
    let job = &app.artist_images.job;
    let emit = |s: JobState| {
        let mut e = serde_json::to_value(s).unwrap_or_default();
        e["type"] = "artist_images".into();
        app.player.emit(e);
    };
    let (lib, images) = (app.player.lib.clone(), app.artist_images.clone());
    let todo = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<(String, Option<String>)>> {
        let all = lib.artists(0, i64::MAX)?.items;
        Ok(all
            .into_iter()
            .filter(|a| !a.has_image && !a.name.trim().is_empty())
            .map(|a| {
                let m = single_mbid(a.mbid.as_deref());
                (a.name, m)
            })
            .filter(|(n, m)| !is_various(n, m.as_deref()) && images.find(n, m.as_deref()).is_none())
            .collect())
    })
    .await
    .map_err(anyhow::Error::from)
    .and_then(|r| r);
    let todo = match todo {
        Ok(t) => t,
        Err(e) => {
            emit(job.update(|s| {
                s.running = false;
                s.error = Some(e.to_string());
            }));
            return;
        }
    };
    tracing::info!("looking up pictures of {} artists", todo.len());
    emit(job.update(|s| s.total = todo.len()));
    for (i, (name, mbid)) in todo.into_iter().enumerate() {
        // Gentle on Wikimedia (MusicBrainz has its own pause).
        if i > 0 {
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        if job.cancelled() {
            break;
        }
        let (net, images, n) = (app.net.clone(), app.artist_images.clone(), name.clone());
        let r = tokio::task::spawn_blocking(move || {
            crate::artist_images::fetch(&net, Default::default(), &images, &n, mbid.as_deref(), None, None)
        })
        .await;
        let outcome = match r {
            Ok(Ok(_)) => Ok(true),
            Ok(Err(ArtistError::NotFound(_) | ArtistError::Ambiguous(_))) => Ok(false),
            Ok(Err(e @ ArtistError::Net(crate::net::NetError::Disabled))) => {
                emit(job.update(|s| s.error = Some(e.to_string())));
                break;
            }
            Ok(Err(e)) => Err(e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        if outcome.is_ok() {
            app.player.emit(json!({"type": "artist_image", "name": name}));
        }
        emit(job.update(|s| {
            s.done += 1;
            match outcome {
                Ok(true) => s.found += 1,
                Ok(false) => s.not_found += 1,
                Err(error) => {
                    tracing::info!("picture of {name}: {error}");
                    s.failed += 1;
                    if s.failures.len() < 50 {
                        s.failures.push(JobFailure { name, error });
                    }
                }
            }
        }));
    }
    let cancelled = job.cancelled();
    let end = job.update(|s| {
        s.running = false;
        s.cancelled = cancelled;
        s.finished = !cancelled && s.error.is_none();
    });
    tracing::info!(
        "pictures of artists: {} found, {} without, {} failed of {}",
        end.found,
        end.not_found,
        end.failed,
        end.total
    );
    emit(end);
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

#[derive(Deserialize)]
struct CatalogQ {
    /// The version the client has; if still current, only the version is sent.
    version: Option<String>,
}

async fn lib_catalog(State(app): State<AppState>, Query(q): Query<CatalogQ>) -> ApiResult {
    let lib = app.player.lib.clone();
    let v = tokio::task::spawn_blocking(move || -> prmp_library::Result<Value> {
        let current = lib.catalog_version()?;
        if q.version.as_deref() == Some(current.as_str()) {
            return Ok(json!({"version": current, "unchanged": true}));
        }
        Ok(json!(lib.catalog()?))
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", e.to_string()))??;
    Ok(Json(v))
}

async fn lib_mbid(State(app): State<AppState>, Path(mbid): Path<String>) -> ApiResult {
    let valid = mbid.len() == 36
        && mbid
            .chars()
            .enumerate()
            .all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { c == '-' } else { c.is_ascii_hexdigit() });
    if !valid {
        return Err(ApiError::bad("not a MusicBrainz ID"));
    }
    let mbid = mbid.to_ascii_lowercase();
    let lib = app.player.lib.clone();
    let m = tokio::task::spawn_blocking(move || lib.by_mbid(&mbid))
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", e.to_string()))??;
    Ok(Json(json!(m)))
}

/// Lyrics from the library (`.lrc` file or tag), else from the metadata
/// folder the apps fill. `found: false, cached: false`: nobody looked yet.
async fn lyrics_get(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let lib = app.player.lib.clone();
    let meta = app.meta.clone();
    tokio::task::spawn_blocking(move || {
        let track = lib.track(id)?;
        if let Some(l) = lib.lyrics(id)? {
            return Ok(json!({"found": true, "cached": false, "text": l.text, "synced": l.synced,
                             "instrumental": false, "source": l.source}));
        }
        Ok(match meta.lyrics(&track.path) {
            Some(c) => json!({"found": c.text.is_some(), "cached": true, "text": c.text, "synced": c.synced,
                              "instrumental": c.instrumental, "source": c.source, "fetched": c.fetched}),
            None => json!({"found": false, "cached": false}),
        })
    })
    .await
    .map_err(internal)?
    .map(Json)
}

async fn lyrics_put(State(app): State<AppState>, Path(id): Path<i64>, b: Bytes) -> ApiResult {
    let c: crate::lyrics::Cached = body_req(&b)?;
    c.check().map_err(ApiError::bad)?;
    let lib = app.player.lib.clone();
    let meta = app.meta.clone();
    let r = tokio::task::spawn_blocking(move || {
        meta.set_lyrics(&lib.track(id)?.path, &c).map_err(internal)?;
        Ok::<_, ApiError>(json!({"ok": true}))
    })
    .await
    .map_err(internal)??;
    app.player.emit(json!({"type": "lyrics", "track": id}));
    Ok(Json(r))
}

async fn lyrics_delete(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let lib = app.player.lib.clone();
    let meta = app.meta.clone();
    let r = tokio::task::spawn_blocking(move || {
        Ok::<_, ApiError>(json!({"deleted": meta.delete_lyrics(&lib.track(id)?.path)}))
    })
    .await
    .map_err(internal)??;
    app.player.emit(json!({"type": "lyrics", "track": id}));
    Ok(Json(r))
}

async fn lyrics_clear(State(app): State<AppState>) -> ApiResult {
    let meta = app.meta.clone();
    let n = tokio::task::spawn_blocking(move || meta.clear_lyrics()).await.map_err(internal)?;
    app.player.emit(json!({"type": "lyrics"}));
    Ok(Json(json!({"deleted": n})))
}

/// Tracks nobody has looked up lyrics for yet (none in the metadata
/// folder; lyrics in the files themselves are not checked here).
async fn lyrics_missing(State(app): State<AppState>) -> ApiResult {
    let lib = app.player.lib.clone();
    let meta = app.meta.clone();
    let tracks = tokio::task::spawn_blocking(move || -> anyhow::Result<_> {
        let ids: Vec<i64> =
            lib.track_paths()?.into_iter().filter(|(_, p, _)| meta.lyrics(p).is_none()).map(|(id, _, _)| id).collect();
        Ok(lib.tracks(&ids)?)
    })
    .await
    .map_err(internal)?
    .map_err(internal)?;
    Ok(Json(json!({"tracks": tracks})))
}

/// A MusicBrainz page an app fetched earlier (404: not yet).
async fn mb_get(State(app): State<AppState>, Path((kind, id)): Path<(String, String)>) -> Result<Response, ApiError> {
    let meta = app.meta.clone();
    match tokio::task::spawn_blocking(move || meta.musicbrainz(&kind, &id)).await.map_err(internal)? {
        Some(b) => Ok(([(header::CONTENT_TYPE, "application/json")], b).into_response()),
        None => Err(ApiError::new(StatusCode::NOT_FOUND, "not_found", "not fetched yet")),
    }
}

async fn mb_put(State(app): State<AppState>, Path((kind, id)): Path<(String, String)>, b: Bytes) -> ApiResult {
    let meta = app.meta.clone();
    tokio::task::spawn_blocking(move || meta.set_musicbrainz(&kind, &id, &b))
        .await
        .map_err(internal)?
        .map_err(|e| ApiError::bad(e.to_string()))?;
    ok()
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

// ---- videos ----

fn videos(app: &AppState) -> Result<Arc<crate::video::Videos>, ApiError> {
    app.player
        .videos()
        .cloned()
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "no_videos", "videos are switched off on this player"))
}

fn video_of(v: &crate::video::Videos, id: i64) -> Result<crate::video::Video, ApiError> {
    v.lib.get(id).map_err(internal)?.ok_or_else(ApiError::not_found)
}

#[derive(Deserialize)]
struct VideosQ {
    #[serde(default)]
    sort: String,
}

async fn videos_list(State(app): State<AppState>, Query(q): Query<VideosQ>) -> ApiResult {
    let v = videos(&app)?;
    let scanning = v.scanning.load(std::sync::atomic::Ordering::SeqCst);
    let list = tokio::task::spawn_blocking(move || v.lib.list(&q.sort)).await.map_err(internal)?.map_err(internal)?;
    Ok(Json(json!({"videos": list, "scanning": scanning})))
}

async fn videos_rescan(State(app): State<AppState>) -> ApiResult {
    let v = videos(&app)?;
    if v.scanning.load(std::sync::atomic::Ordering::SeqCst) {
        return Err(ApiError::new(StatusCode::CONFLICT, "busy", "a scan is already running"));
    }
    let p = app.player.clone();
    tokio::spawn(async move { crate::video::rescan(&p, &v, true).await });
    ok()
}

#[derive(Deserialize, Default)]
struct ExportReq {
    /// Only this video (default: all).
    #[serde(default)]
    id: Option<i64>,
}

/// Write the metadata files (`.prmp.toml`) into the metadata folder's
/// `export/`, mirroring the library.
async fn videos_export(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let v = videos(&app)?;
    let r: ExportReq = if b.is_empty() { ExportReq::default() } else { body_req(&b)? };
    let report = tokio::task::spawn_blocking(move || v.lib.export_files(r.id))
        .await
        .map_err(internal)?
        .map_err(|e| ApiError::bad(e.to_string()))?;
    if !report.failed.is_empty() {
        tracing::warn!(
            "metadata export: {} of {} failed",
            report.failed.len(),
            report.failed.len() + report.files.len()
        );
    }
    Ok(Json(serde_json::to_value(report).map_err(internal)?))
}

async fn video_get(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let v = videos(&app)?;
    tokio::task::spawn_blocking(move || {
        let video = video_of(&v, id)?;
        let details = v.lib.details(&video).map_err(internal)?;
        Ok(Json(json!({"video": video, "details": details})))
    })
    .await
    .map_err(internal)?
}

#[derive(Deserialize)]
struct VideoPlayReq {
    /// Continue where it was left (default).
    #[serde(default = "yes")]
    resume: bool,
    title: Option<i64>,
    #[serde(default)]
    force: bool,
}

fn yes() -> bool {
    true
}

async fn video_play(State(app): State<AppState>, Path(id): Path<i64>, b: Bytes) -> ApiResult {
    let r: VideoPlayReq =
        if b.is_empty() { VideoPlayReq { resume: true, title: None, force: false } } else { body_req(&b)? };
    app.player.video_play(id, r.resume, r.title, r.force).await?;
    Ok(Json(app.player.status()))
}

#[derive(Deserialize)]
struct TitleQ {
    title: Option<i64>,
}

async fn video_reset(State(app): State<AppState>, Path(id): Path<i64>, Query(q): Query<TitleQ>) -> ApiResult {
    let v = videos(&app)?;
    tokio::task::spawn_blocking(move || v.lib.reset_state(&video_of(&v, id)?, q.title).map_err(internal))
        .await
        .map_err(internal)??;
    app.player.emit(json!({"type": "videos", "changed": id}));
    ok()
}

async fn video_titles(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let v = videos(&app)?;
    let video = {
        tokio::task::spawn_blocking({
            let v = v.clone();
            move || video_of(&v, id)
        })
    }
    .await
    .map_err(internal)??;
    let t = v.titles(&video).await.map_err(internal)?;
    Ok(Json(serde_json::to_value(t).map_err(internal)?))
}

#[derive(Deserialize)]
struct EpisodesReq {
    /// Number of the first episode on the disc; null: count again.
    first: Option<i32>,
}

#[derive(Deserialize)]
struct MainTitleReq {
    /// The title to play by default; null: guess again.
    title: Option<i64>,
}

async fn video_main_title(State(app): State<AppState>, Path(id): Path<i64>, b: Bytes) -> ApiResult {
    let v = videos(&app)?;
    let r: MainTitleReq = body_req(&b)?;
    let video = {
        let v = v.clone();
        tokio::task::spawn_blocking(move || {
            let video = video_of(&v, id)?;
            if video.series || video.kind == crate::video::Kind::File {
                return Err(ApiError::bad("not a film disc"));
            }
            v.lib.set_main_title(&video, r.title).map_err(|e| ApiError::bad(e.to_string()))?;
            Ok(video)
        })
        .await
        .map_err(internal)??
    };
    app.player.emit(json!({"type": "videos", "changed": id}));
    let t = v.titles(&video).await.map_err(internal)?;
    Ok(Json(serde_json::to_value(t).map_err(internal)?))
}

async fn video_episodes(State(app): State<AppState>, Path(id): Path<i64>, b: Bytes) -> ApiResult {
    let v = videos(&app)?;
    let r: EpisodesReq = body_req(&b)?;
    let video = {
        let v = v.clone();
        tokio::task::spawn_blocking(move || {
            let video = video_of(&v, id)?;
            if !video.series {
                return Err(ApiError::bad("not a disc of a series"));
            }
            v.lib.set_first_episode(&video, r.first).map_err(|e| ApiError::bad(e.to_string()))?;
            Ok(video)
        })
        .await
        .map_err(internal)??
    };
    app.player.emit(json!({"type": "videos", "changed": id}));
    let t = v.titles(&video).await.map_err(internal)?;
    Ok(Json(serde_json::to_value(t).map_err(internal)?))
}

#[derive(Deserialize)]
struct TitleEpisodeReq {
    /// The episode number of the title; 0: not an episode; null: counted.
    episode: Option<i32>,
    /// The season, if not the disc's (0.6.11).
    #[serde(default)]
    season: Option<i32>,
    /// Episodes the title holds, from `episode` on (0.7.3; default 1).
    #[serde(default)]
    count: Option<i32>,
}

#[derive(Deserialize)]
struct TitleNameReq {
    /// The title's name; null or "": the one from the episode guide.
    name: Option<String>,
}

/// Name a disc title (0.7.3), e.g. a double episode that the episode
/// guide lists as two parts.
async fn video_title_name(State(app): State<AppState>, Path((id, title)): Path<(i64, i64)>, b: Bytes) -> ApiResult {
    let v = videos(&app)?;
    let r: TitleNameReq = body_req(&b)?;
    let video = {
        let v = v.clone();
        tokio::task::spawn_blocking(move || {
            let video = video_of(&v, id)?;
            v.lib.set_title_name(&video, title, r.name.as_deref()).map_err(|e| ApiError::bad(e.to_string()))?;
            Ok::<_, ApiError>(video)
        })
        .await
        .map_err(internal)??
    };
    app.player.emit(json!({"type": "videos", "changed": id}));
    let t = v.titles(&video).await.map_err(internal)?;
    Ok(Json(serde_json::to_value(t).map_err(internal)?))
}

async fn video_title_episode(State(app): State<AppState>, Path((id, title)): Path<(i64, i64)>, b: Bytes) -> ApiResult {
    let v = videos(&app)?;
    let r: TitleEpisodeReq = body_req(&b)?;
    let video = {
        let v = v.clone();
        tokio::task::spawn_blocking(move || {
            let video = video_of(&v, id)?;
            if !video.series {
                return Err(ApiError::bad("not a disc of a series"));
            }
            v.lib
                .set_title_episodes(&video, title, r.episode, r.season, r.count.unwrap_or(1))
                .map_err(|e| ApiError::bad(e.to_string()))?;
            Ok(video)
        })
        .await
        .map_err(internal)??
    };
    app.player.emit(json!({"type": "videos", "changed": id}));
    let t = v.titles(&video).await.map_err(internal)?;
    Ok(Json(serde_json::to_value(t).map_err(internal)?))
}

async fn video_details_put(State(app): State<AppState>, Path(id): Path<i64>, b: Bytes) -> ApiResult {
    let v = videos(&app)?;
    let details: Value = body_req(&b)?;
    tokio::task::spawn_blocking(move || {
        v.lib.set_details(&video_of(&v, id)?, &details).map_err(|e| ApiError::bad(e.to_string()))
    })
    .await
    .map_err(internal)??;
    app.player.emit(json!({"type": "videos", "changed": id}));
    ok()
}

async fn video_details_delete(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let v = videos(&app)?;
    tokio::task::spawn_blocking(move || v.lib.clear_details(&video_of(&v, id)?).map_err(internal))
        .await
        .map_err(internal)??;
    app.player.emit(json!({"type": "videos", "changed": id}));
    ok()
}

async fn video_poster_put(State(app): State<AppState>, Path(id): Path<i64>, b: Bytes) -> ApiResult {
    let v = videos(&app)?;
    tokio::task::spawn_blocking(move || {
        v.lib.set_poster(&video_of(&v, id)?, &b).map_err(|e| ApiError::bad(e.to_string()))
    })
    .await
    .map_err(internal)??;
    app.player.emit(json!({"type": "videos", "changed": id}));
    ok()
}

async fn video_poster(
    State(app): State<AppState>,
    Path(id): Path<i64>,
    Query(q): Query<CoverQ>,
    headers: HeaderMap,
) -> Response {
    let Ok(v) = videos(&app) else { return ApiError::not_found().into_response() };
    // As for covers: a size not offered is a bad request.
    if q.size.is_some_and(|s| !prmp_library::COVER_SIZES.contains(&s)) {
        return ApiError::bad(format!("size must be one of {:?}", prmp_library::COVER_SIZES)).into_response();
    }
    let res = tokio::task::spawn_blocking(move || {
        let video = video_of(&v, id).ok()?;
        let (data, modified) = v.lib.poster(&video)?;
        let data = match q.size {
            Some(s) => prmp_library::thumbnail(&data, s).ok()?,
            None => data,
        };
        Some((data, modified))
    })
    .await;
    let Ok(Some((data, modified))) = res else { return ApiError::not_found().into_response() };
    let etag = format!("\"{}\"", &crate::auth::sha256_hex(format!("{modified:?}{}", data.len()).as_bytes())[..16]);
    if headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) == Some(etag.as_str()) {
        return StatusCode::NOT_MODIFIED.into_response();
    }
    let mime = if data.starts_with(b"\x89PNG") { "image/png" } else { "image/jpeg" };
    (
        [
            (header::CONTENT_TYPE, mime.to_string()),
            (header::ETAG, etag),
            (header::CACHE_CONTROL, "private, max-age=86400".to_string()),
        ],
        data,
    )
        .into_response()
}

// ---- details downloaded by the player (0.6.14) ----

fn lookup_error(e: crate::video::lookup::LookupError) -> ApiError {
    use crate::net::NetError;
    use crate::video::lookup::LookupError;
    match e {
        LookupError::NotFound(_) => ApiError::new(StatusCode::NOT_FOUND, "not_in_wikidata", e.to_string()),
        LookupError::Net(NetError::Disabled) => downloads_off(),
        LookupError::Net(e) => ApiError::new(StatusCode::BAD_GATEWAY, "download_failed", e.to_string()),
        LookupError::Store(m) => internal(m),
    }
}

fn downloads_off() -> ApiError {
    ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "downloads_off", crate::net::NetError::Disabled.to_string())
}

#[derive(Deserialize)]
struct LookupSearchQ {
    #[serde(default)]
    q: String,
    #[serde(default)]
    lang: String,
}

/// Films and series in Wikidata by title (for a disc without IMDb ID).
async fn video_lookup_search(State(app): State<AppState>, Query(q): Query<LookupSearchQ>) -> ApiResult {
    videos(&app)?;
    if !app.net.enabled() {
        return Err(downloads_off());
    }
    let net = app.net.clone();
    let hits = tokio::task::spawn_blocking(move || {
        crate::video::lookup::Lookup::new(&net, Default::default()).search(&q.q, &q.lang)
    })
    .await
    .map_err(internal)?
    .map_err(|e| lookup_error(e.into()))?;
    Ok(Json(json!({"hits": hits})))
}

#[derive(Deserialize, Default)]
struct LookupReq {
    /// Picked by the user (title search); default: the video's, else the
    /// one its details were found by.
    imdb: Option<String>,
    /// Language of the texts (falling back to English).
    #[serde(default)]
    lang: String,
}

/// Look a video up and store what was found (details, poster, a series'
/// episodes); answers the stored details.
async fn video_lookup(State(app): State<AppState>, Path(id): Path<i64>, b: Bytes) -> ApiResult {
    let v = videos(&app)?;
    let r: LookupReq = body(&b)?;
    if r.imdb.as_deref().is_some_and(|i| !crate::video::library::is_imdb(i)) {
        return Err(ApiError::bad("not an IMDb ID (tt and 7 or more digits)"));
    }
    if !app.net.enabled() {
        return Err(downloads_off());
    }
    let net = app.net.clone();
    let stored = tokio::task::spawn_blocking(move || {
        let video = video_of(&v, id)?;
        let old = v.lib.details(&video).map_err(internal)?;
        let old_imdb = old.as_ref().and_then(|d| d["imdb"].as_str()).map(str::to_string);
        let imdb = r
            .imdb
            .clone()
            .or_else(|| video.imdb.clone())
            .or_else(|| old_imdb.clone())
            .ok_or_else(|| ApiError::bad("the video has no IMDb ID: give one"))?;
        // A poster is added, not replaced, unless a different pick corrects an earlier one.
        let correcting = r.imdb.is_some() && old_imdb.is_some_and(|o| Some(o) != r.imdb);
        let put_poster = !video.has_poster || correcting;
        crate::video::lookup::fetch(&net, Default::default(), &v.lib, &video, &imdb, &r.lang, put_poster)
            .map_err(lookup_error)
    })
    .await
    .map_err(internal)??;
    app.player.emit(json!({"type": "videos", "changed": id}));
    Ok(Json(json!({"details": stored.details, "poster": stored.poster})))
}

fn fill_state(v: &crate::video::Videos) -> Value {
    serde_json::to_value(v.fill.state()).unwrap_or_default()
}

async fn lookup_missing_get(State(app): State<AppState>) -> ApiResult {
    Ok(Json(fill_state(&*videos(&app)?)))
}

#[derive(Deserialize, Default)]
struct FillReq {
    #[serde(default)]
    lang: String,
}

/// Start looking up every film and series with an IMDb ID but no details
/// (one at a time, in the background); answers the job's state.
async fn lookup_missing_start(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let v = videos(&app)?;
    let r: FillReq = body(&b)?;
    if !app.net.enabled() {
        return Err(downloads_off());
    }
    if v.fill.begin() {
        tokio::spawn(fill_job(app.clone(), v.clone(), r.lang));
    }
    Ok(Json(fill_state(&v)))
}

async fn lookup_missing_cancel(State(app): State<AppState>) -> ApiResult {
    let v = videos(&app)?;
    v.fill.cancel();
    Ok(Json(fill_state(&v)))
}

async fn fill_job(app: AppState, v: Arc<crate::video::Videos>, lang: String) {
    use crate::video::lookup::{self, FillFailure, FillState, LookupError};
    let emit = |s: FillState| {
        let mut e = serde_json::to_value(s).unwrap_or_default();
        e["type"] = "video_lookup".into();
        app.player.emit(e);
    };
    let lib = v.lib.clone();
    let todo = match tokio::task::spawn_blocking(move || lib.list("")).await.map_err(anyhow::Error::from) {
        Ok(Ok(all)) => lookup::missing(all),
        Ok(Err(e)) | Err(e) => {
            emit(v.fill.update(|s| {
                s.running = false;
                s.error = Some(e.to_string());
            }));
            return;
        }
    };
    tracing::info!("looking up details of {} films and series", todo.len());
    emit(v.fill.update(|s| s.total = todo.len()));
    for (i, video) in todo.into_iter().enumerate() {
        // Gentle on Wikidata and TVmaze: one at a time, with a pause.
        if i > 0 {
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        if v.fill.cancelled() {
            break;
        }
        let (id, title) = (video.id, video.title.clone());
        let (net, vv, lang) = (app.net.clone(), v.clone(), lang.clone());
        let r = tokio::task::spawn_blocking(move || {
            let imdb = video.imdb.clone().unwrap_or_default();
            lookup::fetch(&net, Default::default(), &vv.lib, &video, &imdb, &lang, !video.has_poster)
        })
        .await;
        let error = match r {
            Ok(Ok(_)) => None,
            Ok(Err(e @ LookupError::Net(crate::net::NetError::Disabled))) => {
                emit(v.fill.update(|s| s.error = Some(e.to_string())));
                break;
            }
            Ok(Err(e)) => Some(e.to_string()),
            Err(e) => Some(e.to_string()),
        };
        if error.is_none() {
            app.player.emit(json!({"type": "videos", "changed": id}));
        }
        emit(v.fill.update(|s| {
            s.done += 1;
            match error {
                None => s.found += 1,
                Some(error) => {
                    tracing::info!("details of {title}: {error}");
                    s.failed += 1;
                    if s.failures.len() < 50 {
                        s.failures.push(FillFailure { id, title, error });
                    }
                }
            }
        }));
    }
    let cancelled = v.fill.cancelled();
    let end = v.fill.update(|s| {
        s.running = false;
        s.cancelled = cancelled;
        s.finished = !cancelled && s.error.is_none();
    });
    tracing::info!("details looked up: {} found, {} failed of {}", end.found, end.failed, end.total);
    emit(end);
}

#[derive(Deserialize)]
struct VideoSelectReq {
    audio: Option<Value>,
    sub: Option<Value>,
    chapter: Option<i64>,
    title: Option<i64>,
    /// `false`: picture off, sound only; `true`: picture on again.
    picture: Option<bool>,
    /// Picture settings (0.7.3): a value or "cycle".
    deinterlace: Option<String>,
    aspect: Option<String>,
    zoom: Option<String>,
    quality: Option<String>,
    audio_delay_ms: Option<i64>,
    /// mpv's statistics on the TV.
    info: Option<bool>,
}

async fn video_select(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: VideoSelectReq = body_req(&b)?;
    let others = r.audio.is_some() || r.sub.is_some() || r.chapter.is_some() || r.title.is_some();
    let view = [&r.deinterlace, &r.aspect, &r.zoom, &r.quality].iter().any(|v| v.is_some())
        || r.audio_delay_ms.is_some()
        || r.info.is_some();
    if others || (r.picture.is_none() && !view) {
        app.player.video_select(r.audio, r.sub, r.chapter, r.title).await?;
    }
    if let Some(on) = r.picture {
        app.player.video_picture(on).await?;
    }
    for (what, value) in
        [("deinterlace", &r.deinterlace), ("aspect", &r.aspect), ("zoom", &r.zoom), ("quality", &r.quality)]
    {
        if let Some(v) = value {
            app.player.video_view(what, v).await?;
        }
    }
    if let Some(ms) = r.audio_delay_ms {
        app.player.video_audio_delay(ms).await?;
    }
    if let Some(on) = r.info {
        app.player.video_info(on).await?;
    }
    ok()
}

/// The display modes the TV offers (for the video mode setting).
async fn video_modes(State(app): State<AppState>) -> ApiResult {
    let videos = videos(&app)?;
    let setting = videos.video_mode.lock().unwrap().clone();
    let (connector, modes) = match videos.output().await {
        Some(o) => {
            let mut seen = std::collections::HashSet::new();
            let modes: Vec<Value> = o
                .modes
                .iter()
                .filter(|m| !m.interlaced && seen.insert(m.name()))
                .map(|m| {
                    json!({"name": m.name(), "width": m.width, "height": m.height,
                           "refresh": (m.refresh * 1000.0).round() / 1000.0, "preferred": m.preferred})
                })
                .collect();
            (Some(o.connector), modes)
        }
        None => (None, Vec::new()),
    };
    Ok(Json(json!({"setting": setting, "connector": connector, "modes": modes})))
}

// ---- live TV ----

fn channels(app: &AppState) -> Result<Arc<crate::tv::Channels>, ApiError> {
    app.player
        .videos()
        .and_then(|v| v.channels.clone())
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "no_tv", "live TV is not enabled"))
}

/// The channels, each with what runs now and next (from the guide).
async fn tv_channels(State(app): State<AppState>) -> ApiResult {
    let ch = channels(&app)?;
    let list = blocking(move || ch.list().map_err(internal)).await?;
    let current = app.player.videos().and_then(|v| v.active()).and_then(|a| a.channel.map(|c| c.id));
    let ch = channels(&app)?;
    let last = ch.last();
    let guide = ch.guide.get();
    let at = crate::tv_guide::now();
    let list: Vec<Value> = list
        .into_iter()
        .map(|c| {
            let upcoming = guide.upcoming(c.id, at, 3);
            let mut v = json!(c);
            if !upcoming.is_empty() {
                v["upcoming"] = json!(upcoming);
            }
            v
        })
        .collect();
    Ok(Json(json!({
        "channels": list,
        "current": current,
        "last": last,
        "guide": {"fetched": guide.fetched, "source": guide.source},
    })))
}

#[derive(Deserialize)]
struct GuideQ {
    channel: i64,
    /// Unix seconds; default: 3 hours ago to 8 days ahead.
    from: Option<i64>,
    to: Option<i64>,
}

async fn tv_guide_get(State(app): State<AppState>, Query(q): Query<GuideQ>) -> ApiResult {
    let ch = channels(&app)?;
    let guide = ch.guide.get();
    let at = crate::tv_guide::now();
    let list = guide.programmes(q.channel, q.from.unwrap_or(at - 3 * 3600), q.to.unwrap_or(at + 8 * 86400));
    let small = app.guide_images.on(&ch);
    let list: Vec<Value> = list.iter().map(|p| programme(p, small)).collect();
    Ok(Json(json!({"channel": q.channel, "fetched": guide.fetched, "source": guide.source, "programmes": list})))
}

/// A programme for the apps: with small pictures switched on, also the id of
/// its small one ([`guide_image`]).
fn programme(p: &crate::tv_guide::Programme, small: bool) -> Value {
    let mut v = json!(p);
    if small && let Some(id) = p.image.as_deref().and_then(crate::guide_images::id) {
        v["small_image"] = id.into();
    }
    v
}

/// A small picture of the guide (0.8.52), fetched now if it is not ready.
async fn guide_image(
    State(app): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    use crate::guide_images::ImageError;
    let ch = channels(&app)?;
    if !app.guide_images.on(&ch) {
        return Err(ApiError::not_found());
    }
    let img = blocking(move || {
        app.guide_images.get(&ch.guide.get(), &id).map_err(|e| match e {
            ImageError::NotFound => ApiError::not_found(),
            ImageError::Failed(e) => ApiError::new(StatusCode::BAD_GATEWAY, "download_failed", e),
        })
    })
    .await?;
    Ok(image_response(&headers, img.data, img.modified, "image/jpeg"))
}

/// Longest stretch of [`tv_guide_day`].
const MAX_DAY_S: i64 = 36 * 3600;
/// Characters of a description there.
const DAY_DESC: usize = 400;

#[derive(Deserialize)]
struct GuideDayQ {
    /// Unix seconds; default: now to a day later.
    from: Option<i64>,
    to: Option<i64>,
}

/// The programmes of all visible channels side by side, for a guide like a
/// printed one (0.8.51). Descriptions are cut short; [`tv_guide_get`] has
/// them whole.
async fn tv_guide_day(State(app): State<AppState>, Query(q): Query<GuideDayQ>) -> ApiResult {
    let ch = channels(&app)?;
    let from = q.from.unwrap_or_else(crate::tv_guide::now);
    let to = q.to.unwrap_or(from + 86400).clamp(from, from.saturating_add(MAX_DAY_S));
    let small = app.guide_images.on(&ch);
    blocking(move || {
        let guide = ch.guide.get();
        let list: Vec<Value> = visible(&ch)?
            .into_iter()
            .filter_map(|id| {
                let mut l = guide.programmes(id, from, to);
                for p in &mut l {
                    if let Some(d) = &mut p.desc {
                        shorten(d, DAY_DESC);
                    }
                }
                let l: Vec<Value> = l.iter().map(|p| programme(p, small)).collect();
                (!l.is_empty()).then(|| json!({"channel": id, "programmes": l}))
            })
            .collect();
        Ok(Json(json!({"fetched": guide.fetched, "from": from, "to": to, "until": guide.until(), "channels": list})))
    })
    .await
}

/// `s` cut at a word to `max` characters, with an ellipsis.
fn shorten(s: &mut String, max: usize) {
    if let Some((cut, _)) = s.char_indices().nth(max) {
        let end = s[..cut].rfind(char::is_whitespace).unwrap_or(cut);
        s.truncate(end);
        s.push('…');
    }
}

/// The channels that are not hidden, in list order.
fn visible(ch: &crate::tv::Channels) -> Result<Vec<i64>, ApiError> {
    Ok(ch.list().map_err(internal)?.into_iter().filter(|c| !c.hidden).map(|c| c.id).collect())
}

#[derive(Deserialize)]
struct GuideSearchQ {
    q: String,
    limit: Option<usize>,
}

/// Programmes still to come (or on) by their words, on all visible channels
/// (0.8.51; descriptions since 0.8.52).
async fn tv_guide_search(State(app): State<AppState>, Query(q): Query<GuideSearchQ>) -> ApiResult {
    let ch = channels(&app)?;
    let small = app.guide_images.on(&ch);
    blocking(move || {
        let guide = ch.guide.get();
        let max = q.limit.unwrap_or(100).clamp(1, 500);
        let found = guide.search(&visible(&ch)?, &q.q, crate::tv_guide::now(), max);
        let list: Vec<Value> = found
            .into_iter()
            .map(|h| {
                let mut v = programme(h.programme, small);
                v["channel"] = h.channel.into();
                if h.in_text {
                    v["in_text"] = true.into();
                }
                v
            })
            .collect();
        Ok(Json(json!({"fetched": guide.fetched, "programmes": list})))
    })
    .await
}

/// A guide prepared by an app, as until 0.6.14 (any paired device: it only
/// describes the channels).
async fn tv_guide_put(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let ch = channels(&app)?;
    let up: crate::tv_guide::Upload = serde_json::from_slice(&b).map_err(|e| ApiError::bad(format!("guide: {e}")))?;
    let stats = blocking(move || {
        let known: Vec<i64> = ch.list().map_err(internal)?.iter().map(|c| c.id).collect();
        let g = crate::tv_guide::clean(up, &known, crate::tv_guide::now()).map_err(|e| ApiError::bad(e.to_string()))?;
        ch.guide.put(g).map_err(internal)
    })
    .await?;
    tracing::info!("tv guide: {} programmes for {} channels", stats.programmes, stats.channels);
    app.player.emit(json!({"type": "tv"}));
    Ok(Json(json!(stats)))
}

async fn tv_guide_delete(State(app): State<AppState>, Extension(dev): Extension<Device>) -> ApiResult {
    admin_only(&dev, "only admin devices may remove the guide")?;
    let ch = channels(&app)?;
    blocking(move || ch.guide.clear().map_err(internal)).await?;
    app.player.emit(json!({"type": "tv"}));
    ok()
}

/// Where the guide comes from, its schedule and the last attempt.
#[derive(Deserialize)]
struct GuideMediathekQ {
    id: String,
}

/// A programme's video in the ARD Mediathek (its id from the guide) as an
/// online video, to play like a Mediathek search result (0.8.29).
async fn guide_mediathek(State(app): State<AppState>, Query(q): Query<GuideMediathekQ>) -> ApiResult {
    use crate::net::NetError;
    if app.player.online().is_none() {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "no_online_video",
            "online videos are switched off on the player ([online_video] enabled = false)",
        ));
    }
    if !crate::ard_guide::valid_id(&q.id) {
        return Err(ApiError::bad("not a Mediathek programme"));
    }
    let net = app.net.clone();
    let accessible = app.player.cfg_audio_description();
    let item = blocking(move || {
        crate::ard_guide::video(&net, &q.id, accessible).map_err(|e| match e {
            NetError::Disabled => downloads_off(),
            NetError::NotFound => ApiError::new(StatusCode::NOT_FOUND, "not_found", "no longer in the Mediathek"),
            e => ApiError::new(StatusCode::BAD_GATEWAY, "download_failed", e.to_string()),
        })
    })
    .await?;
    Ok(Json(json!(item)))
}

/// Where the guide comes from and how that went, and how many pictures are
/// still to be made ready (`images_left`).
fn guide_status(app: &AppState, ch: &crate::tv::Channels) -> Value {
    let mut v = crate::tv_guide_update::status(ch, app.net.enabled());
    v["images_left"] = if app.guide_images.on(ch) { app.guide_images.left() } else { 0 }.into();
    v
}

async fn guide_source_get(State(app): State<AppState>) -> ApiResult {
    let ch = channels(&app)?;
    Ok(Json(guide_status(&app, &ch)))
}

async fn guide_source_put_api(State(app): State<AppState>, Extension(dev): Extension<Device>, b: Bytes) -> ApiResult {
    admin_only(&dev, "only admin devices may change where the guide comes from")?;
    guide_source_put(State(app), b).await
}

/// Set the guide's address and schedule (`{"url", "auto", "every_hours",
/// "ard", "dvb", "small_images", "small_images_channels"}`, each optional).
async fn guide_source_put(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let c: crate::tv_guide_update::Change = body_req(&b)?;
    let ch = channels(&app)?;
    let old = ch.source.get().0;
    let src = old.changed(c).map_err(ApiError::bad)?;
    let small = src.small_images != old.small_images;
    let ahead = small || src.small_images_channels != old.small_images_channels;
    let c2 = ch.clone();
    blocking(move || c2.source.set(src).map_err(internal)).await?;
    if ahead {
        app.guide_images.wake.notify_one();
    }
    if small {
        // The programmes now name small pictures, or no longer do.
        app.player.emit(json!({"type": "tv"}));
    }
    app.player.emit(json!({"type": "tv_guide", "running": ch.source.running()}));
    Ok(Json(guide_status(&app, &ch)))
}

async fn guide_update_api(State(app): State<AppState>, Extension(dev): Extension<Device>) -> ApiResult {
    admin_only(&dev, "only admin devices may update the guide")?;
    guide_update(State(app)).await
}

/// What the cable signal of a channel's transponder carries of the guide
/// (`prmpctl live-tv guide dvb CHANNEL`; up to about a minute and a
/// quarter): to see whether the box passes it on.
async fn guide_dvb_test(State(app): State<AppState>, Query(q): Query<DvbTestQ>) -> ApiResult {
    let ch = channels(&app)?;
    let id = q.channel;
    let rec = app.player.videos().and_then(|v| v.recorder.clone());
    blocking(move || {
        let fail = |e: String| ApiError::new(StatusCode::BAD_GATEWAY, "dvb_failed", e);
        // Live TV does not matter here: whoever asks may want to see
        // whether it stands still meanwhile.
        if crate::dvb_guide::busy(rec, || false)().is_some() {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "busy",
                "a recording runs or is due soon; try again after it",
            ));
        }
        let all = ch.list().map_err(internal)?;
        let c = all
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "not_found", "no such channel"))?;
        crate::dvb_guide::test(c, &all, &ch.tuner).map(Json).map_err(fail)
    })
    .await
}

#[derive(Deserialize)]
struct DvbTestQ {
    channel: i64,
}

/// Fetch the guide now; it goes on in the background (see the status's
/// `running` and `last`, and the `tv_guide` events).
async fn guide_update(State(app): State<AppState>) -> ApiResult {
    use crate::tv_guide_update::StartError;
    let ch = channels(&app)?;
    let p = app.player.clone();
    let emit: crate::tv_guide_update::Emit = Arc::new(move |v| p.emit(v));
    let busy = app.player.guide_busy();
    match crate::tv_guide_update::start(&ch, &app.net, &emit, &busy) {
        Ok(_) => Ok(Json(guide_status(&app, &ch))),
        Err(e @ StartError::NoSource) => Err(ApiError::new(StatusCode::CONFLICT, "no_source", e.to_string())),
        Err(e @ StartError::Busy) => Err(ApiError::new(StatusCode::CONFLICT, "busy", e.to_string())),
        Err(e @ StartError::Net(_)) => {
            Err(ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "downloads_off", e.to_string()))
        }
    }
}

impl From<crate::tv::ListError> for ApiError {
    fn from(e: crate::tv::ListError) -> Self {
        match e {
            crate::tv::ListError::Bad(m) => ApiError::bad(m),
            crate::tv::ListError::NotFound => ApiError::not_found(),
            e @ crate::tv::ListError::Db(_) => internal(e),
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct ImportQuery {
    mode: crate::tv::ImportMode,
    /// The playlist's address (http or https): the player downloads it
    /// (as with the TV guide) instead of taking the request body.
    url: Option<String>,
}

/// Take an M3U playlist's channels: as the list (`mode=replace`, the
/// default) or added to its end (`mode=add`: those not in it yet). The
/// playlist is the body, or with `url=` downloaded by the player (503
/// `downloads_off`, 502 `download_failed`).
async fn tv_import(State(app): State<AppState>, _: ListAdmin, Query(q): Query<ImportQuery>, b: Bytes) -> ApiResult {
    let ch = channels(&app)?;
    let text = match q.url {
        Some(url) => {
            let lower = url.to_ascii_lowercase();
            if !lower.starts_with("http://") && !lower.starts_with("https://") {
                return Err(ApiError::bad("the playlist's address must start with http:// or https://"));
            }
            if !app.net.enabled() {
                return Err(downloads_off());
            }
            let net = app.net.clone();
            let body = blocking(move || {
                net.get(&url, crate::tv::MAX_PLAYLIST_BYTES as u64).map_err(|e| match e {
                    crate::net::NetError::Disabled => downloads_off(),
                    crate::net::NetError::NotFound => ApiError::new(
                        StatusCode::BAD_GATEWAY,
                        "download_failed",
                        "no playlist at this address (HTTP 404)",
                    ),
                    e => ApiError::new(StatusCode::BAD_GATEWAY, "download_failed", e.to_string()),
                })
            })
            .await?;
            String::from_utf8_lossy(&body).into_owned()
        }
        None => String::from_utf8_lossy(&b).into_owned(),
    };
    let stats = blocking(move || {
        let (entries, skipped) = crate::tv::parse_m3u(&text);
        if entries.is_empty() {
            return Err(ApiError::bad("no channels found (an M3U playlist with udp, rtp, rtsp or http(s) streams)"));
        }
        ch.import(&entries, skipped, q.mode).map_err(internal)
    })
    .await?;
    tracing::info!("TV: {} channels imported ({:?}), {} new", stats.channels, q.mode, stats.added);
    app.player.emit(json!({"type": "tv"}));
    Ok(Json(json!(stats)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChannelAdd {
    name: String,
    url: String,
    #[serde(default)]
    logo: Option<String>,
    #[serde(default)]
    group: Option<String>,
    #[serde(default)]
    epg_id: Option<String>,
    /// List place (from 0); none: at the end.
    #[serde(default)]
    index: Option<usize>,
}

/// Add one channel (a stream address given by hand).
async fn tv_channel_add(State(app): State<AppState>, _: ListAdmin, b: Bytes) -> ApiResult {
    let r: ChannelAdd = body_req(&b)?;
    let ch = channels(&app)?;
    let c = blocking(move || {
        let e = crate::tv::entry(&r.name, &r.url, r.logo.as_deref(), r.group.as_deref(), r.epg_id.as_deref())?;
        let id = ch.add(&e, r.index)?;
        ch.get(id).map_err(internal)
    })
    .await?;
    app.player.emit(json!({"type": "tv"}));
    Ok(Json(json!({"channel": c})))
}

/// Change a channel: name, stream address, logo, group, guide id, hidden.
async fn tv_channel_put(State(app): State<AppState>, _: ListAdmin, Path(id): Path<i64>, b: Bytes) -> ApiResult {
    let r: crate::tv::Edit = body_req(&b)?;
    let ch = channels(&app)?;
    blocking(move || Ok(ch.edit(id, r)?)).await?;
    app.player.emit(json!({"type": "tv"}));
    ok()
}

async fn tv_channel_delete(State(app): State<AppState>, _: ListAdmin, Path(id): Path<i64>) -> ApiResult {
    let ch = channels(&app)?;
    if !blocking(move || ch.remove(id).map_err(internal)).await? {
        return Err(ApiError::not_found());
    }
    app.player.emit(json!({"type": "tv"}));
    ok()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChannelMove {
    /// The new list place (from 0, counted without the channel).
    to: usize,
}

async fn tv_channel_move(State(app): State<AppState>, _: ListAdmin, Path(id): Path<i64>, b: Bytes) -> ApiResult {
    let r: ChannelMove = body_req(&b)?;
    let ch = channels(&app)?;
    blocking(move || Ok(ch.move_to(id, r.to)?)).await?;
    app.player.emit(json!({"type": "tv"}));
    ok()
}

/// The channels the guide describes (as read at its last update), each
/// with the player's channels it is paired with now: by their guide id,
/// else by name. To choose a guide channel for a channel.
async fn tv_guide_channels(State(app): State<AppState>, _: ListAdmin) -> ApiResult {
    let ch = channels(&app)?;
    let list = {
        let ch = ch.clone();
        blocking(move || ch.list().map_err(internal)).await?
    };
    let guide = ch.guide.get();
    let paired = crate::xmltv::Matcher::new(&list).pair_all(&guide.guide_channels);
    let out: Vec<Value> = guide
        .guide_channels
        .iter()
        .map(|g| json!({"id": g.id, "names": g.names, "paired": paired.get(&g.id).cloned().unwrap_or_default()}))
        .collect();
    Ok(Json(json!({"channels": out, "fetched": guide.fetched, "source": guide.source})))
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct TvPlayReq {
    /// A channel id; or its `number`; or a `step` up (1) or down (-1);
    /// or `previous`; none of them: the channel watched last.
    channel: Option<i64>,
    number: Option<u32>,
    step: Option<i32>,
    /// The channel watched before the one playing (0.8.33).
    previous: bool,
    force: bool,
}

async fn tv_play(State(app): State<AppState>, b: Bytes) -> ApiResult {
    use crate::player::tv_ctl::Pick;
    let r: TvPlayReq = body(&b)?;
    channels(&app)?;
    let pick = match (r.channel, r.number, r.step, r.previous) {
        (Some(id), None, None, false) => Pick::Id(id),
        (None, Some(n), None, false) => Pick::Number(n),
        (None, None, Some(s), false) if s != 0 => Pick::Step(s.signum()),
        (None, None, None, true) => Pick::Previous,
        (None, None, None, false) => Pick::Last,
        _ => return Err(ApiError::bad("give one of channel, number, step or previous")),
    };
    app.player.tv_play(pick, r.force).await?;
    Ok(Json(app.player.status()))
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct ScreenGuideReq {
    /// open, close, toggle (also without a body), or a key: up, down,
    /// page_up, page_down, left, right, ok, back, info, evening, day_back,
    /// day_forward, channel, record.
    #[serde(default)]
    key: String,
    /// Which guide open and toggle mean (0.8.53).
    #[serde(default)]
    view: GuideView,
}

/// The guides on the TV: the list, or the illustrated one.
#[derive(Deserialize, Default, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
enum GuideView {
    #[default]
    List,
    Illustrated,
}

/// The guide on the TV screen, as from the remote: open it, close it or
/// press one of its keys. Answers whether it is open now.
async fn tv_screen_guide(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: ScreenGuideReq = body(&b)?;
    channels(&app)?;
    let p = &app.player;
    match (r.key.as_str(), r.view) {
        ("open", GuideView::List) => p.screen_guide_show(None).await?,
        ("open", GuideView::Illustrated) if p.guide_page_open() => {}
        ("open", GuideView::Illustrated) => p.guide_page_show(None, None, true).await?,
        ("close", _) => {
            p.screen_guide_close().await;
            p.guide_page_hide();
        }
        ("toggle" | "", GuideView::List) => p.screen_guide_toggle().await?,
        ("toggle" | "", GuideView::Illustrated) => p.guide_page_toggle().await?,
        (k, _) => {
            let key = crate::screen_guide::Key::parse(k).ok_or_else(|| {
                ApiError::bad(
                    "key must be open, close, toggle, up, down, page_up, page_down, left, right, ok, back, info, evening, day_back, day_forward, channel or record",
                )
            })?;
            // With both closed this does nothing, as the remote's key.
            if p.guide_page_open() {
                p.guide_page_key(key).await?;
            } else {
                p.screen_guide_key(key).await?;
            }
        }
    }
    let view = match () {
        _ if p.guide_page_open() => Some("illustrated"),
        _ if p.screen_guide_open() => Some("list"),
        _ => None,
    };
    Ok(Json(json!({"open": view.is_some(), "view": view})))
}

// ---- information pages ----

fn info_of(app: &AppState) -> Result<&Arc<crate::info::Info>, ApiError> {
    app.player.info().ok_or_else(|| {
        ApiError::new(StatusCode::NOT_FOUND, "no_info_pages", "information pages are switched off on the player")
    })
}

fn info_settings(app: &AppState, info: &crate::info::Info) -> Value {
    let s = info.settings();
    json!({
        "pages": s.pages,
        "close_after": s.close_after,
        "fuel_key": info.has_fuel_key(),
        "shown": app.player.info_shown(),
        "max_pages": prmp_info::page::MAX_PAGES,
        "max_items": prmp_info::page::MAX_ITEMS,
    })
}

/// The pages as they are set up; of the key for the fuel prices only
/// whether there is one.
async fn info_get(State(app): State<AppState>) -> ApiResult {
    Ok(Json(info_settings(&app, info_of(&app)?)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InfoReq {
    pages: Option<Vec<prmp_info::page::Page>>,
    close_after: Option<u32>,
    /// Tankerkönig's key; "" removes it.
    fuel_key: Option<String>,
}

/// Change the pages (admin devices only); what is left out stays.
async fn info_put(State(app): State<AppState>, IsAdmin(admin): IsAdmin, b: Bytes) -> ApiResult {
    let info = info_of(&app)?.clone();
    if !admin {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "forbidden",
            "only admin devices may change the information pages",
        ));
    }
    let r: InfoReq = body_req(&b)?;
    let i = info.clone();
    blocking(move || {
        if let Some(k) = &r.fuel_key {
            i.set_fuel_key(k).map_err(ApiError::bad)?;
        }
        if r.pages.is_some() || r.close_after.is_some() {
            let mut s = (*i.settings()).clone();
            s.pages = r.pages.unwrap_or(s.pages);
            s.close_after = r.close_after.unwrap_or(s.close_after);
            i.set(s).map_err(ApiError::bad)?;
        }
        Ok(())
    })
    .await?;
    app.player.emit(json!({"type": "info_pages"}));
    Ok(Json(info_settings(&app, &info)))
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct InfoShowReq {
    /// From 0; the first if left out.
    #[serde(default)]
    page: usize,
    /// One item in full, and one of its views.
    item: Option<usize>,
    view: Option<usize>,
    #[serde(default)]
    step: usize,
    #[serde(default)]
    force: bool,
}

/// Show a page on the TV.
async fn info_show(State(app): State<AppState>, b: Bytes) -> ApiResult {
    info_of(&app)?;
    let r: InfoShowReq = body(&b)?;
    app.player.info_show(r.page, r.item.map(|i| (i, r.view, r.step)), r.force).await?;
    Ok(Json(app.player.status()))
}

async fn info_hide(State(app): State<AppState>) -> ApiResult {
    info_of(&app)?;
    app.player.info_hide();
    Ok(Json(app.player.status()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InfoKeyReq {
    key: String,
}

/// A key of a remote control for the page on the TV.
async fn info_key(State(app): State<AppState>, b: Bytes) -> ApiResult {
    use prmp_info::page::Key;
    info_of(&app)?;
    let r: InfoKeyReq = body_req(&b)?;
    let key = match r.key.as_str() {
        "up" => Key::Up,
        "down" => Key::Down,
        "left" => Key::Left,
        "right" => Key::Right,
        "ok" => Key::Ok,
        "back" => Key::Back,
        "next" => Key::Next,
        "previous" => Key::Previous,
        k => {
            return Err(ApiError::bad(format!("no key {k} (up, down, left, right, ok, back, next, previous)")));
        }
    };
    app.player.info_key(key);
    Ok(Json(app.player.status()))
}

/// Which part of the pages is asked for, for the app's own view of them.
#[derive(Deserialize, Default)]
struct InfoQ {
    #[serde(default)]
    page: usize,
    item: Option<usize>,
    view: Option<usize>,
    #[serde(default)]
    step: usize,
    /// "de" or "en"; the TV's language if left out.
    lang: Option<String>,
    width: Option<u32>,
    /// Wait this long for data not known yet (ms, at most 15 s).
    wait: Option<u64>,
}

/// The pages, a place on them and the language that a request means.
type InfoWhat = (Arc<crate::info::Settings>, prmp_info::page::Page, prmp_info::page::Spot, prmp_info::Lang);

fn info_what(app: &AppState, q: &InfoQ) -> Result<InfoWhat, ApiError> {
    use prmp_info::page::{Spot, first_view};
    let s = info_of(app)?.settings();
    let page = s.pages.get(q.page).ok_or_else(ApiError::not_found)?.clone();
    let mut spot = Spot::page(q.page, &s.pages);
    if let Some(i) = q.item {
        let item = page.items.get(i).ok_or_else(ApiError::not_found)?;
        (spot.open, spot.view) = (Some(i), first_view(item));
    }
    if spot.open.is_some() {
        spot.view = q.view.unwrap_or(spot.view);
        spot.step = q.step;
    }
    let lang = match q.lang.as_deref() {
        Some("de") => prmp_info::Lang::De,
        Some(_) => prmp_info::Lang::En,
        None => app.player.info_language(),
    };
    Ok((s, page, spot, lang))
}

/// How long the picture of a page waits for data by default (ms).
const INFO_WAIT: u64 = 8000;

/// What an app needs to move through a page by itself: where the items
/// are in its picture, and the views of the one in full.
async fn info_views(State(app): State<AppState>, Query(q): Query<InfoQ>) -> ApiResult {
    use prmp_info::page::{steps, views};
    let (_, page, spot, lang) = info_what(&app, &q)?;
    let wait = Duration::from_millis(q.wait.unwrap_or(INFO_WAIT).min(15_000));
    let data = info_of(&app)?.data_soon(&page, &spot, wait).await;
    let tiles: Vec<_> = prmp_info::view::places(page.items.len())
        .iter()
        .map(|r| [r.x / 1920.0, r.y / 1080.0, r.w / 1920.0, r.h / 1080.0].map(|f| (f as f64 * 1e4).round() / 1e4))
        .collect();
    let of = spot.open.and_then(|i| Some((page.items.get(i)?, data.get(i)?)));
    let names = of.map(|(i, d)| views(i, d, lang)).unwrap_or_default();
    let steps: Vec<usize> = of.map(|(i, d)| (0..names.len()).map(|v| steps(i, d, v)).collect()).unwrap_or_default();
    Ok(Json(json!({"tiles": tiles, "item": spot.open, "view": spot.view, "views": names, "steps": steps})))
}

/// A page (or one item of it) as a PNG picture.
async fn info_image(State(app): State<AppState>, Query(q): Query<InfoQ>) -> Result<Response, ApiError> {
    let (settings, page, mut spot, lang) = info_what(&app, &q)?;
    let wait = Duration::from_millis(q.wait.unwrap_or(INFO_WAIT).min(15_000));
    let data = info_of(&app)?.data_soon(&page, &spot, wait).await;
    let width = q.width.unwrap_or(1920).clamp(320, 3840);
    let png = tokio::task::spawn_blocking(move || {
        spot.settle(&settings.pages, &data, lang);
        let to = prmp_info::view::Target { width, height: width * 9 / 16, over: false, keys: false };
        crate::player::info_ctl::draw(&settings.pages, &spot, &data, lang, to).still().png()
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", e.to_string()))?;
    Ok(([(header::CONTENT_TYPE, "image/png")], png).into_response())
}

#[derive(Deserialize)]
struct InfoPlacesQ {
    q: String,
    lang: Option<String>,
}

fn info_download(e: crate::net::NetError) -> ApiError {
    ApiError::new(StatusCode::BAD_GATEWAY, "download_failed", e.to_string())
}

/// Places by name or postal code, for the pages' settings.
async fn info_places(State(app): State<AppState>, Query(q): Query<InfoPlacesQ>) -> ApiResult {
    let info = info_of(&app)?.clone();
    let lang = if q.lang.as_deref() == Some("de") { "de" } else { "en" };
    let places = blocking(move || info.places(&q.q, lang).map_err(info_download)).await?;
    Ok(Json(json!({"places": places})))
}

/// The football leagues there are.
async fn info_leagues(State(app): State<AppState>) -> ApiResult {
    let info = info_of(&app)?.clone();
    let leagues = blocking(move || info.known_leagues().map_err(info_download)).await?;
    Ok(Json(json!({"leagues": *leagues})))
}

/// The teams of a football league, by name.
async fn info_teams(State(app): State<AppState>, Path(key): Path<String>) -> ApiResult {
    let info = info_of(&app)?.clone();
    let teams = blocking(move || info.teams(&key).map_err(info_download)).await?;
    Ok(Json(json!({"teams": teams.ok_or_else(ApiError::not_found)?})))
}

// ---- teletext ----

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct TtxQ {
    /// The channel (default: the one playing).
    channel: Option<i64>,
    sub: Option<u16>,
}

/// A channel's teletext (started if need be): its source, state, the pages
/// there are and what the TV shows.
async fn tv_teletext(State(app): State<AppState>, Query(q): Query<TtxQ>) -> ApiResult {
    channels(&app)?;
    let s = app.player.teletext_session(q.channel)?;
    let mut v = s.json();
    v["shown"] = app.player.teletext_shown();
    Ok(Json(v))
}

/// A page: 25 rows of 40 cells (`text`, and per cell one hex digit each of
/// `fg`, `bg` and `flags`), its subpages and links; `found: false` while
/// it is looked for (the header row still comes).
async fn tv_teletext_page(State(app): State<AppState>, Path(n): Path<u16>, Query(q): Query<TtxQ>) -> ApiResult {
    channels(&app)?;
    let (s, view) = app.player.teletext_page(q.channel, n, q.sub).await?;
    let (state, message) = s.state();
    let mut v = view.json();
    v["channel"] = json!(s.channel);
    v["source"] = json!(s.source);
    v["state"] = json!(state);
    v["message"] = json!(message);
    Ok(Json(v))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TtxStepQ {
    channel: Option<i64>,
    from: u16,
    /// up or down.
    dir: String,
}

/// The page after or before `from` that there is (`page`: null if none).
async fn tv_teletext_step(State(app): State<AppState>, Query(q): Query<TtxStepQ>) -> ApiResult {
    channels(&app)?;
    let up = match q.dir.as_str() {
        "up" => true,
        "down" => false,
        _ => return Err(ApiError::bad("dir must be up or down")),
    };
    Ok(Json(json!({"page": app.player.teletext_step(q.channel, q.from, up).await?})))
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct TtxShowReq {
    page: Option<u16>,
    sub: Option<u16>,
    /// page (on black) or mix (over the picture).
    mode: Option<crate::teletext::draw::Mode>,
}

/// Show a page on the TV over the channel playing.
async fn tv_teletext_show(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: TtxShowReq = body(&b)?;
    channels(&app)?;
    app.player.teletext_show(r.page, r.sub, r.mode).await?;
    Ok(Json(json!({"shown": app.player.teletext_shown()})))
}

/// Close the page on the TV.
async fn tv_teletext_hide(State(app): State<AppState>) -> ApiResult {
    channels(&app)?;
    app.player.teletext_hide().await;
    Ok(Json(json!({"shown": null})))
}

// ---- recordings ----

fn recorder(app: &AppState) -> Result<Arc<crate::recordings::Recorder>, ApiError> {
    app.player
        .videos()
        .and_then(|v| v.recorder.clone())
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "no_recordings", "recording is not enabled"))
}

/// The recordings, newest first, and the space they take.
async fn rec_list(State(app): State<AppState>) -> ApiResult {
    let rec = recorder(&app)?;
    let playing = app.player.videos().and_then(|v| v.active()).and_then(|a| a.recording);
    blocking(move || {
        let list = rec.list().map_err(internal)?;
        Ok(Json(json!({"recordings": list, "space": rec.space(), "playing": playing})))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RecAddReq {
    channel: i64,
    /// Unix seconds; the configured extra minutes are added.
    start: i64,
    stop: i64,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    desc: Option<String>,
}

/// Plan a recording (or start one now: a start in the past).
async fn rec_add(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: RecAddReq = body_req(&b)?;
    let rec = recorder(&app)?;
    let added = blocking(move || {
        rec.add(r.channel, r.start, r.stop, r.title, r.desc).map_err(|e| ApiError::bad(e.to_string()))
    })
    .await?;
    Ok(Json(json!(added)))
}

/// End a running recording (it is kept), or cancel a planned one.
async fn rec_stop(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let rec = recorder(&app)?;
    blocking(move || {
        rec.get(id).map_err(internal)?.ok_or_else(ApiError::not_found)?;
        rec.stop(id).map_err(internal)
    })
    .await?;
    ok()
}

/// Delete a recording and its file.
async fn rec_delete(State(app): State<AppState>, By(by): By, Path(id): Path<i64>) -> ApiResult {
    if app.player.videos().and_then(|v| v.active()).and_then(|a| a.recording) == Some(id) {
        app.player.stop(&by).await;
    }
    let rec = recorder(&app)?;
    let r = rec.clone();
    if blocking(move || r.get(id).map_err(internal)).await?.is_some_and(|r| r.state == "recording") {
        return Err(ApiError::new(StatusCode::CONFLICT, "recording", "the recording is still running: stop it first"));
    }
    match blocking(move || rec.delete(id).map_err(internal)).await? {
        true => ok(),
        false => Err(ApiError::not_found()),
    }
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct RecPlayReq {
    /// From where it was left (default) or from the start.
    resume: Option<bool>,
    force: bool,
}

async fn rec_play(State(app): State<AppState>, Path(id): Path<i64>, b: Bytes) -> ApiResult {
    let r: RecPlayReq = body(&b)?;
    recorder(&app)?;
    app.player.recording_play(id, r.resume.unwrap_or(true), r.force).await?;
    Ok(Json(app.player.status()))
}

// ---- online videos ----

fn online(app: &AppState) -> Result<Arc<crate::online::Online>, ApiError> {
    app.player
        .online()
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "no_online_video", "online videos are not enabled"))
}

impl From<crate::online::OnlineError> for ApiError {
    fn from(e: crate::online::OnlineError) -> Self {
        use crate::online::OnlineError as E;
        match e {
            E::Spawn(_) => Self::new(StatusCode::SERVICE_UNAVAILABLE, "online_unavailable", e.to_string()),
            E::Timeout => Self::new(StatusCode::GATEWAY_TIMEOUT, "online_timeout", e.to_string()),
            E::Failed(m) => Self::new(StatusCode::BAD_GATEWAY, "online_error", m),
            E::Bad(m) => Self::bad(m),
        }
    }
}

impl From<crate::online::EditError> for ApiError {
    fn from(e: crate::online::EditError) -> Self {
        use crate::online::EditError as E;
        match e {
            E::NotFound => Self::not_found(),
            E::Conflict(_) => Self::new(StatusCode::PRECONDITION_FAILED, "version_conflict", e.to_string()),
            E::Bad(m) => Self::bad(m),
            E::Db(e) => internal(e),
        }
    }
}

fn online_changed(app: &AppState, what: &str, playlist: Option<i64>) {
    app.player.emit(json!({"type": "online", "what": what, "playlist": playlist}));
}

#[derive(Deserialize)]
struct OnlineSearchQ {
    q: String,
    limit: Option<u32>,
    /// `video` (default) or `playlist`.
    #[serde(default)]
    kind: crate::online::Kind,
    /// `youtube` (default) or `mediathek` (0.8.25).
    #[serde(default)]
    source: Option<String>,
}

impl From<crate::mediathek::MediathekError> for ApiError {
    fn from(e: crate::mediathek::MediathekError) -> Self {
        use crate::mediathek::MediathekError as E;
        match e {
            E::Bad(m) => Self::bad(m),
            E::Failed(_) => Self::new(StatusCode::BAD_GATEWAY, "online_error", e.to_string()),
        }
    }
}

fn mediathek(o: &crate::online::Online) -> Result<Arc<crate::mediathek::Mediathek>, ApiError> {
    o.mediathek.clone().ok_or_else(|| {
        ApiError::new(
            StatusCode::NOT_FOUND,
            "no_mediathek",
            "the Mediathek search is switched off on the player ([online_video] mediathek = false)",
        )
    })
}

/// Search videos or playlists (YouTube, through yt-dlp), or the
/// Mediatheken (`source=mediathek`, through MediathekViewWeb).
async fn online_search(State(app): State<AppState>, Query(q): Query<OnlineSearchQ>) -> ApiResult {
    let o = online(&app)?;
    let n = q.limit.unwrap_or(o.cfg.search_results).clamp(1, 50);
    match q.source.as_deref().unwrap_or("youtube") {
        "youtube" => {
            let results = o.ytdlp.search(&q.q, n, q.kind).await?;
            let results = blocking(move || Ok(o.store.with_resume(results))).await?;
            Ok(Json(json!({"query": q.q.trim(), "kind": q.kind, "source": "youtube", "results": results})))
        }
        "mediathek" => {
            let m = mediathek(&o)?;
            let text = q.q.clone();
            let results = blocking(move || {
                let r = m.search(&text, n as usize)?;
                Ok(o.store.with_resume(r))
            })
            .await?;
            Ok(Json(json!({"query": q.q.trim(), "kind": "video", "source": "mediathek", "results": results})))
        }
        other => Err(ApiError::bad(format!("source must be youtube or mediathek, not {other:?}"))),
    }
}

#[derive(Deserialize)]
struct OnlinePictureQ {
    page: String,
}

/// The picture of a Mediathek programme, found on its page (0.8.25).
async fn online_picture(State(app): State<AppState>, Query(q): Query<OnlinePictureQ>) -> Response {
    let found = online(&app).and_then(|o| mediathek(&o));
    let m = match found {
        Ok(m) => m,
        Err(e) => return e.into_response(),
    };
    match blocking(move || Ok(m.picture(&q.page)?)).await {
        Ok(Some(p)) => {
            ([(header::CONTENT_TYPE, p.mime), (header::CACHE_CONTROL, "private, max-age=86400".to_string())], p.bytes)
                .into_response()
        }
        Ok(None) => ApiError::not_found().into_response(),
        // A page or picture that did not load: none for now (asked again
        // next time).
        Err(e) => {
            tracing::debug!("mediathek: no picture: {}", e.2);
            ApiError::not_found().into_response()
        }
    }
}

#[derive(Deserialize)]
struct OnlineUrlQ {
    url: String,
}

/// What an address is: a video, or a playlist with its videos.
async fn online_resolve(State(app): State<AppState>, Query(q): Query<OnlineUrlQ>) -> ApiResult {
    let o = online(&app)?;
    let mut r = o.ytdlp.resolve(q.url.trim()).await?;
    let r = blocking(move || {
        r.entries = o.store.with_resume(std::mem::take(&mut r.entries));
        Ok(r)
    })
    .await?;
    Ok(Json(json!(r)))
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct OnlinePlayReq {
    /// A video as listed (search, favourites, history); an online
    /// playlist (`kind: playlist`) plays its videos.
    item: Option<crate::online::Item>,
    /// An address only: yt-dlp says what it is first.
    url: Option<String>,
    /// One of our playlists, from `index`.
    playlist: Option<i64>,
    /// A list from the app (search results, …), from `index`.
    entries: Option<Vec<crate::online::Item>>,
    /// The entries are an online playlist's videos (looked up by the
    /// app): they follow each other like a playlist's (0.8.18). Search
    /// results, favourites and the history do not.
    is_playlist: bool,
    index: usize,
    /// The list's name.
    name: Option<String>,
    /// From where it was left (default) or from the start.
    resume: Option<bool>,
    force: bool,
}

/// Play a video, a list of them or one of our playlists on the TV.
async fn online_play(State(app): State<AppState>, b: Bytes) -> ApiResult {
    use crate::online::{Item, Kind};
    use crate::player::online_ctl::OnlineNow;
    let r: OnlinePlayReq = body_req(&b)?;
    let o = online(&app)?;
    let list = |items: Vec<Item>, index: usize, name: Option<String>, playlist: Option<i64>, is_playlist: bool| {
        let items: Vec<Item> = items.into_iter().filter_map(Item::clean).take(crate::online::MAX_ENTRIES).collect();
        if items.is_empty() {
            return Err(ApiError::bad("nothing to play (http(s) addresses only)"));
        }
        let index = index.min(items.len() - 1);
        Ok(OnlineNow { items: Arc::new(items), index, name, playlist, is_playlist })
    };
    let resolve = |url: String| {
        let o = o.clone();
        async move {
            let res = o.ytdlp.resolve(url.trim()).await?;
            if res.item.kind == Kind::Playlist {
                let name = Some(res.item.title.clone());
                list(res.entries, res.start, name, None, true)
            } else {
                Ok(OnlineNow::single(res.item))
            }
        }
    };
    let now = match (r.item, r.url, r.playlist, r.entries) {
        (Some(i), None, None, None) if i.kind == Kind::Playlist => resolve(i.url).await?,
        (Some(i), None, None, None) => {
            OnlineNow::single(i.clean().ok_or_else(|| ApiError::bad("an http(s) address is needed"))?)
        }
        (None, Some(url), None, None) => resolve(url).await?,
        (None, None, Some(id), None) => {
            let store = o.clone();
            let (info, entries) =
                blocking(move || store.store.playlist(id).map_err(internal)?.ok_or_else(ApiError::not_found)).await?;
            list(entries, r.index, Some(info.name), Some(id), true)?
        }
        (None, None, None, Some(entries)) => list(entries, r.index, r.name, None, r.is_playlist)?,
        _ => return Err(ApiError::bad("give one of item, url, playlist or entries")),
    };
    app.player.online_play(now, r.resume.unwrap_or(true), r.force).await?;
    Ok(Json(app.player.status()))
}

async fn online_favorites(State(app): State<AppState>) -> ApiResult {
    let o = online(&app)?;
    blocking(move || Ok(Json(json!({"favorites": o.store.favorites().map_err(internal)?})))).await
}

/// Add a favourite (a video or an online playlist); one already there is updated.
async fn online_favorite_add(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let item: crate::online::Item = body_req(&b)?;
    let o = online(&app)?;
    let f = blocking(move || Ok(o.store.add_favorite(item)?)).await?;
    online_changed(&app, "favorites", None);
    Ok(Json(json!(f)))
}

async fn online_favorite_delete(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let o = online(&app)?;
    if !blocking(move || o.store.remove_favorite(id).map_err(internal)).await? {
        return Err(ApiError::not_found());
    }
    online_changed(&app, "favorites", None);
    ok()
}

async fn online_playlists(State(app): State<AppState>) -> ApiResult {
    let o = online(&app)?;
    blocking(move || Ok(Json(json!({"playlists": o.store.playlists().map_err(internal)?})))).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OnlinePlaylistReq {
    /// Needed unless `source` is given (then its title by default).
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    entries: Vec<crate::online::Item>,
    /// An online playlist's address: its videos are fetched (instead of
    /// `entries`), and the playlist can be updated from there later.
    #[serde(default)]
    source: Option<String>,
}

/// A new playlist: empty, of the entries given, or a copy of an online
/// playlist (`source`).
async fn online_playlist_create(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: OnlinePlaylistReq = body_req(&b)?;
    let o = online(&app)?;
    let (name, entries, source) = match r.source {
        Some(url) => {
            if !r.entries.is_empty() {
                return Err(ApiError::bad("give entries or a source, not both"));
            }
            let url = url.trim().to_string();
            let (item, videos) = o.ytdlp.playlist(&url).await?;
            (r.name.filter(|n| !n.trim().is_empty()).unwrap_or(item.title), videos, Some(url))
        }
        None => (r.name.ok_or_else(|| ApiError::bad("a name is needed"))?, r.entries, None),
    };
    let p = blocking(move || Ok(o.store.create_playlist(&name, entries, source.as_deref())?)).await?;
    online_changed(&app, "playlists", Some(p.id));
    Ok(Json(json!(p)))
}

/// Fetch a playlist taken from an online one anew: its entries become the
/// online playlist's videos as they are now (the name stays).
async fn online_playlist_update(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let o = online(&app)?;
    let store = o.clone();
    let source = blocking(move || Ok(store.store.source(id)?))
        .await?
        .ok_or_else(|| ApiError::bad("this playlist was not taken from an online playlist"))?;
    let (_, videos) = o.ytdlp.playlist(&source).await?;
    let p = blocking(move || Ok(o.store.replace_entries(id, videos)?)).await?;
    online_changed(&app, "playlists", Some(id));
    Ok(Json(json!(p)))
}

async fn online_playlist(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let o = online(&app)?;
    let (p, entries) =
        blocking(move || o.store.playlist(id).map_err(internal)?.ok_or_else(ApiError::not_found)).await?;
    Ok(Json(json!({"playlist": p, "entries": entries})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OnlineRenameReq {
    name: String,
}

async fn online_playlist_rename(State(app): State<AppState>, Path(id): Path<i64>, b: Bytes) -> ApiResult {
    let r: OnlineRenameReq = body_req(&b)?;
    let o = online(&app)?;
    let p = blocking(move || Ok(o.store.rename_playlist(id, &r.name)?)).await?;
    online_changed(&app, "playlists", Some(id));
    Ok(Json(json!(p)))
}

async fn online_playlist_delete(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let o = online(&app)?;
    if !blocking(move || o.store.delete_playlist(id).map_err(internal)).await? {
        return Err(ApiError::not_found());
    }
    online_changed(&app, "playlists", Some(id));
    ok()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OnlineEntriesReq {
    entries: Vec<crate::online::Item>,
    /// Insert before this entry (default: at the end).
    #[serde(default)]
    index: Option<usize>,
}

/// Add videos to a playlist; optional `If-Match: "<version>"`.
async fn online_playlist_add(State(app): State<AppState>, Path(id): Path<i64>, h: HeaderMap, b: Bytes) -> ApiResult {
    let r: OnlineEntriesReq = body_req(&b)?;
    let v = if_match(&h)?;
    let o = online(&app)?;
    let p = blocking(move || Ok(o.store.add_entries(id, r.entries, r.index, v)?)).await?;
    online_changed(&app, "playlists", Some(id));
    Ok(Json(json!(p)))
}

async fn online_playlist_remove(
    State(app): State<AppState>,
    Path((id, index)): Path<(i64, usize)>,
    h: HeaderMap,
) -> ApiResult {
    let v = if_match(&h)?;
    let o = online(&app)?;
    let p = blocking(move || Ok(o.store.remove_entry(id, index, v)?)).await?;
    online_changed(&app, "playlists", Some(id));
    Ok(Json(json!(p)))
}

async fn online_playlist_move(State(app): State<AppState>, Path(id): Path<i64>, h: HeaderMap, b: Bytes) -> ApiResult {
    let r: PlMove = body_req(&b)?;
    let v = if_match(&h)?;
    let o = online(&app)?;
    let p = blocking(move || Ok(o.store.move_entry(id, r.from, r.to, v)?)).await?;
    online_changed(&app, "playlists", Some(id));
    Ok(Json(json!(p)))
}

async fn online_history(State(app): State<AppState>) -> ApiResult {
    let o = online(&app)?;
    blocking(move || Ok(Json(json!({"history": o.store.history().map_err(internal)?})))).await
}

#[derive(Deserialize)]
struct OnlineHistoryQ {
    /// One video; none: all.
    url: Option<String>,
}

async fn online_history_clear(State(app): State<AppState>, Query(q): Query<OnlineHistoryQ>) -> ApiResult {
    let o = online(&app)?;
    let n = blocking(move || o.store.clear_history(q.url.as_deref()).map_err(internal)).await?;
    online_changed(&app, "history", None);
    Ok(Json(json!({"removed": n})))
}

// ---- web pages ----

fn web(app: &AppState) -> Result<Arc<crate::web::Web>, ApiError> {
    app.player
        .web()
        .cloned()
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "web_off", "web pages are not enabled ([web])"))
}

impl From<crate::web::WebError> for ApiError {
    fn from(e: crate::web::WebError) -> Self {
        use crate::web::WebError as E;
        match e {
            E::Invalid(m) => Self::bad(m),
            E::Store(m) => Self::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", m),
            e => Self::new(StatusCode::SERVICE_UNAVAILABLE, "web_error", e.to_string()),
        }
    }
}

fn web_changed(app: &AppState) {
    app.player.emit(json!({"type": "web", "what": "bookmarks"}));
}

async fn web_bookmarks(State(app): State<AppState>) -> ApiResult {
    let w = web(&app)?;
    Ok(Json(json!({"bookmarks": w.store.list()})))
}

async fn web_bookmark_add(State(app): State<AppState>, IsAdmin(admin): IsAdmin, b: Bytes) -> ApiResult {
    let edit: crate::web::BookmarkEdit = body_req(&b)?;
    local_page(admin, edit.url.as_deref())?;
    let w = web(&app)?;
    let added = blocking(move || Ok(w.store.add(edit)?)).await?;
    web_changed(&app);
    Ok(Json(json!(added)))
}

async fn web_bookmark_put(
    State(app): State<AppState>,
    IsAdmin(admin): IsAdmin,
    Path(id): Path<i64>,
    b: Bytes,
) -> ApiResult {
    let edit: crate::web::BookmarkEdit = body_req(&b)?;
    local_page(admin, edit.url.as_deref())?;
    let w = web(&app)?;
    let changed = blocking(move || w.store.update(id, edit)?.ok_or_else(ApiError::not_found)).await?;
    web_changed(&app);
    Ok(Json(json!(changed)))
}

async fn web_bookmark_delete(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let w = web(&app)?;
    if !blocking(move || Ok(w.store.delete(id)?)).await? {
        return Err(ApiError::not_found());
    }
    web_changed(&app);
    ok()
}

#[derive(Deserialize)]
struct WebMoveReq {
    to: usize,
}

async fn web_bookmark_move(State(app): State<AppState>, Path(id): Path<i64>, b: Bytes) -> ApiResult {
    let r: WebMoveReq = body_req(&b)?;
    let w = web(&app)?;
    if !blocking(move || Ok(w.store.move_to(id, r.to)?)).await? {
        return Err(ApiError::not_found());
    }
    web_changed(&app);
    ok()
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct WebPlayReq {
    /// A bookmark's id …
    bookmark: Option<i64>,
    /// … or an address (neither: the bookmark opened last).
    url: Option<String>,
    #[serde(default)]
    force: bool,
}

async fn web_play(State(app): State<AppState>, IsAdmin(admin): IsAdmin, b: Bytes) -> ApiResult {
    use crate::player::web_ctl::WebPick;
    let r: WebPlayReq = body(&b)?;
    local_page(admin, r.url.as_deref())?;
    web(&app)?;
    let pick = match (r.bookmark, r.url) {
        (Some(id), None) => WebPick::Bookmark(id),
        (None, Some(url)) => WebPick::Url(url),
        (None, None) => WebPick::Last,
        _ => return Err(ApiError::bad("give bookmark or url")),
    };
    app.player.web_play(pick, r.force).await?;
    Ok(Json(app.player.status()))
}

/// One input to the page: exactly one field. The body of
/// `POST /web/input`, and each text message on the `GET /web/pad`
/// WebSocket. Numbers are clamped (`move` to ±2 page widths, `scroll` to
/// ±5000 px), `text` is at most 2000 characters.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct WebInputReq {
    /// Move the pointer by [dx, dy], in widths of the page.
    #[serde(rename = "move")]
    move_by: Option<[f64; 2]>,
    /// A left click where the pointer is.
    #[serde(default)]
    click: bool,
    /// Press (true) or release (false) the left button where the pointer is.
    button: Option<bool>,
    text: Option<String>,
    /// "Enter", "Backspace", "Tab", "Escape", "ArrowUp", … or a character.
    key: Option<String>,
    /// Scroll by [dx, dy] pixels where the pointer is (right, down positive).
    scroll: Option<[f64; 2]>,
    navigate: Option<String>,
    #[serde(default)]
    back: bool,
    #[serde(default)]
    forward: bool,
    #[serde(default)]
    reload: bool,
    /// The page's zoom: "in", "out", "reset" (the default) or "get";
    /// answered with `{"zoom": percent}`.
    zoom: Option<String>,
}

async fn web_input(State(app): State<AppState>, IsAdmin(admin): IsAdmin, b: Bytes) -> ApiResult {
    let r: WebInputReq = body_req(&b)?;
    local_page(admin, r.navigate.as_deref())?;
    web(&app)?;
    let (field, zoom) = app.player.web_input(web_input_of(r)?).await?;
    let mut answer = json!({"field": field});
    if let Some(z) = zoom {
        answer["zoom"] = json!(z);
    }
    Ok(Json(answer))
}

/// The one input a request gives.
fn web_input_of(r: WebInputReq) -> Result<crate::player::web_ctl::WebInput, ApiError> {
    use crate::player::web_ctl::WebInput;
    let mut inputs = Vec::new();
    if let Some([dx, dy]) = r.move_by {
        if !(dx.is_finite() && dy.is_finite()) {
            return Err(ApiError::bad("move needs numbers"));
        }
        inputs.push(WebInput::Move { dx: dx.clamp(-2.0, 2.0), dy: dy.clamp(-2.0, 2.0) });
    }
    if r.click {
        inputs.push(WebInput::Click);
    }
    if let Some(down) = r.button {
        inputs.push(WebInput::Button(down));
    }
    if let Some(t) = r.text {
        if t.chars().count() > 2000 {
            return Err(ApiError::bad("text too long"));
        }
        inputs.push(WebInput::Text(t));
    }
    if let Some(k) = r.key {
        inputs.push(WebInput::Key(k));
    }
    if let Some([dx, dy]) = r.scroll {
        if !(dx.is_finite() && dy.is_finite()) {
            return Err(ApiError::bad("scroll needs numbers"));
        }
        inputs.push(WebInput::Scroll { dx: dx.clamp(-5000.0, 5000.0), dy: dy.clamp(-5000.0, 5000.0) });
    }
    if let Some(u) = r.navigate {
        inputs.push(WebInput::Navigate(u));
    }
    if r.back {
        inputs.push(WebInput::Back);
    }
    if r.forward {
        inputs.push(WebInput::Forward);
    }
    if r.reload {
        inputs.push(WebInput::Reload);
    }
    if let Some(z) = r.zoom {
        let step = crate::web::ZoomStep::parse(&z).ok_or_else(|| ApiError::bad("zoom: in, out, reset or get"))?;
        inputs.push(WebInput::Zoom(step));
    }
    let [input] = <[WebInput; 1]>::try_from(inputs).map_err(|_| {
        ApiError::bad("give one of move, click, button, text, key, scroll, navigate, back, forward, reload or zoom")
    })?;
    Ok(input)
}

/// The touchpad as a stream: the app sends inputs as they come (each a
/// JSON text like a body of `POST /web/input`) without waiting for
/// answers; prmpd gives them to the page in order, moves (and scrolling)
/// that piled up meanwhile as one. A click, a release, a key or text is
/// answered with `{"field": …}`, a zoom with `{"zoom": percent}`, a bad or
/// refused input with `{"error": …}` (moves and scrolling quietly).
async fn web_pad(
    State(app): State<AppState>,
    Extension(dev): Extension<Device>,
    ws: WebSocketUpgrade,
) -> Result<Response, ApiError> {
    web(&app)?;
    let admin = dev.role == Role::Admin;
    Ok(ws.max_message_size(16 * 1024).on_upgrade(move |socket| web_pad_loop(app, socket, dev.id, admin)))
}

async fn web_pad_loop(app: AppState, socket: WebSocket, device: i64, admin: bool) {
    use crate::player::web_ctl::{FOCUS_SETTLE, WebInput};
    use futures_util::{SinkExt, StreamExt};
    let (mut to_app, mut from_app) = socket.split();
    let (inputs, mut queued) = tokio::sync::mpsc::unbounded_channel::<WebInput>();
    let (answers, mut answer) = tokio::sync::mpsc::unbounded_channel::<Value>();
    let reader = {
        let answers = answers.clone();
        tokio::spawn(async move {
            while let Some(Ok(m)) = from_app.next().await {
                match m {
                    WsMessage::Text(t) => {
                        let r = serde_json::from_str::<WebInputReq>(&t)
                            .map_err(|e| ApiError::bad(format!("invalid input: {e}")))
                            .and_then(|r| local_page(admin, r.navigate.as_deref()).map(|_| r))
                            .and_then(web_input_of);
                        match r {
                            Ok(i) => {
                                if inputs.send(i).is_err() {
                                    break;
                                }
                            }
                            Err(e) => {
                                let _ = answers.send(json!({"error": e.2}));
                            }
                        }
                    }
                    WsMessage::Close(_) => break,
                    _ => {}
                }
            }
        })
    };
    let writer = tokio::spawn(async move {
        while let Some(v) = answer.recv().await {
            if to_app.send(WsMessage::Text(v.to_string().into())).await.is_err() {
                break;
            }
        }
    });
    let mut access = app.auth.changes();
    loop {
        // Inputs until the app closes, or the device is revoked or given
        // another role.
        let first = tokio::select! {
            input = queued.recv() => match input {
                Some(i) => i,
                None => break,
            },
            change = access.recv() => match access_changed(change, device) {
                true => break,
                false => continue,
            },
        };
        let mut batch = vec![first];
        while let Ok(next) = queued.try_recv() {
            let merged = batch.last_mut().is_some_and(|last| last.merge(&next));
            if !merged {
                batch.push(next);
            }
        }
        for input in batch {
            let quiet = matches!(input, WebInput::Move { .. } | WebInput::Scroll { .. });
            let focus = input.may_focus();
            match app.player.web_send(input).await {
                Ok(Some(zoom)) => {
                    let _ = answers.send(json!({"zoom": zoom}));
                }
                Ok(None) if focus => {
                    // The field after the page's handlers ran; the next
                    // moves need not wait for it.
                    let (app, answers) = (app.clone(), answers.clone());
                    tokio::spawn(async move {
                        tokio::time::sleep(FOCUS_SETTLE).await;
                        let _ = answers.send(json!({"field": app.player.web_field().await}));
                    });
                }
                Ok(None) => {}
                Err(e) if !quiet => {
                    let _ = answers.send(json!({"error": e.to_string()}));
                }
                Err(_) => {}
            }
        }
    }
    drop(answers);
    reader.abort();
    let _ = writer.await;
}

/// Watch the video chosen on the page: prmpd takes the page over (full
/// screen, or its stream to mpv).
async fn web_watch(State(app): State<AppState>) -> ApiResult {
    web(&app)?;
    app.player.web_take_over().await?;
    Ok(Json(app.player.status()))
}

#[derive(Deserialize)]
struct WebFullscreenReq {
    on: bool,
}

async fn web_fullscreen(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: WebFullscreenReq = body_req(&b)?;
    web(&app)?;
    let done = app.player.web_fullscreen(r.on).await?;
    Ok(Json(json!({"done": done})))
}

// ---- internet radio ----

fn radio(app: &AppState) -> Result<Arc<crate::radio::Radio>, ApiError> {
    app.player
        .radio()
        .cloned()
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "radio_off", "internet radio is not enabled ([radio])"))
}

impl From<crate::radio::EditError> for ApiError {
    fn from(e: crate::radio::EditError) -> Self {
        use crate::radio::EditError as E;
        match e {
            E::NotFound => Self::not_found(),
            E::Bad(m) => Self::bad(m),
            E::Db(e) => internal(e),
        }
    }
}

fn radio_changed(app: &AppState, what: &str) {
    app.player.radio_refresh();
    app.player.emit(json!({"type": "radio", "what": what}));
}

/// Search the radio-browser.info directory (the player asks it now).
async fn radio_search(State(app): State<AppState>, Query(q): Query<crate::radio::Search>) -> ApiResult {
    use crate::net::NetError;
    let r = radio(&app)?;
    let r2 = r.clone();
    let q2 = q.clone();
    let found = blocking(move || {
        r2.directory.search(&q2).map_err(|e| match e {
            NetError::Disabled => downloads_off(),
            e => ApiError::new(StatusCode::BAD_GATEWAY, "download_failed", e.to_string()),
        })
    })
    .await?;
    let found = blocking(move || Ok(r.store.annotate(found))).await?;
    Ok(Json(json!({"query": q.q.trim(), "stations": found})))
}

async fn radio_stations(State(app): State<AppState>) -> ApiResult {
    let r = radio(&app)?;
    blocking(move || Ok(Json(json!({"stations": r.store.favorites().map_err(internal)?})))).await
}

#[derive(Deserialize)]
struct RadioAddReq {
    #[serde(flatten)]
    station: crate::radio::Station,
    /// Where in the list (default: at the end).
    #[serde(default)]
    index: Option<usize>,
}

/// Add a favourite (from a search, or a name and stream address); one
/// already there is updated. The player fetches its logo (once).
async fn radio_station_add(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let req: RadioAddReq = body_req(&b)?;
    let r = radio(&app)?;
    let r2 = r.clone();
    let fav = blocking(move || Ok(r2.store.add_favorite(req.station, req.index)?)).await?;
    radio_changed(&app, "favorites");
    if let (Some(id), Some(url), false, true) = (fav.fav_id, fav.favicon.clone(), fav.has_logo, app.net.enabled()) {
        let app2 = app.clone();
        tokio::task::spawn_blocking(move || match r.directory.fetch_logo(&url) {
            Ok(data) => {
                if r.store.set_logo(id, &data).unwrap_or(false) {
                    radio_changed(&app2, "favorites");
                }
            }
            Err(e) => tracing::info!("radio: logo of \"{}\": {e}", fav.name),
        });
    }
    let r = radio(&app)?;
    let id = fav.fav_id.unwrap_or_default();
    blocking(move || Ok(Json(json!(r.store.favorite(id).map_err(internal)?.ok_or_else(ApiError::not_found)?)))).await
}

/// Rename a favourite or change its stream address (`{"name", "url"}`).
async fn radio_station_put(State(app): State<AppState>, Path(id): Path<i64>, b: Bytes) -> ApiResult {
    let c: crate::radio::Change = body_req(&b)?;
    let r = radio(&app)?;
    let s = blocking(move || Ok(r.store.change(id, c)?)).await?;
    radio_changed(&app, "favorites");
    Ok(Json(json!(s)))
}

async fn radio_station_delete(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let r = radio(&app)?;
    if !blocking(move || r.store.remove_favorite(id).map_err(internal)).await? {
        return Err(ApiError::not_found());
    }
    radio_changed(&app, "favorites");
    ok()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RadioMove {
    /// The new index (in the list without the station).
    to: usize,
}

async fn radio_station_move(State(app): State<AppState>, Path(id): Path<i64>, b: Bytes) -> ApiResult {
    let m: RadioMove = body_req(&b)?;
    let r = radio(&app)?;
    let list = blocking(move || Ok(r.store.move_favorite(id, m.to)?)).await?;
    radio_changed(&app, "favorites");
    Ok(Json(json!({"stations": list})))
}

async fn radio_logo(State(app): State<AppState>, Path(id): Path<i64>, headers: HeaderMap) -> Response {
    let Ok(r) = radio(&app) else { return ApiError::not_found().into_response() };
    let Ok(Ok(Some((data, fetched)))) = tokio::task::spawn_blocking(move || r.store.logo(id)).await else {
        return ApiError::not_found().into_response();
    };
    let etag = format!("\"{fetched}-{}\"", data.len());
    if headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) == Some(etag.as_str()) {
        return StatusCode::NOT_MODIFIED.into_response();
    }
    let mime = crate::radio::image_mime(&data).unwrap_or("application/octet-stream");
    (
        [
            (header::CONTENT_TYPE, mime.to_string()),
            (header::ETAG, etag),
            (header::CACHE_CONTROL, "private, max-age=86400".to_string()),
        ],
        data,
    )
        .into_response()
}

async fn radio_recent(State(app): State<AppState>) -> ApiResult {
    let r = radio(&app)?;
    blocking(move || Ok(Json(json!({"recent": r.store.recent().map_err(internal)?})))).await
}

#[derive(Deserialize)]
struct RadioRecentQ {
    /// One station (its stream address); none: all.
    url: Option<String>,
}

async fn radio_recent_clear(State(app): State<AppState>, Query(q): Query<RadioRecentQ>) -> ApiResult {
    let r = radio(&app)?;
    let n = blocking(move || r.store.clear_recent(q.url.as_deref()).map_err(internal)).await?;
    radio_changed(&app, "recent");
    Ok(Json(json!({"removed": n})))
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct RadioPlayReq {
    /// A favourite's id.
    station: Option<i64>,
    /// A station as listed (search results, recent).
    item: Option<crate::radio::Station>,
    /// A stream address (and a name for it).
    url: Option<String>,
    name: Option<String>,
    /// The next (1) or previous (-1) favourite.
    step: Option<i32>,
    /// The favourite numbered so (from 1).
    number: Option<u32>,
    /// A station by its directory id: a favourite, one played lately, or
    /// looked up in the directory.
    uuid: Option<String>,
    force: bool,
}

/// Play a station; with nothing given, the one played last.
async fn radio_play(State(app): State<AppState>, b: Bytes) -> ApiResult {
    use crate::player::radio_ctl::RadioPick;
    let r: RadioPlayReq = body(&b)?;
    radio(&app)?;
    if let Some(uuid) = r.uuid {
        if r.station.is_some() || r.item.is_some() || r.url.is_some() || r.step.is_some() || r.number.is_some() {
            return Err(ApiError::bad("give one of station, item, url, uuid, step or number"));
        }
        let s = radio_by_uuid(&app, uuid).await?;
        app.player.radio_play(RadioPick::Station(Box::new(s)), r.force).await?;
        return Ok(Json(app.player.status()));
    }
    let pick = match (r.station, r.item, r.url, r.step, r.number) {
        (Some(id), None, None, None, None) => RadioPick::Favorite(id),
        (None, Some(s), None, None, None) => RadioPick::Station(Box::new(s)),
        (None, None, Some(url), None, None) => RadioPick::Station(Box::new(crate::radio::Station {
            name: r.name.unwrap_or_default(),
            url,
            ..Default::default()
        })),
        (None, None, None, Some(s), None) if s != 0 => RadioPick::Step(s.signum()),
        (None, None, None, None, Some(n)) => RadioPick::Number(n),
        (None, None, None, None, None) => RadioPick::Last,
        _ => return Err(ApiError::bad("give one of station, item, url, uuid, step or number")),
    };
    app.player.radio_play(pick, r.force).await?;
    Ok(Json(app.player.status()))
}

/// A station by its directory id: a favourite, one played lately, else
/// from the directory.
async fn radio_by_uuid(app: &AppState, uuid: String) -> Result<crate::radio::Station, ApiError> {
    use crate::net::NetError;
    let r = radio(app)?;
    if !crate::radio::valid_uuid(&uuid) {
        return Err(ApiError::bad("not a station id"));
    }
    blocking(move || {
        let id = Some(uuid.as_str());
        if let Some(s) = r.store.find("", id).map_err(internal)? {
            return Ok(s);
        }
        if let Some(s) = r.store.recent().map_err(internal)?.into_iter().find(|s| s.uuid.as_deref() == id) {
            return Ok(s);
        }
        match r.directory.by_uuid(&uuid) {
            Ok(Some(s)) => Ok(s),
            Ok(None) => Err(ApiError::new(StatusCode::NOT_FOUND, "not_found", "no such station")),
            Err(NetError::Disabled) => Err(downloads_off()),
            Err(e) => Err(ApiError::new(StatusCode::BAD_GATEWAY, "download_failed", e.to_string())),
        }
    })
    .await
}

async fn radio_stop(State(app): State<AppState>, By(by): By) -> ApiResult {
    radio(&app)?;
    app.player.radio_stop(&by).await;
    Ok(Json(app.player.status()))
}

// ---- lights ----

fn lights(app: &AppState) -> Result<&Arc<crate::lights::LightsCtl>, ApiError> {
    app.player.lights.as_ref().ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "no_lights", "no lights configured"))
}

async fn lights_get(State(app): State<AppState>) -> ApiResult {
    Ok(Json(lights(&app)?.json()))
}

async fn lights_put(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let l = lights(&app)?;
    let s: crate::lights::Stored = body_req(&b)?;
    l.update(s).map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", e.to_string()))?;
    app.player.emit(json!({"type": "lights"}));
    Ok(Json(l.json()))
}

#[derive(Deserialize)]
struct IdentifyReq {
    lights: Vec<String>,
}

async fn lights_identify(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: IdentifyReq = body_req(&b)?;
    if r.lights.is_empty() || r.lights.len() > 32 {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, "bad_request", "name 1 to 32 lights"));
    }
    lights(&app)?.lights.identify(r.lights);
    ok()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LightsTestReq {
    /// sync, rate or stop.
    kind: String,
    #[serde(default)]
    force: bool,
}

async fn lights_test(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: LightsTestReq = body_req(&b)?;
    let kind = match r.kind.as_str() {
        "sync" => Some(prmp_lights::TestKind::Sync),
        "rate" => Some(prmp_lights::TestKind::Rate),
        "stop" => None,
        _ => return Err(ApiError::new(StatusCode::BAD_REQUEST, "bad_request", "kind must be sync, rate or stop")),
    };
    let l = lights(&app)?.clone();
    app.player.lights_test(kind, r.force).await?;
    Ok(Json(l.diagnostics()))
}

async fn lights_diagnostics(State(app): State<AppState>) -> ApiResult {
    Ok(Json(lights(&app)?.diagnostics()))
}

async fn lights_diagnostics_reset(State(app): State<AppState>) -> ApiResult {
    let l = lights(&app)?;
    l.reset_diagnostics();
    Ok(Json(l.diagnostics()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DebugReq {
    on: bool,
}

async fn lights_debug(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: DebugReq = body_req(&b)?;
    let l = lights(&app)?;
    l.set_debug(r.on);
    Ok(Json(l.diagnostics()))
}

#[derive(Deserialize)]
struct PermitJoinReq {
    seconds: u32,
}

impl From<crate::lights::LightsError> for ApiError {
    fn from(e: crate::lights::LightsError) -> Self {
        use crate::lights::LightsError as E;
        use prmp_lights::RequestError as R;
        let m = e.to_string();
        match e {
            E::NotFound(_) => ApiError::new(StatusCode::NOT_FOUND, "not_found", m),
            E::Bad(_) => ApiError::bad(m),
            E::Z2m(R::NotConnected) => ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "zigbee_unreachable", m),
            E::Z2m(R::Timeout) => ApiError::new(StatusCode::GATEWAY_TIMEOUT, "zigbee_timeout", m),
            E::Z2m(R::Failed(_)) => ApiError::new(StatusCode::BAD_GATEWAY, "zigbee_error", m),
            E::Io(_) => ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", m),
        }
    }
}

/// Changing the Zigbee setup is for admin devices.
fn require_admin(dev: &Device) -> Result<(), ApiError> {
    if dev.role == Role::Admin {
        Ok(())
    } else {
        Err(ApiError::new(StatusCode::FORBIDDEN, "forbidden", "only admin devices may change the light setup"))
    }
}

/// Admin devices only; `msg` says what is refused.
fn admin_only(dev: &Device, msg: &'static str) -> Result<(), ApiError> {
    if dev.role == Role::Admin { Ok(()) } else { Err(ApiError::new(StatusCode::FORBIDDEN, "forbidden", msg)) }
}

fn lights_ok(app: &AppState) -> ApiResult {
    Ok(Json(lights(app)?.json()))
}

/// Let new devices join the Zigbee network (admin devices only).
async fn lights_permit_join(State(app): State<AppState>, Extension(dev): Extension<Device>, b: Bytes) -> ApiResult {
    require_admin(&dev)?;
    let r: PermitJoinReq = body_req(&b)?;
    lights(&app)?.permit_join(r.seconds).await?;
    lights_ok(&app)
}

#[derive(Deserialize)]
struct ControlReq {
    target: String,
    #[serde(flatten)]
    state: serde_json::Map<String, Value>,
}

/// Switch, dim or colour a light or a group.
async fn lights_control(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: ControlReq = body_req(&b)?;
    lights(&app)?.control(&r.target, &Value::Object(r.state))?;
    ok()
}

/// `name`: rename; `room` (a group ID, or null): move into a room.
async fn lights_device_put(
    State(app): State<AppState>,
    Extension(dev): Extension<Device>,
    Path(ieee): Path<String>,
    b: Bytes,
) -> ApiResult {
    require_admin(&dev)?;
    let r: Value = body_req(&b)?;
    let l = lights(&app)?;
    if let Some(n) = r.get("name") {
        l.rename_device(&ieee, n.as_str().ok_or_else(|| ApiError::bad("name: a string"))?).await?;
    }
    let mut out = json!({});
    if let Some(room) = r.get("room") {
        let room = match room {
            Value::Null => None,
            v => Some(v.as_u64().ok_or_else(|| ApiError::bad("room: a group ID or null"))? as u32),
        };
        out = l.set_device_room(&ieee, room).await?;
    }
    let mut v = l.json();
    v["bind_error"] = out["bind_error"].clone();
    Ok(Json(v))
}

#[derive(Deserialize)]
struct ForceQ {
    #[serde(default)]
    force: bool,
}

async fn lights_device_delete(
    State(app): State<AppState>,
    Extension(dev): Extension<Device>,
    Path(ieee): Path<String>,
    Query(q): Query<ForceQ>,
) -> ApiResult {
    require_admin(&dev)?;
    lights(&app)?.remove_device(&ieee, q.force).await?;
    lights_ok(&app)
}

async fn lights_device_bind(
    State(app): State<AppState>,
    Extension(dev): Extension<Device>,
    Path(ieee): Path<String>,
) -> ApiResult {
    require_admin(&dev)?;
    lights(&app)?.bind_remote(&ieee).await?;
    ok()
}

#[derive(Deserialize)]
struct GroupReq {
    name: Option<String>,
    members: Option<Vec<String>>,
    room: Option<bool>,
}

async fn lights_group_add(State(app): State<AppState>, Extension(dev): Extension<Device>, b: Bytes) -> ApiResult {
    require_admin(&dev)?;
    let r: GroupReq = body_req(&b)?;
    let l = lights(&app)?;
    let id = l.create_group(r.name.as_deref().unwrap_or(""), r.room.unwrap_or(false)).await?;
    if let Some(m) = &r.members {
        l.update_group(id, None, Some(m), None).await?;
    }
    let mut v = l.json();
    v["id"] = id.into();
    Ok(Json(v))
}

async fn lights_group_put(
    State(app): State<AppState>,
    Extension(dev): Extension<Device>,
    Path(id): Path<u32>,
    b: Bytes,
) -> ApiResult {
    require_admin(&dev)?;
    let r: GroupReq = body_req(&b)?;
    lights(&app)?.update_group(id, r.name.as_deref(), r.members.as_deref(), r.room).await?;
    lights_ok(&app)
}

async fn lights_group_delete(
    State(app): State<AppState>,
    Extension(dev): Extension<Device>,
    Path(id): Path<u32>,
) -> ApiResult {
    require_admin(&dev)?;
    lights(&app)?.delete_group(id).await?;
    lights_ok(&app)
}

/// A new scene: always the lights' state now.
#[derive(Deserialize)]
struct SceneAddReq {
    name: Option<String>,
}

/// A change to a scene.
#[derive(Deserialize)]
struct SceneReq {
    name: Option<String>,
    /// Store the lights' current state in the scene.
    #[serde(default)]
    capture: bool,
}

async fn lights_scene_add(State(app): State<AppState>, Path(id): Path<u32>, b: Bytes) -> ApiResult {
    let r: SceneAddReq = body_req(&b)?;
    let l = lights(&app)?;
    let sid = l.save_scene(id, r.name.as_deref().unwrap_or("")).await?;
    let mut v = l.json();
    v["scene"] = sid.into();
    Ok(Json(v))
}

async fn lights_scene_put(State(app): State<AppState>, Path((id, sid)): Path<(u32, u32)>, b: Bytes) -> ApiResult {
    let r: SceneReq = body_req(&b)?;
    lights(&app)?.update_scene(id, sid, r.name.as_deref(), r.capture).await?;
    lights_ok(&app)
}

async fn lights_scene_delete(State(app): State<AppState>, Path((id, sid)): Path<(u32, u32)>) -> ApiResult {
    lights(&app)?.delete_scene(id, sid).await?;
    lights_ok(&app)
}

async fn lights_scene_recall(State(app): State<AppState>, Path((id, sid)): Path<(u32, u32)>) -> ApiResult {
    lights(&app)?.recall_scene(id, sid)?;
    ok()
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct SceneStepReq {
    /// 1: the next scene (default), −1: the one before.
    step: Option<i32>,
}

/// The next (or previous) scene of a group, as a remote's arrows do.
async fn lights_scene_step(State(app): State<AppState>, Path(id): Path<u32>, b: Bytes) -> ApiResult {
    let r: SceneStepReq = if b.is_empty() { SceneStepReq::default() } else { body_req(&b)? };
    let step = if r.step.unwrap_or(1) < 0 { -1 } else { 1 };
    let l = lights(&app)?;
    let sid = l.step_scene(id, step)?;
    let mut v = l.json();
    v["scene"] = sid.into();
    Ok(Json(v))
}

async fn lights_atmospheres(State(app): State<AppState>) -> ApiResult {
    Ok(Json(lights(&app)?.atmospheres_json()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AtmosphereReq {
    palette: String,
    speed: Option<prmp_lights::Speed>,
    brightness: Option<u8>,
    depth: Option<f64>,
}

/// Start (or change) a room's atmosphere.
async fn lights_atmosphere_start(State(app): State<AppState>, Path(id): Path<u32>, b: Bytes) -> ApiResult {
    let r: AtmosphereReq = body_req(&b)?;
    let l = lights(&app)?;
    l.start_atmosphere(id, &r.palette, r.speed, r.brightness, r.depth)?;
    Ok(Json(l.json()))
}

async fn lights_atmosphere_stop(State(app): State<AppState>, Path(id): Path<u32>) -> ApiResult {
    let l = lights(&app)?;
    l.stop_atmosphere(id);
    Ok(Json(l.json()))
}

/// The routines alone (prmpctl), with the rooms and scenes to name them.
async fn lights_routines(State(app): State<AppState>) -> ApiResult {
    let l = lights(&app)?;
    let v = l.json();
    Ok(Json(json!({
        "routines": v["routines"],
        "clock": v["clock"],
        "rooms": v["groups"].as_array().map(|g| g.iter().filter(|g| g["room"] == true)
            .map(|g| json!({"id": g["id"], "name": g["name"], "scenes": g["scenes"]})).collect::<Vec<_>>()),
    })))
}

async fn lights_routine_add(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: crate::lights::RoutineReq = body_req(&b)?;
    let l = lights(&app)?;
    let id = l.add_routine(r)?;
    let mut v = l.json();
    v["routine"] = id.into();
    Ok(Json(v))
}

async fn lights_routine_put(State(app): State<AppState>, Path(id): Path<u32>, b: Bytes) -> ApiResult {
    let r: crate::lights::RoutineReq = body_req(&b)?;
    let l = lights(&app)?;
    l.update_routine(id, r)?;
    Ok(Json(l.json()))
}

async fn lights_routine_delete(State(app): State<AppState>, Path(id): Path<u32>) -> ApiResult {
    let l = lights(&app)?;
    l.delete_routine(id)?;
    Ok(Json(l.json()))
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RoutineStartReq {
    /// A short try (a fade in 30 s); the lights are put back after it.
    #[serde(rename = "try", default)]
    try_it: bool,
}

async fn lights_routine_start(State(app): State<AppState>, Path(id): Path<u32>, b: Bytes) -> ApiResult {
    let r: RoutineStartReq = if b.is_empty() { RoutineStartReq::default() } else { body_req(&b)? };
    let l = lights(&app)?;
    l.start_routine(id, r.try_it)?;
    Ok(Json(l.json()))
}

async fn lights_routine_stop(State(app): State<AppState>, Path(id): Path<u32>) -> ApiResult {
    let l = lights(&app)?;
    l.stop_routine(id);
    Ok(Json(l.json()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RoutineSkipReq {
    /// Skip the next run (false: run it after all).
    skip: bool,
}

async fn lights_routine_skip(State(app): State<AppState>, Path(id): Path<u32>, b: Bytes) -> ApiResult {
    let r: RoutineSkipReq = body_req(&b)?;
    let l = lights(&app)?;
    l.skip_routine(id, r.skip)?;
    Ok(Json(l.json()))
}

async fn lights_palette_add(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: crate::lights::PaletteReq = body_req(&b)?;
    let l = lights(&app)?;
    let id = l.add_palette(&r)?;
    let mut v = l.json();
    v["palette"] = id.into();
    Ok(Json(v))
}

async fn lights_palette_put(State(app): State<AppState>, Path(id): Path<String>, b: Bytes) -> ApiResult {
    let r: crate::lights::PaletteReq = body_req(&b)?;
    let l = lights(&app)?;
    l.update_palette(&id, &r)?;
    Ok(Json(l.json()))
}

async fn lights_palette_delete(State(app): State<AppState>, Path(id): Path<String>) -> ApiResult {
    let l = lights(&app)?;
    l.delete_palette(&id)?;
    Ok(Json(l.json()))
}

/// Bring back all built-in palettes: deleted ones return, changed ones are reset.
async fn lights_palettes_restore(State(app): State<AppState>) -> ApiResult {
    let l = lights(&app)?;
    l.restore_palettes(None)?;
    Ok(Json(l.json()))
}

/// Reset one built-in palette (or bring it back).
async fn lights_palette_restore(State(app): State<AppState>, Path(id): Path<String>) -> ApiResult {
    let l = lights(&app)?;
    l.restore_palettes(Some(&id))?;
    Ok(Json(l.json()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShortcutsReq {
    /// Palette IDs, in order.
    palettes: Vec<String>,
}

/// The palettes a room shows as shortcuts on the rooms overview.
async fn lights_shortcuts_put(State(app): State<AppState>, Path(id): Path<u32>, b: Bytes) -> ApiResult {
    let r: ShortcutsReq = body_req(&b)?;
    let l = lights(&app)?;
    l.set_shortcuts(id, &r.palettes)?;
    Ok(Json(l.json()))
}

async fn lib_rescan(State(app): State<AppState>) -> ApiResult {
    if !app.player.music_enabled() {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "no_music", "the music library is off ([music] enabled)"));
    }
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

// ---- playlists ----

impl From<PlError> for ApiError {
    fn from(e: PlError) -> Self {
        match e {
            PlError::NotFound => Self::not_found(),
            PlError::Conflict(_) => Self::new(StatusCode::PRECONDITION_FAILED, "version_conflict", e.to_string()),
            PlError::BadRequest(m) => Self::bad(m),
            PlError::Db(e) => Self::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", e.to_string()),
        }
    }
}

fn internal(e: impl std::fmt::Display) -> ApiError {
    ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", e.to_string())
}

/// Run blocking library/database work off the async worker.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, ApiError> + Send + 'static) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(f).await.map_err(internal)?
}

/// Optional optimistic concurrency: `If-Match: "<version>"` (quotes and a
/// `W/` prefix are accepted). The edit then applies only to that version
/// of the playlist; otherwise 412 `version_conflict`. Without the header
/// the edit applies to whatever is there.
fn if_match(h: &HeaderMap) -> Result<Option<i64>, ApiError> {
    match h.get(header::IF_MATCH) {
        None => Ok(None),
        Some(v) => v
            .to_str()
            .ok()
            .map(|s| s.trim().trim_start_matches("W/").trim_matches('"'))
            .and_then(|s| s.parse().ok())
            .map(Some)
            .ok_or_else(|| ApiError::bad("If-Match must be a playlist version")),
    }
}

fn pl_changed(app: &AppState, id: i64) {
    app.player.emit(json!({"type": "playlists", "playlist": id}));
}

/// Which tracks a playlist request adds: track IDs, an album, the queue.
#[derive(Deserialize, Default)]
struct PlTracks {
    #[serde(default)]
    tracks: Vec<i64>,
    album: Option<String>,
    #[serde(default)]
    from_queue: bool,
}

impl PlTracks {
    fn entries(&self, app: &AppState) -> Result<Vec<Entry>, ApiError> {
        let lib = &app.player.lib;
        let mut ids = self.tracks.clone();
        if self.from_queue {
            ids.extend(app.player.queue_tracks());
        }
        if let Some(a) = &self.album {
            ids.extend(lib.album_tracks(a)?.into_iter().map(|t| t.id));
        }
        if ids.len() > playlists::MAX_ENTRIES {
            return Err(ApiError::bad("too many tracks"));
        }
        Ok(lib.tracks(&ids)?.iter().map(Entry::from_track).collect())
    }
}

async fn pl_list(State(app): State<AppState>) -> ApiResult {
    let db = app.player.db.clone();
    let p = blocking(move || Ok(db.playlists()?)).await?;
    Ok(Json(json!({"playlists": p})))
}

#[derive(Deserialize)]
struct PlCreate {
    name: String,
    #[serde(flatten)]
    tracks: PlTracks,
}

async fn pl_create(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: PlCreate = body_req(&b)?;
    let a = app.clone();
    let s = blocking(move || Ok(a.player.db.playlist_create(&r.name, &r.tracks.entries(&a)?)?)).await?;
    pl_changed(&app, s.id);
    Ok(Json(json!(s)))
}

#[derive(Deserialize)]
struct ImportQ {
    name: Option<String>,
}

/// Body: the M3U/M3U8 file (UTF-8).
async fn pl_import(State(app): State<AppState>, Query(q): Query<ImportQ>, b: Bytes) -> ApiResult {
    let text = String::from_utf8(b.to_vec()).map_err(|_| ApiError::bad("the playlist must be UTF-8 (M3U8)"))?;
    let a = app.clone();
    let (s, missing) = blocking(move || {
        let (name, mut entries) = playlists::parse_m3u8(&text);
        let name = q.name.or(name).unwrap_or_else(|| "Imported playlist".into());
        let missing = playlists::resolve_import(&a.player.lib, &mut entries);
        Ok((a.player.db.playlist_create(&name, &entries)?, missing))
    })
    .await?;
    pl_changed(&app, s.id);
    Ok(Json(json!({"playlist": s, "missing": missing})))
}

async fn pl_get(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let a = app.clone();
    blocking(move || {
        let s = a.player.db.playlist_summary(id)?;
        let lib = &a.player.lib;
        let entries: Vec<Value> = a
            .player
            .db
            .playlist_entries(id)?
            .into_iter()
            .enumerate()
            .map(|(i, e)| {
                let track = e.resolve(lib).and_then(|t| lib.track(t).ok());
                json!({"index": i, "title": e.title, "artist": e.artist, "duration_ms": e.duration_ms,
                       "path": e.path, "track": track})
            })
            .collect();
        Ok(Json(json!({"playlist": s, "entries": entries})))
    })
    .await
}

#[derive(Deserialize)]
struct RenameReq {
    name: String,
}

async fn pl_rename(State(app): State<AppState>, Path(id): Path<i64>, h: HeaderMap, b: Bytes) -> ApiResult {
    let r: RenameReq = body_req(&b)?;
    let v = if_match(&h)?;
    let db = app.player.db.clone();
    let s = blocking(move || Ok(db.playlist_rename(id, &r.name, v)?)).await?;
    pl_changed(&app, id);
    Ok(Json(json!(s)))
}

async fn pl_delete(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let db = app.player.db.clone();
    blocking(move || Ok(db.playlist_delete(id)?)).await?;
    pl_changed(&app, id);
    ok()
}

#[derive(Deserialize)]
struct PlAdd {
    /// Insert before this index; default: at the end.
    position: Option<usize>,
    #[serde(flatten)]
    tracks: PlTracks,
}

async fn pl_add(State(app): State<AppState>, Path(id): Path<i64>, h: HeaderMap, b: Bytes) -> ApiResult {
    let r: PlAdd = body_req(&b)?;
    let v = if_match(&h)?;
    let a = app.clone();
    let s = blocking(move || {
        let new = r.tracks.entries(&a)?;
        Ok(a.player.db.playlist_edit(id, v, |e| {
            let at = r.position.unwrap_or(e.len()).min(e.len());
            e.splice(at..at, new);
            Ok(())
        })?)
    })
    .await?;
    pl_changed(&app, id);
    Ok(Json(json!(s)))
}

async fn pl_replace(State(app): State<AppState>, Path(id): Path<i64>, h: HeaderMap, b: Bytes) -> ApiResult {
    let r: PlTracks = body_req(&b)?;
    let v = if_match(&h)?;
    let a = app.clone();
    let s = blocking(move || {
        let new = r.entries(&a)?;
        Ok(a.player.db.playlist_edit(id, v, |e| {
            *e = new;
            Ok(())
        })?)
    })
    .await?;
    pl_changed(&app, id);
    Ok(Json(json!(s)))
}

async fn pl_remove(State(app): State<AppState>, Path((id, index)): Path<(i64, usize)>, h: HeaderMap) -> ApiResult {
    let v = if_match(&h)?;
    let db = app.player.db.clone();
    let s = blocking(move || {
        Ok(db.playlist_edit(id, v, |e| {
            if index >= e.len() {
                return Err(PlError::BadRequest("no such entry".into()));
            }
            e.remove(index);
            Ok(())
        })?)
    })
    .await?;
    pl_changed(&app, id);
    Ok(Json(json!(s)))
}

#[derive(Deserialize)]
struct PlMove {
    from: usize,
    /// Index after removing the entry.
    to: usize,
}

async fn pl_move(State(app): State<AppState>, Path(id): Path<i64>, h: HeaderMap, b: Bytes) -> ApiResult {
    let r: PlMove = body_req(&b)?;
    let v = if_match(&h)?;
    let db = app.player.db.clone();
    let s = blocking(move || {
        Ok(db.playlist_edit(id, v, |e| {
            if r.from >= e.len() {
                return Err(PlError::BadRequest("no such entry".into()));
            }
            let x = e.remove(r.from);
            let to = r.to.min(e.len());
            e.insert(to, x);
            Ok(())
        })?)
    })
    .await?;
    pl_changed(&app, id);
    Ok(Json(json!(s)))
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct PlQueue {
    #[serde(default = "default_mode")]
    mode: AddMode,
    #[serde(default)]
    play: bool,
    #[serde(default)]
    force: bool,
}

/// Put the playlist into the queue. `item_ids[i]` is the queue item of entry
/// `i` (null if its track is missing), so a client can start at any entry.
async fn pl_queue(State(app): State<AppState>, Path(id): Path<i64>, b: Bytes) -> ApiResult {
    let r: PlQueue = body(&b)?;
    let a = app.clone();
    let resolved: Vec<Option<i64>> = blocking(move || {
        let lib = &a.player.lib;
        Ok(a.player.db.playlist_entries(id)?.iter().map(|e| e.resolve(lib)).collect())
    })
    .await?;
    let tracks: Vec<i64> = resolved.iter().flatten().copied().collect();
    if tracks.is_empty() {
        return Err(ApiError::bad("none of the playlist's tracks is in the library"));
    }
    let (version, first_item) = app.player.queue_add(tracks, r.mode, r.play, r.force).await?;
    let mut next = first_item;
    let item_ids: Vec<Option<u64>> = resolved
        .iter()
        .map(|t| {
            t.map(|_| {
                next += 1;
                next - 1
            })
        })
        .collect();
    let missing = resolved.iter().filter(|t| t.is_none()).count();
    Ok(Json(json!({"version": version, "first_item": first_item, "item_ids": item_ids, "missing": missing})))
}

async fn pl_export(State(app): State<AppState>, Path(id): Path<i64>) -> Result<Response, ApiError> {
    let db = app.player.db.clone();
    let (s, entries) = blocking(move || Ok((db.playlist_summary(id)?, db.playlist_entries(id)?))).await?;
    let file: String =
        s.name.chars().map(|c| if c.is_alphanumeric() || " -_.".contains(c) { c } else { '_' }).collect();
    Ok((
        [
            (header::CONTENT_TYPE, "audio/x-mpegurl; charset=utf-8".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{}.m3u8\"", file.trim())),
        ],
        playlists::to_m3u8(&s.name, &entries),
    )
        .into_response())
}

// ---- favourites ----

async fn fav_list(State(app): State<AppState>) -> ApiResult {
    let a = app.clone();
    blocking(move || {
        let lib = &a.player.lib;
        let (mut tracks, mut albums, mut artists) = (Vec::new(), Vec::new(), Vec::new());
        for f in a.player.db.favorites()? {
            let mut v = json!(f);
            match f.kind {
                FavKind::Track => {
                    v["track"] = json!(playlists::resolve_track_key(lib, &f.key).and_then(|t| lib.track(t).ok()));
                    tracks.push(v);
                }
                FavKind::Album => {
                    v["album"] = json!(playlists::resolve_album_key(lib, &f.key));
                    albums.push(v);
                }
                FavKind::Artist => {
                    let n = lib.albums(Some(&f.title), None, AlbumSort::Artist, 0, 1).map(|p| p.total).unwrap_or(0);
                    v["album_count"] = json!(n);
                    artists.push(v);
                }
            }
        }
        Ok(Json(json!({"tracks": tracks, "albums": albums, "artists": artists})))
    })
    .await
}

fn fav_kind(kind: &str) -> Result<FavKind, ApiError> {
    FavKind::parse(kind).ok_or_else(ApiError::not_found)
}

/// The favourite key, title and subtitle for a library ID: a track ID, an
/// album ID or an artist name.
fn fav_target(
    lib: &prmp_library::Library,
    kind: FavKind,
    id: &str,
) -> Result<(String, String, Option<String>), ApiError> {
    Ok(match kind {
        FavKind::Track => {
            let t = lib.track(id.parse().map_err(|_| ApiError::not_found())?)?;
            (playlists::track_key(&t), t.title.clone(), Some(t.artist.clone()))
        }
        FavKind::Album => {
            let al = lib.album(id)?;
            (playlists::album_key(&al), al.title.clone(), Some(al.albumartist.clone()))
        }
        FavKind::Artist => {
            let p = lib.albums(Some(id), None, AlbumSort::Artist, 0, 1)?;
            let al = p.items.first().ok_or_else(ApiError::not_found)?;
            (playlists::artist_key(id, al.albumartist_mbid.as_deref()), id.to_string(), None)
        }
    })
}

async fn fav_put(State(app): State<AppState>, Path((kind, id)): Path<(String, String)>) -> ApiResult {
    let kind = fav_kind(&kind)?;
    let a = app.clone();
    let key = blocking(move || {
        let (key, title, sub) = fav_target(&a.player.lib, kind, &id)?;
        a.player.db.favorite_set(kind, &key, &title, sub.as_deref())?;
        Ok(key)
    })
    .await?;
    app.player.emit(json!({"type": "favorites"}));
    Ok(Json(json!({"key": key})))
}

/// `id` is either a favourite key (as listed) or a library ID.
async fn fav_delete(State(app): State<AppState>, Path((kind, id)): Path<(String, String)>) -> ApiResult {
    let kind = fav_kind(&kind)?;
    let a = app.clone();
    let removed = blocking(move || {
        let db = &a.player.db;
        if db.favorite_remove(kind, &id)? {
            return Ok(true);
        }
        let (key, _, _) = fav_target(&a.player.lib, kind, &id)?;
        Ok(db.favorite_remove(kind, &key)?)
    })
    .await?;
    if !removed {
        return Err(ApiError::not_found());
    }
    app.player.emit(json!({"type": "favorites"}));
    ok()
}

// ---- server ----

/// Connections at a time, in all and from one address (an app needs a few:
/// requests, the events, the touchpad, pictures).
const MAX_CONNECTIONS: usize = 128;
const MAX_CONNECTIONS_PER_ADDRESS: usize = 24;

/// Accept TCP connections, filter by source network, then serve TLS.
/// At most [`MAX_CONNECTIONS`] connections at a time and
/// [`MAX_CONNECTIONS_PER_ADDRESS`] from one address (more are closed at
/// once); a TLS handshake has 10 s, a request's head 30 s (also the most a
/// HTTP/1.1 connection may sit idle between requests). HTTP/1.1 and
/// HTTP/2 (ALPN; pings every 30 s find dead peers), with upgrades for the
/// WebSockets; the peer address is passed to handlers as `ConnectInfo`.
/// Refusals are logged at most once a minute each.
pub async fn serve_tls(
    listener: tokio::net::TcpListener,
    filter: Arc<NetFilter>,
    tls: Arc<rustls::ServerConfig>,
    app: Router,
) {
    use hyper_util::rt::{TokioExecutor, TokioIo, TokioTimer};
    use tower::ServiceExt;
    let acceptor = tokio_rustls::TlsAcceptor::from(tls);
    let conns = Arc::new(tokio::sync::Semaphore::new(MAX_CONNECTIONS));
    let per_address = Arc::new(PerAddress::default());
    let (mut refused_net, mut refused_busy) = (Hush::default(), Hush::default());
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
            if let Some(more) = refused_net.speak() {
                tracing::info!("refused connection from {peer} (not on an allowed network){more}");
            }
            continue;
        }
        let Some(slot) = per_address.take(peer.ip()) else {
            if let Some(more) = refused_busy.speak() {
                tracing::warn!("too many connections from {}; refusing more{more}", peer.ip());
            }
            continue;
        };
        let Ok(permit) = conns.clone().try_acquire_owned() else {
            if let Some(more) = refused_busy.speak() {
                tracing::warn!("too many connections; refusing {peer}{more}");
            }
            continue;
        };
        let acceptor = acceptor.clone();
        let app = app.clone();
        tokio::spawn(async move {
            let _permit = (permit, slot);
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
            let mut builder = hyper_util::server::conn::auto::Builder::new(TokioExecutor::new());
            builder.http1().timer(TokioTimer::new()).header_read_timeout(Duration::from_secs(30));
            builder
                .http2()
                .timer(TokioTimer::new())
                .keep_alive_interval(Some(Duration::from_secs(30)))
                .keep_alive_timeout(Duration::from_secs(20))
                .max_concurrent_streams(64);
            if let Err(e) = builder.serve_connection_with_upgrades(TokioIo::new(tls), svc).await {
                tracing::debug!("connection {peer}: {e}");
            }
        });
    }
}

/// Open connections per client address.
#[derive(Default)]
struct PerAddress(std::sync::Mutex<std::collections::HashMap<std::net::IpAddr, usize>>);

/// One connection counted in [`PerAddress`] until dropped.
struct AddressSlot(Arc<PerAddress>, std::net::IpAddr);

impl PerAddress {
    /// A slot for one more connection from `ip`, if it has fewer than
    /// [`MAX_CONNECTIONS_PER_ADDRESS`].
    fn take(self: &Arc<Self>, ip: std::net::IpAddr) -> Option<AddressSlot> {
        let mut m = self.0.lock().unwrap();
        let n = m.entry(ip).or_insert(0);
        if *n >= MAX_CONNECTIONS_PER_ADDRESS {
            return None;
        }
        *n += 1;
        Some(AddressSlot(self.clone(), ip))
    }
}

impl Drop for AddressSlot {
    fn drop(&mut self) {
        let mut m = self.0.0.lock().unwrap();
        if let Some(n) = m.get_mut(&self.1) {
            *n -= 1;
            if *n == 0 {
                m.remove(&self.1);
            }
        }
    }
}

/// A log message at most once a minute, telling how many were left out.
#[derive(Default)]
struct Hush {
    last: Option<std::time::Instant>,
    quiet: u64,
}

impl Hush {
    /// `Some(suffix)` when it may be logged now (the suffix counts the
    /// ones left out since), else `None`.
    fn speak(&mut self) -> Option<String> {
        if self.last.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
            self.quiet += 1;
            return None;
        }
        self.last = Some(std::time::Instant::now());
        let more = match std::mem::take(&mut self.quiet) {
            0 => String::new(),
            n => format!(" ({n} more in the last minute)"),
        };
        Some(more)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One address gets at most its share of connections; closing one
    /// frees a place.
    #[test]
    fn connections_per_address() {
        let per = Arc::new(PerAddress::default());
        let (a, b): (std::net::IpAddr, std::net::IpAddr) =
            ("192.168.1.2".parse().unwrap(), "192.168.1.3".parse().unwrap());
        let mut held: Vec<AddressSlot> = (0..MAX_CONNECTIONS_PER_ADDRESS).map(|_| per.take(a).unwrap()).collect();
        assert!(per.take(a).is_none(), "one more from the same address");
        assert!(per.take(b).is_some(), "another address");
        held.pop();
        assert!(per.take(a).is_some(), "a place became free");
        drop(held);
        // The address that took the last place above still holds it.
        assert_eq!(per.0.lock().unwrap().get(&a), None, "slots dropped with their connections");
    }

    /// Refusals are logged once a minute, then with how many were left out.
    #[test]
    fn hushed_logging() {
        let mut h = Hush::default();
        assert_eq!(h.speak().as_deref(), Some(""));
        assert_eq!(h.speak(), None);
        assert_eq!(h.speak(), None);
        h.last = Some(std::time::Instant::now() - Duration::from_secs(61));
        assert_eq!(h.speak().as_deref(), Some(" (2 more in the last minute)"));
    }
}
