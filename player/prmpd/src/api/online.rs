//! Online videos.

use super::*;
use crate::mediathek::{Mediathek, MediathekError};
use crate::online::{EditError, Item, Kind, MAX_ENTRIES, Online, OnlineError};
use crate::player::online_ctl::OnlineNow;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/online/search", get(search))
        .route("/online/picture", get(picture))
        .route("/online/resolve", get(resolve))
        .route("/online/play", post(play))
        .route("/online/favorites", get(favorites).post(favorite_add))
        .route("/online/favorites/{id}", delete(favorite_delete))
        .route("/online/playlists", get(playlists).post(playlist_create))
        .route("/online/playlists/{id}", get(playlist).put(playlist_rename).delete(playlist_delete))
        .route("/online/playlists/{id}/entries", post(entries_add))
        .route("/online/playlists/{id}/entries/{index}", delete(entry_remove))
        .route("/online/playlists/{id}/move", post(entry_move))
        .route("/online/playlists/{id}/update", post(playlist_update))
        .route("/online/history", get(history).delete(history_clear))
}

impl From<OnlineError> for ApiError {
    fn from(e: OnlineError) -> Self {
        use OnlineError as E;
        match e {
            E::Spawn(_) => Self::new(StatusCode::SERVICE_UNAVAILABLE, "online_unavailable", e.to_string()),
            E::Timeout => Self::new(StatusCode::GATEWAY_TIMEOUT, "online_timeout", e.to_string()),
            E::Failed(m) => Self::new(StatusCode::BAD_GATEWAY, "online_error", m),
            E::Bad(m) => Self::bad(m),
        }
    }
}

impl From<EditError> for ApiError {
    fn from(e: EditError) -> Self {
        use EditError as E;
        match e {
            E::NotFound => Self::not_found(),
            E::Conflict(_) => Self::new(StatusCode::PRECONDITION_FAILED, "version_conflict", e.to_string()),
            E::Bad(m) => Self::bad(m),
            E::Db(e) => internal(e),
        }
    }
}

