//! The music library, pictures of artists, lyrics and MusicBrainz.

use super::*;
use crate::artist_images::{ArtistError, file_title, single_mbid};
use prmp_library::{CoverError, CoverImage, Library};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/music/stats", get(stats))
        .route("/music/rescan", post(rescan))
        .route("/music/artists", get(artists))
        .route("/music/artists/images-missing", get(images_job).post(images_job_start).delete(images_job_cancel))
        .route("/music/artist", get(artist))
        .route("/music/artist/image", get(artist_image).delete(artist_image_delete))
        .route("/music/artist/image/lookup", post(artist_image_lookup))
        .route("/music/artist/image/candidates", get(artist_image_candidates))
        .route("/music/artist/image/preview", get(artist_image_preview))
        .route("/music/albums", get(albums))
        .route("/music/albums/{id}", get(album))
        .route("/music/albums/{id}/cover", get(cover))
        .route("/music/tracks/{id}", get(track))
        .route("/music/tracks/{id}/lyrics", get(lyrics).put(lyrics_put).delete(lyrics_delete))
        .route("/music/lyrics", delete(lyrics_clear))
        .route("/music/lyrics/missing", get(lyrics_missing))
        .route("/music/search", get(search))
        .route("/music/catalog", get(catalog))
        .route("/music/mbid/{mbid}", get(by_mbid))
        .route(
            "/music/musicbrainz/{kind}/{id}",
            get(mb_get).put(mb_put).layer(DefaultBodyLimit::max(crate::metadata::MAX_MB_PAGE)),
        )
}

/// Ask the library, off the async worker.
async fn from<T: Send + 'static>(
    app: &AppState,
    f: impl FnOnce(&Library) -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    let lib = app.player.lib.clone();
    blocking(move || f(&lib)).await
}

async fn stats(State(app): State<AppState>) -> ApiResult {
    let (tracks, albums, artists) = from(&app, |lib| Ok(lib.counts()?)).await?;
    Ok(Json(json!({"tracks": tracks, "albums": albums, "artists": artists, "scan": app.scan.status()})))
}

async fn rescan(State(app): State<AppState>) -> ApiResult {
    if !app.player.music_enabled() {
        return Err(Off(Part::Music).into());
    }
    if app.scan.start(app.player.clone()) { ok() } else { Err(ApiError::conflict("busy", "a scan is already running")) }
}

const PAGE: i64 = 100;

