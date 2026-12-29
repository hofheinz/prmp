//! Albums: lists of photos of the library, each in a text file of its own
//! (TOML; the format is described in `docs/PHOTO-ALBUMS.md`).
//!
//! The files are the only place an album is kept. Other programs may write
//! them too: what they add that prmp does not know stays.

use crate::library::{Photo, Photos};
use crate::picture::View;
use crate::{Error, Result, natural};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

/// The version of the format.
pub const FORMAT: u32 = 1;
/// More photos than this an album does not hold.
pub const MAX_PHOTOS: usize = 10_000;
/// Longer files than this are not read.
const MAX_FILE: u64 = 16 * 1024 * 1024;
/// A title is not longer than this.
const MAX_TITLE: usize = 120;
/// Nor a caption.
const MAX_CAPTION: usize = 500;

/// An album, as its file has it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Album {
    /// [`FORMAT`].
    pub format: u32,
    /// What it is called; empty: as the file.
    #[serde(default)]
    pub title: String,
    /// The folder of the library it was made from, if any: photos new there
    /// can be added.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// Photos of that folder that are not wanted in the album.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<String>,
    /// What other programs wrote.
    #[serde(flatten)]
    pub other: toml::Table,
    /// The photos, in order. (Last: tables come after the plain values.)
    #[serde(default)]
    pub photos: Vec<Entry>,
}

/// A photo in an album.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// Its path within the library.
    pub file: String,
    /// The fingerprint of the file ([`Photo::fingerprint`]), by which it is
    /// found again when it was moved or renamed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    /// The size of the photo that `rotate` and `crop` are for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[u32; 2]>,
    /// See [`View::rotate`].
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotate: u16,
    /// See [`View::crop`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<[f32; 4]>,
    /// The text shown with it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub caption: String,
    /// What other programs wrote.
    #[serde(flatten)]
    pub other: toml::Table,
}

fn is_zero(n: &u16) -> bool {
    *n == 0
}

/// How a photo of an album fares in the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// There, as the album has it.
    Ok,
    /// It has another size since: cropped or turned by another program. The
    /// album's own rotation and crop are set aside until they are given
    /// again.
    Changed,
    /// Not in the library (any more). It stays in the album, in case it
    /// comes back.
    Missing,
}

impl Entry {
    /// An entry for a photo of the library, shown as it is.
    pub fn of(p: &Photo) -> Entry {
        Entry {
            file: p.file.clone(),
            fingerprint: Some(p.fingerprint.clone()),
            size: Some([p.width, p.height]),
            ..Default::default()
        }
    }

    /// The photo it means, and how it fares.
    pub fn find<'a>(&self, lib: &'a Photos) -> (Option<&'a Photo>, State) {
        let print = self.fingerprint.as_deref();
        let as_before = |p: &Photo| self.size.is_none_or(|s| s == [p.width, p.height]);
        let moved = || print.and_then(|f| lib.find(f));
        let p = match lib.get(&self.file) {
            // The same file, or a new version of it: its colours improved.
            Some(p) if print == Some(&p.fingerprint) || as_before(p) => p,
            // Another picture took its name, and it is somewhere else now;
            // else a new version of another size.
            Some(p) => moved().unwrap_or(p),
            None => match moved() {
                Some(p) => p,
                None => return (None, State::Missing),
            },
        };
        let own = View { rotate: self.rotate, crop: self.crop } != View::default();
        (Some(p), if as_before(p) || !own { State::Ok } else { State::Changed })
    }

    /// Rotation and crop as they count now.
    pub fn view(&self, state: State) -> View {
        if state == State::Changed {
            return View::default();
        }
        View { rotate: self.rotate, crop: self.crop }.checked().unwrap_or_default()
    }

    /// Note where the photo is now, and which version of it. True if that
    /// changed anything.
    fn settle(&mut self, lib: &Photos) -> bool {
        let (Some(p), state) = self.find(lib) else { return false };
        // (What it has of its own counts for the size it was made for.)
        let size = if state == State::Changed { self.size } else { Some([p.width, p.height]) };
        let now = (&p.file, Some(&p.fingerprint), size);
        let same = (&self.file, self.fingerprint.as_ref(), self.size) == now;
        if !same {
            (self.file, self.fingerprint, self.size) = (p.file.clone(), Some(p.fingerprint.clone()), size);
        }
        !same
    }

    /// The file of its photo is another one now: go with it. What the album
    /// turned stays as it is there; what it did not turn is turned with the
    /// photo. Of a crop stays what the photo still has. `lib`: how it was
    /// before.
    fn follow(&mut self, lib: &Photos, r: &Renewed) {
        let (Some(p), state) = self.find(lib) else { return };
        if p.file != r.was.file {
            return;
        }
        let own = self.view(state);
        let (rotate, crop) = match own.rotate {
            0 => (0, own.crop.map(|c| turned(c, r.view.rotate))),
            n => ((n + 360 - r.view.rotate) % 360, own.crop),
        };
        // What is left of the photo, seen as the album shows it.
        let [l, t, right, bottom] = turned(r.view.crop.unwrap_or(WHOLE), rotate);
        let within = |v: f32, from: f32, to: f32| ((v - from) / (to - from)).clamp(0.0, 1.0);
        let crop = crop.map(|c| {
            [within(c[0], l, right), within(c[1], t, bottom), within(c[2], l, right), within(c[3], t, bottom)]
        });
        let v = View { rotate, crop }.checked().unwrap_or(View { rotate, crop: None });
        (self.rotate, self.crop) = (v.rotate, v.crop);
        self.file = r.is.file.clone();
        self.fingerprint = Some(r.is.fingerprint.clone());
        self.size = Some([r.is.width, r.is.height]);
    }
}

