//! The photo library: a folder that is only read. An index of its photos
//! (size, date, a fingerprint) is kept in a small database in the player's
//! cache; it can always be made again.
//!
//! A photo is named by its path within the library, with `/` between
//! folders (`Phone/2026-07/IMG_1234.jpg`). Hidden files and folders are left
//! out, as in the other libraries.

use crate::head::{self, Head};
use crate::{Error, Result, exif, natural};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

/// The version of the index; another one is made anew.
const INDEX: i64 = 1;
/// So much of a file, from its start, is its fingerprint: enough for the
/// camera's data and the beginning of the picture.
const START: u64 = 64 * 1024;
/// Folders within folders, at most.
const DEEP: usize = 24;

/// A photo of the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Photo {
    /// Its path within the library.
    pub file: String,
    /// Its size as it is shown, upright.
    pub width: u32,
    /// See `width`.
    pub height: u32,
    /// When it was taken, by the camera's clock: `2026-07-12T12:39:10`.
    /// Without such a note, the date in its name, else that of the file.
    pub taken: String,
    /// When the file was changed last (Unix time).
    pub modified: i64,
    /// The size of the file in bytes, a hyphen, and the first 32 digits of
    /// the SHA-256 of its first 64 KiB: the same for a copy or a file that
    /// was moved.
    pub fingerprint: String,
}

impl Photo {
    /// Its name without the folder.
    pub fn name(&self) -> &str {
        self.file.rsplit_once('/').map_or(&self.file, |(_, n)| n)
    }

    /// The folder it is in; empty: the library itself.
    pub fn folder(&self) -> &str {
        self.file.rsplit_once('/').map_or("", |(f, _)| f)
    }
}

/// How the photos of a folder are sorted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    /// By when they were taken, oldest first.
    #[default]
    Taken,
    /// By name.
    Name,
    /// By when the files were changed last, oldest first.
    Modified,
}

impl Order {
    fn compare(self, a: &Photo, b: &Photo) -> Ordering {
        match self {
            Order::Taken => a.taken.cmp(&b.taken),
            Order::Name => Ordering::Equal,
            Order::Modified => a.modified.cmp(&b.modified),
        }
        .then_with(|| natural(&a.file, &b.file))
    }
}

/// A folder within another one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder<'a> {
    /// Its path within the library.
    pub folder: &'a str,
    /// Photos in it, those in its folders included.
    pub photos: usize,
    /// Folders right in it.
    pub folders: usize,
    /// One of them, to show for it: the latest.
    pub cover: &'a Photo,
}

/// The photos of the library at one time.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Photos {
    /// By path, in natural order.
    all: Vec<Photo>,
    by_file: HashMap<String, usize>,
    by_print: HashMap<String, usize>,
    /// Files that cannot be read, and why.
    pub unreadable: Vec<(String, String)>,
}

/// Whether `file` is in `folder` or a folder within it.
pub fn within(file: &str, folder: &str) -> bool {
    folder.is_empty() || file.strip_prefix(folder).is_some_and(|r| r.starts_with('/'))
}

impl Photos {
    /// Put them in order.
    pub fn new(mut all: Vec<Photo>, unreadable: Vec<(String, String)>) -> Photos {
        all.sort_by(|a, b| natural(&a.file, &b.file));
        let by_file = all.iter().enumerate().map(|(i, p)| (p.file.clone(), i)).collect();
        let by_print = all.iter().enumerate().rev().map(|(i, p)| (p.fingerprint.clone(), i)).collect();
        Photos { all, by_file, by_print, unreadable }
    }

