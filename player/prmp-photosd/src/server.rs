//! The service's interface (docs/API.md, "On a computer"): for prmp Photos, on
//! this computer alone. It is a part of the player's, so that the program
//! can talk to either in the same way: the photos and albums are the same
//! routes ([`prmp_serve::photos::api`]), beside the library's own.
//!
//! It listens on the loopback address. Other users of the computer reach that,
//! too, so everything needs the token, which only the user can read
//! ([`Door`]). What phones in the network may ask for is another matter:
//! [`crate::receive`].

use crate::copier::{Order, Part};
use crate::edit::Error;
use crate::home::{Door, Settings};
use crate::remote::Pairing;
use crate::service::Service;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use prmp_photos::picture::View;
use prmp_serve::api::{ApiError, ApiResult, Body, blocking, internal, ok};
use prmp_serve::photos::api::Who;
use prmp_serve::photos::plain_name;
use prmp_serve::system;
use serde::Deserialize;
use serde_json::{Value, json};
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast::error::RecvError;

/// The version of the interface: the player's.
pub const API_VERSION: u32 = 2;

type App = State<Arc<Service>>;

/// Everything the service answers to.
pub fn router(s: &Arc<Service>, token: &str) -> Router {
    let api = Router::new()
        .route("/status", get(status))
        .route("/events", get(events))
        .route("/library", get(library).put(library_put))
        .route("/library/player", put(player_put).delete(player_delete))
        .route("/library/copy", post(copy))
        .route("/library/show", post(show))
        .route("/library/change", post(change))
        .route("/library/undo", post(undo))
        .route("/library/receive", put(receive).delete(receive_end))
        .with_state(s.clone());
    let api = match &s.photos {
        Some(ph) => api.merge(prmp_serve::photos::api::routes().with_state(ph.clone())),
        None => api.route("/photos", get(no_library)).route("/photos/{*rest}", axum::routing::any(no_library)),
    };
    let api = api.fallback(|| async { ApiError::new(StatusCode::NOT_FOUND, "no_route", "there is no such address") });
    let token: Arc<str> = token.into();
    let who = Who(s.settings().name);
    Router::new().nest("/api/v2", api).layer(middleware::from_fn(move |mut r: Request, next: Next| {
        let (token, who) = (token.clone(), who.clone());
        async move {
            let given = r.headers().get(header::AUTHORIZATION).and_then(|h| h.to_str().ok());
            let given = given.and_then(|h| h.strip_prefix("Bearer ")).unwrap_or_default();
            // Of their hashes, so that the time says nothing about the token.
            if system::sha256_hex(given.as_bytes()) != system::sha256_hex(token.as_bytes()) {
                return Err(ApiError::new(StatusCode::UNAUTHORIZED, "unauthorized", "the token is missing or wrong"));
            }
            r.extensions_mut().insert(who);
            Ok::<Response, ApiError>(next.run(r).await)
        }
    }))
}

/// Listen, and tell the user's programs where. As before a restart, if
/// possible: they find it again at once.
pub async fn open(s: &Arc<Service>) -> anyhow::Result<(tokio::net::TcpListener, Door)> {
    let before = Door::read(&s.home);
    let port = before.as_ref().map_or(0, |d| d.port);
    let listener = match tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await {
        Ok(l) => l,
        Err(_) => tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?,
    };
    let door = Door {
        port: listener.local_addr()?.port(),
        token: before.map_or_else(|| system::hex(&system::random_bytes::<32>()), |d| d.token),
        version: env!("CARGO_PKG_VERSION").into(),
        pid: std::process::id(),
    };
    door.write(&s.home)?;
    Ok((listener, door))
}

fn full(s: &Service) -> Value {
    let mut capabilities = vec!["library"];
    if let Some(ph) = &s.photos {
        capabilities.push("photos");
        if ph.takes_uploads() {
            capabilities.push("photo_uploads");
        }
    }
    json!({
        "type": "status",
        "server": {
            "name": s.settings().name,
            "version": env!("CARGO_PKG_VERSION"),
            "api_version": API_VERSION,
            "capabilities": capabilities,
        },
        "library": s.library_json(),
    })
}

async fn status(State(s): App) -> ApiResult {
    Ok(Json(full(&s)))
}

async fn no_library() -> ApiError {
    ApiError::new(StatusCode::NOT_FOUND, "no_library", "there is no library yet, or its folder is not there")
}

async fn events(State(s): App, ws: WebSocketUpgrade) -> Response {
    ws.max_message_size(64 * 1024).on_upgrade(move |socket| events_loop(s, socket))
}

