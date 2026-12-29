//! The routes of a photo library: the photos, the albums, files taken in, and
//! the copies of other libraries.
//!
//! The service that has them checks who asks, and says so with a [`Who`].

use super::copies::{Changes, Copies, CopyError, FileError, Seen, Settled};
use super::{About, MAX_COMPANION, MAX_UPLOAD, Photos, SIZES, Upload, UploadError, photo_json, plain_name};
use crate::api::{ApiError, ApiResult, Body, IfMatch, Path, Query, blocking, image_response, internal, ok};
use axum::extract::{DefaultBodyLimit, FromRequestParts, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use prmp_photos::Error;
use prmp_photos::album::{self, Album, Entry, Stored};
use prmp_photos::export::Export;
use prmp_photos::picture::View;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

/// The name of the device a request comes from; the service attaches it to
/// each request.
#[derive(Debug, Clone)]
pub struct Who(pub String);

impl<S: Send + Sync> FromRequestParts<S> for Who {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, ApiError> {
        parts.extensions.get::<Who>().cloned().ok_or_else(|| internal("who asks is not known"))
    }
}

/// The longest message with the text of an album.
const MAX_ALBUM: usize = 32 << 20;

/// What someone who only brings photos needs: which ones are missing, and to
/// send them.
pub fn taking() -> Router<Arc<Photos>> {
    Router::new().route("/photos/uploads/known", post(known)).route("/photos/uploads/{sha256}", put(upload))
}

/// Everything a client can ask of a photo library.
pub fn routes() -> Router<Arc<Photos>> {
    Router::new()
        .route("/photos", get(overview).put(settings_put))
        .route("/photos/rescan", post(scan))
        .route("/photos/folder", get(folder))
        .route("/photos/loose", get(loose))
        .route("/photos/image", get(image))
        .route("/photos/file", get(file))
        .route("/photos/albums", get(albums).post(album_create))
        .route("/photos/albums/{id}", get(album_get).put(album_put).delete(album_delete))
        .route("/photos/albums/{id}/photos", post(album_add).put(album_arrange))
        .route("/photos/albums/{id}/photos/{index}", put(album_change))
        .route("/photos/new", get(new_ones))
        .route("/photos/uploads/senders", get(senders))
        .route("/photos/uploads/senders/{name}", put(sender_put))
        .route("/photos/uploads/wanted", post(wanted))
        .route("/photos/libraries", get(libraries))
        .route("/photos/libraries/{name}", put(library_claim).delete(library_end))
        .route("/photos/libraries/{name}/files", get(library_files).put(library_change))
        .route("/photos/libraries/{name}/file", get(library_file).put(library_put))
        .route(
            "/photos/libraries/{name}/albums",
            get(albums_changed).put(album_seen).layer(DefaultBodyLimit::max(MAX_ALBUM)),
        )
        .route("/photos/libraries/{name}/inbox", get(inbox).put(inbox_settle))
        .route("/photos/libraries/{name}/inbox/file", get(inbox_file))
        .merge(taking())
}

impl From<Error> for ApiError {
    fn from(e: Error) -> Self {
        match e {
            Error::NotFound => Self::not_found(),
            Error::Conflict => Self::new(StatusCode::PRECONDITION_FAILED, "version_conflict", e.to_string()),
            Error::Album(m) => Self::bad(m),
            Error::Picture(m) => Self::unreadable(m),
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

impl From<CopyError> for ApiError {
    fn from(e: CopyError) -> Self {
        match e {
            CopyError::Taken { .. } => Self::conflict("library_taken", e.to_string()),
            // (Not 409: to the service on a computer that means that the copy
            // is no longer its own, and before 1.5 it stops copying then.)
            CopyError::Changed(_) => Self::new(StatusCode::LOCKED, "album_changed", e.to_string()),
            CopyError::Other(e) => e.into(),
        }
    }
}

impl From<FileError> for ApiError {
    fn from(e: FileError) -> Self {
        match e {
            FileError::Copy(e) => e.into(),
            FileError::Upload(e) => e.into(),
        }
    }
}

type Library = State<Arc<Photos>>;

async fn overview(State(ph): Library) -> ApiResult {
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
            "new": ph.new_ones()?.len(),
            "uploads": ph.uploads(),
            "unreadable": why(&all.unreadable, "file"),
            "unreadable_albums": why(&ph.all_albums().1, "id"),
            "scan": ph.scan_status(),
        })))
    })
    .await
}