/// All of a picture: its edges from 0 to 1.
const WHOLE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

/// Where a part of a picture is when the picture is turned clockwise.
fn turned(part: [f32; 4], rotate: u16) -> [f32; 4] {
    (0..rotate / 90).fold(part, |[l, t, r, b], _| [1.0 - b, l, 1.0 - t, r])
}

/// A photo whose file was changed for good ([`crate::change`]).
#[derive(Debug, Clone)]
pub struct Renewed {
    /// As it was before.
    pub was: Photo,
    /// What the file shows now of what it showed before.
    pub view: View,
    /// As it is now.
    pub is: Photo,
}

/// What to change about one photo of an album; what is left out stays.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    /// See [`View::rotate`].
    pub rotate: Option<u16>,
    /// See [`View::crop`]; the whole picture (0, 0, 1, 1) for no crop.
    pub crop: Option<[f32; 4]>,
    /// The caption; empty for none.
    pub caption: Option<String>,
}

/// A text without line breaks and spaces around it, not too long.
fn tidy(text: &str, max: usize) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

impl Entry {
    /// Whether two entries show the same photo in the same way. Where it is
    /// does not count: each library corrects that by itself.
    fn is_like(&self, o: &Entry) -> bool {
        let same = self.file == o.file || (self.fingerprint.is_some() && self.fingerprint == o.fingerprint);
        same && (self.rotate, self.crop, &self.caption, &self.other) == (o.rotate, o.crop, &o.caption, &o.other)
    }
}

impl Album {
    /// Whether two versions are the same to whoever looks at them.
    pub fn is_like(&self, o: &Album) -> bool {
        (&self.title, &self.folder, &self.left_out, &self.other) == (&o.title, &o.folder, &o.left_out, &o.other)
            && self.photos.len() == o.photos.len()
            && self.photos.iter().zip(&o.photos).all(|(a, b)| a.is_like(b))
    }

    /// A new one with these photos.
    pub fn new(title: &str, folder: Option<String>, photos: Vec<Entry>) -> Album {
        let title = tidy(title, MAX_TITLE);
        Album { format: FORMAT, title, folder, left_out: Vec::new(), other: Default::default(), photos }
    }

    /// Read an album file.
    pub fn parse(text: &str) -> Result<Album> {
        #[derive(Deserialize)]
        struct Format {
            format: Option<u32>,
        }
        let e = |e: toml::de::Error| Error::Album(e.message().to_string());
        match toml::from_str::<Format>(text).map_err(e)?.format {
            None => Err(Error::Album("it does not say \"format = 1\", so it is no album".into())),
            Some(FORMAT) => toml::from_str(text).map_err(e),
            Some(n) => Err(Error::Album(format!("its format is {n}, which this version of prmp does not know"))),
        }
    }

    /// The text of its file.
    pub fn text(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }

