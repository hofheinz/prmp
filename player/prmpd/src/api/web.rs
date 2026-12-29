//! Web pages on the TV.

use super::*;
use crate::player::web_ctl::{FOCUS_SETTLE, WebInput, WebPick};
use crate::web::{BookmarkEdit, WebError, ZoomStep};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/web/play", post(play))
        .route("/web/bookmarks", get(bookmarks).post(bookmark_add))
        .route("/web/bookmarks/{id}", put(bookmark_put).delete(bookmark_delete))
        .route("/web/bookmarks/{id}/move", post(bookmark_move))
        .route("/web/input", post(input))
        .route("/web/pad", get(pad))
        .route("/web/fullscreen", post(fullscreen))
        .route("/web/watch", post(watch))
}

impl From<WebError> for ApiError {
    fn from(e: WebError) -> Self {
        use WebError as E;
        match e {
            E::Invalid(m) => Self::bad(m),
            E::Store(m) => Self::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", m),
            e => Self::new(StatusCode::SERVICE_UNAVAILABLE, "web_error", e.to_string()),
        }
    }
}

/// Pages on the player itself ([`crate::web::on_this_player`]) are for
/// admins: the browser there could reach services meant for the player
/// alone.
fn local_page(who: &Caller, url: Option<&str>) -> Result<(), ApiError> {
    if !who.is_admin() && url.is_some_and(crate::web::on_this_player) {
        return Err(forbidden("open pages on the player itself"));
    }
    Ok(())
}

fn changed(app: &AppState) {
    app.player.emit(json!({"type": "web", "what": "bookmarks"}));
}

async fn bookmarks(State(app): State<AppState>) -> ApiResult {
    let w = app.player.web()?;
    Ok(Json(json!({"bookmarks": w.store.list()})))
}

async fn bookmark_add(State(app): State<AppState>, who: Caller, Body(edit): Body<BookmarkEdit>) -> ApiResult {
    local_page(&who, edit.url.as_deref())?;
    let w = app.player.web()?;
    let added = blocking(move || Ok(w.store.add(edit)?)).await?;
    changed(&app);
    Ok(Json(json!(added)))
}

async fn bookmark_put(
    State(app): State<AppState>,
    who: Caller,
    Path(id): Path<i64>,
    Body(edit): Body<BookmarkEdit>,
) -> ApiResult {
    local_page(&who, edit.url.as_deref())?;
    let w = app.player.web()?;
    let bookmark = blocking(move || w.store.update(id, edit)?.ok_or_else(ApiError::not_found)).await?;
    changed(&app);
    Ok(Json(json!(bookmark)))
}

async fn bookmark_delete(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let w = app.player.web()?;
    if !blocking(move || Ok(w.store.delete(id)?)).await? {
        return Err(ApiError::not_found());
    }
    changed(&app);
    ok()
}

async fn bookmark_move(State(app): State<AppState>, Path(id): Path<i64>, Body(r): Body<MoveReq>) -> ApiResult {
    let w = app.player.web()?;
    if !blocking(move || Ok(w.store.move_to(id, r.to)?)).await? {
        return Err(ApiError::not_found());
    }
    changed(&app);
    ok()
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct PlayReq {
    /// A bookmark's id …
    bookmark: Option<i64>,
    /// … or an address (neither: the bookmark opened last).
    url: Option<String>,
    #[serde(default)]
    force: bool,
}

async fn play(State(app): State<AppState>, who: Caller, Body(r): Body<PlayReq>) -> ApiResult {
    local_page(&who, r.url.as_deref())?;
    app.player.web()?;
    let pick = match (r.bookmark, r.url) {
        (Some(id), None) => WebPick::Bookmark(id),
        (None, Some(url)) => WebPick::Url(url),
        (None, None) => WebPick::Last,
        _ => return Err(ApiError::bad("give bookmark or url")),
    };
    app.player.web_play(pick, r.force).await?;
    status_now(&app)
}

/// One input to the page: exactly one field. The body of
/// `POST /web/input`, and each text message on the `GET /web/pad`
/// WebSocket. Numbers are clamped (`move` to ±2 page widths, `scroll` to
/// ±5000 px), `text` is at most 2000 characters.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct InputReq {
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

async fn input(State(app): State<AppState>, who: Caller, Body(r): Body<InputReq>) -> ApiResult {
    local_page(&who, r.navigate.as_deref())?;
    app.player.web()?;
    let (field, zoom) = app.player.web_input(input_of(r)?).await?;
    let mut answer = json!({"field": field});
    if let Some(z) = zoom {
        answer["zoom"] = json!(z);
    }
    Ok(Json(answer))
}

/// The one input a request gives.
fn input_of(r: InputReq) -> Result<WebInput, ApiError> {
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
        let step = ZoomStep::parse(&z).ok_or_else(|| ApiError::bad("zoom: in, out, reset or get"))?;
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
async fn pad(State(app): State<AppState>, who: Caller, ws: WebSocketUpgrade) -> Result<Response, ApiError> {
    app.player.web()?;
    Ok(ws.max_message_size(16 * 1024).on_upgrade(move |socket| pad_loop(app, socket, who)))
}

async fn pad_loop(app: AppState, socket: WebSocket, who: Caller) {
    use futures_util::{SinkExt, StreamExt};
    let (mut to_app, mut from_app) = socket.split();
    let (inputs, mut queued) = tokio::sync::mpsc::unbounded_channel::<WebInput>();
    let (answers, mut answer) = tokio::sync::mpsc::unbounded_channel::<Value>();
    let reader = {
        let (answers, who) = (answers.clone(), who.clone());
        tokio::spawn(async move {
            while let Some(Ok(m)) = from_app.next().await {
                match m {
                    WsMessage::Text(t) => {
                        let r = serde_json::from_str::<InputReq>(&t)
                            .map_err(|e| ApiError::bad(format!("invalid input: {e}")))
                            .and_then(|r| local_page(&who, r.navigate.as_deref()).map(|_| r))
                            .and_then(input_of);
                        match r {
                            Ok(i) => {
                                if inputs.send(i).is_err() {
                                    break;
                                }
                            }
                            Err(e) => {
                                let _ = answers.send(json!({"error": e.message()}));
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
            change = access.recv() => match who.ended_by(change) {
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
async fn watch(State(app): State<AppState>) -> ApiResult {
    app.player.web()?;
    app.player.web_take_over().await?;
    status_now(&app)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FullscreenReq {
    on: bool,
}

async fn fullscreen(State(app): State<AppState>, Body(r): Body<FullscreenReq>) -> ApiResult {
    app.player.web()?;
    let done = app.player.web_fullscreen(r.on).await?;
    Ok(Json(json!({"done": done})))
}