    /// Put one more in its place.
    fn insert(&mut self, p: Photo) {
        if self.by_file.contains_key(&p.file) {
            let mut all = std::mem::take(&mut self.all);
            all.retain(|q| q.file != p.file);
            all.push(p);
            *self = Photos::new(all, std::mem::take(&mut self.unreadable));
            return;
        }
        let at = self.all.partition_point(|q| natural(&q.file, &p.file).is_lt());
        for i in self.by_file.values_mut().chain(self.by_print.values_mut()) {
            *i += usize::from(*i >= at);
        }
        self.by_file.insert(p.file.clone(), at);
        self.by_print.entry(p.fingerprint.clone()).and_modify(|i| *i = at.min(*i)).or_insert(at);
        self.all.insert(at, p);
    }

    /// All of them.
    pub fn all(&self) -> &[Photo] {
        &self.all
    }

    /// The photo with this path.
    pub fn get(&self, file: &str) -> Option<&Photo> {
        self.by_file.get(file).map(|i| &self.all[*i])
    }

    /// A photo with this fingerprint, wherever it is.
    pub fn find(&self, fingerprint: &str) -> Option<&Photo> {
        self.by_print.get(fingerprint).map(|i| &self.all[*i])
    }

    /// Whether there is such a folder with photos in it. The library itself
    /// (empty) always is.
    pub fn has_folder(&self, folder: &str) -> bool {
        folder.is_empty() || self.all.iter().any(|p| within(&p.file, folder))
    }

    /// The folders right in `folder`, in natural order.
    pub fn folders<'a>(&'a self, folder: &str) -> Vec<Folder<'a>> {
        let mut out: BTreeMap<&str, Folder> = BTreeMap::new();
        let mut inner = HashSet::new();
        for p in self.all.iter().filter(|p| within(&p.file, folder)) {
            let skip = if folder.is_empty() { 0 } else { folder.len() + 1 };
            let Some(end) = p.file[skip..].find('/') else { continue };
            let name = &p.file[..skip + end];
            let f = out.entry(name).or_insert(Folder { folder: name, photos: 0, folders: 0, cover: p });
            f.photos += 1;
            let rest = &p.file[name.len() + 1..];
            f.folders += usize::from(rest.split_once('/').is_some_and(|(sub, _)| inner.insert((name, sub))));
            if p.taken > f.cover.taken {
                f.cover = p;
            }
        }
        let mut out: Vec<_> = out.into_values().collect();
        out.sort_by(|a, b| natural(a.folder, b.folder));
        out
    }

    /// The photos right in `folder`.
    pub fn inside(&self, folder: &str, order: Order) -> Vec<&Photo> {
        let mut out: Vec<_> = self.all.iter().filter(|p| p.folder() == folder).collect();
        out.sort_by(|a, b| order.compare(a, b));
        out
    }

    /// All photos of `folder`: its own first, then folder by folder. What a
    /// slideshow of it shows, and an album made from it holds.
    pub fn below(&self, folder: &str, order: Order) -> Vec<&Photo> {
        let mut out: Vec<_> = self.all.iter().filter(|p| within(&p.file, folder)).collect();
        out.sort_by(|a, b| natural(a.folder(), b.folder()).then_with(|| order.compare(a, b)));
        out
    }
}

/// What a scan found.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Stats {
    /// Photos in the library.
    pub photos: usize,
    /// New ones.
    pub added: usize,
    /// Changed ones.
    pub updated: usize,
    /// Those gone.
    pub removed: usize,
    /// Files that cannot be read.
    pub errors: usize,
}

/// The library and its index.
pub struct Library {
    root: PathBuf,
    offset: fn(i64) -> i32,
    db: Mutex<Connection>,
    now: Mutex<Arc<Photos>>,
}

/// A row of the index.
struct Row {
    bytes: i64,
    modified: i64,
    photo: std::result::Result<Photo, String>,
}