/// Part of a list: from `offset`, at most `limit` (1 to 500).
fn part(offset: Option<i64>, limit: Option<i64>) -> (i64, i64) {
    (offset.unwrap_or(0).max(0), limit.unwrap_or(PAGE).clamp(1, 500))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArtistsQ {
    offset: Option<i64>,
    limit: Option<i64>,
}

async fn artists(State(app): State<AppState>, Query(q): Query<ArtistsQ>) -> ApiResult {
    let (offset, limit) = part(q.offset, q.limit);
    let images = app.artist_images.clone();
    from(&app, move |lib| {
        let mut p = lib.artists(offset, limit)?;
        p.items.iter_mut().for_each(|a| with_download(&images, a));
        Ok(Json(json!(p)))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AlbumsQ {
    offset: Option<i64>,
    limit: Option<i64>,
    artist: Option<String>,
    release_group: Option<String>,
    /// artist (the usual order), title, year or added.
    #[serde(default)]
    sort: AlbumSort,
}

async fn albums(State(app): State<AppState>, Query(q): Query<AlbumsQ>) -> ApiResult {
    let (offset, limit) = part(q.offset, q.limit);
    let p = from(&app, move |lib| {
        Ok(lib.albums(q.artist.as_deref(), q.release_group.as_deref(), q.sort, offset, limit)?)
    });
    Ok(Json(json!(p.await?)))
}

async fn album(State(app): State<AppState>, Path(id): Path<String>) -> ApiResult {
    from(&app, move |lib| Ok(Json(json!({"album": lib.album(&id)?, "tracks": lib.album_tracks(&id)?})))).await
}

async fn track(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    // Pairs of name and value.
    from(&app, move |lib| Ok(Json(json!({"track": lib.track(id)?, "tags": lib.track_tags(id)?})))).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchQ {
    q: String,
    limit: Option<i64>,
}

async fn search(State(app): State<AppState>, Query(q): Query<SearchQ>) -> ApiResult {
    if q.q.len() > 200 {
        return Err(ApiError::bad("query too long"));
    }
    let limit = q.limit.unwrap_or(50).clamp(1, 200);
    let images = app.artist_images.clone();
    from(&app, move |lib| {
        let mut found = lib.search(&q.q, limit)?;
        found.artists.iter_mut().for_each(|a| with_download(&images, a));
        Ok(Json(json!(found)))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogQ {
    /// The version the client has; if still current, only the version is sent.
    version: Option<String>,
}

async fn catalog(State(app): State<AppState>, Query(q): Query<CatalogQ>) -> ApiResult {
    from(&app, move |lib| {
        let current = lib.catalog_version()?;
        if q.version.as_deref() == Some(current.as_str()) {
            return Ok(Json(json!({"version": current, "unchanged": true})));
        }
        Ok(Json(json!(lib.catalog()?)))
    })
    .await
}

async fn by_mbid(State(app): State<AppState>, Path(mbid): Path<String>) -> ApiResult {
    if !crate::util::is_mbid(&mbid) {
        return Err(ApiError::bad("not a MusicBrainz ID"));
    }
    from(&app, move |lib| Ok(Json(json!(lib.by_mbid(&mbid.to_ascii_lowercase())?)))).await
}

// ---- covers and pictures of artists ----

impl From<CoverError> for ApiError {
    fn from(_: CoverError) -> Self {
        // Also a picture that cannot be read: as if there were none.
        Self::not_found()
    }
}

impl From<ArtistError> for ApiError {
    fn from(e: ArtistError) -> Self {
        match e {
            ArtistError::NotFound(m) => Self::new(StatusCode::NOT_FOUND, "no_picture", m),
            ArtistError::Ambiguous(_) => Self::conflict("ambiguous", e.to_string()),
            ArtistError::Net(e) => e.into(),
            ArtistError::Store(m) => internal(m),
        }
    }
}

fn picture(headers: &HeaderMap, i: CoverImage) -> Response {
    image_response(headers, i.data, i.modified)
}

async fn cover(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<SizeQ>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    size_offered(q.size)?;
    let covers = app.covers.clone();
    Ok(picture(&headers, from(&app, move |lib| Ok(covers.get(lib, &id, q.size)?)).await?))
}

/// A downloaded picture is shown instead of one from the folders (it was
/// asked for).
pub(super) fn with_download(images: &crate::artist_images::ArtistImages, a: &mut prmp_library::Artist) {
    let mbid = crate::artist_images::single_mbid(a.mbid.as_deref());
    if let Some((_, version)) = images.image(&a.name, mbid.as_deref()) {
        a.has_image = true;
        a.image_version = version;
    }
}

/// The library's artist by name (404 if there is none), with its MBID.
fn lib_artist(app: &AppState, name: &str) -> Result<(prmp_library::Artist, Option<String>), ApiError> {
    let a = app.player.lib.artist(name)?;
    let mbid = crate::artist_images::single_mbid(a.mbid.as_deref());
    Ok((a, mbid))
}

/// An artist, by name (names may hold slashes: not part of the address).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArtistQ {
    name: String,
}

/// An artist with where its picture comes from and, if it was
/// downloaded, its source, author and licence (or that nothing was found).
async fn artist(State(app): State<AppState>, Query(q): Query<ArtistQ>) -> ApiResult {
    blocking(move || {
        let (mut a, mbid) = lib_artist(&app, &q.name)?;
        let local = a.has_image;
        with_download(&app.artist_images, &mut a);
        let download = app.artist_images.find(&a.name, mbid.as_deref()).map(|e| e.info.clone());
        let downloaded = download.as_ref().is_some_and(|d| d.state == crate::artist_images::State::Image);
        let source = if downloaded { Some("download") } else { local.then_some("folder") };
        Ok(Json(json!({"artist": a, "source": source, "download": download})))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArtistImageQ {
    name: String,
    size: Option<u32>,
    /// The wide backdrop instead of the picture.
    #[serde(default)]
    fanart: bool,
    /// For the client's cache only: the picture's version.
    #[allow(dead_code)]
    v: Option<String>,
}

async fn artist_image(
    State(app): State<AppState>,
    Query(q): Query<ArtistImageQ>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    size_offered(q.size)?;
    let img = blocking(move || {
        let (a, mbid) = lib_artist(&app, &q.name)?;
        let downloaded = if q.fanart { None } else { app.artist_images.image(&a.name, mbid.as_deref()) };
        let path = match downloaded {
            Some((p, _)) => p,
            None => app.player.lib.artist_image(&a.name, q.fanart)?.ok_or_else(ApiError::not_found)?,
        };
        Ok(app.covers.file(&path, q.size)?)
    });
    Ok(picture(&headers, img.await?))
}

/// The MusicBrainz artist picked in the app.
fn picked(mbid: Option<&str>) -> Result<Option<String>, ApiError> {
    let id = |m| single_mbid(Some(m)).ok_or_else(|| ApiError::bad("not a MusicBrainz ID"));
    mbid.map(id).transpose()
}

/// A picture on Commons (`File:…`).
fn commons(file: &str) -> Result<String, ApiError> {
    file_title(file).ok_or_else(|| ApiError::bad("not a file name"))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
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
async fn artist_image_lookup(State(app): State<AppState>, Body(r): Body<ArtistLookupReq>) -> ApiResult {
    let pick = picked(r.mbid.as_deref())?;
    let file = r.file.as_deref().map(commons).transpose()?;
    app.downloads()?;
    let (a, name) = (app.clone(), r.name.clone());
    let found = blocking(move || {
        let (artist, mbid) = lib_artist(&a, &r.name)?;
        let (images, sites) = (&a.artist_images, Default::default());
        let (mbid, pick, file) = (mbid.as_deref(), pick.as_deref(), file.as_deref());
        Ok(crate::artist_images::fetch(&a.net, sites, images, &artist.name, mbid, pick, file))
    })
    .await?;
    app.player.emit(json!({"type": "artist_image", "name": name}));
    Ok(Json(json!({"download": found?})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CandidatesQ {
    name: String,
    /// The MusicBrainz artist; left out: those called like this one.
    mbid: Option<String>,
}

/// Pictures to choose from.
async fn artist_image_candidates(State(app): State<AppState>, Query(q): Query<CandidatesQ>) -> ApiResult {
    let pick = picked(q.mbid.as_deref())?;
    app.downloads()?;
    blocking(move || {
        let (a, mbid) = lib_artist(&app, &q.name)?;
        let f = crate::artist_images::Finder::new(&app.net, Default::default());
        let c = f.candidates(&a.name, pick.or(mbid).as_deref(), &app.artist_images)?;
        Ok(Json(json!({"candidates": c})))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PreviewQ {
    file: String,
}

/// A small copy of a picture to choose from (after `candidates`).
async fn artist_image_preview(
    State(app): State<AppState>,
    Query(q): Query<PreviewQ>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let file = commons(&q.file)?;
    let img = blocking(move || {
        let p = app.artist_images.preview(&file).ok_or_else(ApiError::not_found)?;
        Ok(app.covers.file(&p, None)?)
    });
    Ok(picture(&headers, img.await?))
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

async fn images_job(State(app): State<AppState>) -> ApiResult {
    Ok(Json(json!(app.artist_images.job.state())))
}

/// Look up pictures of all artists without one (in the folders or
/// downloaded) that were never looked up, one after the other in the
/// background; answers the job's state.
async fn images_job_start(State(app): State<AppState>) -> ApiResult {
    app.downloads()?;
    if app.artist_images.job.begin() {
        tokio::spawn(artist_images_job(app.clone()));
    }
    images_job(State(app)).await
}

async fn images_job_cancel(State(app): State<AppState>) -> ApiResult {
    app.artist_images.job.cancel();
    images_job(State(app)).await
}

async fn artist_images_job(app: AppState) {
    use crate::artist_images::is_various;
    use crate::job::Outcome;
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
    let one = |(name, mbid): (String, Option<String>)| {
        let app = app.clone();
        async move {
            let (net, images, n) = (app.net.clone(), app.artist_images.clone(), name.clone());
            let r = tokio::task::spawn_blocking(move || {
                crate::artist_images::fetch(&net, Default::default(), &images, &n, mbid.as_deref(), None, None)
            })
            .await;
            let failed = |e: String| json!({"name": name, "error": e});
            let r = match r {
                Ok(Ok(_)) => Outcome::Found,
                Ok(Err(ArtistError::NotFound(_) | ArtistError::Ambiguous(_))) => Outcome::NotFound,
                Ok(Err(ArtistError::Net(e))) => return Outcome::net(&e, failed),
                Ok(Err(e)) => return Outcome::Failed(failed(e.to_string())),
                Err(e) => return Outcome::Failed(failed(e.to_string())),
            };
            app.player.emit(json!({"type": "artist_image", "name": name}));
            r
        }
    };
    // Gentle on Wikimedia (MusicBrainz has its own pause).
    app.artist_images.job.run(todo, Duration::from_millis(300), |e| app.player.emit(e), one).await;
}

// ---- lyrics ----

/// Lyrics from the library (`.lrc` file or tag), else from the metadata
/// folder the apps fill. `found: false, cached: false`: nobody looked yet.
async fn lyrics(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let meta = app.meta.clone();
    from(&app, move |lib| {
        let track = lib.track(id)?;
        if let Some(l) = lib.lyrics(id)? {
            return Ok(Json(json!({"found": true, "cached": false, "text": l.text, "synced": l.synced,
                                  "instrumental": false, "source": l.source})));
        }
        Ok(Json(match meta.lyrics(&track.path) {
            Some(c) => json!({"found": c.text.is_some(), "cached": true, "text": c.text, "synced": c.synced,
                              "instrumental": c.instrumental, "source": c.source, "fetched": c.fetched}),
            None => json!({"found": false, "cached": false}),
        }))
    })
    .await
}

async fn lyrics_put(
    State(app): State<AppState>,
    Path(id): Path<i64>,
    Body(c): Body<crate::lyrics::Cached>,
) -> ApiResult {
    c.check().map_err(ApiError::bad)?;
    let meta = app.meta.clone();
    from(&app, move |lib| meta.set_lyrics(&lib.track(id)?.path, &c).map_err(internal)).await?;
    app.player.emit(json!({"type": "lyrics", "track": id}));
    ok()
}

async fn lyrics_delete(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let meta = app.meta.clone();
    let removed = from(&app, move |lib| Ok(meta.delete_lyrics(&lib.track(id)?.path))).await?;
    app.player.emit(json!({"type": "lyrics", "track": id}));
    Ok(Json(json!({"removed": removed})))
}

/// Remove all looked-up lyrics; answers how many.
async fn lyrics_clear(State(app): State<AppState>) -> ApiResult {
    let meta = app.meta.clone();
    let removed = blocking(move || Ok(meta.clear_lyrics())).await?;
    app.player.emit(json!({"type": "lyrics"}));
    Ok(Json(json!({"removed": removed})))
}

/// Tracks nobody has looked up lyrics for yet (none in the metadata
/// folder; lyrics in the files themselves are not checked here).
async fn lyrics_missing(State(app): State<AppState>) -> ApiResult {
    let meta = app.meta.clone();
    from(&app, move |lib| {
        let new = lib.track_paths()?.into_iter().filter(|(_, p, _)| meta.lyrics(p).is_none());
        let ids: Vec<i64> = new.map(|(id, _, _)| id).collect();
        Ok(Json(json!({"tracks": lib.tracks(&ids)?})))
    })
    .await
}

// ---- MusicBrainz ----

/// A MusicBrainz page an app fetched earlier (404: not yet).
async fn mb_get(State(app): State<AppState>, Path((kind, id)): Path<(String, String)>) -> Result<Response, ApiError> {
    let page = blocking(move || Ok(app.meta.musicbrainz(&kind, &id))).await?;
    let page = page.ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "not_found", "not fetched yet"))?;
    Ok(([(header::CONTENT_TYPE, "application/json")], page).into_response())
}

async fn mb_put(State(app): State<AppState>, Path((kind, id)): Path<(String, String)>, Raw(b): Raw) -> ApiResult {
    blocking(move || app.meta.set_musicbrainz(&kind, &id, &b).map_err(|e| ApiError::bad(e.to_string()))).await?;
    ok()
}
