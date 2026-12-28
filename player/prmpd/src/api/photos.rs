//! Photos: the library, its albums, and what phones upload.

use super::*;
use crate::photos::{self, About, MAX_COMPANION, MAX_UPLOAD, Photos, SIZES, UploadError, photo_json};
use prmp_photos::Error;
use prmp_photos::album::{self, Album, Entry, Stored};
use prmp_photos::picture::View;
use std::collections::HashSet;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/photos", get(overview).put(settings_put))
        .route("/photos/rescan", post(scan))
        .route("/photos/folder", get(folder))
        .route("/photos/loose", get(loose))
        .route("/photos/image", get(image))
        .route("/photos/albums", get(albums).post(album_create))
        .route("/photos/albums/{id}", get(album_get).put(album_put).delete(album_delete))
        .route("/photos/albums/{id}/photos", post(album_add).put(album_arrange))
        .route("/photos/albums/{id}/photos/{index}", put(album_change))
        .route("/photos/uploads/wanted", post(wanted))
        .route("/photos/uploads/known", post(known))
        .route("/photos/uploads/{sha256}", put(upload))
}

fn unreadable(m: String) -> ApiError {
    ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "unreadable", m)
}

impl From<Error> for ApiError {
    fn from(e: Error) -> Self {
        match e {
            Error::NotFound => Self::not_found(),
            Error::Conflict => Self::new(StatusCode::PRECONDITION_FAILED, "version_conflict", e.to_string()),
            Error::Album(m) => Self::bad(m),
            Error::Picture(m) => unreadable(m),
            e => internal(e),
        }
    }
}

impl From<UploadError> for ApiError {
    fn from(e: UploadError) -> Self {
        match e {
            UploadError::Damaged => Self::bad(e.to_string()),
            UploadError::Full => Self::new(StatusCode::INSUFFICIENT_STORAGE, "disk_full", e.to_string()),
            UploadError::Other(e) => e.into(),
        }
    }
}

/// Tell the apps, and the show on the TV.
fn changed(app: &AppState, ph: &Photos, what: &str, album: Option<&str>) {
    let mut v = json!({"type": "photos", "what": what});
    if let Some(a) = album {
        v["album"] = json!(a);
    }
    app.player.emit(v);
    ph.tell();
}

async fn overview(State(app): State<AppState>) -> ApiResult {
    let ph = app.player.photos()?;
    blocking(move || {
        let all = ph.all();
        let why = |v: &[(String, String)], name: &str| -> Vec<Value> {
            v.iter().take(100).map(|(f, e)| json!({name: f, "why": e})).collect()
        };
        let s = ph.settings();
        Ok(Json(json!({
            "settings": {"seconds": s.seconds, "fade": s.fade, "captions": s.captions, "shuffle": s.shuffle,
                         "order": s.order},
            "photos": all.all().len(),
            "loose": ph.loose().len(),
            "uploads": ph.uploads(),
            "unreadable": why(&all.unreadable, "file"),
            "unreadable_albums": why(&ph.albums.list().1, "id"),
            "scan": ph.scan_status(),
        })))
    })
    .await
}

async fn settings_put(State(app): State<AppState>, Body(r): Body<photos::Change>) -> ApiResult {
    let ph = app.player.photos()?;
    let p = ph.clone();
    blocking(move || p.change(r).map_err(internal)).await?;
    changed(&app, &ph, "settings", None);
    overview(State(app)).await
}