impl Library {
    /// The library in the folder `root`, with its index in the file
    /// `index` (made if there is none). It has what the last scan found.
    /// `offset`: how many seconds the local time is ahead of UTC at a Unix
    /// time.
    pub fn open(root: &Path, index: &Path, offset: fn(i64) -> i32) -> Result<Library> {
        if let Some(dir) = index.parent() {
            fs::create_dir_all(dir)?;
        }
        let db = Connection::open(index)?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        if db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? != INDEX {
            db.execute_batch(
                "DROP TABLE IF EXISTS photos;
                 CREATE TABLE photos (file TEXT PRIMARY KEY, bytes INTEGER NOT NULL, modified INTEGER NOT NULL,
                   width INTEGER, height INTEGER, taken TEXT, fingerprint TEXT, error TEXT) WITHOUT ROWID;",
            )?;
            db.pragma_update(None, "user_version", INDEX)?;
        }
        let l = Library { root: root.to_path_buf(), offset, db: Mutex::new(db), now: Mutex::default() };
        l.refresh()?;
        Ok(l)
    }

    /// Its folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The photos as the last scan found them.
    pub fn photos(&self) -> Arc<Photos> {
        self.now.lock().unwrap().clone()
    }

    /// Where a photo of the library is on the disk; `None`: a path that
    /// leads out of it.
    pub fn path(&self, file: &str) -> Option<PathBuf> {
        is_plain(file).then(|| self.root.join(file))
    }

