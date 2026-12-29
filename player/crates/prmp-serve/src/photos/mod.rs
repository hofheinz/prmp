//! A photo library as a service: the library, its albums, and files taken
//! into it. Finding and reading photos and the album files are the crate
//! `prmp-photos`; this module keeps the settings, runs the scans, makes the
//! small pictures for the apps and takes new files.
//!
//! There are two of them: `prmpd` serves the photos of the player, and
//! `prmp-photosd` the library of whoever uses the computer ([`Setup`] says how
//! they differ).
//!
//! - **The library** is only read, but for the folder new files go to
//!   ([`Arrivals`]), where files are added and nothing is ever changed or
//!   removed, and the copies of other libraries ([`copies`]).
//! - **Albums** are files in a folder of their own (`docs/PHOTO-ALBUMS.md`),
//!   watched like the library: other programs may write them.
//! - **Kept**: the index of the library (`photos.db`) and the small
//!   pictures (`photos/`) in the cache; the settings and what was shown last
//!   in the service's database under `photos`; which files were uploaded in
//!   its table `photo_uploads` ([`UPLOADS`]).

pub mod api;
pub mod copies;

use crate::db::Db;
use crate::system;
use copies::Copies;
use prmp_photos::album::{Album, Albums, Elsewhere, Merged, Renewed, State, Stored};
use prmp_photos::export::{self, Export};
use prmp_photos::library::{Found, Library, Order, Photo, Photos as All};
use prmp_photos::picture::{Fit, Reader, Rgb, View};
use prmp_photos::{Error, Result};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, SystemTime};
use tokio::sync::{broadcast, watch};

/// Where the settings are kept in the database.
const SETTINGS: &str = "photos";
/// The longer edge of the pictures the apps may ask for.
pub const SIZES: [u32; 5] = [240, 480, 1080, 2160, 3840];
/// Pictures read at the same time: each takes a processor and, for a large
/// photo, some hundred megabytes.
const AT_ONCE: usize = 2;
/// The small pictures may take this much space; then the oldest go until
/// three quarters are left.
const MAX_CACHE: u64 = 1_500_000_000;
/// The largest photo taken.
pub const MAX_UPLOAD: u64 = 300 << 20;
/// The largest film or raw file taken.
pub const MAX_COMPANION: u64 = 100 << 30;
/// A file being uploaded is called this, and a number.
const UPLOADING: &str = ".prmp-upload-";
/// So much stays free on the disk photos are uploaded to.
const KEEP_FREE: u64 = 1_000_000_000;

/// The steps that make the table of the files that were uploaded, by the
/// SHA-256 of the file and by the fingerprint the library knows photos by
/// (NULL: from before 1.2.0), so that none comes twice, also after it was
/// moved or deleted. `became`: the fingerprint of what it is now, if the file
/// was changed for good. (A photo that never came, but was changed, is there,
/// too: from its phone it is not to come again.)
pub const UPLOADS: [&str; 3] = [
    "CREATE TABLE photo_uploads(sha256 TEXT PRIMARY KEY, file TEXT NOT NULL, added INTEGER NOT NULL) WITHOUT ROWID;",
    "ALTER TABLE photo_uploads ADD COLUMN fingerprint TEXT;
     CREATE INDEX photo_uploads_print ON photo_uploads(fingerprint);",
    "ALTER TABLE photo_uploads ADD COLUMN became TEXT;",
];

/// So long is waited for a scan at most.
const SCAN: Duration = Duration::from_secs(600);
/// So long a photo that was taken in is a new one.
pub const NEW_DAYS: i64 = 30;
/// Photos that came with no more than this between them came together
/// (seconds).
const TOGETHER: i64 = 3600;

/// Where new files go in the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arrivals {
    /// None are taken.
    Refused,
    /// Into this folder, in it into one for each device, and there into one
    /// for each month. The player: phones upload to it.
    Folder(String),
    /// Into the library itself, into a folder for each month within one for
    /// the year (`2026/2026-07`). Someone's own library.
    Library,
}

/// What a photo service is made with.
pub struct Setup {
    /// The folder of the library.
    pub library: PathBuf,
    /// The folder of the albums.
    pub albums: PathBuf,
    /// Where the index and the small pictures are.
    pub cache: PathBuf,
    /// Where new files go.
    pub arrivals: Arrivals,
    /// The folder within the library that holds the copies of other
    /// libraries, if there may be any.
    pub copies: Option<String>,
    /// Has the tables of [`crate::db::VALUES`] and [`UPLOADS`].
    pub db: Arc<Db>,
    /// Gets an object for each change, for the clients.
    pub events: broadcast::Sender<Value>,
}

/// What a slideshow is made of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// An album, by its ID.
    Album(String),
    /// A folder with the folders in it; empty: all photos.
    Folder(String),
}

/// The settings of slideshows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// How long a photo is shown.
    pub seconds: u32,
    /// One photo passes into the next.
    pub fade: bool,
    /// The captions of an album are shown.
    pub captions: bool,
    /// In random order.
    pub shuffle: bool,
    /// How the photos of a folder are sorted.
    pub order: Order,
    /// What was shown last.
    pub last: Option<Source>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { seconds: 8, fade: true, captions: true, shuffle: false, order: Order::Taken, last: None }
    }
}

/// Settings to change; what is left out stays.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    seconds: Option<u32>,
    fade: Option<bool>,
    captions: Option<bool>,
    shuffle: Option<bool>,
    order: Option<Order>,
}

/// A photo of a slideshow.
#[derive(Debug, Clone, PartialEq)]
pub struct Slide {
    /// Its place in the album or folder.
    pub index: usize,
    /// The photo in the library.
    pub photo: Photo,
    /// Rotation and crop.
    pub view: View,
    /// What the album says about it.
    pub caption: String,
    /// How it fares in the library.
    pub state: State,
}

