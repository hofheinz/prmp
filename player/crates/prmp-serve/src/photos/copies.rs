//! The copies of other people's libraries that a player keeps (DESIGN
//! §8.23): each a folder in the player's library (`Libraries/anna/…`), made and
//! kept up to date by `prmp-photosd` on their computer.
//!
//! - **One owner**: whoever made a copy has a secret ID for it, kept in the
//!   copy's hidden file `.prmp-library.json`. Nobody else may change it. All devices
//!   may read it: the photos are there to be seen by everyone.
//! - **The owner decides what is to be done, this module does it**: it lists
//!   what is there, takes files, moves and removes them. It never changes the
//!   photos of a copy by itself.
//! - **Trash**: what is removed or replaced goes to `.trash/<library>/<date>/`
//!   beside the copies, for [`TRASH_DAYS`].
//! - **Albums**: the files in the copy's folder [`ALBUMS`] name photos by
//!   their paths in the owner's library. Here they are read as albums of this
//!   library: with the ID `anna:Summer 2026` and the paths of the copy.
//! - **Changed albums** ([`Changed`]): the devices of a library's owner may
//!   change its albums here, too. What the owner's computer had last is kept
//!   beside each of them in `.prmp-changed`, until the computer has taken over what
//!   became of it; as long as that is there, it does not replace the album.
//! - **Inbox**: what phones uploaded is in `Uploads/<sender>/…`. A sender
//!   belongs to at most one library, noted with its copy. The library's owner
//!   fetches what is there, and says what is to become of it ([`Settled`]).

use super::{Upload, UploadError, plain_name};
use crate::system;
use prmp_photos::album::{Album, Albums, Stored};
use prmp_photos::library::{self, Found, is_plain};
use prmp_photos::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

/// The folder of a library that holds its owner's albums.
pub const ALBUMS: &str = "Albums";
/// Who a copy belongs to: a hidden file in its folder.
const NOTE: &str = ".prmp-library.json";
/// The version of that file, and of those in [`CHANGED`].
const FORMAT: u32 = 1;
/// The folder of a copy for what is to be remembered of albums changed here.
const CHANGED: &str = ".prmp-changed";
/// The folder for what was removed, among those of the copies.
const TRASH: &str = ".trash";
/// It is kept so long.
pub const TRASH_DAYS: i64 = 30;

/// Whether a file of a library belongs to its copy: photos, the raw files
/// and films beside them, and albums. Never a hidden one.
pub fn belongs(file: &str) -> bool {
    let name = file.rsplit('/').next().unwrap_or(file);
    is_plain(file)
        && !file.split('/').any(|p| p.starts_with('.'))
        && (prmp_photos::is_photo(name) || prmp_photos::is_companion(name) || is_album(file))
}

/// Whether the file at `path` has this very name, not one that a disk without
/// upper and lower case takes for the same.
fn is_named_so(path: &Path) -> bool {
    let entries = path.parent().map(fs::read_dir).into_iter().flatten().flatten().flatten();
    entries.map(|e| e.file_name()).any(|n| Some(n.as_os_str()) == path.file_name())
}

/// Whether a file of a library is one of its albums.
pub fn is_album(file: &str) -> bool {
    file.strip_prefix(ALBUMS)
        .and_then(|f| f.strip_prefix('/'))
        .is_some_and(|f| f.ends_with(".toml") && !f.contains('/'))
}

/// Who a copy belongs to.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Note {
    format: u32,
    /// The owner's secret.
    id: String,
    /// The device that keeps it up to date.
    device: String,
    /// When it was begun, and when it was last found or made the same as the
    /// library (Unix time; 0: not yet).
    since: i64,
    #[serde(default)]
    complete: i64,
    /// Whose uploads belong to this library: folders in that for uploads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    senders: Vec<String>,
}

/// A copy, as the interface lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Copy {
    /// The name of the library: that of its owner.
    pub name: String,
    /// The device that keeps it up to date; none: nobody does.
    pub device: Option<String>,
    /// When it was last the same as the library (Unix time; 0: not yet).
    pub complete: i64,
}

/// A file of a copy that moved in the library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Move {
    /// Where it is in the copy.
    pub from: String,
    /// Where it belongs now.
    pub to: String,
    /// What it must be ([`prmp_photos::library::Photo::fingerprint`]).
    pub fingerprint: String,
}

/// What the owner wants done.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Changes {
    /// The owner's secret.
    pub id: String,
    /// Files to move; first.
    pub moves: Vec<Move>,
    /// Files to put into the trash.
    pub remove: Vec<String>,
    /// Folders to delete for good, also from the trash: they stay on the
    /// owner's computer only.
    pub forget: Vec<String>,
    /// The copy is the same as the library now.
    pub complete: bool,
}

/// A file of the inbox that the library has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Arrived {
    /// Where it is in the folder for uploads.
    pub file: String,
    /// Where it belongs in the copy; none: it stays on the owner's computer.
    pub to: Option<String>,
    /// What it must be ([`prmp_photos::library::Photo::fingerprint`]).
    pub fingerprint: String,
    /// When it was changed, in the library (Unix time).
    pub modified: i64,
}

/// What becomes of files of the inbox. All paths are within the folder for
/// uploads.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settled {
    /// The owner's secret.
    pub id: String,
    /// They are in the library: they become part of its copy.
    pub arrived: Vec<Arrived>,
    /// They were in the library, and the owner deleted them: to the trash.
    pub remove: Vec<String>,
}

/// What is kept about an album that was changed here.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Before {
    format: u32,
    /// The text of its file as the owner's computer had it last; none: the
    /// album is new here.
    before: Option<String>,
    /// The device that changed it last.
    device: String,
}

/// An album that was changed here, as the owner's computer is told of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Changed {
    /// The name of its file, without the ending.
    pub album: String,
    /// The text of its file as the computer had it last; none: it is new.
    pub before: Option<String>,
    /// Its text now; none: it was deleted.
    pub now: Option<String>,
    /// When its file was changed (Unix time).
    pub modified: i64,
    /// The device that changed it last.
    pub device: String,
}

/// The owner's computer has seen what became of an album here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seen {
    /// The owner's secret.
    pub id: String,
    /// The name of the album's file, without the ending.
    pub album: String,
    /// The text it saw; none: that it was deleted.
    pub now: Option<String>,
}

/// A file with which something was not possible, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refused {
    /// Its path in the library.
    pub file: String,
    /// For people.
    pub why: String,
}