async fn scan(State(app): State<AppState>) -> ApiResult {
    if !app.player.photos()?.scan(app.player.clone()) {
        return Err(ApiError::conflict("busy", "a scan is running"));
    }
    ok()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FolderQ {
    #[serde(default)]
    folder: String,
}

async fn folder(State(app): State<AppState>, Query(q): Query<FolderQ>) -> ApiResult {
    let ph = app.player.photos()?;
    blocking(move || {
        let all = ph.all();
        if !all.has_folder(&q.folder) {
            return Err(ApiError::not_found());
        }
        let folders: Vec<Value> = all
            .folders(&q.folder)
            .into_iter()
            .map(|f| {
                let name = f.folder.rsplit('/').next();
                json!({"folder": f.folder, "name": name, "photos": f.photos, "folders": f.folders, "cover": photo_json(f.cover)})
            })
            .collect();
        let photos: Vec<Value> = all.inside(&q.folder, ph.settings().order).into_iter().map(photo_json).collect();
        Ok(Json(json!({"folder": q.folder, "folders": folders, "photos": photos})))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LooseQ {
    limit: Option<usize>,
}

/// The photos in no album, latest first.
async fn loose(State(app): State<AppState>, Query(q): Query<LooseQ>) -> ApiResult {
    let ph = app.player.photos()?;
    blocking(move || {
        let photos: Vec<Value> = ph.loose().iter().take(q.limit.unwrap_or(500)).map(photo_json).collect();
        Ok(Json(json!({"photos": photos})))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImageQ {
    file: String,
    size: Option<u32>,
    #[serde(default)]
    rotate: u16,
    crop: Option<String>,
    /// The client's own mark, for its cache.
    #[serde(rename = "version")]
    _version: Option<String>,
}

impl ImageQ {
    fn view(&self) -> Option<View> {
        let crop = match &self.crop {
            Some(c) => {
                let v: Vec<f32> = c.split(',').map(|v| v.trim().parse().ok()).collect::<Option<_>>()?;
                Some(v.try_into().ok()?)
            }
            None => None,
        };
        View { rotate: self.rotate, crop }.checked()
    }
}

/// A photo, small or as large as a screen, as a picture.
async fn image(State(app): State<AppState>, headers: HeaderMap, Query(q): Query<ImageQ>) -> Result<Response, ApiError> {
    let ph = app.player.photos()?;
    let size = q.size.unwrap_or(1080);
    if !SIZES.contains(&size) {
        return Err(ApiError::bad(format!("size must be one of {SIZES:?}")));
    }
    let view =
        q.view().ok_or_else(|| ApiError::bad("rotate: 0, 90, 180 or 270; crop: left,top,right,bottom from 0 to 1"))?;
    let (data, modified) = blocking(move || Ok(ph.small(&q.file, &view, size)?)).await?;
    Ok(image_response(&headers, data, modified))
}

// ---- albums ----

/// Photos of the library, for an album.
fn entries(ph: &Photos, files: &[String]) -> Result<Vec<Entry>, ApiError> {
    let all = ph.all();
    let find = |f: &String| all.get(f).map(Entry::of).ok_or_else(ApiError::not_found);
    files.iter().map(find).collect()
}

/// Those of a folder and the folders in it.
fn folder_entries(ph: &Photos, folder: &str) -> Result<Vec<Entry>, ApiError> {
    let all = ph.all();
    if !all.has_folder(folder) {
        return Err(ApiError::not_found());
    }
    Ok(all.below(folder, ph.settings().order).into_iter().map(Entry::of).collect())
}

async fn albums(State(app): State<AppState>) -> ApiResult {
    let ph = app.player.photos()?;
    blocking(move || {
        let all: Vec<Value> = ph.albums.list().0.iter().map(|a| ph.summary(a)).collect();
        Ok(Json(json!({"albums": all})))
    })
    .await
}

/// Do something with the albums; what came of it is announced, and answered
/// as a summary.
async fn edited(app: AppState, f: impl FnOnce(&Photos) -> Result<Stored, ApiError> + Send + 'static) -> ApiResult {
    let ph = app.player.photos()?;
    let p = ph.clone();
    let (id, summary) = blocking(move || {
        let a = f(&p)?;
        Ok((a.id.clone(), p.summary(&a)))
    })
    .await?;
    changed(&app, &ph, "albums", Some(&id));
    Ok(Json(summary))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateReq {
    title: String,
    #[serde(default)]
    files: Vec<String>,
    folder: Option<String>,
}

async fn album_create(State(app): State<AppState>, Body(r): Body<CreateReq>) -> ApiResult {
    edited(app, move |ph| {
        let mut photos = entries(ph, &r.files)?;
        if let Some(f) = &r.folder {
            photos.extend(folder_entries(ph, f)?);
        }
        Ok(ph.albums.create(Album::new(&r.title, r.folder, photos))?)
    })
    .await
}

async fn album_get(State(app): State<AppState>, Path(id): Path<String>) -> ApiResult {
    let ph = app.player.photos()?;
    blocking(move || {
        let a = ph.albums.get(&id)?;
        let new: Vec<Value> = a.album.fresh(&ph.all(), ph.settings().order).into_iter().map(photo_json).collect();
        Ok(Json(json!({"album": ph.summary(&a), "photos": ph.album_json(&a), "new": new})))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AlbumReq {
    title: Option<String>,
    /// The photos new in its folder are not wanted.
    #[serde(default)]
    skip_new: bool,
}

/// The files of an album's folder it does not know yet.
fn new_files(ph: &Photos, a: &Album) -> Vec<String> {
    a.fresh(&ph.all(), ph.settings().order).into_iter().map(|p| p.file.clone()).collect()
}

async fn album_put(
    State(app): State<AppState>,
    Path(id): Path<String>,
    IfMatch(version): IfMatch,
    Body(r): Body<AlbumReq>,
) -> ApiResult {
    edited(app, move |ph| {
        Ok(ph.albums.edit(&id, version, |a| {
            if let Some(t) = &r.title {
                a.rename(t)?;
            }
            if r.skip_new {
                let new = new_files(ph, a);
                a.left_out.extend(new);
            }
            Ok(())
        })?)
    })
    .await
}

async fn album_delete(State(app): State<AppState>, Path(id): Path<String>, IfMatch(version): IfMatch) -> ApiResult {
    let ph = app.player.photos()?;
    let (p, i) = (ph.clone(), id.clone());
    blocking(move || Ok(p.albums.delete(&i, version)?)).await?;
    tracing::info!("photos: the album \"{id}\" was deleted");
    changed(&app, &ph, "albums", Some(&id));
    ok()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddReq {
    #[serde(default)]
    files: Vec<String>,
    folder: Option<String>,
    /// Those new in the folder it was made from.
    #[serde(default)]
    new: bool,
    /// Leave out those the album has already.
    #[serde(default)]
    unique: bool,
    index: Option<usize>,
}

async fn album_add(
    State(app): State<AppState>,
    Path(id): Path<String>,
    IfMatch(version): IfMatch,
    Body(r): Body<AddReq>,
) -> ApiResult {
    edited(app, move |ph| {
        let mut photos = entries(ph, &r.files)?;
        if let Some(f) = &r.folder {
            photos.extend(folder_entries(ph, f)?);
        }
        Ok(ph.albums.edit(&id, version, |a| {
            if r.new {
                let all = ph.all();
                photos.extend(new_files(ph, a).iter().filter_map(|f| all.get(f)).map(Entry::of));
            }
            if r.unique {
                let mut here: HashSet<String> = a.photos.iter().map(|e| e.file.clone()).collect();
                photos.retain(|e| here.insert(e.file.clone()));
            }
            a.add(r.index, photos)
        })?)
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArrangeReq {
    order: Vec<usize>,
}

async fn album_arrange(
    State(app): State<AppState>,
    Path(id): Path<String>,
    IfMatch(version): IfMatch,
    Body(r): Body<ArrangeReq>,
) -> ApiResult {
    edited(app, move |ph| Ok(ph.albums.edit(&id, version, |a| a.arrange(&r.order))?)).await
}

async fn album_change(
    State(app): State<AppState>,
    Path((id, index)): Path<(String, usize)>,
    IfMatch(version): IfMatch,
    Body(r): Body<album::Change>,
) -> ApiResult {
    edited(app, move |ph| Ok(ph.albums.edit(&id, version, |a| a.change(index, r, &ph.all()))?)).await
}

// ---- uploads ----

/// The photos, if phones may upload.
fn uploads(app: &AppState) -> Result<Arc<Photos>, ApiError> {
    let ph = app.player.photos()?;
    if !ph.takes_uploads() {
        let why = "the player takes no photos ([photos] uploads = \"\")";
        return Err(ApiError::new(StatusCode::NOT_FOUND, "no_photo_uploads", why));
    }
    Ok(ph)
}

fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WantedPhoto {
    sha256: String,
    /// Not needed to tell; a file that is too large is not wanted.
    bytes: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WantedReq {
    photos: Vec<WantedPhoto>,
}

/// Which files the player never got.
async fn wanted(State(app): State<AppState>, Body(r): Body<WantedReq>) -> ApiResult {
    let ph = uploads(&app)?;
    if r.photos.len() > 1000 || r.photos.iter().any(|p| !is_sha256(&p.sha256)) {
        return Err(ApiError::bad("at most 1000 photos, each with the SHA-256 of its file (64 digits 0-9a-f)"));
    }
    let all = r.photos.into_iter().filter(|p| p.bytes <= MAX_UPLOAD).map(|p| p.sha256).collect();
    let wanted = blocking(move || Ok(ph.wanted(all)?)).await?;
    Ok(Json(json!({"wanted": wanted})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KnownReq {
    fingerprints: Vec<String>,
}

/// Which files the library has, wherever they came from.
async fn known(State(app): State<AppState>, Body(r): Body<KnownReq>) -> ApiResult {
    let ph = uploads(&app)?;
    if r.fingerprints.len() > 1000 {
        return Err(ApiError::bad("at most 1000 fingerprints"));
    }
    let known = blocking(move || Ok(ph.known(r.fingerprints)?)).await?;
    Ok(Json(json!({"known": known})))
}

/// So long without anything arriving, and the upload is given up.
const STANDSTILL: Duration = Duration::from_secs(60);
/// So much is written at a time.
const PIECE: usize = 1 << 20;

/// Take a photo. The body is written as it arrives: a file may be larger
/// than what is to be held in memory.
async fn upload(
    State(app): State<AppState>,
    who: Caller,
    Path(sha256): Path<String>,
    Query(q): Query<About>,
    headers: axum::http::HeaderMap,
    body: axum::body::Body,
) -> ApiResult {
    use futures_util::StreamExt;
    let ph = uploads(&app)?;
    if !is_sha256(&sha256) {
        return Err(ApiError::bad("the address must end with the SHA-256 of the file (64 digits 0-9a-f)"));
    }
    let most = match &q.name {
        n if prmp_photos::is_photo(n) => MAX_UPLOAD,
        n if prmp_photos::is_companion(n) => MAX_COMPANION,
        n => {
            return Err(unreadable(format!(
                "{n:?} is no photo of a kind prmp reads, nor a film or raw file, by its name"
            )));
        }
    };
    let too_large = || {
        let limit = format!("such a file may have at most {} MB", most >> 20);
        ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, "too_large", limit)
    };
    let bytes = headers.get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
    if bytes.is_some_and(|b| b > most) {
        return Err(too_large());
    }
    let p = ph.clone();
    let mut file = blocking(move || Ok(p.upload(bytes)?)).await?;
    let mut body = body.into_data_stream();
    let (mut all, mut piece) = (0, Vec::new());
    loop {
        let next = tokio::time::timeout(STANDSTILL, body.next()).await;
        let next = next.map_err(|_| ApiError::bad("nothing more of the file arrived"))?;
        let data = next.transpose().map_err(|e| ApiError::bad(format!("the file did not arrive: {e}")))?;
        let over = data.is_none();
        piece.extend_from_slice(&data.unwrap_or_default());
        if over || piece.len() >= PIECE {
            all += piece.len() as u64;
            if all > most {
                return Err(too_large());
            }
            let data = std::mem::take(&mut piece);
            file = blocking(move || {
                file.write(&data).map_err(UploadError::from)?;
                Ok(file)
            })
            .await?;
        }
        if over {
            break;
        }
    }
    let device = match who {
        Caller::Device(d) => d.name,
        Caller::Local => "prmpctl".to_string(),
    };
    let done = blocking(move || Ok(ph.place(file, &sha256, &device, &q)?)).await?;
    if done.stored {
        app.player.photo_came();
    }
    Ok(Json(json!(done)))
}