/// The photos of an album or folder, for a slideshow: those that are there.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Slides {
    /// The title of the album or the name of the folder; empty: all photos.
    pub title: String,
    /// In their order.
    pub slides: Vec<Slide>,
    /// Photos in it, those missing included.
    pub count: usize,
}

/// The service. [`api::routes`] makes it available to clients.
pub struct Photos {
    lib: Library,
    /// The service's own albums. (Those of the copies: [`Photos::album`].)
    pub albums: Albums,
    copies: Option<Copies>,
    reader: Reader,
    db: Arc<Db>,
    settings: Mutex<Settings>,
    small: PathBuf,
    arrivals: Arrivals,
    storing: Mutex<()>,
    scanning: AtomicBool,
    last_scan: Mutex<Value>,
    /// The clients are about to be told of photos that came.
    news: AtomicBool,
    /// How many pictures are being read.
    reading: Mutex<usize>,
    read: Condvar,
    events: broadcast::Sender<Value>,
    changed: watch::Sender<u64>,
}

/// One of the [`AT_ONCE`] turns to read a picture.
struct Turn<'a>(&'a Photos);

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        *self.0.reading.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
        self.0.read.notify_one();
    }
}

/// A photo as the interface gives it.
pub fn photo_json(p: &Photo) -> Value {
    json!({"file": p.file, "width": p.width, "height": p.height, "taken": p.taken, "version": p.fingerprint})
}

impl Slide {
    /// The same with what the album says about it.
    pub fn json(&self) -> Value {
        let mut v = photo_json(&self.photo);
        v["index"] = json!(self.index);
        v["rotate"] = json!(self.view.rotate);
        v["crop"] = json!(self.view.crop.map(tidy));
        v["caption"] = json!(self.caption);
        v["state"] = json!(self.state);
        v
    }
}

/// Four digits, not the seventeen a number of half the precision gets.
fn tidy(crop: [f32; 4]) -> [f64; 4] {
    crop.map(|v| (v as f64 * 10_000.0).round() / 10_000.0)
}

/// What is said about a file that is uploaded.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct About {
    /// Its name.
    pub name: String,
    /// The sender's date of the photo, for one that has none itself.
    pub taken: Option<String>,
    /// The folder for it within the one for new files.
    pub folder: Option<String>,
    /// In that folder, into one for the month it was taken in.
    #[serde(default)]
    pub monthly: bool,
    /// Take it although it came before and is not there any more.
    #[serde(default)]
    pub again: bool,
}

/// A file that came before, or that the library has.
#[derive(Debug, Serialize)]
pub struct Known {
    /// Which one was asked about.
    pub fingerprint: String,
    /// Where it is; none: not there now.
    pub file: Option<String>,
}

/// Whose uploads are in the folder for them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Sender {
    /// Its folder there: the name of the device.
    pub name: String,
    /// The photos that are there now.
    pub photos: usize,
    /// The library they belong to, if that was said.
    pub library: Option<String>,
}

/// What became of an uploaded file.
#[derive(Debug, Serialize)]
pub struct Uploaded {
    /// Its path within the library, as it was put there.
    pub file: String,
    /// False: it had come before, or the library has it.
    pub stored: bool,
}

/// Why an upload is not taken.
#[derive(Debug, thiserror::Error)]
pub enum UploadError {
    /// It has another SHA-256.
    #[error("the file did not arrive as it was sent")]
    Damaged,
    /// Too little space would be left.
    #[error("the disk for photos is full")]
    Full,
    /// Anything else.
    #[error(transparent)]
    Other(#[from] Error),
}

impl From<std::io::Error> for UploadError {
    fn from(e: std::io::Error) -> Self {
        if e.kind() == std::io::ErrorKind::StorageFull { UploadError::Full } else { UploadError::Other(e.into()) }
    }
}

/// A file being uploaded: hidden beside its later place until all of it is
/// there. Removed unless it was put in place.
pub struct Upload {
    path: PathBuf,
    file: fs::File,
    hash: ring::digest::Context,
    placed: bool,
}

impl Upload {
    /// Begin to take a file into the folder `dir`, of so many bytes if that
    /// is known.
    fn begin(dir: &Path, bytes: Option<u64>) -> std::result::Result<Upload, UploadError> {
        fs::create_dir_all(dir)?;
        if system::free_bytes(dir).is_some_and(|f| f < KEEP_FREE + bytes.unwrap_or(0)) {
            return Err(UploadError::Full);
        }
        let path = dir.join(format!("{UPLOADING}{}", system::hex(&system::random_bytes::<8>())));
        let file = fs::OpenOptions::new().write(true).create_new(true).open(&path)?;
        Ok(Upload { path, file, hash: ring::digest::Context::new(&ring::digest::SHA256), placed: false })
    }

    /// The next piece of it.
    pub fn write(&mut self, data: &[u8]) -> std::io::Result<()> {
        self.hash.update(data);
        self.file.write_all(data)
    }

    /// The SHA-256 of what has arrived.
    pub fn sha256(&self) -> String {
        system::hex(self.hash.clone().finish().as_ref())
    }

    /// Whether all of it arrived.
    fn check(&self, sha256: &str) -> std::result::Result<(), UploadError> {
        if self.sha256() == sha256 { Ok(()) } else { Err(UploadError::Damaged) }
    }

    /// Give it a time (Unix) as if it had been changed then.
    fn set_time(&self, t: i64) -> std::io::Result<()> {
        self.file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(t.max(0) as u64))
    }

    /// Give it its name, instead of whatever is there.
    fn put(mut self, to: &Path) -> std::io::Result<()> {
        self.file.sync_all()?;
        fs::rename(&self.path, to)?;
        self.placed = true;
        Ok(())
    }

