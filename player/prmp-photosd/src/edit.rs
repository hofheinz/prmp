//! Photos turned and cropped for good, and that taken back.
//!
//! It is the user who decides this, in prmp Photos, and only for their own
//! library: the copy on the player follows as it does for any changed file.
//! Where something of a photo is lost, the file as it was goes to the trash.
//!
//! The albums go with their photos ([`prmp_photos::album::Albums::follow`]).

use crate::service::Service;
use crate::trash::{self, Trashed};
use prmp_photos::album::{Renewed, Stored};
use prmp_photos::change::{Changer, Refusal};
use prmp_photos::library::{Photo, Photos as All};
use prmp_photos::picture::View;
use prmp_serve::photos::Photos;
use prmp_serve::system;
use serde::Serialize;
use std::collections::VecDeque;
use std::fs;
use std::path::Path;
use std::sync::Mutex;
use std::time::SystemTime;

/// So many changes can be taken back, as long as the service runs.
const BACK: usize = 50;
/// So many photos can be changed together.
const TOGETHER: usize = 1000;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("this can no longer be taken back")]
    Gone,
    #[error("there is no library yet, or its folder is not there")]
    NoLibrary,
    #[error("{0}")]
    Wrong(String),
}

/// The last changes, the newest last. Held while one is made: one after the
/// other.
#[derive(Default)]
pub struct Edits(Mutex<(u64, VecDeque<Edit>)>);

/// A change of some photos.
struct Edit {
    id: u64,
    files: Vec<Done>,
    /// The albums that went with them, before and after.
    albums: Vec<(Stored, Stored)>,
}

struct Done {
    /// As it is since then.
    now: Photo,
    /// When its file had been changed before.
    modified: SystemTime,
    back: Back,
}

/// How a file becomes again what it was.
enum Back {
    /// Turned by so much.
    Turn(u16),
    Trash(Trashed),
}

/// What became of a change.
#[derive(Debug, Default, Serialize)]
pub struct Outcome {
    /// What it is called for taking it back; none: nothing was changed.
    pub undo: Option<u64>,
    /// So many photos are different now.
    pub changed: usize,
    /// A file as it was is in the trash.
    pub kept: bool,
    /// Photos that stay as they are.
    pub failed: Vec<Failed>,
}

/// A photo that stays as it is, and why.
#[derive(Debug, Serialize)]
pub struct Failed {
    pub file: String,
    pub error: &'static str,
    pub why: String,
}

impl Failed {
    fn new(file: String, e: &Refusal) -> Failed {
        tracing::warn!("not changed: {file}: {e}");
        let error = match e {
            Refusal::Protected => "protected",
            Refusal::Moves => "moving",
            Refusal::Meanwhile => "changed",
            Refusal::Other(_) => "failed",
        };
        Failed { file, error, why: e.to_string() }
    }
}

/// What cannot be done, in words.
fn no(why: impl std::fmt::Display) -> Refusal {
    Refusal::Other(prmp_photos::Error::Picture(why.to_string()))
}

/// One photo and what it was; the time its file had.
struct One {
    was: Photo,
    now: Photo,
    modified: SystemTime,
    back: Back,
}

impl Service {
    fn library(&self) -> Result<&Photos, Error> {
        self.photos.as_deref().ok_or(Error::NoLibrary)
    }

    fn changer(&self, ph: &Photos) -> Changer {
        Changer {
            reader: ph.reader().clone(),
            heif_enc: system::find_program("heif-enc"),
            temp: self.home.cache.join("changing"),
        }
    }

    /// Turn and crop photos for good, all in the same way.
    pub fn change_photos(&self, files: &[String], view: View) -> Result<Outcome, Error> {
        let wrong = |m: &str| Err(Error::Wrong(m.into()));
        let Some(view) = view.checked() else {
            return wrong("rotate: 0, 90, 180 or 270; crop: left, top, right, bottom from 0 to 1");
        };
        if view == View::default() || files.is_empty() || files.len() > TOGETHER {
            return wrong("files: 1 to 1000 photos, and how they are to be turned or cropped");
        }
        let ph = self.library()?;
        let changer = self.changer(ph);
        let mut edits = self.edits.0.lock().unwrap_or_else(|e| e.into_inner());
        let before = ph.all();
        let mut out = Outcome::default();
        let mut all = Vec::new();
        for file in files {
            match one(ph, &changer, &self.home.trash, &before, file, &view) {
                Ok(o) => all.push(o),
                Err(e) => out.failed.push(Failed::new(file.clone(), &e)),
            }
        }
        out.changed = all.len();
        if all.is_empty() {
            return Ok(out);
        }
        tracing::info!("{} photos were changed", all.len());
        out.kept = all.iter().any(|o| matches!(o.back, Back::Trash(_)));
        let renewed: Vec<Renewed> =
            all.iter().map(|o| Renewed { was: o.was.clone(), view, is: o.now.clone() }).collect();
        let albums = ph.follow(&before, &renewed);
        self.tell_of_change(ph, !albums.is_empty());
        let (count, last) = &mut *edits;
        *count += 1;
        out.undo = Some(*count);
        let files = all.into_iter().map(|o| Done { now: o.now, modified: o.modified, back: o.back }).collect();
        last.push_back(Edit { id: *count, files, albums });
        if last.len() > BACK {
            last.pop_front();
        }
        Ok(out)
    }