async fn events_loop(s: Arc<Service>, mut socket: WebSocket) {
    let mut events = s.events.subscribe();
    let text = |v: Value| Message::Text(v.to_string().into());
    let mut ping = tokio::time::interval(Duration::from_secs(25));
    let mut next = Some(text(full(&s)));
    loop {
        if let Some(m) = next.take()
            && socket.send(m).await.is_err()
        {
            return;
        }
        tokio::select! {
            e = events.recv() => next = match e {
                Ok(v) => Some(text(v)),
                // Too slow: everything instead of the missed events.
                Err(RecvError::Lagged(_)) => Some(text(full(&s))),
                Err(RecvError::Closed) => return,
            },
            m = socket.recv() => match m {
                Some(Ok(Message::Close(_)) | Err(_)) | None => return,
                Some(Ok(_)) => {}
            },
            _ = ping.tick() => next = Some(Message::Ping(Vec::new().into())),
        }
    }
}

async fn library(State(s): App) -> ApiResult {
    blocking(move || Ok(Json(s.library_json()))).await
}

/// What is to be different; what is not given stays.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LibraryReq {
    path: Option<PathBuf>,
    name: Option<String>,
    here_only: Option<Vec<String>>,
    copying: Option<bool>,
}

async fn library_put(State(s): App, Body(r): Body<LibraryReq>) -> ApiResult {
    blocking(move || {
        let name = r.name.map(|n| n.trim().to_string());
        if name.as_ref().is_some_and(|n| n.is_empty() || plain_name(n) != *n) {
            return Err(ApiError::bad("the name of a library must be one that a folder can have"));
        }
        let folder = |f: &String| prmp_photos::library::is_plain(f);
        if r.here_only.iter().flatten().any(|f| !folder(f)) {
            return Err(ApiError::bad("here_only: folders within the library"));
        }
        let others = |s: &mut Settings| {
            if let Some(n) = name {
                s.name = n;
            }
            if let Some(mut h) = r.here_only {
                h.sort();
                h.dedup();
                s.here_only = h;
            }
            if let Some(c) = r.copying {
                s.copying = c;
            }
        };
        match &r.path {
            Some(p) => s.set_library(p, others).map_err(|e| ApiError::bad(format!("{e:#}")))?,
            None => s.change(others).map_err(internal)?,
        }
        Ok(Json(s.library_json()))
    })
    .await
}

async fn player_put(State(s): App, Body(p): Body<Pairing>) -> ApiResult {
    let digits = |t: &str| t.bytes().all(|b| b.is_ascii_hexdigit());
    if p.host.is_empty() || p.token.is_empty() || p.fingerprint.len() != 64 || !digits(&p.fingerprint) {
        return Err(ApiError::bad("the address, the fingerprint (64 hex digits) and the token of the player"));
    }
    blocking(move || {
        let another = s.settings().player.is_none_or(|old| old.fingerprint != p.fingerprint);
        if another {
            s.copier.forget(&s.db);
        }
        s.change(|s| s.player = Some(p)).map_err(internal)
    })
    .await?;
    ok()
}