    /// Photos of the folder it was made from that are neither in it nor
    /// left out.
    pub fn fresh<'a>(&self, lib: &'a Photos, order: crate::library::Order) -> Vec<&'a Photo> {
        let Some(folder) = &self.folder else { return Vec::new() };
        let known: HashSet<&str> = self.photos.iter().map(|e| e.file.as_str()).collect();
        let known: HashSet<&str> = known.into_iter().chain(self.left_out.iter().map(String::as_str)).collect();
        lib.below(folder, order).into_iter().filter(|p| !known.contains(p.file.as_str())).collect()
    }

    /// Change its title.
    pub fn rename(&mut self, title: &str) -> Result<()> {
        let title = tidy(title, MAX_TITLE);
        if title.is_empty() {
            return Err(Error::Album("an album needs a title".into()));
        }
        self.title = title;
        Ok(())
    }

    /// Add photos at a place (from 0; none: at the end).
    pub fn add(&mut self, at: Option<usize>, photos: Vec<Entry>) -> Result<()> {
        if self.photos.len() + photos.len() > MAX_PHOTOS {
            return Err(Error::Album(format!("an album holds at most {MAX_PHOTOS} photos")));
        }
        let at = at.unwrap_or(self.photos.len()).min(self.photos.len());
        let files: HashSet<&str> = photos.iter().map(|e| e.file.as_str()).collect();
        self.left_out.retain(|f| !files.contains(f.as_str()));
        self.photos.splice(at..at, photos);
        Ok(())
    }

    /// Put the photos in a new order, given as their places until now
    /// (from 0). What is not named there leaves the album; one named twice
    /// is there twice.
    pub fn arrange(&mut self, places: &[usize]) -> Result<()> {
        if places.len() > MAX_PHOTOS {
            return Err(Error::Album(format!("an album holds at most {MAX_PHOTOS} photos")));
        }
        let new: Option<Vec<Entry>> = places.iter().map(|i| self.photos.get(*i).cloned()).collect();
        let old = std::mem::replace(&mut self.photos, new.ok_or(Error::NotFound)?);
        if let Some(folder) = &self.folder {
            // Not to be offered again as new in the folder.
            let here: HashSet<&str> = self.photos.iter().map(|e| e.file.as_str()).collect();
            let known: HashSet<String> = self.left_out.iter().cloned().collect();
            let inside =
                |f: &str| folder.is_empty() || f.strip_prefix(folder.as_str()).is_some_and(|r| r.starts_with('/'));
            let gone = old.into_iter().map(|e| e.file);
            let mut gone: Vec<String> =
                gone.filter(|f| !here.contains(f.as_str()) && !known.contains(f) && inside(f)).collect();
            gone.dedup();
            self.left_out.extend(gone);
        }
        Ok(())
    }

    /// Change one of its photos (its place, from 0).
    pub fn change(&mut self, at: usize, c: Change, lib: &Photos) -> Result<()> {
        let e = self.photos.get_mut(at).ok_or(Error::NotFound)?;
        if c.rotate.is_some() || c.crop.is_some() {
            let (photo, state) = e.find(lib);
            let now = e.view(state);
            let v = View { rotate: c.rotate.unwrap_or(now.rotate), crop: c.crop.or(now.crop) };
            let v = v.checked().ok_or_else(|| {
                Error::Album("rotate: 0, 90, 180 or 270; crop: left, top, right, bottom from 0 to 1".into())
            })?;
            (e.rotate, e.crop) = (v.rotate, v.crop);
            // They are for the photo as it is now.
            if let Some(p) = photo {
                e.size = Some([p.width, p.height]);
            }
        }
        if let Some(t) = c.caption {
            e.caption = tidy(&t, MAX_CAPTION);
        }
        Ok(())
    }
}

/// An album with what belongs to its file.
#[derive(Debug, Clone)]
pub struct Stored {
    /// The name of its file, without the ending.
    pub id: String,
    /// Another number whenever the file has other contents.
    pub version: i64,
    /// When the file was changed last.
    pub modified: SystemTime,
    /// What it holds.
    pub album: Album,
}

impl Stored {
    /// Its title; without one, the name of its file.
    pub fn title(&self) -> &str {
        if self.album.title.is_empty() { &self.id } else { &self.album.title }
    }
}

/// An album that was changed in a copy of its library.
#[derive(Debug, Clone, Copy)]
pub struct Elsewhere<'a> {
    /// The name of its file, without the ending.
    pub id: &'a str,
    /// The text of the file both had last; none: it is new there.
    pub before: Option<&'a str>,
    /// Its text there now; none: it was deleted.
    pub now: Option<&'a str>,
    /// When it was changed there.
    pub modified: SystemTime,
    /// Where: a name for people.
    pub device: &'a str,
}

/// What came of an album that was changed elsewhere ([`Albums::merge`]).
#[derive(Debug)]
pub enum Merged {
    /// Both are the same already.
    Same,
    /// Here it is now as there.
    Taken,
    /// It was changed here and deleted there: it stays.
    Stays,
    /// It was changed on both sides. Here it stays as it is, and the other
    /// version is this new album.
    Both(Stored),
}

/// Writes a file as a whole.
type Write = fn(&Path, &[u8]) -> std::io::Result<()>;

/// What a file was like when it was read: its size and time.
type Seen = (u64, SystemTime);

/// What reading it gave: an album, or why it is none.
type Read = std::result::Result<Stored, String>;

/// The folder with the album files.
pub struct Albums {
    dir: PathBuf,
    write: Write,
    /// Those read, or why not.
    known: Mutex<BTreeMap<String, (Seen, Read)>>,
    /// Held while an album is changed.
    changing: Mutex<()>,
}

/// A number for the contents of a file, one JSON and JavaScript can hold.
fn version(text: &str) -> i64 {
    let hash = ring::digest::digest(&ring::digest::SHA256, text.as_bytes());
    let first = hash.as_ref().first_chunk::<8>().expect("32 bytes");
    (u64::from_be_bytes(*first) >> 11) as i64
}

/// A name for the file of an album called `title`.
fn file_name(title: &str) -> String {
    let plain = |c: char| if c.is_control() || "/\\:*?\"<>|".contains(c) { ' ' } else { c };
    let name = tidy(&title.chars().map(plain).collect::<String>(), 80);
    let name = name.trim_matches(['.', ' ']);
    if name.is_empty() { "Album".into() } else { name.to_string() }
}

