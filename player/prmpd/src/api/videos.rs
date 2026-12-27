//! The video library.

use super::*;
use crate::video::library::{VideoSort, is_imdb};
use crate::video::lookup::LookupError;
use crate::video::{Kind, Video, Videos};
use std::sync::atomic::Ordering;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/videos", get(list))
        .route("/videos/rescan", post(rescan))
        .route("/videos/export-metadata", post(export))
        .route("/videos/lookup/search", get(lookup_search))
        .route("/videos/lookup-missing", get(lookup_job).post(lookup_job_start).delete(lookup_job_cancel))
        .route("/videos/{id}", get(video))
        .route("/videos/{id}/play", post(play))
        .route("/videos/{id}/state", delete(state_reset))
        .route("/videos/{id}/titles", get(titles))
        .route("/videos/{id}/titles/{title}/episode", put(title_episode))
        .route("/videos/{id}/titles/{title}/name", put(title_name))
        .route("/videos/{id}/main-title", put(main_title))
        .route("/videos/{id}/episodes", put(episodes))
        .route("/videos/{id}/details", put(details_put).delete(details_delete))
        .route("/videos/{id}/lookup", post(lookup))
        .route(
            "/videos/{id}/poster",
            get(poster).put(poster_put).layer(DefaultBodyLimit::max(crate::metadata::MAX_POSTER + 1024)),
        )
}

/// The videos, with their library on.
fn videos(app: &AppState) -> Result<Arc<Videos>, Off> {
    app.player.videos().filter(|v| v.has_library).cloned().ok_or(Off(Part::Videos))
}

/// Do something with one video, off the async worker (404: no such video).
async fn with<T: Send + 'static>(
    v: &Arc<Videos>,
    id: i64,
    f: impl FnOnce(&Videos, &Video) -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    let v = v.clone();
    blocking(move || f(&v, &v.lib.get(id).map_err(internal)?.ok_or_else(ApiError::not_found)?)).await
}

fn refused(e: anyhow::Error) -> ApiError {
    ApiError::bad(e.to_string())
}