    /// Remove what a stop in the middle of an upload left in `dir`.
    fn clear(dir: &Path) {
        for f in fs::read_dir(dir).into_iter().flatten().flatten() {
            if f.file_name().to_str().is_some_and(|n| n.starts_with(UPLOADING)) {
                let _ = fs::remove_file(f.path());
            }
        }
    }
}

impl Drop for Upload {
    fn drop(&mut self) {
        if !self.placed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// A name for a file or folder on any disk: no signs that mean something
/// there, not hidden, not too long. The end (with the kind of file) stays.
pub fn plain_name(name: &str) -> String {
    let bad = |c: char| c.is_control() || "/\\:*?\"<>|".contains(c);
    let skip = name.chars().count().saturating_sub(60);
    let name: String = name.chars().skip(skip).map(|c| if bad(c) { '_' } else { c }).collect();
    name.trim().trim_start_matches('.').trim_end_matches(['.', ' ']).to_string()
}

/// A path within the library from its parts, some of them empty.
fn joined(parts: &[&str]) -> String {
    parts.iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join("/")
}

/// Whether files can be put into a folder of the library, which is made if it
/// is not there (the library itself is not: its disk may not be mounted).
fn writable(library: &Path, folder: &str) -> std::io::Result<()> {
    fs::metadata(library)?;
    let dir = library.join(folder);
    fs::create_dir_all(&dir)?;
    let probe = dir.join(format!("{UPLOADING}probe"));
    fs::write(&probe, "")?;
    fs::remove_file(probe)
}

/// The folder within the library that new files go to.
fn arrivals_folder(a: &Arrivals) -> Option<&str> {
    match a {
        Arrivals::Refused => None,
        Arrivals::Folder(f) => Some(f),
        Arrivals::Library => Some(""),
    }
}

impl Photos {
    /// Open the library with what its last scan found.
    pub fn open(s: Setup) -> Result<Photos> {
        let write = |p: &Path, d: &[u8]| crate::files::write(p, d, crate::files::Keep::Settings);
        let ffmpeg = system::find_program("ffmpeg");
        if ffmpeg.is_none() {
            tracing::warn!("photos: HEIC and AVIF files cannot be shown without ffmpeg");
        }
        // Folders of the library that files are put into.
        let usable = |folder: &str, what: &str| {
            let writable = writable(&s.library, folder);
            if let Err(e) = &writable {
                tracing::warn!("photos: {what}, as {} cannot be written to: {e}", s.library.join(folder).display());
            }
            writable.is_ok()
        };
        let arrivals = match s.arrivals {
            Arrivals::Folder(f) if !usable(&f, "phones cannot upload") => Arrivals::Refused,
            Arrivals::Library if !usable("", "no photos are taken in") => Arrivals::Refused,
            a => a,
        };
        if let Some(folder) = arrivals_folder(&arrivals) {
            Upload::clear(&s.library.join(folder));
        }
        let copies = s.copies.filter(|f| usable(f, "no copies of libraries are taken"));
        let copies = copies.map(|f| Copies::open(&s.library, &f, write));
        Ok(Photos {
            lib: Library::open(&s.library, &s.cache.join("photos.db"), system::local_offset)?,
            albums: Albums::new(&s.albums, write),
            copies,
            reader: Reader { ffmpeg },
            settings: Mutex::new(s.db.get(SETTINGS).unwrap_or_default()),
            db: s.db,
            small: s.cache.join("photos"),
            arrivals,
            storing: Mutex::default(),
            scanning: AtomicBool::new(false),
            last_scan: Mutex::default(),
            news: AtomicBool::new(false),
            reading: Mutex::default(),
            read: Condvar::new(),
            events: s.events,
            changed: watch::Sender::new(0),
        })
    }

    /// The folder of the library.
    pub fn root(&self) -> &Path {
        self.lib.root()
    }

    /// Where a file of the library is on the disk; `None`: a path that leads
    /// out of it.
    pub fn path(&self, file: &str) -> Option<PathBuf> {
        self.lib.path(file)
    }

    /// The copies of other libraries, if this one takes any.
    pub fn copies(&self) -> Option<&Copies> {
        self.copies.as_ref()
    }

    /// The photos there are, as the last scan found them.
    pub fn all(&self) -> Arc<All> {
        self.lib.photos()
    }

    /// How slideshows look, and what was shown last.
    pub fn settings(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }

    /// Change the settings.
    pub fn change(&self, c: Change) -> anyhow::Result<()> {
        self.keep(|s| {
            s.seconds = c.seconds.unwrap_or(s.seconds).clamp(3, 600);
            s.fade = c.fade.unwrap_or(s.fade);
            s.captions = c.captions.unwrap_or(s.captions);
            s.shuffle = c.shuffle.unwrap_or(s.shuffle);
            s.order = c.order.unwrap_or(s.order);
        })
    }

    /// What is shown now is what is shown next time.
    pub fn shown(&self, source: &Source) {
        if let Err(e) = self.keep(|s| s.last = Some(source.clone())) {
            tracing::warn!("photos: {e}");
        }
    }

    fn keep(&self, f: impl FnOnce(&mut Settings)) -> anyhow::Result<()> {
        let mut now = self.settings.lock().unwrap();
        let mut s = now.clone();
        f(&mut s);
        if s != *now {
            self.db.put(SETTINGS, &s)?;
            *now = s;
            drop(now);
            self.tell();
        }
        Ok(())
    }

    /// Changes when photos, albums or settings do.
    pub fn changes(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    /// Something changed: whoever shows it looks again.
    pub fn tell(&self) {
        self.changed.send_modify(|n| *n += 1);
    }

    /// Something changed: the clients are told, and whoever shows it here.
    /// `what`: `library`, `albums` or `settings`.
    pub fn changed(&self, what: &str, album: Option<&str>) {
        let mut v = json!({"type": "photos", "what": what});
        if let Some(a) = album {
            v["album"] = json!(a);
        }
        self.emit(v);
        self.tell();
    }

    fn emit(&self, v: Value) {
        let _ = self.events.send(v);
    }

    /// Files came: the clients are told, once for all that come one after
    /// the other.
    pub fn came(self: &Arc<Self>) {
        if self.news.swap(true, Ordering::SeqCst) {
            return;
        }
        let me = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(2)).await;
            me.news.store(false, Ordering::SeqCst);
            me.changed("library", None);
        });
    }