    fn rows(&self) -> Result<HashMap<String, Row>> {
        let db = self.db.lock().unwrap();
        let mut q =
            db.prepare_cached("SELECT file, bytes, modified, width, height, taken, fingerprint, error FROM photos")?;
        let rows = q.query_map([], |r| {
            let (file, modified): (String, i64) = (r.get(0)?, r.get(2)?);
            let photo = match r.get::<_, Option<String>>(7)? {
                Some(e) => Err(e),
                None => Ok(Photo {
                    file: file.clone(),
                    width: r.get(3)?,
                    height: r.get(4)?,
                    taken: r.get(5)?,
                    modified,
                    fingerprint: r.get(6)?,
                }),
            };
            Ok((file, Row { bytes: r.get(1)?, modified, photo }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Take the photos from the index.
    fn refresh(&self) -> Result<()> {
        // Held from the start: one that is added meanwhile comes after this.
        let mut now = self.now.lock().unwrap();
        let rows = self.rows()?;
        let good = rows.values().filter_map(|r| r.photo.as_ref().ok().cloned()).collect();
        let bad = rows.iter().filter_map(|(f, r)| Some((f.clone(), r.photo.as_ref().err()?.clone())));
        let mut bad: Vec<_> = bad.collect();
        bad.sort();
        *now = Arc::new(Photos::new(good, bad));
        Ok(())
    }

    /// Look for photos that are new, changed or gone. `progress` gets how
    /// many files were seen and how many of them read, now and then. The
    /// folder's absence is an error (a disk that is not there): the index
    /// stays.
    pub fn scan(&self, progress: &dyn Fn(usize, usize)) -> Result<Stats> {
        fs::read_dir(&self.root)?;
        let mut rows = self.rows()?;
        let mut files = Vec::new();
        let failed = &mut |dir: &Path, e| tracing::warn!("photos: {}: {e}", dir.display());
        find(&self.root, "", 0, &head::is_photo, failed, &mut files);
        let mut stats = Stats::default();
        let mut done: Vec<(String, Row)> = Vec::new();
        let mut kept = HashMap::new();
        for (i, f) in files.iter().enumerate() {
            let before = rows.remove(&f.file);
            if let Some(r) = before {
                if (r.bytes, r.modified) == (f.bytes, f.modified) {
                    kept.insert(f.file.clone(), r);
                    continue;
                }
                stats.updated += 1;
            } else {
                stats.added += 1;
            }
            let photo = self.look(f).map_err(|e| e.to_string());
            done.push((f.file.clone(), Row { bytes: f.bytes, modified: f.modified, photo }));
            if done.len().is_multiple_of(100) {
                self.store(&done[done.len() - 100..], &[])?;
                progress(i + 1, done.len());
            }
        }
        let gone: Vec<String> = rows.into_keys().collect();
        stats.removed = gone.len();
        self.store(&done[done.len() - done.len() % 100..], &gone)?;
        kept.extend(done);
        self.refresh()?;
        stats.errors = kept.values().filter(|r| r.photo.is_err()).count();
        stats.photos = kept.len() - stats.errors;
        Ok(stats)
    }

    /// Take a file into the index that was just put into the library, and
    /// give it back as a photo.
    pub fn add(&self, file: &str) -> Result<Photo> {
        let path = self.path(file).ok_or(Error::NotFound)?;
        let md = fs::metadata(&path)?;
        let f = Found { file: file.to_string(), bytes: md.len() as i64, modified: modified(&md) };
        let photo = self.look(&f)?;
        let row = Row { bytes: f.bytes, modified: f.modified, photo: Ok(photo.clone()) };
        self.store(&[(f.file, row)], &[])?;
        Arc::make_mut(&mut self.now.lock().unwrap()).insert(photo.clone());
        Ok(photo)
    }

    /// Read what a file says about its photo.
    fn look(&self, f: &Found) -> Result<Photo> {
        let path = self.root.join(&f.file);
        let mut start = Vec::with_capacity(START as usize);
        fs::File::open(&path)?.take(START).read_to_end(&mut start)?;
        let Head { width, height, taken, .. } = head::read(&path, &start)?;
        let name = f.file.rsplit_once('/').map_or(f.file.as_str(), |(_, n)| n);
        Ok(Photo {
            file: f.file.clone(),
            width,
            height,
            taken: taken
                .or_else(|| date_in(name))
                .unwrap_or_else(|| date(f.modified + (self.offset)(f.modified) as i64)),
            modified: f.modified,
            fingerprint: fingerprint(f.bytes, &start),
        })
    }

    fn store(&self, rows: &[(String, Row)], gone: &[String]) -> Result<()> {
        let mut db = self.db.lock().unwrap();
        let tx = db.transaction()?;
        {
            let mut put = tx.prepare_cached("INSERT OR REPLACE INTO photos VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)")?;
            for (file, r) in rows {
                let (p, e) = (r.photo.as_ref().ok(), r.photo.as_ref().err());
                put.execute(params![
                    file,
                    r.bytes,
                    r.modified,
                    p.map(|p| p.width),
                    p.map(|p| p.height),
                    p.map(|p| &p.taken),
                    p.map(|p| &p.fingerprint),
                    e
                ])?;
            }
            let mut del = tx.prepare_cached("DELETE FROM photos WHERE file = ?1")?;
            for f in gone {
                del.execute([f])?;
            }
        }
        Ok(tx.commit()?)
    }
}

/// Whether a path stays within the folder it is meant for.
pub fn is_plain(path: &str) -> bool {
    !path.is_empty() && !path.contains('\0') && path.split('/').all(|p| !p.is_empty() && p != "." && p != "..")
}

/// When the photo in a file says it was taken, if it does. An error: it is no
/// photo.
pub fn date_of(path: &Path) -> Result<Option<String>> {
    let mut start = Vec::with_capacity(START as usize);
    fs::File::open(path)?.take(START).read_to_end(&mut start)?;
    Ok(head::read(path, &start)?.taken)
}

/// The fingerprint of any file, in the library or elsewhere; see
/// [`Photo::fingerprint`].
pub fn fingerprint_of(path: &Path) -> Result<String> {
    let f = fs::File::open(path)?;
    let bytes = f.metadata()?.len();
    let mut start = Vec::with_capacity(START as usize);
    f.take(START).read_to_end(&mut start)?;
    Ok(fingerprint(bytes as i64, &start))
}

/// See [`Photo::fingerprint`].
fn fingerprint(bytes: i64, start: &[u8]) -> String {
    let hash = ring::digest::digest(&ring::digest::SHA256, start);
    let hex: String = hash.as_ref()[..16].iter().map(|b| format!("{b:02x}")).collect();
    format!("{bytes}-{hex}")
}

/// A file in a library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Its path within the library.
    pub file: String,
    /// Its size.
    pub bytes: i64,
    /// When it was changed last (Unix time).
    pub modified: i64,
}

/// The files below `root` that `take` wants by their path: photos or others.
/// Hidden ones are left out, as in the library. A folder that cannot be read
/// is an error: its files must not seem to be gone.
pub fn files(root: &Path, take: &dyn Fn(&str) -> bool) -> Result<Vec<Found>> {
    let mut out = Vec::new();
    let mut failed = None;
    find(root, "", 0, take, &mut |dir, e| failed = failed.take().or(Some((dir.to_path_buf(), e))), &mut out);
    match failed {
        None => Ok(out),
        Some((dir, e)) => Err(std::io::Error::new(e.kind(), format!("{}: {e}", dir.display())).into()),
    }
}

fn modified(md: &fs::Metadata) -> i64 {
    md.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64)
}

/// Find the files `take` wants in `dir`, whose path within the library is
/// `folder`. `failed` hears of folders that cannot be read.
fn find(
    dir: &Path,
    folder: &str,
    deep: usize,
    take: &dyn Fn(&str) -> bool,
    failed: &mut dyn FnMut(&Path, std::io::Error),
    out: &mut Vec<Found>,
) {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) => return failed(dir, e),
    };
    for e in entries.flatten() {
        let name = e.file_name();
        let Some(name) = name.to_str() else {
            tracing::warn!("photos: {}: its name is not UTF-8", e.path().display());
            continue;
        };
        // Links count as what they lead to.
        let Ok(md) = fs::metadata(e.path()) else { continue };
        if name.starts_with('.') {
            continue;
        }
        let file = if folder.is_empty() { name.to_string() } else { format!("{folder}/{name}") };
        if md.is_dir() {
            if deep < DEEP {
                find(&e.path(), &file, deep + 1, take, failed, out);
            }
        } else if md.is_file() && take(&file) {
            out.push(Found { file, bytes: md.len() as i64, modified: modified(&md) });
        }
    }
}

/// The date many cameras and messengers put into a name: `20260712_123910`,
/// `IMG-20260712-WA0001`, `2026-07-12 12.39.10`.
pub fn date_in(name: &str) -> Option<String> {
    let digits: Vec<(usize, char)> = name.char_indices().filter(|(_, c)| c.is_ascii_digit()).collect();
    for (i, (at, _)) in digits.iter().enumerate() {
        // Not in the middle of a longer number.
        if name[..*at].ends_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        let d: String = digits[i..].iter().take(14).map(|d| d.1).collect();
        let n = |a: usize, b: usize| d.get(a..b).and_then(|s| s.parse::<u32>().ok());
        let (Some(y), Some(mo), Some(da)) = (n(0, 4), n(4, 6), n(6, 8)) else { return None };
        if !(1990..2100).contains(&y) {
            continue;
        }
        // The eight digits belong together, but for one sign between them.
        if digits[i..i + 8].windows(2).any(|w| w[1].0 - w[0].0 > 2) {
            continue;
        }
        let end = digits[i + 7].0 + 1;
        let time = digits.get(i + 8).is_some_and(|x| x.0 - end <= 1) && d.len() == 14;
        let with = time.then(|| exif::stamp(y, mo, da, n(8, 10)?, n(10, 12)?, n(12, 14)?)).flatten();
        if let Some(t) = with.or_else(|| exif::stamp(y, mo, da, 0, 0, 0)) {
            return Some(t);
        }
    }
    None
}

/// A Unix time as date and time, without a time zone.
fn date(t: i64) -> String {
    let (days, secs) = (t.div_euclid(86_400), t.rem_euclid(86_400) as u32);
    // Days since 0000-03-01, in eras of 400 years.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = ((doy - (153 * mp + 2) / 5 + 1) as u32, if mp < 10 { mp + 3 } else { mp - 9 } as u32);
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A photo for tests.
    pub fn photo(file: &str, taken: &str, print: &str) -> Photo {
        let (width, height) = (4000, 3000);
        Photo { file: file.into(), width, height, taken: taken.into(), modified: 0, fingerprint: print.into() }
    }

    fn files(p: &[&Photo]) -> Vec<String> {
        p.iter().map(|p| p.file.clone()).collect()
    }

    #[test]
    fn folders_and_orders() {
        let p = Photos::new(
            vec![
                photo("Phone/2026-10/b.jpg", "2026-10-02", "1"),
                photo("Phone/2026-9/c.jpg", "2026-09-05", "2"),
                photo("Phone/2026-9/a.jpg", "2026-09-07", "3"),
                photo("Phone/x.jpg", "2026-01-01", "4"),
                photo("Phones/y.jpg", "2025-01-01", "5"),
                photo("top.jpg", "2024-01-01", "6"),
            ],
            vec![],
        );
        let top = p.folders("");
        assert_eq!(top.iter().map(|f| (f.folder, f.photos)).collect::<Vec<_>>(), [("Phone", 4), ("Phones", 1)]);
        assert_eq!(top[0].cover.file, "Phone/2026-10/b.jpg");
        let sub = p.folders("Phone");
        assert_eq!(sub.iter().map(|f| f.folder).collect::<Vec<_>>(), ["Phone/2026-9", "Phone/2026-10"]);
        assert!(p.folders("Phone/2026-9").is_empty() && p.folders("nowhere").is_empty());
        assert_eq!(files(&p.inside("", Order::Taken)), ["top.jpg"]);
        assert_eq!(files(&p.inside("Phone/2026-9", Order::Taken)), ["Phone/2026-9/c.jpg", "Phone/2026-9/a.jpg"]);
        assert_eq!(files(&p.inside("Phone/2026-9", Order::Name)), ["Phone/2026-9/a.jpg", "Phone/2026-9/c.jpg"]);
        assert_eq!(
            files(&p.below("Phone", Order::Taken)),
            ["Phone/x.jpg", "Phone/2026-9/c.jpg", "Phone/2026-9/a.jpg", "Phone/2026-10/b.jpg"]
        );
        assert!(p.has_folder("Phone") && p.has_folder("") && !p.has_folder("Pho"));
        assert_eq!((p.get("top.jpg").unwrap().name(), p.find("4").unwrap().folder()), ("top.jpg", "Phone"));
    }

    #[test]
    fn a_new_one_goes_to_its_place() {
        let mut one_by_one = Photos::default();
        let all = [
            photo("b/IMG_10.jpg", "2026", "x"),
            photo("b/IMG_9.jpg", "2025", "x"),
            photo("a.jpg", "2024", "y"),
            photo("c/z.jpg", "2024", "x"),
            photo("a/1.jpg", "2024", "z"),
        ];
        for (n, p) in all.iter().enumerate() {
            one_by_one.insert(p.clone());
            assert_eq!(one_by_one, Photos::new(all[..=n].to_vec(), Vec::new()));
        }
        // Again, with another date.
        one_by_one.insert(photo("a.jpg", "2027", "q"));
        assert_eq!((one_by_one.all().len(), one_by_one.get("a.jpg").unwrap().taken.as_str()), (5, "2027"));
        assert!(one_by_one.find("y").is_none());
    }

    #[test]
    fn a_scan_finds_what_changed() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("lib");
        fs::create_dir_all(root.join("a/.thumbs")).unwrap();
        let save = |name: &str, w: u32| {
            image::RgbImage::from_pixel(w, 10, image::Rgb([1, 2, w as u8])).save(root.join(name)).unwrap();
        };
        save("a/IMG_20260712_123910.png", 20);
        save("a/.thumbs/t.png", 5);
        save("b.jpg", 30);
        fs::write(root.join("broken.jpg"), b"no").unwrap();
        fs::write(root.join("film.mp4"), b"no").unwrap();
        let index = d.path().join("cache/photos.db");
        let l = Library::open(&root, &index, |_| 0).unwrap();
        assert!(l.photos().all().is_empty());
        let s = l.scan(&|_, _| {}).unwrap();
        assert_eq!(s, Stats { photos: 2, added: 3, updated: 0, removed: 0, errors: 1 });
        let p = l.photos();
        let a = p.get("a/IMG_20260712_123910.png").unwrap();
        assert_eq!((a.width, a.height, a.taken.as_str()), (20, 10, "2026-07-12T12:39:10"));
        assert_eq!(p.unreadable[0].0, "broken.jpg");
        // Nothing changed, so nothing is read again; also after a restart.
        let l = Library::open(&root, &index, |_| 0).unwrap();
        assert_eq!(l.photos().all().len(), 2);
        assert_eq!(l.scan(&|_, _| {}).unwrap(), Stats { photos: 2, errors: 1, ..Default::default() });
        // Moved: gone here, new there, with the same fingerprint.
        fs::rename(root.join("b.jpg"), root.join("a/c.jpg")).unwrap();
        let print = p.get("b.jpg").unwrap().fingerprint.clone();
        let s = l.scan(&|_, _| {}).unwrap();
        assert_eq!((s.added, s.removed, s.photos), (1, 1, 2));
        assert_eq!(l.photos().find(&print).unwrap().file, "a/c.jpg");
        // One put there by the player itself is known at once.
        save("new.png", 40);
        assert_eq!(l.add("new.png").unwrap().width, 40);
        assert!(l.photos().get("new.png").is_some());
        assert_eq!(l.scan(&|_, _| {}).unwrap().added, 0);
        // The folder is gone (a disk that is not there): all stays known.
        fs::rename(&root, d.path().join("away")).unwrap();
        assert!(l.scan(&|_, _| {}).is_err());
        assert_eq!(l.photos().all().len(), 3);
    }