fn changed(app: &AppState, id: i64) {
    app.player.emit(json!({"type": "videos", "changed": id}));
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListQ {
    #[serde(default)]
    sort: VideoSort,
}

async fn list(State(app): State<AppState>, Query(q): Query<ListQ>) -> ApiResult {
    let v = videos(&app)?;
    let scanning = v.scanning.load(Ordering::SeqCst);
    let list = blocking(move || v.lib.list(q.sort).map_err(internal)).await?;
    Ok(Json(json!({"videos": list, "scanning": scanning})))
}

async fn rescan(State(app): State<AppState>) -> ApiResult {
    let v = videos(&app)?;
    if v.scanning.load(Ordering::SeqCst) {
        return Err(ApiError::conflict("busy", "a scan is already running"));
    }
    let p = app.player.clone();
    tokio::spawn(async move { crate::video::rescan(&p, &v, true).await });
    ok()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExportReq {
    /// Only this video (default: all).
    id: Option<i64>,
}

/// Write the metadata files (`.prmp.toml`) into the metadata folder's
/// `export/`, mirroring the library.
async fn export(State(app): State<AppState>, Body(r): Body<ExportReq>) -> ApiResult {
    let v = videos(&app)?;
    let report = blocking(move || v.lib.export_files(r.id).map_err(refused)).await?;
    let (failed, done) = (report.failed.len(), report.files.len());
    if failed > 0 {
        tracing::warn!("metadata export: {failed} of {} failed", failed + done);
    }
    Ok(Json(json!(report)))
}

async fn video(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    with(&videos(&app)?, id, |v, video| {
        Ok(Json(json!({"video": video, "details": v.lib.details(video).map_err(internal)?})))
    })
    .await
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlayReq {
    /// Continue where it was left (default).
    #[serde(default = "yes")]
    resume: bool,
    title: Option<i64>,
    #[serde(default)]
    force: bool,
}

async fn play(State(app): State<AppState>, Path(id): Path<i64>, Body(r): Body<PlayReq>) -> ApiResult {
    app.player.video_play(id, r.resume, r.title, r.force).await?;
    status_now(&app)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TitleQ {
    title: Option<i64>,
}

/// Forget where it was left and what was watched, of one title or all.
async fn state_reset(State(app): State<AppState>, Path(id): Path<i64>, Query(q): Query<TitleQ>) -> ApiResult {
    with(&videos(&app)?, id, move |v, video| v.lib.reset_state(video, q.title).map_err(internal)).await?;
    changed(&app, id);
    ok()
}

// ---- the titles of a disc ----

async fn titles(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    titles_of(&videos(&app)?, id).await
}

async fn titles_of(v: &Arc<Videos>, id: i64) -> ApiResult {
    let video = with(v, id, |_, video| Ok(video.clone())).await?;
    Ok(Json(json!(v.titles(&video).await.map_err(internal)?)))
}

/// Change something about them; answers them as they are then.
async fn titles_change(
    app: &AppState,
    id: i64,
    f: impl FnOnce(&Videos, &Video) -> Result<(), ApiError> + Send + 'static,
) -> ApiResult {
    let v = videos(app)?;
    with(&v, id, f).await?;
    changed(app, id);
    titles_of(&v, id).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MainTitleReq {
    /// The title to play by default; null: guess again.
    title: Option<i64>,
}

async fn main_title(State(app): State<AppState>, Path(id): Path<i64>, Body(r): Body<MainTitleReq>) -> ApiResult {
    titles_change(&app, id, move |v, video| {
        if video.series || video.kind == Kind::File {
            return Err(ApiError::bad("not a film disc"));
        }
        v.lib.set_main_title(video, r.title).map_err(refused)
    })
    .await
}

fn series(video: &Video) -> Result<(), ApiError> {
    if video.series { Ok(()) } else { Err(ApiError::bad("not a disc of a series")) }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EpisodesReq {
    /// Number of the first episode on the disc; null: count again.
    first: Option<i32>,
}

async fn episodes(State(app): State<AppState>, Path(id): Path<i64>, Body(r): Body<EpisodesReq>) -> ApiResult {
    titles_change(&app, id, move |v, video| {
        series(video)?;
        v.lib.set_first_episode(video, r.first).map_err(refused)
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TitleEpisodeReq {
    /// The episode number of the title; 0: not an episode; null: counted.
    episode: Option<i32>,
    /// The season, if not the disc's (0.6.11).
    season: Option<i32>,
    /// Episodes the title holds, from `episode` on (0.7.3; default 1).
    count: Option<i32>,
}

async fn title_episode(
    State(app): State<AppState>,
    Path((id, title)): Path<(i64, i64)>,
    Body(r): Body<TitleEpisodeReq>,
) -> ApiResult {
    titles_change(&app, id, move |v, video| {
        series(video)?;
        v.lib.set_title_episodes(video, title, r.episode, r.season, r.count.unwrap_or(1)).map_err(refused)
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TitleNameReq {
    /// The title's name; null or "": the one from the episode guide.
    name: Option<String>,
}

/// Name a disc title (0.7.3), e.g. a double episode that the episode
/// guide lists as two parts.
async fn title_name(
    State(app): State<AppState>,
    Path((id, title)): Path<(i64, i64)>,
    Body(r): Body<TitleNameReq>,
) -> ApiResult {
    titles_change(&app, id, move |v, video| v.lib.set_title_name(video, title, r.name.as_deref()).map_err(refused))
        .await
}

// ---- details and posters ----

async fn details_put(State(app): State<AppState>, Path(id): Path<i64>, Body(d): Body<Value>) -> ApiResult {
    with(&videos(&app)?, id, move |v, video| v.lib.set_details(video, &d).map_err(refused)).await?;
    changed(&app, id);
    ok()
}

async fn details_delete(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    with(&videos(&app)?, id, |v, video| v.lib.clear_details(video).map_err(internal)).await?;
    changed(&app, id);
    ok()
}

async fn poster_put(State(app): State<AppState>, Path(id): Path<i64>, Raw(b): Raw) -> ApiResult {
    with(&videos(&app)?, id, move |v, video| v.lib.set_poster(video, &b).map_err(refused)).await?;
    changed(&app, id);
    ok()
}

async fn poster(
    State(app): State<AppState>,
    Path(id): Path<i64>,
    Query(q): Query<SizeQ>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    size_offered(q.size)?;
    let library = videos(&app)?;
    let image = with(&library, id, move |v, video| {
        let (data, modified) = v.lib.poster(video).ok_or_else(ApiError::not_found)?;
        Ok(match q.size {
            Some(s) => (prmp_library::thumbnail(&data, s).map_err(|_| ApiError::not_found())?, modified),
            None => (data, modified),
        })
    });
    let (data, modified) = image.await?;
    Ok(image_response(&headers, data, modified))
}

// ---- details downloaded by the player ----

impl From<LookupError> for ApiError {
    fn from(e: LookupError) -> Self {
        match e {
            LookupError::NotFound(_) => Self::new(StatusCode::NOT_FOUND, "not_in_wikidata", e.to_string()),
            LookupError::Net(e) => e.into(),
            LookupError::Store(m) => internal(m),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LookupSearchQ {
    q: String,
    /// Language of the texts (falling back to English).
    #[serde(default)]
    lang: String,
}

/// Films and series in Wikidata by title (for a disc without IMDb ID).
async fn lookup_search(State(app): State<AppState>, Query(q): Query<LookupSearchQ>) -> ApiResult {
    videos(&app)?;
    app.downloads()?;
    blocking(move || {
        let hits = crate::video::lookup::Lookup::new(&app.net, Default::default()).search(&q.q, &q.lang)?;
        Ok(Json(json!({"hits": hits})))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LookupReq {
    /// Picked by the user (title search); default: the video's, else the
    /// one its details were found by.
    imdb: Option<String>,
    #[serde(default)]
    lang: String,
}

/// Look a video up and store what was found (details, poster, a series'
/// episodes); answers the stored details.
async fn lookup(State(app): State<AppState>, Path(id): Path<i64>, Body(r): Body<LookupReq>) -> ApiResult {
    let v = videos(&app)?;
    if r.imdb.as_deref().is_some_and(|i| !is_imdb(i)) {
        return Err(ApiError::bad("not an IMDb ID (tt and 7 or more digits)"));
    }
    app.downloads()?;
    let net = app.net.clone();
    let stored = with(&v, id, move |v, video| {
        let old = v.lib.details(video).map_err(internal)?;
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
        Ok(crate::video::lookup::fetch(&net, Default::default(), &v.lib, video, &imdb, &r.lang, put_poster)?)
    })
    .await?;
    changed(&app, id);
    Ok(Json(json!({"details": stored.details, "poster": stored.poster})))
}

async fn lookup_job(State(app): State<AppState>) -> ApiResult {
    Ok(Json(json!(videos(&app)?.fill.state())))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LookupAllReq {
    #[serde(default)]
    lang: String,
}

/// Start looking up every film and series with an IMDb ID but no details
/// (one at a time, in the background); answers the job's state.
async fn lookup_job_start(State(app): State<AppState>, Body(r): Body<LookupAllReq>) -> ApiResult {
    let v = videos(&app)?;
    app.downloads()?;
    if v.fill.begin() {
        tokio::spawn(fill_job(app.clone(), v.clone(), r.lang));
    }
    Ok(Json(json!(v.fill.state())))
}

async fn lookup_job_cancel(State(app): State<AppState>) -> ApiResult {
    let v = videos(&app)?;
    v.fill.cancel();
    Ok(Json(json!(v.fill.state())))
}

async fn fill_job(app: AppState, v: Arc<Videos>, lang: String) {
    use crate::job::Outcome;
    use crate::video::lookup;
    let lib = v.lib.clone();
    let todo = tokio::task::spawn_blocking(move || lib.list(Default::default()).map(lookup::missing))
        .await
        .map_err(anyhow::Error::from)
        .and_then(|r| r);
    let one = |video: Video| {
        let (app, vv, lang) = (app.clone(), v.clone(), lang.clone());
        async move {
            let (id, title, net) = (video.id, video.title.clone(), app.net.clone());
            let r = tokio::task::spawn_blocking(move || {
                let imdb = video.imdb.clone().unwrap_or_default();
                lookup::fetch(&net, Default::default(), &vv.lib, &video, &imdb, &lang, !video.has_poster)
            })
            .await;
            let failed = |e: String| json!({"id": id, "title": title, "error": e});
            match r {
                Ok(Ok(_)) => {
                    app.player.emit(json!({"type": "videos", "changed": id}));
                    Outcome::Found
                }
                Ok(Err(LookupError::Net(e))) => Outcome::net(&e, failed),
                Ok(Err(e)) => Outcome::Failed(failed(e.to_string())),
                Err(e) => Outcome::Failed(failed(e.to_string())),
            }
        }
    };
    // Gentle on Wikidata and TVmaze.
    v.fill.run(todo, Duration::from_millis(500), |e| app.player.emit(e), one).await;
}
