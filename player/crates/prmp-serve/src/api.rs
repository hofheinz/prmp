//! How a request is read and refused, the same in every service of prmp;
//! `docs/API.md` has the reference for clients.

use axum::Json;
use axum::body::Bytes;
use axum::extract::{FromRequest, FromRequestParts, Request};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

/// An error: HTTP status, a stable machine-readable code (snake_case,
/// listed in `docs/API.md`) and a message for people; sent as the JSON body
/// `{"error": code, "message": text}`. Server errors (5xx) are logged as
/// warnings, refusals other than 401 and 404 as information.
pub struct ApiError(StatusCode, &'static str, String);

impl ApiError {
    /// An error with that status and code.
    pub fn new(status: StatusCode, code: &'static str, msg: impl Into<String>) -> Self {
        ApiError(status, code, msg.into())
    }
    /// 400 `bad_request`.
    pub fn bad(msg: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "bad_request", msg)
    }
    /// 404 `not_found`.
    pub fn not_found() -> Self {
        Self::new(StatusCode::NOT_FOUND, "not_found", "not found")
    }
    /// 409 with that code.
    pub fn conflict(code: &'static str, msg: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, code, msg)
    }
    /// 422 `unreadable`: a file is not what it should be.
    pub fn unreadable(msg: impl Into<String>) -> Self {
        Self::new(StatusCode::UNPROCESSABLE_ENTITY, "unreadable", msg)
    }
    /// Its message.
    pub fn message(&self) -> &str {
        &self.2
    }
}

/// 500 `internal`: something that should not fail did.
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

#[cfg(feature = "music")]
impl From<prmp_library::Error> for ApiError {
    fn from(e: prmp_library::Error) -> Self {
        match e {
            prmp_library::Error::NotFound => Self::not_found(),
            e => internal(e),
        }
    }
}

#[cfg(feature = "music")]
impl From<prmp_library::CoverError> for ApiError {
    fn from(_: prmp_library::CoverError) -> Self {
        // Also a picture that cannot be read: as if there were none.
        Self::not_found()
    }
}

// ---- requests ----

/// The body of a request, as JSON; an empty one counts as `{}`.
pub struct Body<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequest<S> for Body<T> {
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self, ApiError> {
        read(&Raw::from_request(req, state).await?.0).map(Body)
    }
}

/// The body of a request that is not JSON: a picture, a playlist.
pub struct Raw(pub Bytes);

impl<S: Send + Sync> FromRequest<S> for Raw {
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self, ApiError> {
        Bytes::from_request(req, state).await.map(Raw).map_err(|e| {
            let code = if e.status() == StatusCode::PAYLOAD_TOO_LARGE { "too_large" } else { "bad_request" };
            ApiError::new(e.status(), code, e.body_text())
        })
    }
}

/// JSON of a request; nothing counts as `{}`.
pub fn read<T: DeserializeOwned>(b: &[u8]) -> Result<T, ApiError> {
    let b = if b.trim_ascii().is_empty() { b"{}" } else { b };
    serde_json::from_slice(b).map_err(|e| ApiError::bad(format!("invalid request body: {e}")))
}

/// At the end of a request with a `#[serde(flatten)]` part, for which serde
/// has no `deny_unknown_fields`: refuses the fields left over.
pub struct NoMore;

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
pub struct Query<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequestParts<S> for Query<T> {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        let q = axum::extract::Query::<T>::from_request_parts(parts, state).await;
        q.map(|q| Query(q.0)).map_err(|e| ApiError::bad(e.body_text()))
    }
}

/// The variable parts of the address.
pub struct Path<T>(pub T);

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
pub struct IfMatch(pub Option<i64>);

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

// ---- answers ----

/// What most handlers answer.
pub type ApiResult = Result<Json<Value>, ApiError>;

/// `{"ok": true}`.
pub fn ok() -> ApiResult {
    Ok(Json(json!({"ok": true})))
}

/// Run blocking library/database work off the async worker.
pub async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(f).await.map_err(internal)?
}

/// The picture kind by its first bytes: PNG, JPEG, GIF, WebP, ICO, BMP.
pub fn image_mime(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if data.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if data.len() > 12 && data.starts_with(b"RIFF") && &data[8..12] == b"WEBP" {
        Some("image/webp")
    } else if data.starts_with(&[0, 0, 1, 0]) && data.len() > 6 {
        Some("image/x-icon")
    } else if data.starts_with(b"BM") && data.len() > 26 {
        Some("image/bmp")
    } else {
        None
    }
}

/// A picture as it is on the disk: the client may keep it for a day and then
/// ask whether it is still the same (a strong ETag, answered 304).
pub fn image_response(headers: &HeaderMap, data: Vec<u8>, modified: std::time::SystemTime) -> Response {
    let etag = format!("\"{}\"", &crate::system::sha256_hex(format!("{modified:?}{}", data.len()).as_bytes())[..16]);
    if headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) == Some(etag.as_str()) {
        return StatusCode::NOT_MODIFIED.into_response();
    }
    let mime = image_mime(&data).unwrap_or("application/octet-stream");
    let cache = "private, max-age=86400".to_string();
    ([(header::CONTENT_TYPE, mime.to_string()), (header::ETAG, etag), (header::CACHE_CONTROL, cache)], data)
        .into_response()
}
