//! The status, and the events WebSocket.

use super::*;
use tokio::sync::broadcast::error::RecvError;

pub fn routes() -> Router<AppState> {
    Router::new().route("/status", get(status)).route("/events", get(events))
}

/// The player's name for its apps: the machine's host name (read once),
/// "prmp" if it has none. An app paired with several players tells them
/// apart by it ("prmp" before).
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

/// The `server` object of the status: name, version, [`API_VERSION`] and
/// `capabilities`, the parts of this player that are switched on and work.
/// Apps show only what is listed.
fn server_info(app: &AppState) -> Value {
    let p = &app.player;
    let mediathek = p.online().is_ok_and(|o| o.mediathek.is_some());
    let parts = [
        ("music", p.music_enabled()),
        // The video library; without it, live TV and the like still have
        // settings for the picture.
        ("videos", p.videos().is_some_and(|v| v.has_library)),
        ("video_output", p.videos().is_some()),
        ("tv", p.tv_enabled()),
        ("teletext", p.tv_enabled() && p.teletext.enabled()),
        ("recordings", p.videos().is_some_and(|v| v.recorder.is_some())),
        ("online_video", p.online().is_ok()),
        ("mediathek", mediathek),
        ("radio", p.radio().is_ok()),
        ("web", p.web().is_ok()),
        ("info_pages", p.info().is_ok()),
        ("photos", p.photos().is_ok()),
        ("photo_uploads", p.photos().is_ok_and(|p| p.takes_uploads())),
        ("photo_libraries", p.photos().is_ok_and(|p| p.copies().is_some())),
        ("lights", p.lights.is_some()),
        ("keys", p.cfg_remote_keys()),
        ("downloads", app.net.enabled()),
    ];
    let on: Vec<&str> = parts.into_iter().filter(|p| p.1).map(|p| p.0).collect();
    json!({"name": player_name(), "version": env!("CARGO_PKG_VERSION"), "api_version": API_VERSION, "capabilities": on})
}

/// The status with `server`, as a client gets it first.
fn full(app: &AppState) -> Value {
    let mut s = app.player.status();
    s["server"] = server_info(app);
    s
}

async fn status(State(app): State<AppState>) -> ApiResult {
    let mut s = full(&app);
    s["music_scan"] = app.scan.status();
    if let Some(v) = app.player.videos().filter(|v| v.has_library) {
        s["video_scan"] = json!({"scanning": v.scanning.load(std::sync::atomic::Ordering::SeqCst)});
    }
    Ok(Json(s))
}

/// The events WebSocket. Server to client only: text frames, each one JSON
/// object with a `type` (see `docs/API.md` for the types). The first is
/// the full status with `server`; whatever the client sends is ignored
/// (but a close ends it). The connection ends when the device is revoked
/// or given another role (a new one then sees the change).
async fn events(State(app): State<AppState>, who: Caller, ws: WebSocketUpgrade) -> Response {
    ws.max_message_size(64 * 1024).on_upgrade(move |socket| events_loop(app, socket, who))
}

impl Caller {
    /// Whether a change of access (from [`crate::auth::Auth::changes`]) ends
    /// this one's connection.
    pub fn ended_by(&self, change: Result<i64, RecvError>) -> bool {
        let Caller::Device(d) = self else { return false };
        match change {
            Ok(changed) => changed == d.id,
            // Missed changes might have been this device's.
            Err(RecvError::Lagged(_)) => true,
            Err(RecvError::Closed) => false,
        }
    }
}

/// One events connection: the player's broadcast (256 events deep) passed
/// on; a client too slow to keep up gets the full status instead of what
/// it missed. A ping every 25 s keeps an idle connection alive and finds a
/// dead one.
async fn events_loop(app: AppState, mut socket: WebSocket, who: Caller) {
    let mut events = app.player.events.subscribe();
    let mut access = app.auth.changes();
    let text = |v: Value| WsMessage::Text(v.to_string().into());
    let mut ping = tokio::time::interval(Duration::from_secs(25));
    let mut next = Some(text(full(&app)));
    loop {
        if let Some(m) = next.take()
            && socket.send(m).await.is_err()
        {
            return;
        }
        tokio::select! {
            e = events.recv() => next = match e {
                Ok(v) => Some(text(v)),
                // Too slow: the full status instead of the missed events.
                Err(RecvError::Lagged(_)) => Some(text(app.player.status())),
                Err(RecvError::Closed) => return,
            },
            m = socket.recv() => match m {
                Some(Ok(WsMessage::Close(_)) | Err(_)) | None => return,
                Some(Ok(_)) => {}
            },
            change = access.recv() => if who.ended_by(change) {
                let _ = socket.send(WsMessage::Close(None)).await;
                return;
            },
            _ = ping.tick() => next = Some(WsMessage::Ping(Vec::new().into())),
        }
    }
}