    /// Take a change back, unless its photos were changed again since.
    pub fn undo_change(&self, id: u64) -> Result<Outcome, Error> {
        let ph = self.library()?;
        let changer = self.changer(ph);
        let mut edits = self.edits.0.lock().unwrap_or_else(|e| e.into_inner());
        let last = &mut edits.1;
        let edit = last.iter().position(|e| e.id == id).and_then(|i| last.remove(i)).ok_or(Error::Gone)?;
        let all = ph.all();
        let mut out = Outcome::default();
        for d in edit.files {
            let file = d.now.file.clone();
            match back(ph, &changer, &all, d) {
                Ok(()) => out.changed += 1,
                Err(e) => out.failed.push(Failed::new(file, &e)),
            }
        }
        let mut albums = false;
        // (Where a photo stays as it is, so do its albums.)
        for (before, after) in edit.albums.into_iter().filter(|_| out.failed.is_empty()) {
            let r = ph.edit_album(&after.id, "", Some(after.version), |a| {
                *a = before.album;
                Ok(())
            });
            match r {
                Ok(_) => albums = true,
                // It was changed since: that counts.
                Err(e) => tracing::info!("the album {} stays: {e}", after.id),
            }
        }
        if out.changed > 0 || albums {
            self.tell_of_change(ph, albums);
        }
        Ok(out)
    }

    fn tell_of_change(&self, ph: &Photos, albums: bool) {
        ph.changed("library", None);
        if albums {
            ph.changed("albums", None);
        }
        self.copier.library_changed();
    }
}

fn one(ph: &Photos, c: &Changer, trash: &Path, all: &All, file: &str, view: &View) -> Result<One, Refusal> {
    let was = all.get(file).ok_or_else(|| no("there is no such photo"))?.clone();
    let path = ph.path(file).ok_or_else(|| no("it is not in the library"))?;
    // (The file itself, if a link to it is in the library.)
    let path = fs::canonicalize(path)?;
    let modified = fs::metadata(&path)?.modified()?;
    let sha256 = system::sha256_of(&path)?;
    let new = c.change(&path, view)?;
    let back = if new.lossless {
        Back::Turn(360 - view.rotate)
    } else {
        Back::Trash(trash::put(trash, &path).map_err(|e| no(format!("the trash cannot keep it as it was: {e}")))?)
    };
    if let Err(e) = new.put() {
        if let Back::Trash(t) = back {
            t.forget();
        }
        return Err(e);
    }
    let now = ph.renew(&was, Some(&sha256))?;
    Ok(One { was, now, modified, back })
}

fn back(ph: &Photos, c: &Changer, all: &All, d: Done) -> Result<(), Refusal> {
    // Where it is by now.
    let is_it = |p: &&Photo| p.fingerprint == d.now.fingerprint;
    let now = all.get(&d.now.file).filter(is_it).or_else(|| all.find(&d.now.fingerprint)).ok_or(Refusal::Meanwhile)?;
    let path = ph.path(&now.file).ok_or_else(|| no("it is not in the library"))?;
    let path = fs::canonicalize(path)?;
    if prmp_photos::library::fingerprint_of(&path)? != now.fingerprint {
        return Err(Refusal::Meanwhile);
    }
    match d.back {
        Back::Turn(rotate) => {
            let mut new = c.change(&path, &View { rotate, crop: None })?;
            new.modified = d.modified;
            new.put()?;
        }
        Back::Trash(t) => t.back(&path).map_err(|e| no(format!("it is no longer in the trash: {e}")))?,
    }
    ph.renew(now, None)?;
    Ok(())
}