async fn settings_put(State(ph): Library, Body(r): Body<super::Change>) -> ApiResult {
    let p = ph.clone();
    blocking(move || p.change(r).map_err(internal)).await?;
    ph.changed("settings", None);
    overview(State(ph)).await
}

async fn scan(State(ph): Library) -> ApiResult {
    if !ph.scan() {
        return Err(ApiError::conflict("busy", "a scan is running"));
    }
    ok()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FolderQ {
    #[serde(default)]
    folder: String,
    /// With the photos of the folders in it, as in a slideshow.
    #[serde(default)]
    below: bool,
}

async fn folder(State(ph): Library, Query(q): Query<FolderQ>) -> ApiResult {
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
        let order = ph.settings().order;
        let photos = if q.below { all.below(&q.folder, order) } else { all.inside(&q.folder, order) };
        let photos: Vec<Value> = photos.into_iter().map(photo_json).collect();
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
async fn loose(State(ph): Library, Query(q): Query<LooseQ>) -> ApiResult {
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

/// How a photo is turned and cropped, as a request says it.
fn view(rotate: u16, crop: Option<&str>) -> Result<View, ApiError> {
    let of = || {
        let crop = match crop {
            Some(c) => {
                let v: Vec<f32> = c.split(',').map(|v| v.trim().parse().ok()).collect::<Option<_>>()?;
                Some(v.try_into().ok()?)
            }
            None => None,
        };
        View { rotate, crop }.checked()
    };
    of().ok_or_else(|| ApiError::bad("rotate: 0, 90, 180 or 270; crop: left,top,right,bottom from 0 to 1"))
}

/// A photo, small or as large as a screen, as a picture.
async fn image(State(ph): Library, headers: HeaderMap, Query(q): Query<ImageQ>) -> Result<Response, ApiError> {
    let size = q.size.unwrap_or(1080);
    if !SIZES.contains(&size) {
        return Err(ApiError::bad(format!("size must be one of {SIZES:?}")));
    }
    let view = view(q.rotate, q.crop.as_deref())?;
    let (data, modified) = blocking(move || Ok(ph.small(&q.file, &view, size)?)).await?;
    Ok(image_response(&headers, data, modified))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExportQ {
    file: String,
    #[serde(default)]
    rotate: u16,
    crop: Option<String>,
    #[serde(default)]
    common: bool,
}

/// A photo as a file, in full size, for other programs.
async fn file(State(ph): Library, Query(q): Query<ExportQ>) -> Result<Response, ApiError> {
    let view = view(q.rotate, q.crop.as_deref())?;
    let (path, of, mime) = blocking(move || Ok(ph.export(&q.file, &view, q.common)?)).await?;
    match of {
        Export::Itself => whole(path, mime).await,
        Export::Made(data) => Ok(([(header::CONTENT_TYPE, mime)], data).into_response()),
    }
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

async fn albums(State(ph): Library, who: Who) -> ApiResult {
    blocking(move || {
        let theirs = theirs(&ph, &who);
        let all: Vec<Value> = ph.all_albums().0.iter().map(|a| ph.summary(a, &theirs)).collect();
        Ok(Json(json!({"albums": all})))
    })
    .await
}

/// The libraries whose albums a device may change.
fn theirs(ph: &Photos, who: &Who) -> HashSet<String> {
    ph.copies().map(|c| c.of_device(&who.0)).unwrap_or_default()
}

/// Whether a device may change the albums of the copy `library`: only those
/// of its owner may.
fn may_change(ph: &Photos, library: &str, who: &Who) -> Result<(), ApiError> {
    if theirs(ph, who).contains(library) {
        return Ok(());
    }
    let why = format!(
        "the album belongs to the library of {library}: only the computer and the phones of its owner may change it"
    );
    Err(ApiError::conflict("library_album", why))
}

/// Whether an album of the copy `library` may have these photos.
fn are_for(ph: &Photos, library: &str, photos: &[Entry]) -> Result<(), ApiError> {
    match photos.iter().find(|e| !ph.is_for(library, &e.file)) {
        None => Ok(()),
        Some(e) => {
            let why = format!("{:?} is not in the library of {library}: an album for everyone can have it", e.file);
            Err(ApiError::conflict("not_in_library", why))
        }
    }
}

/// Change the album `id`, if the device may; with `photos` for it.
fn edit(
    ph: &Photos,
    id: &str,
    who: &Who,
    version: Option<i64>,
    photos: &[Entry],
    f: impl FnOnce(&mut Album) -> prmp_photos::Result<()>,
) -> Result<Stored, ApiError> {
    if let Some(l) = ph.copies().and_then(|c| c.album_of(id)) {
        may_change(ph, &l, who)?;
        are_for(ph, &l, photos)?;
    }
    Ok(ph.edit_album(id, &who.0, version, f)?)
}

/// Do something with the albums for a device; what came of it is announced,
/// and answered as a summary.
async fn edited(
    ph: Arc<Photos>,
    who: Who,
    f: impl FnOnce(&Photos, &Who) -> Result<Stored, ApiError> + Send + 'static,
) -> ApiResult {
    let p = ph.clone();
    let (id, summary) = blocking(move || {
        let a = f(&p, &who)?;
        Ok((a.id.clone(), p.summary(&a, &theirs(&p, &who))))
    })
    .await?;
    ph.changed("albums", Some(&id));
    Ok(Json(summary))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateReq {
    title: String,
    #[serde(default)]
    files: Vec<String>,
    folder: Option<String>,
    /// The library whose album it is to be; none: one for everyone.
    library: Option<String>,
}

async fn album_create(State(ph): Library, who: Who, Body(r): Body<CreateReq>) -> ApiResult {
    edited(ph, who, move |ph, who| {
        let mut photos = entries(ph, &r.files)?;
        if let Some(f) = &r.folder {
            photos.extend(folder_entries(ph, f)?);
        }
        let Some(l) = r.library else {
            return Ok(ph.albums.create(Album::new(&r.title, r.folder, photos))?);
        };
        let c = copies(ph)?;
        may_change(ph, &l, who)?;
        are_for(ph, &l, &photos)?;
        // (A folder for uploads is none of the library.)
        let folder = r.folder.filter(|f| format!("{f}/").starts_with(&c.here(&l, "")));
        Ok(c.create(&l, &who.0, Album::new(&r.title, folder, photos))?)
    })
    .await
}

async fn album_get(State(ph): Library, who: Who, Path(id): Path<String>) -> ApiResult {
    blocking(move || {
        let a = ph.album(&id)?;
        let new: Vec<Value> = a.album.fresh(&ph.all(), ph.settings().order).into_iter().map(photo_json).collect();
        Ok(Json(json!({"album": ph.summary(&a, &theirs(&ph, &who)), "photos": ph.album_json(&a), "new": new})))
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
    State(ph): Library,
    who: Who,
    Path(id): Path<String>,
    IfMatch(version): IfMatch,
    Body(r): Body<AlbumReq>,
) -> ApiResult {
    edited(ph, who, move |ph, who| {
        edit(ph, &id, who, version, &[], |a| {
            if let Some(t) = &r.title {
                a.rename(t)?;
            }
            if r.skip_new {
                let new = new_files(ph, a);
                a.left_out.extend(new);
            }
            Ok(())
        })
    })
    .await
}

async fn album_delete(State(ph): Library, who: Who, Path(id): Path<String>, IfMatch(version): IfMatch) -> ApiResult {
    let (p, i) = (ph.clone(), id.clone());
    blocking(move || {
        if let Some(l) = p.copies().and_then(|c| c.album_of(&i)) {
            may_change(&p, &l, &who)?;
        }
        Ok(p.delete_album(&i, &who.0, version)?)
    })
    .await?;
    tracing::info!("photos: the album \"{id}\" was deleted");
    ph.changed("albums", Some(&id));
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
    State(ph): Library,
    who: Who,
    Path(id): Path<String>,
    IfMatch(version): IfMatch,
    Body(r): Body<AddReq>,
) -> ApiResult {
    edited(ph, who, move |ph, who| {
        let mut photos = entries(ph, &r.files)?;
        if let Some(f) = &r.folder {
            photos.extend(folder_entries(ph, f)?);
        }
        let all = ph.all();
        let given = photos.clone();
        edit(ph, &id, who, version, &given, |a| {
            if r.new {
                photos.extend(new_files(ph, a).iter().filter_map(|f| all.get(f)).map(Entry::of));
            }
            if r.unique {
                // (Wherever they are now.)
                let now = |e: &Entry| e.find(&all).0.map_or(&e.file, |p| &p.file).clone();
                let mut here: HashSet<String> = a.photos.iter().map(now).collect();
                photos.retain(|e| here.insert(e.file.clone()));
            }
            a.add(r.index, photos)
        })
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArrangeReq {
    order: Vec<usize>,
}

async fn album_arrange(
    State(ph): Library,
    who: Who,
    Path(id): Path<String>,
    IfMatch(version): IfMatch,
    Body(r): Body<ArrangeReq>,
) -> ApiResult {
    edited(ph, who, move |ph, who| edit(ph, &id, who, version, &[], |a| a.arrange(&r.order))).await
}

async fn album_change(
    State(ph): Library,
    who: Who,
    Path((id, index)): Path<(String, usize)>,
    IfMatch(version): IfMatch,
    Body(r): Body<album::Change>,
) -> ApiResult {
    edited(ph, who, move |ph, who| edit(ph, &id, who, version, &[], |a| a.change(index, r, &ph.all()))).await
}

// ---- uploads ----

/// Whether files are taken.
fn takes(ph: &Photos) -> Result<(), ApiError> {
    if ph.takes_uploads() {
        return Ok(());
    }
    let why = "no photos are taken here (on the player: [photos] uploads = \"\", or its folder cannot be written to)";
    Err(ApiError::new(StatusCode::NOT_FOUND, "no_photo_uploads", why))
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

/// Which files the player never got. (For apps before 1.4; with the next
/// version of the interface it goes: [`known`] says more.)
async fn wanted(State(ph): Library, Body(r): Body<WantedReq>) -> ApiResult {
    takes(&ph)?;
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
async fn known(State(ph): Library, Body(r): Body<KnownReq>) -> ApiResult {
    takes(&ph)?;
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

/// How large a file of this name may be; an error: it is none for a library.
fn most(name: &str) -> Result<u64, ApiError> {
    match name {
        n if prmp_photos::is_photo(n) => Ok(MAX_UPLOAD),
        n if prmp_photos::is_companion(n) || super::copies::is_album(n) => Ok(MAX_COMPANION),
        n => Err(ApiError::unreadable(format!(
            "{n:?} is no photo of a kind prmp reads, nor a film or raw file, by its name"
        ))),
    }
}

/// The length of the body, if the client says so.
fn length(headers: &HeaderMap) -> Option<u64> {
    headers.get(header::CONTENT_LENGTH)?.to_str().ok()?.parse().ok()
}

/// Take a file of at most `most` bytes. The body is written as it arrives: it
/// may be larger than what is to be held in memory.
async fn receive(
    most: u64,
    headers: &HeaderMap,
    body: axum::body::Body,
    begin: impl FnOnce() -> Result<Upload, ApiError> + Send + 'static,
) -> Result<Upload, ApiError> {
    use futures_util::StreamExt;
    let too_large = || {
        let limit = format!("such a file may have at most {} MB", most >> 20);
        ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, "too_large", limit)
    };
    if length(headers).is_some_and(|b| b > most) {
        return Err(too_large());
    }
    let mut file = blocking(begin).await?;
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
            return Ok(file);
        }
    }
}

/// Take a photo, or what belongs to one.
async fn upload(
    State(ph): Library,
    who: Who,
    Path(sha256): Path<String>,
    Query(q): Query<About>,
    headers: HeaderMap,
    body: axum::body::Body,
) -> ApiResult {
    takes(&ph)?;
    if !is_sha256(&sha256) {
        return Err(ApiError::bad("the address must end with the SHA-256 of the file (64 digits 0-9a-f)"));
    }
    let (p, bytes) = (ph.clone(), length(&headers));
    let file = receive(most(&q.name)?, &headers, body, move || Ok(p.upload(bytes)?)).await?;
    let p = ph.clone();
    let done = blocking(move || Ok(p.place(file, &sha256, &who.0, &q)?)).await?;
    if done.stored {
        ph.came();
    }
    Ok(Json(json!(done)))
}

/// What came lately.
async fn new_ones(State(ph): Library) -> ApiResult {
    blocking(move || {
        let photos = ph.new_ones()?.into_iter().map(|(p, came)| {
            let mut v = photo_json(&p);
            v["came"] = json!(came);
            v
        });
        Ok(Json(json!({"photos": photos.collect::<Vec<_>>(), "days": super::NEW_DAYS})))
    })
    .await
}

// ---- the inbox ----

async fn senders(State(ph): Library, who: Who) -> ApiResult {
    if ph.copies().is_none() {
        takes(&ph)?;
    }
    blocking(move || {
        let you = plain_name(&who.0);
        let senders = ph.senders(&you)?.into_iter().map(|s| {
            let is_you = s.name == you;
            json!({"name": s.name, "photos": s.photos, "library": s.library, "you": is_you})
        });
        Ok(Json(json!({"senders": senders.collect::<Vec<_>>()})))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SenderReq {
    library: Option<String>,
}

async fn sender_put(State(ph): Library, Path(name): Path<String>, Body(r): Body<SenderReq>) -> ApiResult {
    let p = ph.clone();
    blocking(move || Ok(copies(&p)?.give(&name, r.library.as_deref())?)).await?;
    ph.changed("senders", None);
    ok()
}

/// What waits for a library: `[path, bytes, modified, fingerprint]` for each.
async fn inbox(State(ph): Library, Path(name): Path<String>) -> ApiResult {
    blocking(move || {
        let files = ph.inbox(&name)?.into_iter();
        let files: Vec<Value> = files.map(|(f, print)| json!([f.file, f.bytes, f.modified, print])).collect();
        Ok(Json(json!({"files": files})))
    })
    .await
}

/// What became of it.
async fn inbox_settle(State(ph): Library, Path(name): Path<String>, Body(r): Body<Settled>) -> ApiResult {
    let p = ph.clone();
    let refused = blocking(move || Ok(p.settle(&name, &r)?)).await?;
    ph.scan();
    Ok(Json(json!({"refused": refused})))
}

async fn inbox_file(State(ph): Library, Query(q): Query<FileQ>) -> Result<Response, ApiError> {
    whole(blocking(move || Ok(ph.inbox_path(&q.file)?)).await?, ANY).await
}

// ---- copies of other libraries ----

/// The copies, if this service keeps any.
fn copies(ph: &Photos) -> Result<&Copies, ApiError> {
    ph.copies().ok_or_else(|| {
        let why = "no copies of libraries are taken here (on the player: [photos] libraries = \"\", or its folder \
                   cannot be written to)";
        ApiError::new(StatusCode::NOT_FOUND, "no_photo_libraries", why)
    })
}

async fn libraries(State(ph): Library, who: Who) -> ApiResult {
    blocking(move || {
        let c = copies(&ph)?;
        let theirs = theirs(&ph, &who);
        let all = ph.all();
        let albums = ph.all_albums().0;
        let list = c.list().into_iter().map(|l| {
            let of = albums.iter().filter(|a| c.album_of(&a.id).as_ref() == Some(&l.name)).count();
            let folder = format!("{}/{}", c.folder(), l.name);
            let photos = all.all().iter().filter(|p| prmp_photos::library::within(&p.file, &folder)).count();
            let changed = c.changed_count(&l.name);
            json!({"name": l.name, "device": l.device, "complete": l.complete, "folder": folder, "photos": photos,
                   "albums": of, "changed": changed, "yours": theirs.contains(&l.name)})
        });
        let list: Vec<Value> = list.collect();
        let free = crate::system::free_bytes(&ph.root().join(c.folder()));
        Ok(Json(json!({"libraries": list, "free": free})))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ClaimReq {
    id: String,
    #[serde(default)]
    take_over: bool,
}

/// Begin a copy, or go on with one.
async fn library_claim(State(ph): Library, who: Who, Path(name): Path<String>, Body(r): Body<ClaimReq>) -> ApiResult {
    let p = ph.clone();
    let copy = blocking(move || {
        let c = copies(&p)?;
        let mut copy = json!(c.claim(&name, &r.id, &who.0, r.take_over)?);
        copy["folder"] = format!("{}/{name}", c.folder()).into();
        Ok(copy)
    })
    .await?;
    Ok(Json(copy))
}

/// Whose copy it is.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OwnerQ {
    id: String,
}

/// End a copy; its files go to the trash.
async fn library_end(State(ph): Library, Path(name): Path<String>, Query(q): Query<OwnerQ>) -> ApiResult {
    let p = ph.clone();
    blocking(move || Ok(copies(&p)?.end(&name, &q.id)?)).await?;
    ph.changed("albums", None);
    ph.scan();
    ok()
}

/// The files of a copy: `[path, bytes, modified]` for each.
async fn library_files(State(ph): Library, Path(name): Path<String>) -> ApiResult {
    blocking(move || {
        let files = copies(&ph)?.files(&name)?;
        let files: Vec<Value> = files.into_iter().map(|f| json!([f.file, f.bytes, f.modified])).collect();
        Ok(Json(json!({"files": files})))
    })
    .await
}

async fn library_change(State(ph): Library, Path(name): Path<String>, Body(r): Body<Changes>) -> ApiResult {
    let p = ph.clone();
    let (refused, albums) = blocking(move || {
        let albums = r.remove.iter().any(|f| super::copies::is_album(f)) || r.complete;
        Ok((copies(&p)?.change(&name, &r)?, albums))
    })
    .await?;
    if albums {
        ph.changed("albums", None);
    }
    Ok(Json(json!({"refused": refused})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileQ {
    file: String,
}

/// The albums that were changed here since the owner's computer saw them.
async fn albums_changed(State(ph): Library, Path(name): Path<String>) -> ApiResult {
    blocking(move || Ok(Json(json!({"albums": copies(&ph)?.changed(&name)?})))).await
}

/// The owner's computer has seen what became of one.
async fn album_seen(State(ph): Library, Path(name): Path<String>, Body(r): Body<Seen>) -> ApiResult {
    blocking(move || Ok(copies(&ph)?.seen(&name, &r)?)).await?;
    ok()
}

/// A file of a copy as it is: for its owner's new computer.
async fn library_file(
    State(ph): Library,
    Path(name): Path<String>,
    Query(q): Query<FileQ>,
) -> Result<Response, ApiError> {
    whole(blocking(move || Ok(copies(&ph)?.path(&name, &q.file)?)).await?, ANY).await
}

/// The type of a file that can be anything.
const ANY: &str = "application/octet-stream";

/// The file at `path`, as it is.
async fn whole(path: std::path::PathBuf, mime: &str) -> Result<Response, ApiError> {
    let (file, md) = blocking(move || {
        let gone = |e: std::io::Error| ApiError::from(Error::Io(e));
        let file = std::fs::File::open(&path).map_err(|_| ApiError::not_found())?;
        let md = file.metadata().map_err(gone)?;
        Ok((file, md))
    })
    .await?;
    let (tx, rx) = tokio::sync::mpsc::channel::<std::io::Result<Vec<u8>>>(2);
    tokio::task::spawn_blocking(move || {
        let mut file = file;
        loop {
            let mut piece = vec![0; PIECE];
            let r = std::io::Read::read(&mut file, &mut piece);
            let over = !matches!(r, Ok(n) if n > 0);
            if let Ok(n) = r {
                piece.truncate(n);
            }
            if matches!(r, Ok(0)) || tx.blocking_send(r.map(|_| piece)).is_err() || over {
                return;
            }
        }
    });
    let stream = futures_util::stream::unfold(rx, |mut rx| async { Some((rx.recv().await?, rx)) });
    let response = Response::builder().header(header::CONTENT_TYPE, mime);
    response.header(header::CONTENT_LENGTH, md.len()).body(axum::body::Body::from_stream(stream)).map_err(internal)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PutQ {
    id: String,
    file: String,
    sha256: String,
    modified: i64,
}

/// Take a file for a copy.
async fn library_put(
    State(ph): Library,
    Path(name): Path<String>,
    Query(q): Query<PutQ>,
    headers: HeaderMap,
    body: axum::body::Body,
) -> ApiResult {
    if !is_sha256(&q.sha256) {
        return Err(ApiError::bad("sha256: 64 digits 0-9a-f"));
    }
    let most = most(&q.file)?;
    let (p, n, bytes) = (ph.clone(), name.clone(), length(&headers));
    let (id, file) = (q.id.clone(), q.file.clone());
    let begin = move || Ok(copies(&p)?.upload(&n, &id, &file, bytes)?);
    let arrived = receive(most, &headers, body, begin).await?;
    let p = ph.clone();
    let album = super::copies::is_album(&q.file);
    blocking(move || {
        let c = copies(&p)?;
        let here = c.here(&name, &q.file);
        let was = p.all().get(&here).cloned();
        c.place(arrived, &name, &q.id, &q.file, &q.sha256, q.modified)?;
        let look = || match &was {
            Some(w) => p.renew(w, None),
            None => p.lib.add(&here),
        };
        if prmp_photos::is_photo(&q.file)
            && let Err(e) = look()
        {
            // It is kept all the same; the scan lists it with the reason.
            tracing::debug!("photos: {}: {e}", q.file);
        }
        Ok(())
    })
    .await?;
    if album {
        ph.changed("albums", None)
    } else {
        ph.came()
    }
    ok()
}