/// Why a copy is not begun or changed.
#[derive(Debug, thiserror::Error)]
pub enum CopyError {
    /// The copy belongs to someone else.
    #[error("the library {name:?} on the player belongs to {device}")]
    Taken {
        /// Its name.
        name: String,
        /// The device that keeps it up to date.
        device: String,
    },
    /// The owner's computer does not know yet what became of an album here.
    #[error("{0}")]
    Changed(&'static str),
    /// Anything else.
    #[error(transparent)]
    Other(#[from] Error),
}

impl From<std::io::Error> for CopyError {
    fn from(e: std::io::Error) -> Self {
        CopyError::Other(e.into())
    }
}

/// Why an album is not replaced.
const NOT_SEEN: &str = "the album was changed in the app; prmp Photos takes that over from version 1.5 on";

type Write = fn(&Path, &[u8]) -> std::io::Result<()>;

/// The copies in a folder of the library.
pub struct Copies {
    /// Their folder within the library.
    folder: String,
    dir: PathBuf,
    write: Write,
    albums: Mutex<BTreeMap<String, Arc<Albums>>>,
    /// Held while something is changed.
    changing: Mutex<()>,
}

impl Copies {
    pub(super) fn open(library: &Path, folder: &str, write: Write) -> Copies {
        let c = Copies {
            folder: folder.to_string(),
            dir: library.join(folder),
            write,
            albums: Mutex::default(),
            changing: Mutex::default(),
        };
        for name in c.names() {
            Upload::clear(&c.dir.join(name));
        }
        c
    }

    /// Their folder within the library.
    pub fn folder(&self) -> &str {
        &self.folder
    }

    /// Whether a photo of the library belongs to one of them.
    pub fn has(&self, file: &str) -> bool {
        library::within(file, &self.folder)
    }

    fn names(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.dir).into_iter().flatten().flatten();
        let dirs = entries.filter(|e| e.file_type().is_ok_and(|t| t.is_dir()));
        let mut names: Vec<_> = dirs.filter_map(|e| e.file_name().into_string().ok()).collect();
        names.retain(|n| !n.starts_with('.'));
        names.sort_by(|a, b| prmp_photos::natural(a, b));
        names
    }

    /// The folder of a copy, if there is one with that name.
    fn dir_of(&self, name: &str) -> Result<PathBuf> {
        let plain = is_plain(name) && !name.contains('/') && !name.starts_with('.');
        let dir = self.dir.join(name);
        if plain && dir.is_dir() { Ok(dir) } else { Err(Error::NotFound) }
    }

    fn note(&self, dir: &Path) -> Option<Note> {
        serde_json::from_slice(&fs::read(dir.join(NOTE)).ok()?).ok()
    }

    /// The folder of a copy that belongs to `id`.
    fn own(&self, name: &str, id: &str) -> std::result::Result<(PathBuf, Note), CopyError> {
        let dir = self.dir_of(name)?;
        match self.note(&dir) {
            Some(n) if n.id == id => Ok((dir, n)),
            Some(n) => Err(CopyError::Taken { name: name.into(), device: n.device }),
            None => Err(Error::NotFound.into()),
        }
    }

    /// All of them, by name.
    pub fn list(&self) -> Vec<Copy> {
        let one = |name: String| {
            let note = self.note(&self.dir.join(&name));
            let complete = note.as_ref().map_or(0, |n| n.complete);
            Copy { name, device: note.map(|n| n.device), complete }
        };
        self.names().into_iter().map(one).collect()
    }

    /// Begin a copy, or go on with one. The one `id` had under another name
    /// gets this name. `take_over`: also one that belongs to someone else (the
    /// same person with a new computer).
    pub fn claim(&self, name: &str, id: &str, device: &str, take_over: bool) -> std::result::Result<Copy, CopyError> {
        if name.is_empty() || plain_name(name) != name {
            return Err(Error::Album("the name of a library cannot be that of a folder".into()).into());
        }
        if id.len() < 16 {
            return Err(Error::Album("the ID of a library has at least 16 characters".into()).into());
        }
        let _one = self.changing.lock().unwrap();
        let dir = self.dir.join(name);
        let before = self.note(&dir);
        if let Some(n) = before.as_ref().filter(|n| n.id != id && !take_over) {
            return Err(CopyError::Taken { name: name.into(), device: n.device.clone() });
        }
        if !dir.exists()
            && let Some(old) =
                self.names().into_iter().find(|n| self.note(&self.dir.join(n)).is_some_and(|n| n.id == id))
        {
            fs::rename(self.dir.join(&old), &dir)?;
            let trash = self.dir.join(TRASH);
            let _ = fs::rename(trash.join(&old), trash.join(name));
            tracing::info!("photos: the library {old:?} is called {name:?} now");
        }
        fs::create_dir_all(&dir)?;
        let now = self.note(&dir).filter(|n| n.id == id);
        let (since, complete) = now.as_ref().map_or((system::now(), 0), |n| (n.since, n.complete));
        if now.as_ref().is_none_or(|n| n.device != device) {
            tracing::info!("photos: the library {name:?} is copied from {device:?}");
            // Whose uploads they are does not change with the computer.
            let senders = self.note(&dir).map(|n| n.senders).unwrap_or_default();
            let note = Note { format: FORMAT, id: id.into(), device: device.into(), since, complete, senders };
            self.keep(&dir, &note)?;
        }
        Ok(Copy { name: name.into(), device: Some(device.into()), complete })
    }

    fn keep(&self, dir: &Path, n: &Note) -> Result<()> {
        Ok((self.write)(&dir.join(NOTE), &serde_json::to_vec(n).unwrap_or_default())?)
    }

    /// The files of a copy.
    pub fn files(&self, name: &str) -> Result<Vec<Found>> {
        library::files(&self.dir_of(name)?, &belongs)
    }

    /// Where a file of a copy is on the disk.
    pub fn path(&self, name: &str, file: &str) -> Result<PathBuf> {
        if belongs(file) { Ok(self.dir_of(name)?.join(file)) } else { Err(Error::NotFound) }
    }

    /// Its path within the player's library.
    pub fn here(&self, name: &str, file: &str) -> String {
        format!("{}/{name}/{file}", self.folder)
    }

    /// Begin to take a file for a copy.
    pub(super) fn upload(
        &self,
        name: &str,
        id: &str,
        file: &str,
        bytes: Option<u64>,
    ) -> std::result::Result<Upload, FileError> {
        let (dir, _) = self.own(name, id)?;
        if !belongs(file) {
            return Err(FileError::Upload(Error::Album(format!("{file:?} is not a file of a library")).into()));
        }
        Ok(Upload::begin(&dir, bytes)?)
    }

    /// Put a file that arrived in its place. What was there goes to the trash.
    pub(super) fn place(
        &self,
        u: Upload,
        name: &str,
        id: &str,
        file: &str,
        sha256: &str,
        modified: i64,
    ) -> std::result::Result<(), FileError> {
        u.check(sha256)?;
        u.set_time(modified).map_err(UploadError::from)?;
        let _one = self.changing.lock().unwrap();
        let (dir, _) = self.own(name, id)?;
        if self.is_changed(&dir, file) {
            return Err(CopyError::Changed(NOT_SEEN).into());
        }
        let to = dir.join(file);
        let there = fs::symlink_metadata(&to).is_ok();
        if there && !is_named_so(&to) {
            // Each would replace the other, again and again.
            return Err(FileError::Upload(
                Error::Album("a file with this name in other letters is there (the disk makes no difference)".into())
                    .into(),
            ));
        }
        let put = || -> std::io::Result<()> {
            if there && !is_album(file) {
                // (Its folder goes with it, if nothing else is in it.)
                self.discard(name, &dir, file)?;
            }
            fs::create_dir_all(to.parent().unwrap_or(&dir))?;
            u.put(&to)
        };
        Ok(put().map_err(UploadError::from)?)
    }

    /// Do what the owner wants done; what was not possible is given back.
    pub fn change(&self, name: &str, c: &Changes) -> std::result::Result<Vec<Refused>, CopyError> {
        let _one = self.changing.lock().unwrap();
        let (dir, mut note) = self.own(name, &c.id)?;
        let mut refused = Vec::new();
        let mut done = |file: &str, r: std::result::Result<(), String>| {
            if let Err(why) = r {
                refused.push(Refused { file: file.to_string(), why });
            }
        };
        for m in &c.moves {
            done(&m.to, self.relocate(&dir, m));
        }
        let (mut removed, mut forgotten) = (0, 0);
        for f in c.remove.iter().filter(|f| belongs(f)) {
            if self.is_changed(&dir, f) {
                done(f, Err(NOT_SEEN.into()));
                continue;
            }
            let r = self.discard(name, &dir, f);
            removed += usize::from(r.is_ok());
            done(f, ignore_missing(r));
        }
        for f in c.forget.iter().filter(|f| is_plain(f) && !f.split('/').any(|p| p.starts_with('.')) && *f != ALBUMS) {
            let r = fs::remove_dir_all(dir.join(f));
            forgotten += usize::from(r.is_ok());
            tidy_up(&dir, f);
            done(f, ignore_missing(r));
            for day in self.trash_days(name) {
                let _ = fs::remove_dir_all(day.join(f));
                tidy_up(&day, f);
            }
        }
        if !c.moves.is_empty() || removed + forgotten > 0 {
            tracing::info!(
                "photos: the library {name:?}: {} moved, {removed} to the trash, {forgotten} folders deleted, {} refused",
                c.moves.len(),
                refused.len()
            );
        }
        if c.complete {
            note.complete = system::now();
            self.keep(&dir, &note)?;
        }
        Ok(refused)
    }

    fn relocate(&self, dir: &Path, m: &Move) -> std::result::Result<(), String> {
        if !belongs(&m.from) || !belongs(&m.to) {
            return Err("not a file of a library".into());
        }
        let (from, to) = (dir.join(&m.from), dir.join(&m.to));
        let there = library::fingerprint_of(&from).map_err(|e| e.to_string())?;
        if there != m.fingerprint {
            return Err("another file is there".into());
        }
        if fs::symlink_metadata(&to).is_ok() {
            return Err("there is a file already".into());
        }
        let done = fs::create_dir_all(to.parent().unwrap_or(dir)).and_then(|()| fs::rename(&from, &to));
        done.map_err(|e| e.to_string())?;
        tidy_up(dir, &m.from);
        Ok(())
    }

    /// Put a file of a copy into the trash.
    fn discard(&self, name: &str, dir: &Path, file: &str) -> std::io::Result<()> {
        fs::symlink_metadata(dir.join(file))?;
        let day = self.dir.join(TRASH).join(name).join(system::local_date(system::now()));
        let (stem, end) = file.rsplit_once('.').unwrap_or((file, ""));
        let names = std::iter::once(file.to_string()).chain((2..).map(|n| format!("{stem} ({n}).{end}")));
        let mut free = names.map(|n| day.join(n)).skip_while(|p| fs::symlink_metadata(p).is_ok());
        let to = free.next().expect("there is always another number");
        fs::create_dir_all(to.parent().unwrap_or(&day))?;
        fs::rename(dir.join(file), to)?;
        tidy_up(dir, file);
        Ok(())
    }

    // ---- the inbox ----

    /// The library each sender's uploads belong to.
    pub fn senders(&self) -> BTreeMap<String, String> {
        let of = |name: String| {
            let senders = self.note(&self.dir.join(&name)).map(|n| n.senders).unwrap_or_default();
            senders.into_iter().map(move |s| (s, name.clone()))
        };
        self.names().into_iter().flat_map(of).collect()
    }

    /// The uploads of `sender` belong to this library, and to no other; to
    /// none, if none is given.
    pub fn give(&self, sender: &str, library: Option<&str>) -> Result<()> {
        if sender.is_empty() || plain_name(sender) != sender {
            return Err(Error::Album("a sender is a folder in that for uploads".into()));
        }
        let _one = self.changing.lock().unwrap();
        if let Some(l) = library {
            self.note(&self.dir_of(l)?).ok_or(Error::NotFound)?;
        }
        for name in self.names() {
            let dir = self.dir.join(&name);
            let Some(mut n) = self.note(&dir) else { continue };
            let before = n.senders.clone();
            n.senders.retain(|s| s != sender);
            if library == Some(name.as_str()) {
                n.senders.push(sender.into());
                n.senders.sort();
            }
            if n.senders != before {
                self.keep(&dir, &n)?;
            }
        }
        tracing::info!("photos: the uploads of {sender:?} belong to {}", library.unwrap_or("nobody"));
        Ok(())
    }

    /// Do with files of the inbox in the folder `uploads` what the owner of
    /// the library says; what was not possible is given back, and what is in
    /// the copy now.
    pub(super) fn settle(
        &self,
        name: &str,
        uploads: &Path,
        s: &Settled,
    ) -> std::result::Result<(Vec<Refused>, Vec<String>), CopyError> {
        let _one = self.changing.lock().unwrap();
        let (dir, note) = self.own(name, &s.id)?;
        let is_ours = |f: &str| {
            let sender = f.split_once('/').map(|(s, _)| s).unwrap_or_default();
            belongs(f) && note.senders.iter().any(|s| s == sender)
        };
        let (mut refused, mut came) = (Vec::new(), Vec::new());
        for a in &s.arrived {
            let done = if is_ours(&a.file) { self.arrive(&dir, uploads, a) } else { Err("not in the inbox".into()) };
            match done {
                Ok(()) => came.extend(a.to.clone()),
                Err(why) => refused.push(Refused { file: a.file.clone(), why }),
            }
        }
        for f in s.remove.iter().filter(|f| is_ours(f)) {
            if let Err(why) = ignore_missing(self.discard(name, uploads, f)) {
                refused.push(Refused { file: f.clone(), why });
            }
        }
        tracing::info!(
            "photos: from the inbox of {name:?}: {} are in the library, {} to the trash, {} refused",
            s.arrived.len(),
            s.remove.len(),
            refused.len()
        );
        Ok((refused, came))
    }

    /// A file of the inbox takes its place in the copy.
    fn arrive(&self, dir: &Path, uploads: &Path, a: &Arrived) -> std::result::Result<(), String> {
        let text = |e: std::io::Error| e.to_string();
        let from = uploads.join(&a.file);
        if library::fingerprint_of(&from).map_err(|e| e.to_string())? != a.fingerprint {
            return Err("another file is there".into());
        }
        let to = match &a.to {
            Some(to) if belongs(to) => dir.join(to),
            Some(_) => return Err("not a file of a library".into()),
            None => {
                fs::remove_file(&from).map_err(text)?;
                tidy_up(uploads, &a.file);
                return Ok(());
            }
        };
        if fs::symlink_metadata(&to).is_ok() {
            // The copy has it, or another version of it.
            let of = |p: &Path| system::sha256_of(p).map_err(text);
            if of(&from)? != of(&to)? {
                return Err("there is another file already".into());
            }
            fs::remove_file(&from).map_err(text)?;
        } else {
            let time = SystemTime::UNIX_EPOCH + Duration::from_secs(a.modified.max(0) as u64);
            fs::File::open(&from).and_then(|f| f.set_modified(time)).map_err(text)?;
            fs::create_dir_all(to.parent().unwrap_or(dir)).and_then(|()| fs::rename(&from, &to)).map_err(text)?;
        }
        tidy_up(uploads, &a.file);
        Ok(())
    }

    /// End a copy: all of it goes to the trash.
    pub fn end(&self, name: &str, id: &str) -> std::result::Result<(), CopyError> {
        let _one = self.changing.lock().unwrap();
        let (dir, _) = self.own(name, id)?;
        for f in library::files(&dir, &belongs)? {
            self.discard(name, &dir, &f.file)?;
        }
        fs::remove_file(dir.join(NOTE))?;
        let _ = fs::remove_dir_all(dir.join(CHANGED));
        // Stays if anything else is in it.
        let _ = fs::remove_dir(&dir);
        self.albums.lock().unwrap().remove(name);
        tracing::info!("photos: the library {name:?} is no longer copied; its files are in the trash");
        Ok(())
    }

    fn trash_days(&self, name: &str) -> Vec<PathBuf> {
        let days = fs::read_dir(self.dir.join(TRASH).join(name)).into_iter().flatten().flatten();
        days.map(|e| e.path()).filter(|p| p.is_dir()).collect()
    }

    /// What was in the trash for its time is deleted.
    pub(super) fn empty_trash(&self) {
        let _one = self.changing.lock().unwrap();
        let until = system::local_date(system::now() - TRASH_DAYS * 86_400);
        let is_date = |n: &str| n.len() == 10 && n.bytes().all(|b| b.is_ascii_digit() || b == b'-');
        let names = fs::read_dir(self.dir.join(TRASH)).into_iter().flatten().flatten();
        for name in names.filter_map(|e| e.file_name().into_string().ok()) {
            for day in self.trash_days(&name) {
                let old = day.file_name().and_then(|n| n.to_str()).is_some_and(|n| is_date(n) && n < until.as_str());
                if old {
                    match fs::remove_dir_all(&day) {
                        Ok(()) => tracing::info!("photos: deleted from the trash: {}", day.display()),
                        Err(e) => tracing::warn!("photos: {}: {e}", day.display()),
                    }
                }
            }
            let _ = fs::remove_dir(self.dir.join(TRASH).join(&name));
        }
    }

    // ---- albums ----

    fn albums_in(&self, name: &str) -> Arc<Albums> {
        let mut all = self.albums.lock().unwrap();
        let new = || Arc::new(Albums::new(&self.dir.join(name).join(ALBUMS), self.write));
        all.entry(name.to_string()).or_insert_with(new).clone()
    }

    /// An album of the copy `name` as one of this library.
    fn as_here(&self, name: &str, mut a: Stored) -> Stored {
        self.to_here(name, &a.id, &mut a.album);
        a.id = format!("{name}:{}", a.id);
        a
    }

    fn to_here(&self, name: &str, own: &str, a: &mut Album) {
        let here = |f: &str| self.here(name, f).trim_end_matches('/').to_string();
        if a.title.is_empty() {
            a.title = own.to_string();
        }
        with_paths(a, here);
    }

    /// The way back. (What is not in the copy, but on its way to the library,
    /// keeps its path here: it is found by its fingerprint wherever it goes.)
    fn to_own(&self, name: &str, a: &mut Album) {
        let root = self.here(name, "");
        with_paths(a, |f| {
            if f == root.trim_end_matches('/') { String::new() } else { f.strip_prefix(&root).unwrap_or(f).to_string() }
        });
    }

    /// The albums of all copies, by library and title; and the files that
    /// cannot be read.
    pub(super) fn albums(&self) -> (Vec<Stored>, Vec<(String, String)>) {
        let (mut good, mut bad) = (Vec::new(), Vec::new());
        for name in self.names() {
            let (g, b) = self.albums_in(&name).list();
            good.extend(g.into_iter().map(|a| self.as_here(&name, a)));
            bad.extend(b.into_iter().map(|(id, e)| (format!("{name}:{id}"), e)));
        }
        (good, bad)
    }

    /// The library that has the album `id`; none: it is none of a copy.
    pub fn album_of(&self, id: &str) -> Option<String> {
        let (name, _) = id.split_once(':')?;
        self.dir_of(name).ok().map(|_| name.to_string())
    }

    /// An album of a copy.
    pub(super) fn album(&self, id: &str) -> Result<Stored> {
        let (name, own) = id.split_once(':').ok_or(Error::NotFound)?;
        self.dir_of(name)?;
        Ok(self.as_here(name, self.albums_in(name).get(own)?))
    }

    // ---- albums that are changed here ----

    /// The libraries whose albums `device` may change: it keeps the copy up
    /// to date, or what it uploads belongs to that library.
    pub fn of_device(&self, device: &str) -> HashSet<String> {
        let sender = plain_name(device);
        let is_of = |n: &Note| n.device == device || n.senders.contains(&sender);
        self.names().into_iter().filter(|n| self.note(&self.dir.join(n)).is_some_and(|n| is_of(&n))).collect()
    }

    /// The library of the uploads in the folder of this `sender`.
    pub(super) fn library_of(&self, sender: &str) -> Option<String> {
        self.senders().remove(sender)
    }

    /// The copy and the name of the file of an album, if someone keeps the
    /// copy up to date.
    fn kept<'a>(&self, id: &'a str) -> Result<(&'a str, &'a str, PathBuf)> {
        let (name, own) = id.split_once(':').ok_or(Error::NotFound)?;
        let dir = self.dir_of(name)?;
        self.note(&dir).ok_or(Error::NotFound)?;
        Ok((name, own, dir))
    }