async fn player_delete(State(s): App) -> ApiResult {
    blocking(move || {
        s.copier.forget(&s.db);
        s.change(|s| s.player = None).map_err(internal)
    })
    .await?;
    ok()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CopyReq {
    r#do: Order,
}

async fn copy(State(s): App, Body(r): Body<CopyReq>) -> ApiResult {
    blocking(move || s.order(r.r#do).map_err(internal)).await?;
    ok()
}

/// Let phones in the network send photos, for as long as this is asked again
/// and again.
async fn receive(State(s): App) -> ApiResult {
    Ok(Json(s.receiver.keep_open(&s).await?))
}

async fn receive_end(State(s): App) -> ApiResult {
    s.receiver.close();
    ok()
}

async fn show(State(s): App, Body(part): Body<Part>) -> ApiResult {
    if s.photos.is_none() {
        return Err(no_library().await);
    }
    blocking(move || Ok(Json(json!(s.show(&part)?)))).await
}

impl From<Error> for ApiError {
    fn from(e: Error) -> Self {
        match e {
            Error::Gone => Self::conflict("cannot_undo", e.to_string()),
            Error::Wrong(m) => Self::bad(m),
            Error::NoLibrary => Self::new(StatusCode::NOT_FOUND, "no_library", e.to_string()),
        }
    }
}

/// How the files are to be changed.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChangeReq {
    files: Vec<String>,
    #[serde(default)]
    rotate: u16,
    #[serde(default)]
    crop: Option<[f32; 4]>,
}

/// Turn or crop photos for good. This may take a while; it goes on if nobody
/// waits any more.
async fn change(State(s): App, Body(r): Body<ChangeReq>) -> ApiResult {
    let view = View { rotate: r.rotate, crop: r.crop };
    blocking(move || Ok(Json(json!(s.change_photos(&r.files, view)?)))).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UndoReq {
    undo: u64,
}

async fn undo(State(s): App, Body(r): Body<UndoReq>) -> ApiResult {
    blocking(move || Ok(Json(json!(s.undo_change(r.undo)?)))).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::tests::home;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    async fn ask(app: &Router, token: &str, method: &str, path: &str, body: Value) -> (u16, Value) {
        let r = Request::builder().method(method).uri(format!("/api/v2{path}"));
        let r = r.header("authorization", format!("Bearer {token}"));
        let body = if body.is_null() { String::new() } else { body.to_string() };
        let r = r.body(axum::body::Body::from(body)).unwrap();
        let a = app.clone().oneshot(r).await.unwrap();
        let status = a.status().as_u16();
        (status, serde_json::from_slice(&a.into_body().collect().await.unwrap().to_bytes()).unwrap_or_default())
    }

    #[tokio::test]
    async fn from_nothing_to_a_library_with_a_photo() {
        let d = tempfile::tempdir().unwrap();
        let home = home(d.path());
        std::fs::create_dir_all(&home.user).unwrap();
        let s = Service::open(home.clone(), "anna").unwrap();
        let (_, door) = open(&s).await.unwrap();
        let app = router(&s, &door.token);
        let get = |path: &'static str| ask(&app, &door.token, "GET", path, Value::Null);
        assert_eq!(ask(&app, "guess", "GET", "/status", Value::Null).await.0, 401);
        assert_eq!(get("/status").await.1["server"]["capabilities"], json!(["library"]));
        assert_eq!(get("/photos/albums").await.1["error"], "no_library");
        assert_eq!(get("/player").await.1["error"], "no_route");
        let put = |v: Value| ask(&app, &door.token, "PUT", "/library", v);
        for wrong in [json!({"path": "/"}), json!({"name": "a/b"}), json!({"here_only": ["../x"]}), json!({"x": 1})] {
            assert_eq!(put(wrong.clone()).await.0, 400, "{wrong}");
        }
        let v = put(json!({"path": home.user.join("Bilder"), "name": " Anna ", "here_only": ["Private"]})).await.1;
        assert_eq!(
            (&v["name"], &v["here_only"], &v["copy"]["state"]),
            (&json!("Anna"), &json!(["Private"]), &json!("off"))
        );

        // It begins anew where it was.
        drop(app);
        let s = Service::open(home.clone(), "anna").unwrap();
        let again = open(&s).await.unwrap().1;
        assert_eq!(again.token, door.token);
        let app = router(&s, &door.token);
        let (st, v) = ask(&app, &door.token, "GET", "/status", Value::Null).await;
        assert_eq!((st, &v["server"]["capabilities"]), (200, &json!(["library", "photos", "photo_uploads"])));
        // From a camera: into the folder for its month.
        let file = "a film of the camera";
        let path =
            format!("/photos/uploads/{}?name=C0001.MP4&taken=2026-07-14T10:00:00", system::sha256_hex(file.as_bytes()));
        let r = Request::put(format!("/api/v2{path}")).header("authorization", format!("Bearer {}", door.token));
        let a = app.clone().oneshot(r.body(axum::body::Body::from(file)).unwrap()).await.unwrap();
        assert_eq!(a.status(), 200);
        assert!(home.user.join("Bilder/2026/2026-07/C0001.MP4").exists());
        // A player: its token is not told again.
        let at = json!({"host": "prmp.example", "port": 7443, "fingerprint": "ab".repeat(32), "token": "secret"});
        assert_eq!(ask(&app, &door.token, "PUT", "/library/player", at).await.0, 200);
        let v = ask(&app, &door.token, "GET", "/library", Value::Null).await.1;
        assert_eq!(v["player"]["host"], "prmp.example");
        assert!(!v.to_string().contains("secret"));
        assert_eq!(ask(&app, &door.token, "POST", "/library/copy", json!({"do": "now"})).await.0, 200);
        assert_eq!(ask(&app, &door.token, "POST", "/library/show", json!({"folder": ""})).await.1["ready"], false);
    }
}
