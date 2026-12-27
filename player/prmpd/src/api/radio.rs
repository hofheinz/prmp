//! Internet radio.

use super::*;
use crate::player::radio_ctl::RadioPick;
use crate::radio::{Change, EditError, Search, Station, valid_uuid};
use std::time::UNIX_EPOCH;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/radio/search", get(search))
        .route("/radio/play", post(play))
        .route("/radio/favorites", get(favorites).post(favorite_add))
        .route("/radio/favorites/{id}", put(favorite_put).delete(favorite_delete))
        .route("/radio/favorites/{id}/move", post(favorite_move))
        .route("/radio/favorites/{id}/logo", get(logo))
        .route("/radio/recent", get(recent).delete(recent_clear))
}

impl From<EditError> for ApiError {
    fn from(e: EditError) -> Self {
        use EditError as E;
        match e {
            E::NotFound => Self::not_found(),
            E::Bad(m) => Self::bad(m),
            E::Db(e) => internal(e),
        }
    }
}

fn changed(app: &AppState, what: &str) {
    app.player.radio_refresh();
    app.player.emit(json!({"type": "radio", "what": what}));
}

/// Search the radio-browser.info directory (the player asks it now).
async fn search(State(app): State<AppState>, Query(q): Query<Search>) -> ApiResult {
    let r = app.player.radio()?;
    let text = q.q.trim().to_string();
    let found = blocking(move || {
        let found = r.directory.search(&q)?;
        Ok(r.store.annotate(found))
    })
    .await?;
    Ok(Json(json!({"query": text, "stations": found})))
}

async fn favorites(State(app): State<AppState>) -> ApiResult {
    let r = app.player.radio()?;
    blocking(move || Ok(Json(json!({"favorites": r.store.favorites().map_err(internal)?})))).await
}

#[derive(Deserialize)]
struct AddReq {
    #[serde(flatten)]
    station: Station,
    /// Where in the list (default: at the end).
    #[serde(default)]
    index: Option<usize>,
    #[serde(flatten)]
    _more: NoMore,
}

/// Add a favourite (from a search, or a name and stream address); one
/// already there is updated. The player fetches its logo (once).
async fn favorite_add(State(app): State<AppState>, Body(req): Body<AddReq>) -> ApiResult {
    let r = app.player.radio()?;
    let r2 = r.clone();
    let fav = blocking(move || Ok(r2.store.add_favorite(req.station, req.index)?)).await?;
    changed(&app, "favorites");
    if let (Some(id), Some(url), false, true) = (fav.fav_id, fav.favicon.clone(), fav.has_logo, app.net.enabled()) {
        let app2 = app.clone();
        tokio::task::spawn_blocking(move || match r.directory.fetch_logo(&url) {
            Ok(data) => {
                if r.store.set_logo(id, &data).unwrap_or(false) {
                    changed(&app2, "favorites");
                }
            }
            Err(e) => tracing::info!("radio: logo of \"{}\": {e}", fav.name),
        });
    }
    let r = app.player.radio()?;
    let id = fav.fav_id.unwrap_or_default();
    blocking(move || Ok(Json(json!(r.store.favorite(id).map_err(internal)?.ok_or_else(ApiError::not_found)?)))).await
}

/// Rename a favourite or change its stream address (`{"name", "url"}`).
async fn favorite_put(State(app): State<AppState>, Path(id): Path<i64>, Body(c): Body<Change>) -> ApiResult {
    let r = app.player.radio()?;
    let s = blocking(move || Ok(r.store.change(id, c)?)).await?;
    changed(&app, "favorites");
    Ok(Json(json!(s)))
}

async fn favorite_delete(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let r = app.player.radio()?;
    if !blocking(move || r.store.remove_favorite(id).map_err(internal)).await? {
        return Err(ApiError::not_found());
    }
    changed(&app, "favorites");
    ok()
}

async fn favorite_move(State(app): State<AppState>, Path(id): Path<i64>, Body(m): Body<MoveReq>) -> ApiResult {
    let r = app.player.radio()?;
    let list = blocking(move || Ok(r.store.move_favorite(id, m.to)?)).await?;
    changed(&app, "favorites");
    Ok(Json(json!({"favorites": list})))
}

async fn logo(State(app): State<AppState>, Path(id): Path<i64>, headers: HeaderMap) -> Response {
    let Ok(r) = app.player.radio() else { return ApiError::not_found().into_response() };
    let Ok(Ok(Some((data, fetched)))) = tokio::task::spawn_blocking(move || r.store.logo(id)).await else {
        return ApiError::not_found().into_response();
    };
    image_response(&headers, data, UNIX_EPOCH + Duration::from_secs(fetched.max(0) as u64))
}

async fn recent(State(app): State<AppState>) -> ApiResult {
    let r = app.player.radio()?;
    blocking(move || Ok(Json(json!({"recent": r.store.recent().map_err(internal)?})))).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RecentQ {
    /// One station (its stream address); none: all.
    url: Option<String>,
}

async fn recent_clear(State(app): State<AppState>, Query(q): Query<RecentQ>) -> ApiResult {
    let r = app.player.radio()?;
    let n = blocking(move || r.store.clear_recent(q.url.as_deref()).map_err(internal)).await?;
    changed(&app, "recent");
    Ok(Json(json!({"removed": n})))
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct PlayReq {
    /// A favourite's id.
    favorite: Option<i64>,
    /// A station as listed (search results, recent).
    item: Option<Station>,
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
async fn play(State(app): State<AppState>, Body(r): Body<PlayReq>) -> ApiResult {
    app.player.radio()?;
    if let Some(uuid) = r.uuid {
        if r.favorite.is_some() || r.item.is_some() || r.url.is_some() || r.step.is_some() || r.number.is_some() {
            return Err(ApiError::bad("give one of favorite, item, url, uuid, step or number"));
        }
        let s = by_uuid(&app, uuid).await?;
        app.player.radio_play(RadioPick::Station(Box::new(s)), r.force).await?;
        return status_now(&app);
    }
    let pick = match (r.favorite, r.item, r.url, r.step, r.number) {
        (Some(id), None, None, None, None) => RadioPick::Favorite(id),
        (None, Some(s), None, None, None) => RadioPick::Station(Box::new(s)),
        (None, None, Some(url), None, None) => {
            RadioPick::Station(Box::new(Station { name: r.name.unwrap_or_default(), url, ..Default::default() }))
        }
        (None, None, None, Some(s), None) if s != 0 => RadioPick::Step(s.signum()),
        (None, None, None, None, Some(n)) => RadioPick::Number(n),
        (None, None, None, None, None) => RadioPick::Last,
        _ => return Err(ApiError::bad("give one of favorite, item, url, uuid, step or number")),
    };
    app.player.radio_play(pick, r.force).await?;
    status_now(&app)
}

/// A station by its directory id: a favourite, one played lately, else
/// from the directory.
async fn by_uuid(app: &AppState, uuid: String) -> Result<Station, ApiError> {
    let r = app.player.radio()?;
    if !valid_uuid(&uuid) {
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
        r.directory.by_uuid(&uuid)?.ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "not_found", "no such station"))
    })
    .await
}