    #[test]
    fn paths_stay_inside() {
        let d = tempfile::tempdir().unwrap();
        let l = Library::open(d.path(), &d.path().join("i.db"), |_| 0).unwrap();
        assert!(l.path("a/b.jpg").is_some());
        for p in ["", "/etc/passwd", "../a.jpg", "a/../../b.jpg", "a//b.jpg", "./a.jpg", "a\0.jpg"] {
            assert!(l.path(p).is_none(), "{p:?}");
        }
    }

    #[test]
    fn dates_in_names() {
        let t = |n: &str| date_in(n);
        assert_eq!(t("20260712_123910.jpg").as_deref(), Some("2026-07-12T12:39:10"));
        assert_eq!(t("IMG-20260712-WA0001.jpg").as_deref(), Some("2026-07-12T00:00:00"));
        assert_eq!(t("Photo 2026-07-12 12.39.10.png").as_deref(), Some("2026-07-12T12:39:10"));
        assert_eq!(t("Screenshot_20260712-123910_Maps.jpg").as_deref(), Some("2026-07-12T12:39:10"));
        assert_eq!(t("PXL_20260712_123910123.jpg").as_deref(), Some("2026-07-12T12:39:10"));
        for n in ["IMG_1234.jpg", "DSC00001.jpg", "99999999.jpg", "20261350.jpg", "12345678901234.jpg", ""] {
            assert_eq!(t(n), None, "{n}");
        }
    }

    #[test]
    fn dates_of_files() {
        assert_eq!(date(0), "1970-01-01T00:00:00");
        assert_eq!(date(951_827_696), "2000-02-29T12:34:56");
        assert_eq!(date(1_798_761_599), "2026-12-31T23:59:59");
    }
}