    fn before(&self, dir: &Path, own: &str) -> Option<Before> {
        serde_json::from_slice(&fs::read(changed_file(dir, own)).ok()?).ok()
    }

    /// Whether `file` is an album that was changed here, and its owner's
    /// computer has not seen that.
    fn is_changed(&self, dir: &Path, file: &str) -> bool {
        is_album(file) && fs::symlink_metadata(changed_file(dir, own_id(file))).is_ok()
    }

    /// Remember what the owner's computer has of an album, before it changes
    /// here for the first time.
    fn remember(&self, dir: &Path, own: &str, device: &str) -> Result<()> {
        let before = match self.before(dir, own) {
            Some(b) if b.device == device => return Ok(()),
            Some(b) => b.before,
            None => text_of(&album_file(dir, own))?,
        };
        let b = Before { format: FORMAT, before, device: device.into() };
        Ok((self.write)(&changed_file(dir, own), &serde_json::to_vec(&b).unwrap_or_default())?)
    }

    /// Nothing is to be remembered if the album is as it was.
    fn settled(&self, dir: &Path, own: &str) {
        let now = text_of(&album_file(dir, own)).ok();
        if self.before(dir, own).is_some_and(|b| now == Some(b.before)) {
            forget(dir, own);
        }
    }

    /// Change an album of a copy; as [`Albums::edit`].
    pub(super) fn edit(
        &self,
        id: &str,
        device: &str,
        expected: Option<i64>,
        f: impl FnOnce(&mut Album) -> Result<()>,
    ) -> Result<Stored> {
        let _one = self.changing.lock().unwrap();
        let (name, own, dir) = self.kept(id)?;
        let albums = self.albums_in(name);
        albums.get(own)?;
        self.remember(&dir, own, device)?;
        let done = albums.edit(own, expected, |a| {
            let untitled = a.title.is_empty();
            self.to_here(name, own, a);
            f(a)?;
            self.to_own(name, a);
            if untitled && a.title == own {
                a.title.clear();
            }
            Ok(())
        });
        self.settled(&dir, own);
        Ok(self.as_here(name, done?))
    }