impl Albums {
    /// Albums in the folder `dir`; `write` writes a file as a whole (and
    /// makes the folder).
    pub fn new(dir: &Path, write: Write) -> Albums {
        Albums { dir: dir.to_path_buf(), write, known: Mutex::default(), changing: Mutex::default() }
    }

    /// Their folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The file of album `id`; `None`: such a name an album cannot have.
    fn path(&self, id: &str) -> Option<PathBuf> {
        let plain = !id.is_empty() && !id.starts_with('.') && !id.contains(['/', '\0']);
        plain.then(|| self.dir.join(format!("{id}.toml")))
    }

    fn read(&self, id: &str) -> Result<Stored> {
        let path = self.path(id).ok_or(Error::NotFound)?;
        let md = fs::metadata(&path).map_err(|e| if gone(&e) { Error::NotFound } else { e.into() })?;
        if md.len() > MAX_FILE {
            return Err(Error::Album("the file is too large for an album".into()));
        }
        let text = fs::read_to_string(&path)?;
        let modified = md.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        Ok(Stored { id: id.to_string(), version: version(&text), modified, album: Album::parse(&text)? })
    }

    /// Every album by title, and the files that cannot be read, with the
    /// reason. Only files that changed are read again.
    pub fn list(&self) -> (Vec<Stored>, Vec<(String, String)>) {
        let mut files = BTreeMap::new();
        for e in fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let name = e.file_name();
            let Some(id) = name.to_str().and_then(|n| n.strip_suffix(".toml")) else { continue };
            // (A link counts as what it leads to.)
            let Ok(md) = fs::metadata(e.path()) else { continue };
            if md.is_file() && self.path(id).is_some() {
                files.insert(id.to_string(), (md.len(), md.modified().unwrap_or(SystemTime::UNIX_EPOCH)));
            }
        }
        let mut known = self.known.lock().unwrap();
        known.retain(|id, (seen, _)| files.get(id) == Some(seen));
        for (id, seen) in files {
            known.entry(id).or_insert_with_key(|id| (seen, self.read(id).map_err(|e| e.to_string())));
        }
        let (mut good, mut bad) = (Vec::new(), Vec::new());
        for (id, (_, a)) in known.iter() {
            match a {
                Ok(a) => good.push(a.clone()),
                Err(e) => bad.push((id.clone(), e.clone())),
            }
        }
        good.sort_by(|a, b| natural(a.title(), b.title()));
        (good, bad)
    }

    /// One album, from its file.
    pub fn get(&self, id: &str) -> Result<Stored> {
        self.read(id)
    }

    fn save(&self, id: &str, a: &Album) -> Result<Stored> {
        let path = self.path(id).ok_or(Error::NotFound)?;
        (self.write)(&path, a.text().as_bytes())?;
        // The same size and time as before would hide the change.
        self.known.lock().unwrap().remove(id);
        self.read(id)
    }

    /// Store a new album; its file is named after its title.
    pub fn create(&self, a: Album) -> Result<Stored> {
        let _one = self.changing.lock().unwrap();
        self.add(a)
    }

    fn add(&self, a: Album) -> Result<Stored> {
        if a.title.is_empty() {
            return Err(Error::Album("an album needs a title".into()));
        }
        if a.photos.len() > MAX_PHOTOS {
            return Err(Error::Album(format!("an album holds at most {MAX_PHOTOS} photos")));
        }
        let name = file_name(&a.title);
        let mut names = std::iter::once(name.clone()).chain((2..1000).map(|n| format!("{name} {n}")));
        let free = names.find(|n| self.path(n).is_some_and(|p| fs::symlink_metadata(p).is_err()));
        self.save(&free.ok_or_else(|| Error::Album("too many albums with this title".into()))?, &a)
    }

    /// Change album `id`. `expected`: only if it still is that version
    /// ([`Stored::version`]).
    pub fn edit(&self, id: &str, expected: Option<i64>, f: impl FnOnce(&mut Album) -> Result<()>) -> Result<Stored> {
        let _one = self.changing.lock().unwrap();
        let before = self.read(id)?;
        if expected.is_some_and(|v| v != before.version) {
            return Err(Error::Conflict);
        }
        let mut a = before.album.clone();
        f(&mut a)?;
        if a == before.album { Ok(before) } else { self.save(id, &a) }
    }

    /// Delete an album. (The photos stay in the library.)
    pub fn delete(&self, id: &str, expected: Option<i64>) -> Result<()> {
        let _one = self.changing.lock().unwrap();
        if expected.is_some_and(|v| self.read(id).is_ok_and(|a| a.version != v)) {
            return Err(Error::Conflict);
        }
        let path = self.path(id).ok_or(Error::NotFound)?;
        fs::remove_file(path).map_err(|e| if gone(&e) { Error::NotFound } else { e.into() })?;
        self.known.lock().unwrap().remove(id);
        Ok(())
    }

    /// Take over what became of an album in a copy of this library. Whoever
    /// changed it since both had the same decides; if both did, nothing of
    /// either is lost.
    pub fn merge(&self, e: &Elsewhere) -> Result<Merged> {
        let _one = self.changing.lock().unwrap();
        let there = e.now.map(Album::parse).transpose()?;
        // (One that cannot be read is not like any other.)
        let before = e.before.map(Album::parse);
        let here = match self.read(e.id) {
            Err(Error::NotFound) => None,
            r => Some(r.map(|a| a.album)),
        };
        let like = |a: &Option<Result<Album>>, b: Option<&Album>| match (a, b) {
            (None, None) => true,
            (Some(Ok(a)), Some(b)) => a.is_like(b),
            _ => false,
        };
        if like(&here, there.as_ref()) {
            return Ok(Merged::Same);
        }
        let as_before = match (&here, &before) {
            (None, None) => true,
            (Some(Ok(h)), Some(Ok(b))) => h.is_like(b),
            _ => false,
        };
        match (e.now, there) {
            // Deleted there, changed here.
            (None, _) if !as_before => Ok(Merged::Stays),
            // Changed on both sides. (Deleted here and changed there: it is wanted.)
            (Some(_), Some(mut a)) if !as_before && here.is_some() => {
                let title = if a.title.is_empty() { e.id } else { &a.title };
                a.title = tidy(&format!("{title} ({})", e.device), MAX_TITLE);
                // Unless that was done before, and the other side does not know.
                let known = self.list().0.into_iter().find(|s| s.album.is_like(&a));
                known.map_or_else(|| self.add(a), Ok).map(Merged::Both)
            }
            (now, _) => {
                let path = self.path(e.id).ok_or(Error::NotFound)?;
                match now {
                    Some(text) => {
                        (self.write)(&path, text.as_bytes())?;
                        // As old as there: the two are the same file.
                        fs::File::options().write(true).open(&path)?.set_modified(e.modified)?;
                    }
                    None => fs::remove_file(path)?,
                }
                self.known.lock().unwrap().remove(e.id);
                Ok(Merged::Taken)
            }
        }
    }

    /// Photos' files were changed for good: the albums go with them, so that
    /// each shows what it showed as far as that is still there. `lib`: how it
    /// was before. Returns the albums that are different now, as they were and
    /// as they are.
    pub fn follow(&self, lib: &Photos, all: &[Renewed]) -> Vec<(Stored, Stored)> {
        let mut changed = Vec::new();
        for before in self.list().0 {
            let r = self.edit(&before.id, None, |a| {
                for e in &mut a.photos {
                    all.iter().for_each(|r| e.follow(lib, r));
                }
                Ok(())
            });
            match r {
                Ok(after) if after.version == before.version => {}
                Ok(after) => changed.push((before, after)),
                Err(e) => tracing::warn!("photos: the album {}: {e}", before.id),
            }
        }
        changed
    }

    /// Note in the albums where photos are now that were moved, and which
    /// version of them is there: after each scan. The albums changed.
    pub fn settle(&self, lib: &Photos) -> Vec<String> {
        let mut changed = Vec::new();
        for a in self.list().0 {
            if !a.album.photos.iter().any(|e| e.clone().settle(lib)) {
                continue;
            }
            let r = self.edit(&a.id, None, |a| {
                a.photos.iter_mut().for_each(|e| {
                    e.settle(lib);
                });
                Ok(())
            });
            match r {
                Ok(_) => changed.push(a.id),
                Err(e) => tracing::warn!("photos: the album {}: {e}", a.id),
            }
        }
        changed
    }
}