fn changed(app: &AppState, what: &str, playlist: Option<i64>) {
    app.player.emit(json!({"type": "online", "what": what, "playlist": playlist}));
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchQ {
    q: String,
    limit: Option<u32>,
    /// `video` (default) or `playlist`.
    #[serde(default)]
    kind: Kind,
    /// `youtube` (default) or `mediathek` (0.8.25).
    #[serde(default)]
    source: Option<String>,
}

impl From<MediathekError> for ApiError {
    fn from(e: MediathekError) -> Self {
        use MediathekError as E;
        match e {
            E::Bad(m) => Self::bad(m),
            E::Failed(_) => Self::new(StatusCode::BAD_GATEWAY, "online_error", e.to_string()),
        }
    }
}

fn mediathek(o: &Online) -> Result<Arc<Mediathek>, Off> {
    o.mediathek.clone().ok_or(Off(Part::Mediathek))
}

/// Search videos or playlists (YouTube, through yt-dlp), or the
/// Mediatheken (`source=mediathek`, through MediathekViewWeb).
async fn search(State(app): State<AppState>, Query(q): Query<SearchQ>) -> ApiResult {
    let o = app.player.online()?;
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
#[serde(deny_unknown_fields)]
struct PictureQ {
    page: String,
}

/// The picture of a Mediathek programme, found on its page (0.8.25).
async fn picture(State(app): State<AppState>, Query(q): Query<PictureQ>) -> Response {
    let found = app.player.online().and_then(|o| mediathek(&o));
    let m = match found {
        Ok(m) => m,
        Err(e) => return ApiError::from(e).into_response(),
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
#[serde(deny_unknown_fields)]
struct UrlQ {
    url: String,
}

/// What an address is: a video, or a playlist with its videos.
async fn resolve(State(app): State<AppState>, Query(q): Query<UrlQ>) -> ApiResult {
    let o = app.player.online()?;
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
struct PlayReq {
    /// A video as listed (search, favourites, history); an online
    /// playlist (`kind: playlist`) plays its videos.
    item: Option<Item>,
    /// An address only: yt-dlp says what it is first.
    url: Option<String>,
    /// One of our playlists, from `index`.
    playlist: Option<i64>,
    /// A list from the app (search results, …), from `index`.
    entries: Option<Vec<Item>>,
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
async fn play(State(app): State<AppState>, Body(r): Body<PlayReq>) -> ApiResult {
    let o = app.player.online()?;
    let list = |items: Vec<Item>, index: usize, name: Option<String>, playlist: Option<i64>, is_playlist: bool| {
        let items: Vec<Item> = items.into_iter().filter_map(Item::clean).take(MAX_ENTRIES).collect();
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
    status_now(&app)
}

async fn favorites(State(app): State<AppState>) -> ApiResult {
    let o = app.player.online()?;
    blocking(move || Ok(Json(json!({"favorites": o.store.favorites().map_err(internal)?})))).await
}

/// Add a favourite (a video or an online playlist); one already there is updated.
async fn favorite_add(State(app): State<AppState>, Body(item): Body<Item>) -> ApiResult {
    let o = app.player.online()?;
    let f = blocking(move || Ok(o.store.add_favorite(item)?)).await?;
    changed(&app, "favorites", None);
    Ok(Json(json!(f)))
}

async fn favorite_delete(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let o = app.player.online()?;
    if !blocking(move || o.store.remove_favorite(id).map_err(internal)).await? {
        return Err(ApiError::not_found());
    }
    changed(&app, "favorites", None);
    ok()
}

async fn playlists(State(app): State<AppState>) -> ApiResult {
    let o = app.player.online()?;
    blocking(move || Ok(Json(json!({"playlists": o.store.playlists().map_err(internal)?})))).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlaylistReq {
    /// Needed unless `source` is given (then its title by default).
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    entries: Vec<Item>,
    /// An online playlist's address: its videos are fetched (instead of
    /// `entries`), and the playlist can be updated from there later.
    #[serde(default)]
    source: Option<String>,
}

/// A new playlist: empty, of the entries given, or a copy of an online
/// playlist (`source`).
async fn playlist_create(State(app): State<AppState>, Body(r): Body<PlaylistReq>) -> ApiResult {
    let o = app.player.online()?;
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
    changed(&app, "playlists", Some(p.id));
    Ok(Json(json!(p)))
}

/// Fetch a playlist taken from an online one anew: its entries become the
/// online playlist's videos as they are now (the name stays).
async fn playlist_update(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let o = app.player.online()?;
    let store = o.clone();
    let source = blocking(move || Ok(store.store.source(id)?))
        .await?
        .ok_or_else(|| ApiError::bad("this playlist was not taken from an online playlist"))?;
    let (_, videos) = o.ytdlp.playlist(&source).await?;
    let p = blocking(move || Ok(o.store.replace_entries(id, videos)?)).await?;
    changed(&app, "playlists", Some(id));
    Ok(Json(json!(p)))
}

async fn playlist(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let o = app.player.online()?;
    let (p, entries) =
        blocking(move || o.store.playlist(id).map_err(internal)?.ok_or_else(ApiError::not_found)).await?;
    Ok(Json(json!({"playlist": p, "entries": entries})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RenameReq {
    name: String,
}

async fn playlist_rename(State(app): State<AppState>, Path(id): Path<i64>, Body(r): Body<RenameReq>) -> ApiResult {
    let o = app.player.online()?;
    let p = blocking(move || Ok(o.store.rename_playlist(id, &r.name)?)).await?;
    changed(&app, "playlists", Some(id));
    Ok(Json(json!(p)))
}

async fn playlist_delete(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let o = app.player.online()?;
    if !blocking(move || o.store.delete_playlist(id).map_err(internal)).await? {
        return Err(ApiError::not_found());
    }
    changed(&app, "playlists", Some(id));
    ok()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EntriesReq {
    entries: Vec<Item>,
    /// Insert before this entry (default: at the end).
    #[serde(default)]
    index: Option<usize>,
}

/// Add videos to a playlist; optional `If-Match: "<version>"`.
async fn entries_add(
    State(app): State<AppState>,
    Path(id): Path<i64>,
    IfMatch(v): IfMatch,
    Body(r): Body<EntriesReq>,
) -> ApiResult {
    let o = app.player.online()?;
    let p = blocking(move || Ok(o.store.add_entries(id, r.entries, r.index, v)?)).await?;
    changed(&app, "playlists", Some(id));
    Ok(Json(json!(p)))
}

async fn entry_remove(
    State(app): State<AppState>,
    Path((id, index)): Path<(i64, usize)>,
    IfMatch(v): IfMatch,
) -> ApiResult {
    let o = app.player.online()?;
    let p = blocking(move || Ok(o.store.remove_entry(id, index, v)?)).await?;
    changed(&app, "playlists", Some(id));
    Ok(Json(json!(p)))
}

async fn entry_move(
    State(app): State<AppState>,
    Path(id): Path<i64>,
    IfMatch(v): IfMatch,
    Body(r): Body<super::playlists::EntryMove>,
) -> ApiResult {
    let o = app.player.online()?;
    let p = blocking(move || Ok(o.store.move_entry(id, r.from, r.to, v)?)).await?;
    changed(&app, "playlists", Some(id));
    Ok(Json(json!(p)))
}

async fn history(State(app): State<AppState>) -> ApiResult {
    let o = app.player.online()?;
    blocking(move || Ok(Json(json!({"history": o.store.history().map_err(internal)?})))).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HistoryQ {
    /// One video; none: all.
    url: Option<String>,
}

async fn history_clear(State(app): State<AppState>, Query(q): Query<HistoryQ>) -> ApiResult {
    let o = app.player.online()?;
    let n = blocking(move || o.store.clear_history(q.url.as_deref()).map_err(internal)).await?;
    changed(&app, "history", None);
    Ok(Json(json!({"removed": n})))
}