    /// A new album in the copy `name`.
    pub(super) fn create(&self, name: &str, device: &str, mut a: Album) -> Result<Stored> {
        let _one = self.changing.lock().unwrap();
        let dir = self.dir_of(name)?;
        self.note(&dir).ok_or(Error::NotFound)?;
        self.to_own(name, &mut a);
        let new = self.albums_in(name).create(a)?;
        // (One with its name may have been deleted here.)
        let before = self.before(&dir, &new.id).and_then(|b| b.before);
        let b = Before { format: FORMAT, before, device: device.into() };
        (self.write)(&changed_file(&dir, &new.id), &serde_json::to_vec(&b).unwrap_or_default())?;
        Ok(self.as_here(name, new))
    }

    /// Delete an album of a copy: its file goes to the trash.
    pub(super) fn delete(&self, id: &str, device: &str, expected: Option<i64>) -> Result<()> {
        let _one = self.changing.lock().unwrap();
        let (name, own, dir) = self.kept(id)?;
        // (Also one that cannot be read.)
        let version = match self.albums_in(name).get(own) {
            Err(Error::NotFound) => return Err(Error::NotFound),
            r => r.ok().map(|a| a.version),
        };
        if expected.is_some_and(|e| version.is_some_and(|v| v != e)) {
            return Err(Error::Conflict);
        }
        self.remember(&dir, own, device)?;
        let done = self.discard(name, &dir, &format!("{ALBUMS}/{own}.toml"));
        self.settled(&dir, own);
        Ok(done?)
    }

