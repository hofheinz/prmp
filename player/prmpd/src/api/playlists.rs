//! Playlists and favourites.

use super::*;
use crate::playlists::{self, Entry, FavKind, PlError};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/music/playlists", get(pl_list).post(pl_create))
        .route("/music/playlists/import", post(pl_import))
        .route("/music/playlists/{id}", get(pl_get).put(pl_rename).delete(pl_delete))
        .route("/music/playlists/{id}/entries", post(pl_add).put(pl_replace))
        .route("/music/playlists/{id}/entries/{index}", delete(pl_remove))
        .route("/music/playlists/{id}/move", post(pl_move))
        .route("/music/playlists/{id}/queue", post(pl_queue))
        .route("/music/playlists/{id}/m3u8", get(pl_export))
        .route("/music/favorites", get(fav_list))
        .route("/music/favorites/{kind}/{id}", put(fav_put).delete(fav_delete))
}

impl From<PlError> for ApiError {
    fn from(e: PlError) -> Self {
        match e {
            PlError::NotFound => Self::not_found(),
            PlError::Conflict(_) => Self::new(StatusCode::PRECONDITION_FAILED, "version_conflict", e.to_string()),
            PlError::BadRequest(m) => Self::bad(m),
            PlError::Db(e) => internal(e),
        }
    }
}

fn pl_changed(app: &AppState, id: i64) {
    app.player.emit(json!({"type": "playlists", "playlist": id}));
}

/// Which tracks a playlist request adds: track IDs, an album, the queue.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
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
    #[serde(flatten)]
    _no_more: NoMore,
}

async fn pl_create(State(app): State<AppState>, Body(r): Body<PlCreate>) -> ApiResult {
    let a = app.clone();
    let s = blocking(move || Ok(a.player.db.playlist_create(&r.name, &r.tracks.entries(&a)?)?)).await?;
    pl_changed(&app, s.id);
    Ok(Json(json!(s)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportQ {
    name: Option<String>,
}

/// Body: the M3U/M3U8 file (UTF-8).
async fn pl_import(State(app): State<AppState>, Query(q): Query<ImportQ>, Raw(b): Raw) -> ApiResult {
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
#[serde(deny_unknown_fields)]
struct RenameReq {
    name: String,
}

async fn pl_rename(
    State(app): State<AppState>,
    Path(id): Path<i64>,
    IfMatch(v): IfMatch,
    Body(r): Body<RenameReq>,
) -> ApiResult {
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
    index: Option<usize>,
    #[serde(flatten)]
    tracks: PlTracks,
    #[serde(flatten)]
    _no_more: NoMore,
}

async fn pl_add(
    State(app): State<AppState>,
    Path(id): Path<i64>,
    IfMatch(v): IfMatch,
    Body(r): Body<PlAdd>,
) -> ApiResult {
    let a = app.clone();
    let s = blocking(move || {
        let new = r.tracks.entries(&a)?;
        Ok(a.player.db.playlist_edit(id, v, |e| {
            let at = r.index.unwrap_or(e.len()).min(e.len());
            e.splice(at..at, new);
            Ok(())
        })?)
    })
    .await?;
    pl_changed(&app, id);
    Ok(Json(json!(s)))
}

/// Replace what is in it.
async fn pl_replace(
    State(app): State<AppState>,
    Path(id): Path<i64>,
    IfMatch(v): IfMatch,
    Body(r): Body<PlTracks>,
) -> ApiResult {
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

async fn pl_remove(
    State(app): State<AppState>,
    Path((id, index)): Path<(i64, usize)>,
    IfMatch(v): IfMatch,
) -> ApiResult {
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
#[serde(deny_unknown_fields)]
pub(super) struct EntryMove {
    pub from: usize,
    /// Index after removing the entry.
    pub to: usize,
}

async fn pl_move(
    State(app): State<AppState>,
    Path(id): Path<i64>,
    IfMatch(v): IfMatch,
    Body(r): Body<EntryMove>,
) -> ApiResult {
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlQueue {
    #[serde(default)]
    mode: AddMode,
    #[serde(default)]
    play: bool,
    #[serde(default)]
    force: bool,
}

/// Put the playlist into the queue. `item_ids[i]` is the queue item of entry
/// `i` (null if its track is missing), so a client can start at any entry.
async fn pl_queue(State(app): State<AppState>, Path(id): Path<i64>, Body(r): Body<PlQueue>) -> ApiResult {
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
                    let mut artist = lib.artist(&f.title).ok();
                    artist.iter_mut().for_each(|r| super::music::with_download(&a.artist_images, r));
                    v["artist"] = json!(artist);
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