    /// Whether files are taken.
    pub fn takes_uploads(&self) -> bool {
        self.arrivals != Arrivals::Refused
    }

    /// `{scanning, last}`.
    pub fn scan_status(&self) -> Value {
        json!({"scanning": self.scanning.load(Ordering::SeqCst), "last": *self.last_scan.lock().unwrap()})
    }

    /// Look for changes in the library, unless a scan runs (false).
    pub fn scan(self: &Arc<Self>) -> bool {
        if self.scanning.swap(true, Ordering::SeqCst) {
            return false;
        }
        let me = self.clone();
        tokio::task::spawn_blocking(move || {
            let told = std::cell::Cell::new(false);
            let r = me.scan_now(&|seen, read| {
                told.set(true);
                me.emit(json!({"type": "photos", "what": "scan", "scanning": true, "seen": seen, "read": read}));
            });
            me.scanning.store(false, Ordering::SeqCst);
            let (value, changed) = match r {
                Ok(s) => (json!(s), s.added + s.updated + s.removed > 0),
                Err(e) => {
                    tracing::error!("photos: {e}");
                    (json!({"error": e}), false)
                }
            };
            *me.last_scan.lock().unwrap() = value;
            if told.get() {
                me.emit(json!({"type": "photos", "what": "scan", "scanning": false, "seen": 0, "read": 0}));
            }
            if changed {
                me.changed("library", None);
            }
            // Photos that were moved are noted in the albums.
            let settled = me.albums.settle(&me.lib.photos());
            if !settled.is_empty() {
                tracing::info!("photos: moved or changed photos noted in the albums {}", settled.join(", "));
                me.changed("albums", None);
            }
            me.trim_cache();
            if let Some(c) = &me.copies {
                c.empty_trash();
            }
        });
        true
    }

    fn scan_now(&self, progress: &dyn Fn(usize, usize)) -> std::result::Result<prmp_photos::library::Stats, String> {
        let indexed = !self.lib.photos().all().is_empty();
        if let Some(e) = crate::watch::missing("photos", self.lib.root(), indexed) {
            return Err(e);
        }
        let began = std::time::Instant::now();
        let s = self.lib.scan(progress).map_err(|e| e.to_string())?;
        tracing::info!(
            "photos: {} in the library, {} new, {} changed, {} gone, {} unreadable ({} ms)",
            s.photos,
            s.added,
            s.updated,
            s.removed,
            s.errors,
            began.elapsed().as_millis()
        );
        Ok(s)
    }