    /// How many albums of a copy its owner's computer has yet to see.
    pub(super) fn changed_count(&self, name: &str) -> usize {
        fs::read_dir(self.dir.join(name).join(CHANGED)).map_or(0, |d| d.flatten().count())
    }

    /// The albums of a copy that were changed here since its owner's
    /// computer saw them.
    pub fn changed(&self, name: &str) -> Result<Vec<Changed>> {
        let _one = self.changing.lock().unwrap();
        let dir = self.dir_of(name)?;
        let files = fs::read_dir(dir.join(CHANGED)).into_iter().flatten().flatten();
        let names = files.filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".json")?.to_string()));
        let mut out = Vec::new();
        for album in names {
            // Unreadable: as if it were new; then both versions are kept.
            let b = self.before(&dir, &album);
            let (before, device) = b.map_or((None, String::new()), |b| (b.before, b.device));
            let path = album_file(&dir, &album);
            let time = fs::metadata(&path).and_then(|m| m.modified()).ok();
            let modified = time.and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok());
            let modified = modified.map_or_else(system::now, |d| d.as_secs() as i64);
            out.push(Changed { now: text_of(&path)?, album, before, modified, device });
        }
        out.sort_by(|a, b| a.album.cmp(&b.album));
        Ok(out)
    }

    /// The owner's computer has seen a change: what it saw is what both have.
    pub fn seen(&self, name: &str, s: &Seen) -> std::result::Result<(), CopyError> {
        let _one = self.changing.lock().unwrap();
        let (dir, _) = self.own(name, &s.id)?;
        let file = format!("{ALBUMS}/{}.toml", s.album);
        // (Nothing to say if there is nothing to be seen.)
        let Some(b) = self.before(&dir, &s.album).filter(|_| is_album(&file)) else {
            if self.is_changed(&dir, &file) {
                forget(&dir, &s.album);
            }
            return Ok(());
        };
        let b = Before { before: s.now.clone(), ..b };
        let data = serde_json::to_vec(&b).unwrap_or_default();
        (self.write)(&changed_file(&dir, &s.album), &data)?;
        // Changed again meanwhile: that is still to be seen.
        self.settled(&dir, &s.album);
        Ok(())
    }
}

/// The paths in an album by those that `f` makes of them.
fn with_paths(a: &mut Album, f: impl Fn(&str) -> String) {
    a.folder = a.folder.as_deref().map(&f);
    a.left_out.iter_mut().for_each(|p| *p = f(p));
    a.photos.iter_mut().for_each(|e| e.file = f(&e.file));
}

fn album_file(dir: &Path, own: &str) -> PathBuf {
    dir.join(ALBUMS).join(format!("{own}.toml"))
}

/// Where it is noted that an album was changed here.
fn changed_file(dir: &Path, own: &str) -> PathBuf {
    dir.join(CHANGED).join(format!("{own}.json"))
}