fn gone(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::NotFound
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{Order, tests::photo};

    fn write(p: &Path, d: &[u8]) -> std::io::Result<()> {
        fs::create_dir_all(p.parent().unwrap())?;
        fs::write(p, d)
    }

    /// Four photos: a and b in `Trip`, c in `Trip/later`, d elsewhere.
    fn lib() -> Photos {
        let p = |f, n: &str| photo(f, &format!("2026-07-0{n}"), &format!("{n}-print"));
        Photos::new(
            vec![p("Trip/a.jpg", "1"), p("Trip/b.jpg", "2"), p("Trip/later/c.jpg", "3"), p("d.jpg", "4")],
            vec![],
        )
    }

    fn files(a: &Album) -> Vec<&str> {
        a.photos.iter().map(|e| e.file.as_str()).collect()
    }

    /// The example of docs/PHOTO-ALBUMS.md is read, and written again as it
    /// is, with what another program added.
    #[test]
    fn the_format_as_documented() {
        let doc = include_str!("../../../../docs/PHOTO-ALBUMS.md");
        let example = doc.split("```toml\n").nth(1).unwrap().split("```").next().unwrap();
        let a = Album::parse(example).unwrap();
        assert_eq!((a.title.as_str(), a.photos.len()), ("Summer 2026", 3));
        let e = &a.photos[0];
        assert_eq!((e.rotate, e.crop, e.size), (90, Some([0.1, 0.0, 0.85, 1.0]), Some([4000, 3000])));
        assert_eq!(e.caption, "On the way to the beach");
        assert_eq!(a.text(), example);
        let more =
            example.replace("title =", "colour = \"blue\"\ntitle =").replace("rotate = 90", "rotate = 90\nstars = 5");
        let a = Album::parse(&more).unwrap();
        assert!(a.text().contains("colour = \"blue\"") && a.text().contains("stars = 5"));
        assert_eq!(Album::parse(&a.text()).unwrap(), a);
    }

    #[test]
    fn what_is_no_album() {
        let e = |t: &str| Album::parse(t).unwrap_err().to_string();
        assert!(e("title = \"x\"").contains("format = 1"));
        assert!(e("format = 2\nphotos = 3").contains("format is 2"));
        assert!(e("format = ").len() > 5 && e("format = 1\n[[photos]]\nrotate = 90").contains("file"));
        assert_eq!(Album::parse("format = 1").unwrap().photos, []);
    }

    #[test]
    fn photos_are_found_again() {
        let l = lib();
        let a = Entry { rotate: 90, crop: Some([0.0, 0.0, 0.5, 1.0]), ..Entry::of(l.get("Trip/a.jpg").unwrap()) };
        assert_eq!(a.find(&l).1, State::Ok);
        let with = |p: Photo| Photos::new(vec![p, photo("d.jpg", "2026", "4-print")], vec![]);
        // Moved: the same fingerprint elsewhere.
        let moved = with(photo("Other/x.jpg", "2026", "1-print"));
        assert_eq!((a.find(&moved).0.unwrap().file.as_str(), a.find(&moved).1), ("Other/x.jpg", State::Ok));
        // Its colours changed: the new version, with the album's crop.
        let better = with(photo("Trip/a.jpg", "2026", "1-new"));
        let (p, s) = a.find(&better);
        assert_eq!((p.unwrap().fingerprint.as_str(), s, a.view(s).rotate), ("1-new", State::Ok, 90));
        // Cropped or turned: shown as it is.
        let cut = with(Photo { width: 3000, height: 4000, ..photo("Trip/a.jpg", "2026", "1-new") });
        let (p, s) = a.find(&cut);
        assert_eq!((p.unwrap().width, s, a.view(s)), (3000, State::Changed, View::default()));
        // What has no view of its own is shown like any photo.
        let plain = Entry::of(l.get("Trip/a.jpg").unwrap());
        assert_eq!(plain.find(&cut).1, State::Ok);
        let mut settled = plain.clone();
        assert!(settled.settle(&cut) && settled.size == Some([3000, 4000]) && !settled.settle(&cut));
        // Another picture took its name, and it was moved.
        let taken = Photos::new(
            vec![Photo { width: 100, ..photo("Trip/a.jpg", "2026", "9") }, photo("Other/x.jpg", "2026", "1-print")],
            vec![],
        );
        assert_eq!(a.find(&taken).0.unwrap().file, "Other/x.jpg");
        assert_eq!(a.find(&with(photo("z.jpg", "2026", "5"))).1, State::Missing);
        // Written by hand, with nothing but the name.
        let plain = Entry { file: "d.jpg".into(), ..Default::default() };
        assert_eq!(plain.find(&l).1, State::Ok);
    }

    #[test]
    fn an_album_from_a_folder_knows_what_is_new() {
        let l = lib();
        let photos = l.below("Trip", Order::Taken).into_iter().map(Entry::of).collect();
        let mut a = Album::new(" Our\n trip ", Some("Trip".into()), photos);
        assert_eq!((a.title.as_str(), files(&a)), ("Our trip", vec!["Trip/a.jpg", "Trip/b.jpg", "Trip/later/c.jpg"]));
        assert!(a.fresh(&l, Order::Taken).is_empty());
        // Sorted anew, and one left out: it is not new.
        a.arrange(&[2, 0]).unwrap();
        assert_eq!(
            (files(&a), a.left_out.clone()),
            (vec!["Trip/later/c.jpg", "Trip/a.jpg"], vec!["Trip/b.jpg".into()])
        );
        let more = Photos::new([l.all().to_vec(), vec![photo("Trip/e.jpg", "2026-08", "5")]].concat(), vec![]);
        assert_eq!(a.fresh(&more, Order::Taken)[0].file, "Trip/e.jpg");
        assert_eq!(a.fresh(&more, Order::Taken).len(), 1);
        // Put in after all, at the front.
        a.add(Some(0), vec![Entry::of(l.get("Trip/b.jpg").unwrap())]).unwrap();
        assert_eq!((files(&a)[0], a.left_out.len()), ("Trip/b.jpg", 0));
        assert!(a.arrange(&[7]).is_err());
        assert_eq!(a.photos.len(), 3);
    }

    #[test]
    fn changing_a_photo() {
        let l = lib();
        let mut a = Album::new("x", None, vec![Entry::of(&l.all()[0])]);
        let c = |r: Option<u16>, crop: Option<[f32; 4]>| Change { rotate: r, crop, caption: None };
        a.change(0, c(Some(90), None), &l).unwrap();
        a.change(0, c(None, Some([0.0, 0.0, 0.5, 0.5])), &l).unwrap();
        assert_eq!((a.photos[0].rotate, a.photos[0].crop), (90, Some([0.0, 0.0, 0.5, 0.5])));
        a.change(0, c(None, Some([0.0, 0.0, 1.0, 1.0])), &l).unwrap();
        assert_eq!(a.photos[0].crop, None);
        assert!(a.change(0, c(Some(45), None), &l).is_err() && a.change(1, c(None, None), &l).is_err());
        a.change(0, Change { caption: Some(" At\nthe sea ".into()), ..Default::default() }, &l).unwrap();
        assert_eq!(a.photos[0].caption, "At the sea");
        // The photo has another size now: what is given is for that one.
        let cut = Photos::new(vec![Photo { width: 100, ..l.all()[0].clone() }], vec![]);
        assert_eq!(a.photos[0].find(&cut).1, State::Changed);
        a.change(0, c(Some(180), None), &cut).unwrap();
        assert_eq!((a.photos[0].find(&cut).1, a.photos[0].rotate), (State::Ok, 180));
    }

    #[test]
    fn files_of_albums() {
        let d = tempfile::tempdir().unwrap();
        let s = Albums::new(&d.path().join("albums"), write);
        assert!(s.list().0.is_empty());
        let l = lib();
        let new = |t: &str| Album::new(t, None, vec![Entry::of(&l.all()[0])]);
        let a = s.create(new("Summer: 2026/07")).unwrap();
        assert_eq!((a.id.as_str(), a.title()), ("Summer 2026 07", "Summer: 2026/07"));
        assert_eq!(s.create(new("Summer: 2026/07")).unwrap().id, "Summer 2026 07 2");
        assert_eq!(s.create(new("..")).unwrap().id, "Album");
        assert!(s.create(new(" ")).is_err());
        // An edit counts only for the version it was made for.
        let b = s.edit(&a.id, Some(a.version), |a| a.rename("Autumn")).unwrap();
        assert_ne!(a.version, b.version);
        assert!(matches!(s.edit(&a.id, Some(a.version), |a| a.rename("x")), Err(Error::Conflict)));
        assert_eq!(s.edit(&a.id, None, |_| Ok(())).unwrap().version, b.version);
        // Another program writes one, and one that is broken.
        fs::write(s.dir().join("Mine.toml"), "format = 1\n[[photos]]\nfile = \"d.jpg\"\n").unwrap();
        fs::write(s.dir().join("Bad.toml"), "format = 1\n[[photos]]\n").unwrap();
        fs::write(s.dir().join("notes.txt"), "x").unwrap();
        let (good, bad) = s.list();
        assert_eq!(good.iter().map(Stored::title).collect::<Vec<_>>(), ["..", "Autumn", "Mine", "Summer: 2026/07"]);
        assert_eq!((bad.len(), bad[0].0.as_str()), (1, "Bad"));
        // Where the photo is gets noted, in those that did not say.
        assert_eq!(s.settle(&l), ["Mine"]);
        assert_eq!(s.get("Mine").unwrap().album.photos[0].fingerprint.as_deref(), Some("4-print"));
        assert!(s.settle(&l).is_empty());
        for id in ["../x", ".x", "", "none"] {
            assert!(matches!(s.get(id), Err(Error::NotFound)), "{id}");
        }
        s.delete("Mine", None).unwrap();
        assert!(matches!(s.delete("Mine", None), Err(Error::NotFound)));
        assert!(matches!(s.delete(&a.id, Some(a.version)), Err(Error::Conflict)));
    }

    #[test]
    fn albums_go_with_a_photo_changed_for_good() {
        let d = tempfile::tempdir().unwrap();
        let s = Albums::new(&d.path().join("albums"), write);
        let l = lib();
        let was = l.get("Trip/a.jpg").unwrap().clone();
        let entry = |rotate, crop| Entry { rotate, crop, ..Entry::of(&was) };
        let photos = vec![
            entry(0, None),
            entry(90, None),
            entry(180, None),
            entry(0, Some([0.0, 0.0, 0.5, 0.25])),
            entry(90, Some([0.5, 0.0, 1.0, 1.0])),
            Entry::of(l.get("d.jpg").unwrap()),
        ];
        s.create(Album::new("Sea", None, photos)).unwrap();
        s.create(Album::new("Other", None, vec![Entry::of(l.get("d.jpg").unwrap())])).unwrap();
        // The file is turned, and its right half is all that is left.
        let is = Photo { width: 1500, height: 4000, fingerprint: "1-new".into(), ..was.clone() };
        let r = Renewed { was: was.clone(), view: View { rotate: 90, crop: Some([0.5, 0.0, 1.0, 1.0]) }, is };
        let done = s.follow(&l, std::slice::from_ref(&r));
        assert_eq!((done.len(), done[0].0.id.as_str()), (1, "Sea"));
        let a = s.get("Sea").unwrap().album;
        let views: Vec<_> = a.photos.iter().map(|e| (e.rotate, e.crop)).collect();
        assert_eq!(
            views,
            [
                // As the file is now; no longer turned by the album; still
                // upside down there.
                (0, None),
                (0, None),
                (90, None),
                // Its left upper corner is the right upper one now.
                (0, Some([0.5, 0.0, 1.0, 0.5])),
                (0, None),
                (0, None),
            ]
        );
        let now = Photos::new(vec![r.is.clone(), l.get("d.jpg").unwrap().clone()], vec![]);
        assert!(a.photos.iter().all(|e| e.find(&now).1 == State::Ok) && s.settle(&now).is_empty());
        // And as it was.
        let (was, is) = &done[0];
        let back = s.edit("Sea", Some(is.version), |a| {
            *a = was.album.clone();
            Ok(())
        });
        assert_eq!(back.unwrap().version, was.version);
    }

    /// An album changed in a copy: what each side did since both had the same.
    #[test]
    fn changed_here_and_there() {
        let d = tempfile::tempdir().unwrap();
        let s = Albums::new(&d.path().join("albums"), write);
        let l = lib();
        let first = s.create(Album::new("Sea", None, l.all().iter().take(2).map(Entry::of).collect())).unwrap();
        let text = |a: &Album| a.text();
        let with = |f: &dyn Fn(&mut Album)| {
            let mut a = first.album.clone();
            f(&mut a);
            text(&a)
        };
        let (was, renamed) = (text(&first.album), with(&|a| a.rename("Beach").unwrap()));
        let modified = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        let e = |id, before, now| Elsewhere { id, before, now, modified, device: "Phone" };
        let titles = |s: &Albums| s.list().0.iter().map(|a| a.title().to_string()).collect::<Vec<_>>();

        // Only there: as there, and as old. Twice makes no difference.
        assert!(matches!(s.merge(&e("Sea", Some(&was), Some(&renamed))).unwrap(), Merged::Taken));
        assert_eq!((s.get("Sea").unwrap().title(), s.get("Sea").unwrap().modified), ("Beach", modified));
        assert!(matches!(s.merge(&e("Sea", Some(&was), Some(&renamed))).unwrap(), Merged::Same));
        // A photo that moved here since is no change; what it is about counts.
        let moved = with(&|a| {
            a.photos[0].file = "elsewhere.jpg".into();
            a.photos[0].size = None;
        });
        fs::write(s.dir().join("Sea.toml"), &moved).unwrap();
        assert!(matches!(s.merge(&e("Sea", Some(&was), Some(&was))).unwrap(), Merged::Same));
        let turned = with(&|a| a.photos[0].rotate = 90);
        assert!(matches!(s.merge(&e("Sea", Some(&was), Some(&turned))).unwrap(), Merged::Taken));

        // On both sides: this one stays, that one is another album; once.
        s.edit("Sea", None, |a| a.arrange(&[1])).unwrap();
        for _ in 0..2 {
            let r = s.merge(&e("Sea", Some(&turned), Some(&renamed))).unwrap();
            assert!(matches!(r, Merged::Both(a) if a.title() == "Beach (Phone)" && a.album.photos.len() == 2));
        }
        assert_eq!(titles(&s), ["Beach (Phone)", "Sea"]);
        assert_eq!(s.get("Sea").unwrap().album.photos.len(), 1);

        // Deleted on one side: gone, unless the other one changed it.
        assert!(matches!(s.merge(&e("Sea", Some(&turned), None)).unwrap(), Merged::Stays));
        let now = text(&s.get("Sea").unwrap().album);
        assert!(matches!(s.merge(&e("Sea", Some(&now), None)).unwrap(), Merged::Taken));
        assert_eq!(titles(&s), ["Beach (Phone)"]);
        assert!(matches!(s.merge(&e("Sea", Some(&now), None)).unwrap(), Merged::Same));
        assert!(matches!(s.merge(&e("Sea", Some(&now), Some(&was))).unwrap(), Merged::Taken));
        // New there, under a name that is taken here by another.
        assert!(matches!(s.merge(&e("New", None, Some(&renamed))).unwrap(), Merged::Taken));
        fs::write(s.dir().join("Broken.toml"), "no album").unwrap();
        assert!(matches!(s.merge(&e("Broken", None, Some(&was))).unwrap(), Merged::Both(_)));
        assert_eq!(fs::read(s.dir().join("Broken.toml")).unwrap(), b"no album");
        assert!(s.merge(&e("Sea", None, Some("nonsense"))).is_err());
        assert!(s.merge(&e("../x", None, Some(&was))).is_err());
        assert_eq!(titles(&s), ["Beach", "Beach (Phone)", "Sea", "Sea (Phone)"]);
    }
}