    /// Wait for a turn to read a picture.
    fn turn(&self) -> Turn<'_> {
        let mut n = self.reading.lock().unwrap();
        while *n >= AT_ONCE {
            n = self.read.wait(n).unwrap();
        }
        *n += 1;
        Turn(self)
    }

    /// The pixels of a photo. Blocks: some tenths of a second.
    pub fn picture(&self, file: &str, view: &View, fit: Fit) -> Result<Rgb> {
        let path = self.lib.path(file).ok_or(Error::NotFound)?;
        let _turn = self.turn();
        self.reader.read(&path, view, fit).map_err(|e| match e {
            Error::Io(e) if e.kind() == std::io::ErrorKind::NotFound => Error::NotFound,
            e => e,
        })
    }

    /// A photo for other programs, in full size ([`export`]), and where its
    /// own file is. Blocks: some seconds for a large one.
    pub fn export(&self, file: &str, view: &View, common: bool) -> Result<(PathBuf, Export, &'static str)> {
        self.lib.photos().get(file).ok_or(Error::NotFound)?;
        let path = self.lib.path(file).ok_or(Error::NotFound)?;
        let _turn = self.turn();
        let (of, mime) = export::export(&self.reader, &path, view, common)?;
        Ok((path, of, mime))
    }

    /// A photo as a JPEG picture of one of [`SIZES`], kept for the next
    /// time.
    pub fn small(&self, file: &str, view: &View, size: u32) -> Result<(Vec<u8>, SystemTime)> {
        let all = self.lib.photos();
        let p = all.get(file).ok_or(Error::NotFound)?;
        let key = format!("{} {} {:?} {size}", p.fingerprint, view.rotate, view.crop);
        let path = self.small.join(format!("{}.jpg", &system::sha256_hex(key.as_bytes())[..32]));
        let kept = || {
            let data = fs::read(&path).ok()?;
            Some((data, fs::metadata(&path).and_then(|m| m.modified()).ok()?))
        };
        if let Some(k) = kept() {
            return Ok(k);
        }
        let jpeg = self.picture(file, view, Fit::Within(size, size))?.jpeg(if size < 1000 { 82 } else { 88 })?;
        if let Err(e) = crate::files::write(&path, &jpeg, crate::files::Keep::Again) {
            tracing::warn!("photos: {}: {e}", self.small.display());
        }
        Ok((jpeg, SystemTime::now()))
    }

    /// The oldest small pictures go when they take too much space.
    fn trim_cache(&self) {
        let mut files: Vec<(SystemTime, u64, PathBuf)> = fs::read_dir(&self.small)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| Some((e.metadata().ok()?, e.path())))
            .map(|(m, p)| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len(), p))
            .collect();
        let mut all: u64 = files.iter().map(|f| f.1).sum();
        if all <= MAX_CACHE {
            return;
        }
        files.sort();
        for (_, len, path) in files {
            if all <= MAX_CACHE / 4 * 3 {
                break;
            }
            if fs::remove_file(path).is_ok() {
                all -= len;
            }
        }
    }

    /// The photos of an album, missing ones too: as the interface gives
    /// them.
    pub fn album_json(&self, a: &Stored) -> Vec<Value> {
        let all = self.lib.photos();
        let photos = a.album.photos.iter().enumerate();
        photos
            .map(|(index, e)| match self.slide(&all, index, e) {
                Ok(s) => s.json(),
                Err(state) => json!({"index": index, "file": e.file, "width": null, "height": null, "taken": null,
                    "version": null, "rotate": 0, "crop": null, "caption": e.caption, "state": state}),
            })
            .collect()
    }

    fn slide(&self, all: &All, index: usize, e: &prmp_photos::album::Entry) -> std::result::Result<Slide, State> {
        let (photo, state) = e.find(all);
        let photo = photo.ok_or(state)?.clone();
        Ok(Slide { index, photo, view: e.view(state), caption: e.caption.clone(), state })
    }

    /// What the list of albums says about one, to a device that may change
    /// the albums of the libraries `theirs` ([`Copies::of_device`]).
    pub fn summary(&self, a: &Stored, theirs: &HashSet<String>) -> Value {
        let all = self.lib.photos();
        let mut cover = Value::Null;
        let (mut missing, mut changed) = (0, 0);
        for (i, e) in a.album.photos.iter().enumerate() {
            match self.slide(&all, i, e) {
                Ok(s) => {
                    changed += usize::from(s.state == State::Changed);
                    if cover.is_null() {
                        cover = s.json();
                    }
                }
                Err(_) => missing += 1,
            }
        }
        let modified = a.modified.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let of = self.copies.as_ref().and_then(|c| c.album_of(&a.id));
        let changeable = of.as_ref().is_none_or(|l| theirs.contains(l));
        json!({"id": a.id, "library": of, "changeable": changeable, "title": a.title(), "version": a.version,
               "modified": modified,
               "photos": a.album.photos.len(), "missing": missing, "changed": changed, "folder": a.album.folder,
               "new": a.album.fresh(&all, self.settings().order).len(), "cover": cover})
    }

    /// Every album: the service's own ones, then those of the copies; and the
    /// files that cannot be read, with the reason.
    pub fn all_albums(&self) -> (Vec<Stored>, Vec<(String, String)>) {
        let (mut good, mut bad) = self.albums.list();
        if let Some(c) = &self.copies {
            let (more, unread) = c.albums();
            good.extend(more);
            bad.extend(unread);
        }
        (good, bad)
    }

    /// One album, also of a copy.
    pub fn album(&self, id: &str) -> Result<Stored> {
        match self.copies.as_ref().filter(|c| c.album_of(id).is_some()) {
            Some(c) => c.album(id),
            None => self.albums.get(id),
        }
    }

    /// Change an album for `device`, also one of a copy; as [`Albums::edit`].
    pub fn edit_album(
        &self,
        id: &str,
        device: &str,
        expected: Option<i64>,
        f: impl FnOnce(&mut Album) -> Result<()>,
    ) -> Result<Stored> {
        match self.copies.as_ref().filter(|c| c.album_of(id).is_some()) {
            Some(c) => c.edit(id, device, expected, f),
            None => self.albums.edit(id, expected, f),
        }
    }

    /// Delete an album for `device`; as [`Albums::delete`].
    pub fn delete_album(&self, id: &str, device: &str, expected: Option<i64>) -> Result<()> {
        match self.copies.as_ref().filter(|c| c.album_of(id).is_some()) {
            Some(c) => c.delete(id, device, expected),
            None => self.albums.delete(id, expected),
        }
    }

    /// Take over what became of an album in a copy of this library.
    pub fn merge_album(&self, e: &Elsewhere) -> Result<Merged> {
        let done = self.albums.merge(e)?;
        match &done {
            Merged::Taken => self.changed("albums", Some(e.id)),
            Merged::Both(new) => self.changed("albums", Some(&new.id)),
            Merged::Same | Merged::Stays => {}
        }
        Ok(done)
    }

    /// Whether an album of the copy `library` may have this photo: it is in
    /// it, or on its way there from one of its owner's devices.
    pub fn is_for(&self, library: &str, file: &str) -> bool {
        let Some(c) = &self.copies else { return false };
        let uploaded = || {
            let (sender, _) = file.strip_prefix(self.uploads()?)?.strip_prefix('/')?.split_once('/')?;
            c.library_of(sender)
        };
        file.starts_with(&c.here(library, "")) || uploaded().as_deref() == Some(library)
    }

    /// The photos in no album, latest first. (Not those of the copies: who
    /// owns them puts them in albums.)
    pub fn loose(&self) -> Vec<Photo> {
        let all = self.lib.photos();
        let albums = self.albums.list().0;
        let used: HashSet<&str> =
            albums.iter().flat_map(|a| &a.album.photos).filter_map(|e| Some(e.find(&all).0?.file.as_str())).collect();
        let here = |p: &&Photo| !self.copies.as_ref().is_some_and(|c| c.has(&p.file));
        let mut loose: Vec<Photo> =
            all.all().iter().filter(here).filter(|p| !used.contains(p.file.as_str())).cloned().collect();
        loose.sort_by(|a, b| b.taken.cmp(&a.taken).then_with(|| prmp_photos::natural(&a.file, &b.file)));
        loose
    }

    /// The photos of a slideshow.
    pub fn slides(&self, of: &Source) -> Result<Slides> {
        let all = self.lib.photos();
        match of {
            Source::Album(id) => {
                let a = self.album(id)?;
                let photos = a.album.photos.iter().enumerate();
                let slides = photos.filter_map(|(i, e)| self.slide(&all, i, e).ok()).collect();
                Ok(Slides { title: a.title().to_string(), slides, count: a.album.photos.len() })
            }
            Source::Folder(f) => {
                if !all.has_folder(f) {
                    return Err(Error::NotFound);
                }
                let photos = all.below(f, self.settings().order);
                let slide = |(index, p): (usize, &&Photo)| Slide {
                    index,
                    photo: (*p).clone(),
                    view: View::default(),
                    caption: String::new(),
                    state: State::Ok,
                };
                let title = f.rsplit('/').next().unwrap_or_default().to_string();
                Ok(Slides { title, slides: photos.iter().enumerate().map(slide).collect(), count: photos.len() })
            }
        }
    }

    /// What a key for photos without a name shows: what was shown last, else
    /// the album changed last, else all photos.
    pub fn usual(&self) -> Source {
        let there = |s: &Source| self.slides(s).is_ok_and(|s| !s.slides.is_empty());
        let latest = || self.all_albums().0.into_iter().max_by_key(|a| a.modified).map(|a| Source::Album(a.id));
        let last = self.settings().last.filter(there);
        last.or_else(|| latest().filter(there)).unwrap_or(Source::Folder(String::new()))
    }

    // ---- uploads ----

    /// The folder within the library that new files go to; empty: the
    /// library itself.
    pub fn uploads(&self) -> Option<&str> {
        arrivals_folder(&self.arrivals)
    }

    /// Of files with these SHA-256, those that never came.
    pub fn wanted(&self, all: Vec<String>) -> Result<Vec<String>> {
        let conn = self.db.conn();
        let mut q = conn.prepare_cached("SELECT 1 FROM photo_uploads WHERE sha256 = ?1")?;
        let mut out = Vec::new();
        for s in all {
            if !q.exists([&s])? {
                out.push(s);
            }
        }
        Ok(out)
    }

    /// Of files with these fingerprints, those that are in the library or
    /// were uploaded once, with where they are. No file: it came, and is not
    /// there now. Blocks while a scan runs: it may not have seen them yet, and
    /// what is not known comes twice.
    pub fn known(&self, prints: Vec<String>) -> Result<Vec<Known>> {
        let until = std::time::Instant::now() + SCAN;
        while self.scanning.load(Ordering::SeqCst) && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        let all = self.all();
        let conn = self.db.conn();
        let mut q = conn.prepare_cached("SELECT file FROM photo_uploads WHERE fingerprint = ?1")?;
        let mut out = Vec::new();
        for fingerprint in prints {
            let file = match all.find(&fingerprint).filter(|p| self.is_there(&p.file, &fingerprint)) {
                Some(p) => Some(p.file.clone()),
                None => {
                    let came = q.query_map([&fingerprint], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
                    if came.is_empty() {
                        continue;
                    }
                    came.into_iter().find(|f| self.is_there(f, &fingerprint))
                }
            };
            out.push(Known { fingerprint, file });
        }
        Ok(out)
    }

    /// The file of a photo is another version of it now: look at it again. It
    /// stays the photo it was, a new one also if it was one. `sha256`: that of
    /// the file before, if it could come here once more.
    pub fn renew(&self, was: &Photo, sha256: Option<&str>) -> Result<Photo> {
        let now = self.lib.add(&was.file)?;
        let conn = self.db.conn();
        let known = conn.execute(
            "UPDATE photo_uploads SET became = ?2 WHERE coalesce(became, fingerprint) = ?1",
            [&was.fingerprint, &now.fingerprint],
        )?;
        if let Some(sha256) = sha256.filter(|_| known == 0) {
            conn.execute(
                "INSERT OR REPLACE INTO photo_uploads(sha256, file, added, fingerprint, became)
                 VALUES(?1, ?2, 0, ?3, ?4)",
                [sha256, &was.file, &was.fingerprint, &now.fingerprint],
            )?;
        }
        Ok(now)
    }

    /// Photos' files were changed for good: see [`Albums::follow`].
    pub fn follow(&self, before: &All, all: &[Renewed]) -> Vec<(Stored, Stored)> {
        self.albums.follow(before, all)
    }

    /// What reads its pictures.
    pub fn reader(&self) -> &Reader {
        &self.reader
    }

    /// Whether this very file is still at its place: by now there may be
    /// another with its name.
    fn is_there(&self, file: &str, fingerprint: &str) -> bool {
        let there = self.lib.path(file).and_then(|p| prmp_photos::library::fingerprint_of(&p).ok());
        there.as_deref() == Some(fingerprint)
    }

    /// Where the file with this SHA-256 was put when it was uploaded, and the
    /// fingerprint it has now, if that is another one.
    fn uploaded(&self, sha256: &str) -> Result<Option<(String, Option<String>)>> {
        let conn = self.db.conn();
        let mut q = conn.prepare_cached("SELECT file, became FROM photo_uploads WHERE sha256 = ?1")?;
        Ok(q.query_row([sha256], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    }

    /// The photo in the library that is this very file, however it came
    /// there.
    fn same(&self, fingerprint: &str, sha256: &str) -> Option<String> {
        let all = self.all();
        let p = all.find(fingerprint)?;
        let there = system::sha256_of(&self.lib.path(&p.file)?).ok()?;
        (there == sha256).then(|| p.file.clone())
    }

    /// Begin to take a file, of so many bytes if that is known.
    pub fn upload(&self, bytes: Option<u64>) -> std::result::Result<Upload, UploadError> {
        let folder = self.uploads().ok_or(Error::NotFound)?;
        Upload::begin(&self.lib.root().join(folder), bytes)
    }

    /// Put a file into the library just where it belongs, unless something is
    /// there by now: one that comes back from the library's copy, which is not
    /// a new photo.
    pub fn bring_back(&self, u: Upload, file: &str, modified: i64) -> std::result::Result<(), UploadError> {
        if !copies::belongs(file) {
            return Err(Error::Album(format!("{file:?} is not a file of a library")).into());
        }
        u.set_time(modified)?;
        let _one = self.storing.lock().unwrap();
        let to = self.lib.root().join(file);
        fs::create_dir_all(to.parent().unwrap_or(self.lib.root()))?;
        if fs::symlink_metadata(&to).is_ok() {
            return Ok(());
        }
        u.put(&to)?;
        if prmp_photos::is_photo(file)
            && let Err(e) = self.lib.add(file)
        {
            // It is kept all the same; the scan lists it with the reason.
            tracing::debug!("photos: {file}: {e}");
        }
        Ok(())
    }

    /// Put a file that arrived in its place: into the folder it was sent for
    /// or one for the month there (`Trip/2026-07`), or else, on the player, one
    /// for the month in that of the device (`Uploads/Phone/2026-07`), and in
    /// someone's own library one in that for the year (`2026/2026-07`). The
    /// month is from the photo itself, its name or `taken`. A file that came
    /// before, or that the library has, does not come twice.
    pub fn place(
        &self,
        u: Upload,
        sha256: &str,
        device: &str,
        about: &About,
    ) -> std::result::Result<Uploaded, UploadError> {
        u.check(sha256)?;
        let _one = self.storing.lock().unwrap();
        let fingerprint = prmp_photos::library::fingerprint_of(&u.path)?;
        if let Some((file, became)) = self.uploaded(sha256)?
            && (!about.again || self.is_there(&file, became.as_ref().unwrap_or(&fingerprint)))
        {
            return Ok(Uploaded { file, stored: false });
        }
        let taken = about.taken.as_deref();
        let is_photo = prmp_photos::is_photo(&about.name);
        let own = if is_photo { prmp_photos::library::date_of(&u.path)? } else { None };
        let came = |file: &str, added: i64| -> Result<()> {
            self.db.conn().execute(
                "INSERT OR REPLACE INTO photo_uploads(sha256, file, added, fingerprint) VALUES(?1, ?2, ?3, ?4)",
                params![sha256, file, added, fingerprint],
            )?;
            Ok(())
        };
        if let Some(file) = self.same(&fingerprint, sha256) {
            // It was there before: not a new one.
            came(&file, 0)?;
            return Ok(Uploaded { file, stored: false });
        }
        let base = self.uploads().ok_or(Error::NotFound)?;
        // Its own date, if the photo has none: that of the phone.
        if let Some(t) = taken.and_then(system::unix) {
            u.set_time(t)?;
        }
        let in_name = prmp_photos::library::date_in(&about.name);
        let date = own.as_deref().or(in_name.as_deref()).or(taken).filter(|d| d.len() >= 7 && d.is_ascii());
        let month = date.map_or_else(|| system::local_date(system::now())[..7].to_string(), |d| d[..7].to_string());
        let device = Some(plain_name(device)).filter(|d| !d.is_empty()).unwrap_or_else(|| "Phone".into());
        let named: Vec<_> =
            about.folder.iter().flat_map(|f| f.split('/')).map(plain_name).filter(|p| !p.is_empty()).collect();
        let month = plain_name(&month);
        let folder = match (&named[..], &self.arrivals) {
            ([], Arrivals::Library) => joined(&[month.split('-').next().unwrap_or_default(), &month]),
            ([], _) => joined(&[base, &device, &month]),
            (parts, _) => joined(&[base, &parts.join("/"), if about.monthly { &month } else { "" }]),
        };
        let dir = self.lib.root().join(&folder);
        fs::create_dir_all(&dir)?;
        let name = plain_name(&about.name);
        let (stem, end) = name.rsplit_once('.').unwrap_or((&name, "jpg"));
        let mut names = std::iter::once(format!("{stem}.{end}")).chain((2..).map(|n| format!("{stem} ({n}).{end}")));
        let file = loop {
            let name = names.next().expect("there is always another number");
            // Reserved first, so that nothing there is written over.
            match fs::OpenOptions::new().write(true).create_new(true).open(dir.join(&name)) {
                Ok(_) => break format!("{folder}/{name}"),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
        };
        let to = self.lib.root().join(&file);
        if let Err(e) = u.put(&to) {
            let _ = fs::remove_file(&to);
            return Err(e.into());
        }
        if is_photo {
            self.lib.add(&file)?;
        }
        came(&file, system::now())?;
        Ok(Uploaded { file, stored: true })
    }

    /// The photos taken in during the last [`NEW_DAYS`], wherever they are
    /// now, with when they came (Unix time): those that came together latest
    /// first, and among them the ones taken last.
    pub fn new_ones(&self) -> Result<Vec<(Photo, i64)>> {
        let all = self.all();
        let conn = self.db.conn();
        let mut q = conn.prepare_cached(
            "SELECT file, coalesce(became, fingerprint), added FROM photo_uploads WHERE added > ?1
             ORDER BY added DESC",
        )?;
        let rows = q.query_map([system::now() - NEW_DAYS * 86_400], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, i64>(2)?))
        })?;
        let mut seen = HashSet::new();
        // The batch it came with, counted from the last one.
        let (mut batch, mut before) = (0, None);
        let mut new = Vec::new();
        for row in rows {
            let (file, print, added) = row?;
            let is_it = |p: &&Photo| print.as_ref().is_none_or(|f| *f == p.fingerprint);
            let found = all.get(&file).filter(is_it).or_else(|| all.find(print.as_deref()?));
            let Some(p) = found.filter(|p| seen.insert(p.file.clone())) else { continue };
            batch += usize::from(before.is_some_and(|b| b - added > TOGETHER));
            before = Some(added);
            new.push((batch, p.clone(), added));
        }
        new.sort_by(|(a, p, _), (b, q, _)| {
            a.cmp(b).then_with(|| q.taken.cmp(&p.taken)).then_with(|| prmp_photos::natural(&p.file, &q.file))
        });
        Ok(new.into_iter().map(|(_, p, added)| (p, added)).collect())
    }

    // ---- the inbox ----

    /// The folder for uploads, if there is one apart from the library.
    fn inbox_dir(&self) -> Result<(&str, PathBuf)> {
        match &self.arrivals {
            Arrivals::Folder(f) => Ok((f, self.lib.root().join(f))),
            _ => Err(Error::NotFound),
        }
    }

    /// Whose uploads are there, and those of `asks` if there are none now.
    pub fn senders(&self, asks: &str) -> Result<Vec<Sender>> {
        let whose = self.copies.as_ref().map(|c| c.senders()).unwrap_or_default();
        // (Without a folder for uploads, a device belongs to a library for
        // its albums.)
        let (folder, dir) =
            self.inbox_dir().or_else(|e| if self.copies.is_some() { Ok(("", PathBuf::new())) } else { Err(e) })?;
        let entries = if folder.is_empty() { None } else { Some(fs::read_dir(&dir)?) };
        let entries = entries.into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir()));
        let mut names: Vec<String> = entries.filter_map(|e| e.file_name().into_string().ok()).collect();
        names.retain(|n| !n.starts_with('.'));
        names.extend(whose.keys().cloned());
        names.push(plain_name(asks));
        names.retain(|n| !n.is_empty());
        names.sort_by(|a, b| prmp_photos::natural(a, b).then_with(|| a.cmp(b)));
        names.dedup();
        let all = self.all();
        let one = |name: String| {
            let photos = if folder.is_empty() { 0 } else { all.below(&joined(&[folder, &name]), Order::Name).len() };
            Sender { photos, library: whose.get(&name).cloned(), name }
        };
        Ok(names.into_iter().map(one).collect())
    }

    /// The files that wait for the library `name`, by their paths in the
    /// folder for uploads, with their fingerprints.
    pub fn inbox(&self, name: &str) -> Result<Vec<(Found, String)>> {
        let (folder, dir) = self.inbox_dir()?;
        let senders = self.copies.as_ref().ok_or(Error::NotFound)?.senders();
        let all = self.all();
        let mut out = Vec::new();
        for (sender, _) in senders.iter().filter(|(_, l)| *l == name) {
            let there = dir.join(sender);
            if !there.is_dir() {
                continue;
            }
            for mut f in prmp_photos::library::files(&there, &copies::belongs)? {
                f.file = format!("{sender}/{}", f.file);
                let known = all.get(&joined(&[folder, &f.file])).filter(|p| p.modified == f.modified);
                let print = match known {
                    Some(p) => p.fingerprint.clone(),
                    // Gone meanwhile, perhaps.
                    None => match prmp_photos::library::fingerprint_of(&dir.join(&f.file)) {
                        Ok(p) => p,
                        Err(_) => continue,
                    },
                };
                out.push((f, print));
            }
        }
        out.sort_by(|(a, _), (b, _)| prmp_photos::natural(&a.file, &b.file));
        Ok(out)
    }

    /// Where a file of the inbox is on the disk.
    pub fn inbox_path(&self, file: &str) -> Result<PathBuf> {
        if copies::belongs(file) { Ok(self.inbox_dir()?.1.join(file)) } else { Err(Error::NotFound) }
    }

    /// Do with files of the inbox what the owner of the library says; what
    /// was not possible is given back.
    pub fn settle(
        &self,
        name: &str,
        s: &copies::Settled,
    ) -> std::result::Result<Vec<copies::Refused>, copies::CopyError> {
        let (_, dir) = self.inbox_dir()?;
        let c = self.copies.as_ref().ok_or(Error::NotFound)?;
        // (Empty folders go: not while a file is put into one.)
        let _one = self.storing.lock().unwrap();
        let (refused, came) = c.settle(name, &dir, s)?;
        for f in came.iter().filter(|f| prmp_photos::is_photo(f)) {
            if let Err(e) = self.lib.add(&c.here(name, f)) {
                tracing::debug!("photos: {f}: {e}");
            }
        }
        Ok(refused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_uploads() {
        for (name, plain) in [
            ("IMG_2031.jpg", "IMG_2031.jpg"),
            ("../../etc/passwd", "_.._etc_passwd"),
            ("..", ""),
            (" .hidden. ", "hidden"),
            ("Ä: ö?.heic", "Ä_ ö_.heic"),
        ] {
            assert_eq!(plain_name(name), plain, "{name}");
        }
        let long = plain_name(&format!("{}.jpg", "ü".repeat(300)));
        assert!(long.len() < 200 && long.ends_with("ü.jpg"));
    }

    /// Only a library that is there gets a folder for uploads.
    #[test]
    fn folder_for_uploads() {
        let dir = tempfile::tempdir().unwrap();
        assert!(writable(&dir.path().join("not mounted"), "Uploads").is_err());
        assert!(!dir.path().join("not mounted").exists());
        writable(dir.path(), "From phones/here").unwrap();
        assert_eq!(fs::read_dir(dir.path().join("From phones/here")).unwrap().count(), 0);
    }
}