fn forget(dir: &Path, own: &str) {
    if let Err(e) = fs::remove_file(changed_file(dir, own)) {
        tracing::warn!("photos: {}: {e}", changed_file(dir, own).display());
    }
    // The folder goes with the last one.
    let _ = fs::remove_dir(dir.join(CHANGED));
}

/// The name of an album's file `Albums/<name>.toml`.
fn own_id(file: &str) -> &str {
    let name = file.rsplit('/').next().unwrap_or(file);
    name.strip_suffix(".toml").unwrap_or(name)
}

/// The text of a file, if there is one.
fn text_of(path: &Path) -> std::io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Why a file for a copy is not taken.
#[derive(Debug, thiserror::Error)]
pub(super) enum FileError {
    #[error(transparent)]
    Copy(#[from] CopyError),
    #[error(transparent)]
    Upload(#[from] UploadError),
}

/// What is to go and is not there is gone.
fn ignore_missing(r: std::io::Result<()>) -> std::result::Result<(), String> {
    match r {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

/// Remove the folders of `file` within `dir` that are empty now.
fn tidy_up(dir: &Path, file: &str) {
    let mut folder = file;
    while let Some((up, _)) = folder.rsplit_once('/') {
        if fs::remove_dir(dir.join(up)).is_err() {
            break;
        }
        folder = up;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef";

    fn write(p: &Path, d: &[u8]) -> std::io::Result<()> {
        crate::files::write(p, d, crate::files::Keep::Again)
    }

    fn put(c: &Copies, name: &str, file: &str, data: &[u8], t: i64) {
        let mut u = c.upload(name, ID, file, None).unwrap();
        u.write(data).unwrap();
        c.place(u, name, ID, file, &system::sha256_hex(data), t).unwrap();
    }

    fn names(c: &Copies, name: &str) -> Vec<String> {
        let mut f: Vec<_> = c.files(name).unwrap().into_iter().map(|f| f.file).collect();
        f.sort();
        f
    }

    #[test]
    fn what_belongs_to_a_copy() {
        for f in ["2026/a.JPG", "2026/2026-07/b.nef", "film.mp4", "Albums/Summer 2026.toml", "Albums/c.jpg"] {
            assert!(belongs(f), "{f}");
        }
        for f in [
            "a.txt",
            ".a.jpg",
            ".trash/a.jpg",
            "../a.jpg",
            "a//b.jpg",
            "/a.jpg",
            "x/Albums/a.toml",
            "Albums/x/a.toml",
            "",
        ] {
            assert!(!belongs(f), "{f}");
        }
    }

    #[test]
    fn owners() {
        let d = tempfile::tempdir().unwrap();
        let c = Copies::open(d.path(), "Libraries", write);
        assert!(c.list().is_empty() && c.files("anna").is_err());
        let first = c.claim("anna", ID, "Laptop", false).unwrap();
        assert_eq!((first.device.as_deref(), first.complete), (Some("Laptop"), 0));
        c.claim("anna", ID, "Laptop", false).unwrap();
        put(&c, "anna", "a.jpg", b"one", 100);
        // Someone else, or the same person with a new computer.
        let other = "another computer";
        assert!(
            matches!(c.claim("anna", other, "New", false), Err(CopyError::Taken { device, .. }) if device == "Laptop")
        );
        assert!(c.change("anna", &Changes { id: other.into(), ..Default::default() }).is_err());
        c.claim("anna", other, "New", true).unwrap();
        assert!(matches!(c.upload("anna", ID, "b.jpg", None), Err(FileError::Copy(CopyError::Taken { .. }))));
        assert_eq!(names(&c, "anna"), ["a.jpg"]);
        // Another name for it; names that are no folders.
        c.claim("Anna B", other, "New", false).unwrap();
        assert_eq!(c.list().iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Anna B"]);
        for bad in ["", "..", ".x", "a/b", "a:b"] {
            assert!(c.claim(bad, ID, "Laptop", false).is_err(), "{bad}");
        }
        c.end("Anna B", other).unwrap();
        assert!(c.list().is_empty());
        let day = system::local_date(system::now());
        assert!(d.path().join(format!("Libraries/.trash/Anna B/{day}/a.jpg")).is_file());
    }

    #[test]
    fn files_come_move_and_go() {
        let d = tempfile::tempdir().unwrap();
        let c = Copies::open(d.path(), "Libraries", write);
        c.claim("anna", ID, "Laptop", false).unwrap();
        let day = d.path().join("Libraries/.trash/anna").join(system::local_date(system::now()));
        put(&c, "anna", "2026/a.jpg", b"one", 100);
        put(&c, "anna", "2026/b.jpg", b"two", 200);
        put(&c, "anna", "Private/c.jpg", b"three", 300);
        let f = c.files("anna").unwrap().into_iter().find(|f| f.file == "2026/b.jpg").unwrap();
        assert_eq!((f.bytes, f.modified), (3, 200));
        // One that did not arrive whole; one that is none.
        let mut u = c.upload("anna", ID, "x.jpg", None).unwrap();
        u.write(b"on").unwrap();
        let r = c.place(u, "anna", ID, "x.jpg", &system::sha256_hex(b"one"), 1);
        assert!(matches!(r, Err(FileError::Upload(UploadError::Damaged))));
        assert!(c.upload("anna", ID, "../x.jpg", None).is_err() && c.upload("anna", ID, "x.exe", None).is_err());
        // Another version: the old one is in the trash.
        put(&c, "anna", "2026/a.jpg", b"one, better", 150);
        assert_eq!(fs::read(day.join("2026/a.jpg")).unwrap(), b"one");
        // Moved, if it is that file and nothing is in the way.
        let print = library::fingerprint_of(&d.path().join("Libraries/anna/2026/b.jpg")).unwrap();
        let m = |from: &str, to: &str, f: &str| Move { from: from.into(), to: to.into(), fingerprint: f.into() };
        let moves = vec![
            m("2026/b.jpg", "Sea/b.jpg", &print),
            m("2026/a.jpg", "Sea/a.jpg", &print),
            m("Sea/b.jpg", "2026/a.jpg", &print),
            m("no.jpg", "x.jpg", &print),
            m("Sea/b.jpg", "../b.jpg", &print),
        ];
        let refused = c.change("anna", &Changes { id: ID.into(), moves, ..Default::default() }).unwrap();
        assert_eq!(
            refused.iter().map(|r| r.file.as_str()).collect::<Vec<_>>(),
            ["Sea/a.jpg", "2026/a.jpg", "x.jpg", "../b.jpg"]
        );
        assert_eq!(names(&c, "anna"), ["2026/a.jpg", "Private/c.jpg", "Sea/b.jpg"]);
        // Removed: into the trash beside the older version. Forgotten: gone.
        let all = Changes {
            id: ID.into(),
            remove: vec!["2026/a.jpg".into(), "not there.jpg".into(), "../../etc/x.jpg".into()],
            forget: vec!["Private".into(), "not there".into(), "..".into()],
            complete: true,
            ..Default::default()
        };
        assert_eq!(c.change("anna", &all).unwrap(), []);
        assert_eq!(names(&c, "anna"), ["Sea/b.jpg"]);
        assert!(!d.path().join("Libraries/anna/2026").exists() && !d.path().join("Libraries/anna/Private").exists());
        assert!(day.join("2026/a (2).jpg").is_file());
        // What is in the trash of a folder goes with it.
        c.change("anna", &Changes { id: ID.into(), forget: vec!["2026".into()], ..Default::default() }).unwrap();
        assert!(!day.exists() || !day.join("2026").exists());
        assert!(c.list()[0].complete > 0);
    }

    #[test]
    fn the_inbox_becomes_part_of_the_copy() {
        let d = tempfile::tempdir().unwrap();
        let c = Copies::open(d.path(), "Libraries", write);
        c.claim("anna", ID, "Laptop", false).unwrap();
        c.claim("ben", "another computer", "Other", false).unwrap();
        // Each sender belongs to one library at most.
        assert!(c.give("Phone", Some("carl")).is_err() && c.give("../x", Some("anna")).is_err());
        c.give("Phone", Some("ben")).unwrap();
        c.give("Phone", Some("anna")).unwrap();
        c.give("Tablet", Some("ben")).unwrap();
        let whose = |c: &Copies| c.senders().into_iter().map(|(s, l)| format!("{s} {l}")).collect::<Vec<_>>();
        assert_eq!(whose(&c), ["Phone anna", "Tablet ben"]);
        // It stays so with another name and another computer.
        c.claim("Anna B", ID, "New", false).unwrap();
        c.claim("anna", ID, "Laptop", false).unwrap();
        assert_eq!(whose(&c), ["Phone anna", "Tablet ben"]);

        let up = d.path().join("Uploads");
        for (f, data) in [("a", "one"), ("b", "two"), ("c", "three"), ("d", "four"), ("e", "five")] {
            write(&up.join(format!("Phone/2026-07/{f}.jpg")), data.as_bytes()).unwrap();
        }
        write(&up.join("Tablet/2026-07/x.jpg"), b"one").unwrap();
        put(&c, "anna", "Sea/b.jpg", b"two", 5);
        put(&c, "anna", "Sea/c.jpg", b"another", 5);
        let print = |f: &str| library::fingerprint_of(&up.join(f)).unwrap();
        let arrived = |f: &str, to: Option<&str>| Arrived {
            file: f.into(),
            to: to.map(str::to_string),
            fingerprint: print(f),
            modified: 100,
        };
        let s = Settled {
            id: ID.into(),
            arrived: vec![
                arrived("Phone/2026-07/a.jpg", Some("2026/2026-07/a.jpg")),
                arrived("Phone/2026-07/b.jpg", Some("Sea/b.jpg")),
                arrived("Phone/2026-07/c.jpg", Some("Sea/c.jpg")),
                arrived("Phone/2026-07/d.jpg", None),
                arrived("Tablet/2026-07/x.jpg", Some("x.jpg")),
                Arrived { fingerprint: "3-0".into(), ..arrived("Phone/2026-07/e.jpg", Some("e.jpg")) },
            ],
            remove: vec!["Phone/2026-07/e.jpg".into(), "Phone/gone.jpg".into(), "Tablet/2026-07/x.jpg".into()],
        };
        assert!(c.settle("ben", &up, &s).is_err());
        let (refused, came) = c.settle("anna", &up, &s).unwrap();
        assert_eq!(came, ["2026/2026-07/a.jpg", "Sea/b.jpg"]);
        assert_eq!(
            refused.iter().map(|r| r.file.as_str()).collect::<Vec<_>>(),
            ["Phone/2026-07/c.jpg", "Tablet/2026-07/x.jpg", "Phone/2026-07/e.jpg"]
        );
        // As it is in the library, with its time; the other version stays.
        let f = c.files("anna").unwrap().into_iter().find(|f| f.file == "2026/2026-07/a.jpg").unwrap();
        assert_eq!((f.bytes, f.modified), (3, 100));
        assert_eq!(names(&c, "anna"), ["2026/2026-07/a.jpg", "Sea/b.jpg", "Sea/c.jpg"]);
        assert!(up.join("Phone/2026-07/c.jpg").exists() && up.join("Tablet/2026-07/x.jpg").exists());
        let day = d.path().join("Libraries/.trash/anna").join(system::local_date(system::now()));
        assert!(day.join("Phone/2026-07/e.jpg").exists());
        for f in ["a", "b", "d", "e"] {
            assert!(!up.join(format!("Phone/2026-07/{f}.jpg")).exists(), "{f}");
        }
        c.give("Phone", None).unwrap();
        assert_eq!(whose(&c), ["Tablet ben"]);
    }

    #[test]
    fn trash_goes_after_its_time() {
        let d = tempfile::tempdir().unwrap();
        let c = Copies::open(d.path(), "Libraries", write);
        let trash = d.path().join("Libraries/.trash");
        let day = |ago: i64| system::local_date(system::now() - ago * 86_400);
        for p in [
            format!("anna/{}/a.jpg", day(40)),
            format!("anna/{}/b.jpg", day(3)),
            "ben/2020-01-01/c.jpg".into(),
            "ben/keep/d.jpg".into(),
        ] {
            write(&trash.join(p), b"x").unwrap();
        }
        c.empty_trash();
        assert!(!trash.join("anna").join(day(40)).exists() && trash.join("anna").join(day(3)).join("b.jpg").exists());
        assert!(!trash.join("ben/2020-01-01").exists() && trash.join("ben/keep/d.jpg").exists());
    }

    #[test]
    fn albums_with_the_paths_of_the_copy() {
        let d = tempfile::tempdir().unwrap();
        let c = Copies::open(d.path(), "Libraries", write);
        c.claim("anna", ID, "Laptop", false).unwrap();
        let album = "format = 1\nfolder = \"Sea\"\nleft_out = [\"Sea/b.jpg\"]\n\n[[photos]]\nfile = \"Sea/a.jpg\"\n";
        put(&c, "anna", "Albums/Summer.toml", album.as_bytes(), 100);
        put(&c, "anna", "Albums/All.toml", b"format = 1\ntitle = \"Everything\"\nfolder = \"\"\n", 100);
        put(&c, "anna", "Albums/Bad.toml", b"no", 100);
        let (all, bad) = c.albums();
        assert_eq!(
            all.iter().map(|a| (a.id.as_str(), a.title())).collect::<Vec<_>>(),
            [("anna:All", "Everything"), ("anna:Summer", "Summer")]
        );
        assert_eq!(all[0].album.folder.as_deref(), Some("Libraries/anna"));
        assert_eq!(bad[0].0, "anna:Bad");
        let a = c.album("anna:Summer").unwrap().album;
        assert_eq!(
            (a.photos[0].file.as_str(), a.left_out[0].as_str()),
            ("Libraries/anna/Sea/a.jpg", "Libraries/anna/Sea/b.jpg")
        );
        assert_eq!(
            (c.album_of("anna:Summer").as_deref(), c.album_of("ben:x"), c.album_of("Summer")),
            (Some("anna"), None, None)
        );
        assert!(c.album("ben:x").is_err() && c.album("anna:../x").is_err() && c.album(".trash:x").is_err());
        assert!(c.has("Libraries/anna/Sea/a.jpg") && !c.has("Uploads/a.jpg"));
    }

    /// An album of a copy is changed here: what the owner's computer had is
    /// kept until it has seen what became of it.
    #[test]
    fn albums_changed_here() {
        let d = tempfile::tempdir().unwrap();
        let c = Copies::open(d.path(), "Libraries", write);
        c.claim("anna", ID, "Laptop", false).unwrap();
        c.claim("ben", "another computer", "Other", false).unwrap();
        c.give("Phone", Some("anna")).unwrap();
        // Whose device may change what: a phone's is that of its uploads.
        let of = |d: &str| c.of_device(d).into_iter().collect::<Vec<_>>().join(" ");
        assert_eq!([of("Laptop"), of("Phone"), of("Other"), of("Tablet")], ["anna", "anna", "ben", ""]);

        let text =
            "format = 1\nfolder = \"Sea\"\n\n[[photos]]\nfile = \"Sea/a.jpg\"\n\n[[photos]]\nfile = \"Sea/b.jpg\"\n";
        put(&c, "anna", "Albums/Summer.toml", text.as_bytes(), 100);
        assert_eq!(c.changed("anna").unwrap(), []);
        let first = c.album("anna:Summer").unwrap();
        // Nothing that counts: nothing to be seen.
        c.edit("anna:Summer", "Phone", None, |_| Ok(())).unwrap();
        assert!(c.edit("anna:Summer", "Phone", None, |a| a.arrange(&[7])).is_err());
        assert!(matches!(c.edit("anna:Summer", "Phone", Some(1), |_| Ok(())), Err(Error::Conflict)));
        assert_eq!((c.changed("anna").unwrap(), c.changed_count("anna")), (vec![], 0));
        // The paths are those of the library, and those here.
        let a = c.edit("anna:Summer", "Phone", Some(first.version), |a| a.arrange(&[1])).unwrap();
        assert_eq!(
            (a.id.as_str(), a.title(), a.album.left_out.as_slice()),
            ("anna:Summer", "Summer", &["Libraries/anna/Sea/a.jpg".to_string()][..])
        );
        let all = c.changed("anna").unwrap();
        assert_eq!((all.len(), all[0].album.as_str(), all[0].device.as_str()), (1, "Summer", "Phone"));
        assert_eq!(all[0].before.as_deref(), Some(text));
        let now = all[0].now.clone().unwrap();
        assert!(now.contains("left_out = [\"Sea/a.jpg\"]") && now.contains("file = \"Sea/b.jpg\""), "{now}");
        assert!(now.contains("title = \"\"") && now.contains("folder = \"Sea\""), "{now}");
        assert_eq!(names(&c, "anna"), ["Albums/Summer.toml"], "what is kept beside it is no part of the copy");

        // The computer does not replace what it has not seen.
        let mut u = c.upload("anna", ID, "Albums/Summer.toml", None).unwrap();
        u.write(text.as_bytes()).unwrap();
        let r = c.place(u, "anna", ID, "Albums/Summer.toml", &system::sha256_hex(text.as_bytes()), 1);
        assert!(matches!(r, Err(FileError::Copy(CopyError::Changed(_)))));
        let remove = Changes { id: ID.into(), remove: vec!["Albums/Summer.toml".into()], ..Default::default() };
        assert_eq!(c.change("anna", &remove).unwrap()[0].file, "Albums/Summer.toml");
        // It has seen that, but it was changed again meanwhile; then this, too.
        c.edit("anna:Summer", "Laptop", None, |a| a.rename("Sea")).unwrap();
        let seen = |now: Option<String>| Seen { id: ID.into(), album: "Summer".into(), now };
        assert!(c.seen("anna", &Seen { id: "another computer".into(), ..seen(None) }).is_err());
        c.seen("anna", &seen(Some(now.clone()))).unwrap();
        let all = c.changed("anna").unwrap();
        assert_eq!((all[0].before.as_ref(), all[0].device.as_str()), (Some(&now), "Laptop"));
        c.seen("anna", &seen(all[0].now.clone())).unwrap();
        c.seen("anna", &seen(None)).unwrap();
        assert_eq!(c.changed("anna").unwrap(), []);
        assert!(!d.path().join("Libraries/anna").join(CHANGED).exists());

        // New, also with a photo that is on its way to the library.
        let entry = |f: &str| prmp_photos::album::Entry { file: f.into(), ..Default::default() };
        let photos = vec![entry("Libraries/anna/Sea/a.jpg"), entry("Uploads/Phone/2026-07/x.jpg")];
        let new = c.create("anna", "Phone", Album::new("Trip", None, photos)).unwrap();
        assert_eq!(new.id, "anna:Trip");
        let all = c.changed("anna").unwrap();
        let now = all[0].now.as_deref().unwrap();
        assert!(
            all[0].before.is_none() && now.contains("\"Sea/a.jpg\"") && now.contains("\"Uploads/Phone/2026-07/x.jpg\"")
        );
        assert!(c.create("ben x", "Phone", Album::new("Trip", None, vec![])).is_err());
        // Deleted before it was seen: it never was. Deleted after it: that is to be seen.
        c.delete("anna:Trip", "Phone", None).unwrap();
        assert_eq!(c.changed("anna").unwrap(), []);
        assert!(matches!(c.delete("anna:Summer", "Phone", Some(1)), Err(Error::Conflict)));
        c.delete("anna:Summer", "Phone", None).unwrap();
        assert!(matches!(c.delete("anna:Summer", "Phone", None), Err(Error::NotFound)));
        let all = c.changed("anna").unwrap();
        assert!(all.len() == 1 && all[0].before.is_some() && all[0].now.is_none());
        let day = d.path().join("Libraries/.trash/anna").join(system::local_date(system::now()));
        assert!(day.join("Albums/Summer.toml").is_file() && day.join("Albums/Trip.toml").is_file());
        // Another one by its name instead: a change of it.
        c.create("anna", "Phone", Album::new("Summer", None, vec![])).unwrap();
        assert!(c.changed("anna").unwrap()[0].before.is_some());
        c.end("anna", ID).unwrap();
        assert_eq!(c.list().len(), 1);
    }
}
