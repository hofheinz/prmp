//! Keeps the library's copy on the player like the library (DESIGN §8.23).
//!
//! One task ([`run`]) compares both when something changed, when the player
//! is within reach again and once an hour, and does what [`crate::plan`]
//! says. It can be interrupted at any time: the next comparison finds out
//! what is left to do.
//!
//! Nothing goes from the copy because a disk is not there: without the
//! library's folder nothing is done, and before many files go the user is
//! asked.

use crate::home::{Home, Settings};
use crate::plan::{Plan, is_many, plan, same};
use crate::remote::{Remote, Trouble, encoded};
use crate::service::Service;
use axum::http::Method;
use prmp_photos::library::{self, Found, within};
use prmp_serve::db::Db;
use prmp_serve::files::{self, Keep};
use prmp_serve::photos::copies::{Changes, Refused};
use prmp_serve::photos::{Photos, UploadError};
use prmp_serve::system;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;
use tokio::time::Instant;

/// Changes often come several at a time: so long is waited for more.
const SETTLE: Duration = Duration::from_secs(3);
/// So often the player is looked for while it does not answer.
const LOOK: Duration = Duration::from_secs(60);
/// So long until something that went wrong is tried again.
const AGAIN: Duration = Duration::from_secs(600);
/// So often both are compared without a reason.
const CHECK: Duration = Duration::from_secs(3600);
/// During a long copy, changes of the library are looked at after this time.
const FRESH: Duration = Duration::from_secs(60);
/// The clients hear of progress so often at most.
const TELL: Duration = Duration::from_millis(400);
/// Files to move or remove in one request: the player reads each of them.
const AT_ONCE: usize = 200;
/// So many problems are listed.
const PROBLEMS: usize = 100;
/// So many files one after the other that the player does not take: the fault
/// is not with them.
const HOPELESS: usize = 20;
/// When the copy was last like the library, in the database.
const LAST: &str = "copy_last";

/// What it is doing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// There is no library, no player, or it is not to be copied.
    #[default]
    Off,
    /// The player does not answer: not at home.
    Away,
    Comparing,
    Copying,
    /// Files come back from the copy.
    Fetching,
    /// The user has to decide before anything is done ([`Question`]).
    Waiting,
    /// Something is wrong; `error` says what.
    Failed,
    Done,
}

/// What the user has to decide.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Question {
    /// So many files are gone from the library: shall they go from the copy
    /// (`remove`) or come back from it (`restore`)?
    Gone { files: usize, of: usize },
    /// There is a copy with this name, from another computer: is it theirs,
    /// from before (`take_over`), or is this library to have another name?
    Taken { name: String },
}

/// What went wrong, as in docs/API.md: a word and a text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Fault {
    pub code: String,
    pub message: String,
}

/// How it is going.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Status {
    pub state: State,
    /// Still to be copied (or fetched), as far as is known.
    pub files: usize,
    pub bytes: i64,
    /// The one on its way, and how much of it went.
    pub file: Option<String>,
    pub sent: u64,
    /// When the copy was last like the library (Unix time; 0: never).
    pub last: i64,
    /// Its folder in the player's library, once that is known.
    pub folder: Option<String>,
    pub question: Option<Question>,
    pub error: Option<Fault>,
    /// Files that could not be copied, and why.
    pub problems: Vec<Refused>,
}

/// What the user wants done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    /// Compare now.
    Now,
    /// The files that are gone from the library go from the copy, too.
    Remove,
    /// They come back from it.
    Restore,
    /// The copy with this name is this user's; what is in it comes back.
    TakeOver,
}

/// The files of the copy, as last seen: path to size and time.
type There = HashMap<String, (i64, i64)>;

/// What the task works with.
pub struct Copier {
    status: Mutex<Status>,
    /// Wakes the task.
    wake: Notify,
    /// Something changed in the library since both were compared.
    news: AtomicBool,
    /// Do not wait for more changes.
    hurry: AtomicBool,
    /// The settings are others: what is being done may be wrong now.
    changed: AtomicBool,
    /// Files somebody waits for: first.
    wanted: Mutex<Vec<String>>,
    /// So many files may go: the user said so.
    allowed: Mutex<usize>,
    there: Mutex<Option<There>>,
    /// Where `there` is kept, to know what is left to do while away.
    kept: PathBuf,
    told: Mutex<Option<Instant>>,
}

/// How a comparison ended.
enum End {
    /// Both are the same, but for problems and questions.
    Done,
    /// Compare again: something changed meanwhile.
    Again,
    Off,
    Asks(Question),
}

impl Copier {
    pub fn new(home: &Home, db: &Db) -> Copier {
        let kept = home.cache.join("copy.json");
        let there = std::fs::read(&kept).ok().and_then(|d| serde_json::from_slice(&d).ok());
        Copier {
            status: Mutex::new(Status { last: db.get(LAST).unwrap_or(0), ..Status::default() }),
            wake: Notify::new(),
            news: AtomicBool::new(true),
            hurry: AtomicBool::new(false),
            changed: AtomicBool::new(false),
            wanted: Mutex::default(),
            allowed: Mutex::new(0),
            there: Mutex::new(there),
            kept,
            told: Mutex::default(),
        }
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }

    /// Something changed in the library.
    pub fn library_changed(&self) {
        self.news.store(true, Ordering::SeqCst);
        self.wake.notify_one();
    }

    pub fn settings_changed(&self) {
        self.changed.store(true, Ordering::SeqCst);
        self.now();
    }

    /// Compare without waiting for more changes.
    fn now(&self) {
        self.hurry.store(true, Ordering::SeqCst);
        self.library_changed();
    }

    /// What was known about the copy does not hold for another player.
    pub fn forget(&self, db: &Db) {
        *self.there.lock().unwrap() = None;
        let _ = std::fs::remove_file(&self.kept);
        if let Err(e) = db.put(LAST, &0) {
            tracing::warn!("{e:#}");
        }
        *self.status.lock().unwrap() = Status::default();
    }

    fn is_there(&self, f: &Found) -> bool {
        let there = self.there.lock().unwrap();
        let copy = there.as_ref().and_then(|t| t.get(&f.file));
        copy.is_some_and(|&(bytes, modified)| same(f, &Found { file: String::new(), bytes, modified }))
    }

    fn see(&self, there: &[Found]) {
        let all: There = there.iter().map(|f| (f.file.clone(), (f.bytes, f.modified))).collect();
        *self.there.lock().unwrap() = Some(all);
    }

    fn keep(&self) {
        let there = self.there.lock().unwrap().clone();
        if let Some(t) = there
            && let Err(e) = files::write_json(&self.kept, &t, Keep::Settings)
        {
            tracing::warn!("{}: {e}", self.kept.display());
        }
    }
}

/// What the player calls a part of the library, and how much of it is there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shown {
    /// For `PUT /player/overlay`: `{album}` or `{folder}`; none: the player
    /// has not been reached yet.
    pub source: Option<Value>,
    pub photos: usize,
    /// So many of them are on the player.
    pub there: usize,
    /// It can be shown: it is known on the player as it is here, and its first
    /// photos are there. The others follow.
    pub ready: bool,
}

/// So many photos are there before a slideshow begins; the others come faster
/// than they are shown.
const FIRST: usize = 5;

/// Part of a library.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Part {
    pub album: Option<String>,
    pub folder: Option<String>,
}

impl Service {
    /// Do what the user wants.
    pub fn order(&self, o: Order) -> std::io::Result<()> {
        let c = &self.copier;
        match o {
            Order::Now => {}
            Order::Remove => {
                if let Some(Question::Gone { files, .. }) = c.status().question {
                    *c.allowed.lock().unwrap() = files;
                }
            }
            Order::Restore => self.change(|s| s.restore = true)?,
            Order::TakeOver => self.change(|s| (s.take_over, s.restore) = (true, true))?,
        }
        c.now();
        Ok(())
    }

    /// Somebody wants to see a part of the library on the TV: what the player
    /// calls it. What is not there yet is copied first.
    pub fn show(&self, part: &Part) -> prmp_photos::Result<Shown> {
        let ph = self.photos.as_ref().ok_or(prmp_photos::Error::NotFound)?;
        let s = self.settings();
        let all = ph.all();
        let (source, files, album): (_, Vec<String>, _) = match (&part.album, &part.folder) {
            (Some(id), _) => {
                let a = ph.album(id)?;
                let photos = a.album.photos.iter().filter_map(|e| e.find(&all).0);
                let file = format!("{}/{id}.toml", prmp_serve::photos::copies::ALBUMS);
                let source = Some(json!({"album": format!("{}:{id}", s.name)}));
                (source, photos.map(|p| p.file.clone()).collect(), Some(file))
            }
            (None, folder) => {
                let folder = folder.as_deref().unwrap_or_default();
                let order = ph.settings().order;
                let photos = all.below(folder, order).into_iter().map(|p| p.file.clone());
                let copy = self.copier.status().folder;
                let below = if folder.is_empty() { String::new() } else { format!("/{folder}") };
                (copy.map(|c| json!({"folder": format!("{c}{below}")})), photos.collect(), None)
            }
        };
        let files: Vec<String> = files.into_iter().filter(|f| s.is_copied(f)).collect();
        let missing: Vec<&String> = files.iter().filter(|f| !self.is_copied(ph, f)).collect();
        let known = album.as_ref().is_none_or(|a| self.is_copied(ph, a));
        let there = files.len() - missing.len();
        let ready = known && source.is_some() && there >= files.len().min(FIRST);
        let wanted: Vec<String> = if known { vec![] } else { album.into_iter().collect() };
        let wanted: Vec<String> = wanted.into_iter().chain(missing.into_iter().cloned()).collect();
        // Asked again while they are on their way: they are.
        let mut before = self.copier.wanted.lock().unwrap();
        if wanted.iter().any(|w| !before.contains(w)) {
            *before = wanted;
            self.copier.now();
        }
        Ok(Shown { source, photos: files.len(), there, ready })
    }

    /// Whether the player has a file as it is here.
    fn is_copied(&self, ph: &Photos, file: &str) -> bool {
        found(&ph.root().join(file), file).is_some_and(|f| self.copier.is_there(&f))
    }

    // ---- telling ----

    fn tell(&self, f: impl FnOnce(&mut Status)) {
        let status = {
            let mut s = self.copier.status.lock().unwrap();
            let before = s.clone();
            f(&mut s);
            if *s == before {
                return;
            }
            // Only the numbers: not too often.
            let quiet = (s.state, &s.question, &s.error) == (before.state, &before.question, &before.error);
            let mut told = self.copier.told.lock().unwrap();
            if quiet && told.is_some_and(|t| t.elapsed() < TELL) {
                return;
            }
            *told = Some(Instant::now());
            s.clone()
        };
        let mut v = json!(status);
        v["type"] = "copy".into();
        let _ = self.events.send(v);
    }

    fn state(&self, state: State) {
        self.tell(|s| {
            s.state = state;
            (s.file, s.sent) = (None, 0);
            if state != State::Failed {
                s.error = None;
            }
        });
    }

    // ---- copying ----

    /// One comparison, and what comes of it.
    async fn round(&self) -> Result<End, Trouble> {
        let c = &self.copier;
        c.changed.store(false, Ordering::SeqCst);
        c.news.store(false, Ordering::SeqCst);
        let s = self.settings();
        let (Some(folder), Some(at)) = (&s.library, s.player.clone()) else { return Ok(End::Off) };
        let ph = self.photos.clone().filter(|_| folder.is_dir());
        let Some(ph) = ph else {
            return Err(Trouble::Library(format!("the folder {} is not there", folder.display())));
        };
        let mut r = Remote::new(at);
        let place = format!("/photos/libraries/{}", encoded(&s.name));
        let all_files = format!("{place}/files");
        if !s.copying {
            return self.end(&mut r, &place, &s).await;
        }
        let here = list(&ph, &s).await?;
        self.guess(&here);
        let claim = json!({"id": s.id, "take_over": s.take_over});
        match r.json(Method::PUT, &place, Some(&claim)).await {
            Ok(v) => {
                self.tell(|t| t.folder = v["folder"].as_str().map(str::to_string));
                self.change_quietly(|s| s.take_over = false)?
            }
            Err(Trouble::Refused { code, .. }) if code == "library_taken" => {
                return Ok(End::Asks(Question::Taken { name: s.name }));
            }
            Err(e) => return Err(e),
        }
        self.state(State::Comparing);
        if !s.here_only.is_empty() {
            let c = Changes { id: s.id.clone(), forget: s.here_only.clone(), ..Changes::default() };
            r.json(Method::PUT, &all_files, Some(&c)).await?;
        }
        let there = listed(&r.json(Method::GET, &all_files, None::<&()>).await?);
        c.see(&there);
        c.keep();
        let kept_here = |f: &Found| s.here_only.iter().any(|h| within(&f.file, h));
        let there: Vec<Found> = there.into_iter().filter(|f| !kept_here(f)).collect();
        let (p, all, left) = {
            let (ph, there) = (ph.clone(), there.clone());
            let print = move |f: &str| library::fingerprint_of(&ph.root().join(f)).ok();
            tokio::task::spawn_blocking(move || (plan(&here, &there, print), there.len(), here.len()))
        }
        .await
        .expect("a comparison ends");
        let Plan { moves, mut remove, mut send } = p;

        let mut problems: Vec<Refused> = Vec::new();
        for part in moves.chunks(AT_ONCE) {
            let c = Changes { id: s.id.clone(), moves: part.to_vec(), ..Changes::default() };
            for no in refused(&r.json(Method::PUT, &all_files, Some(&c)).await?) {
                // Then as if it were another file.
                tracing::info!("not moved on the player: {}: {}", no.file, no.why);
                if let Some(m) = part.iter().find(|m| m.to == no.file) {
                    remove.push(m.from.clone());
                    send.extend(found(&ph.root().join(&m.to), &m.to));
                }
            }
        }
        if s.restore {
            let back: Vec<Found> = there.into_iter().filter(|f| remove.contains(&f.file)).collect();
            if !self.fetch(&mut r, &ph, &place, back).await? {
                return Ok(End::Again);
            }
            self.change_quietly(|s| s.restore = false)?;
            return Ok(End::Again);
        }
        let question = (is_many(remove.len(), all, left) && remove.len() > *c.allowed.lock().unwrap())
            .then_some(Question::Gone { files: remove.len(), of: all });
        if question.is_none() {
            for part in remove.chunks(AT_ONCE) {
                let c = Changes { id: s.id.clone(), remove: part.to_vec(), ..Changes::default() };
                problems.extend(refused(&r.json(Method::PUT, &all_files, Some(&c)).await?));
            }
            *c.allowed.lock().unwrap() = 0;
        }
        self.tell(|t| t.question = question.clone());
        if !self.send(&mut r, &ph, &place, &s, send, &mut problems).await? {
            return Ok(End::Again);
        }
        let complete = problems.is_empty() && question.is_none();
        if complete {
            let c = Changes { id: s.id.clone(), complete, ..Changes::default() };
            r.json(Method::PUT, &all_files, Some(&c)).await?;
            if let Err(e) = self.db.put(LAST, &system::now()) {
                tracing::warn!("{e:#}");
            }
        }
        c.keep();
        self.tell(|t| {
            problems.truncate(PROBLEMS);
            t.problems = problems;
            if complete {
                t.last = system::now();
            }
        });
        Ok(End::Done)
    }

    /// End the copy on the player, if there is one.
    async fn end(&self, r: &mut Remote, place: &str, s: &Settings) -> Result<End, Trouble> {
        if self.copier.there.lock().unwrap().is_none() && self.copier.status().last == 0 {
            return Ok(End::Off);
        }
        match r.json(Method::DELETE, &format!("{place}?id={}", encoded(&s.id)), None::<&()>).await {
            // There was none, or it is someone else's: just as well.
            Ok(_) | Err(Trouble::Refused { status: 404 | 409, .. }) => {}
            Err(e) => return Err(e),
        }
        tracing::info!("the library is no longer copied to the player");
        self.copier.forget(&self.db);
        Ok(End::Off)
    }

    /// Changes of the settings that this task makes itself.
    fn change_quietly(&self, f: impl FnOnce(&mut Settings)) -> Result<(), Trouble> {
        let before = self.copier.changed.load(Ordering::SeqCst);
        self.change(f)?;
        self.copier.changed.store(before, Ordering::SeqCst);
        Ok(())
    }

    /// What is left to do, as far as is known without the player.
    fn guess(&self, here: &[Found]) {
        if self.copier.there.lock().unwrap().is_none() {
            return;
        }
        let new: Vec<_> = here.iter().filter(|f| !self.copier.is_there(f)).collect();
        self.tell(|t| (t.files, t.bytes) = (new.len(), new.iter().map(|f| f.bytes).sum()));
    }

    /// Whether to stop and compare again.
    fn is_old(&self, since: Instant) -> bool {
        let c = &self.copier;
        let hurry = c.hurry.load(Ordering::SeqCst);
        c.changed.load(Ordering::SeqCst) || (c.news.load(Ordering::SeqCst) && (hurry || since.elapsed() > FRESH))
    }

    /// Send files; false: something changed, compare again.
    async fn send(
        &self,
        r: &mut Remote,
        ph: &Photos,
        place: &str,
        s: &Settings,
        files: Vec<Found>,
        problems: &mut Vec<Refused>,
    ) -> Result<bool, Trouble> {
        let began = Instant::now();
        let mut bytes: i64 = files.iter().map(|f| f.bytes).sum();
        let mut files: VecDeque<Found> = files.into();
        self.tell(|t| (t.files, t.bytes) = (files.len(), bytes));
        if !files.is_empty() {
            tracing::info!("copying {} files to the player ({} MB)", files.len(), bytes >> 20);
            self.state(State::Copying);
        }
        let mut failed = 0;
        while !files.is_empty() {
            if self.is_old(began) {
                return Ok(false);
            }
            let wanted: HashSet<String> = self.copier.wanted.lock().unwrap().iter().cloned().collect();
            let next = files.iter().position(|f| wanted.contains(&f.file)).unwrap_or(0);
            let f = files.remove(next).expect("there is one");
            self.tell(|t| (t.file, t.sent) = (Some(f.file.clone()), 0));
            match self.send_one(r, ph, place, s, &f).await {
                Ok(()) => {
                    failed = 0;
                    if let Some(t) = self.copier.there.lock().unwrap().as_mut() {
                        t.insert(f.file.clone(), (f.bytes, f.modified));
                    }
                }
                Err(e @ (Trouble::Away(_) | Trouble::Stranger)) => return Err(e),
                Err(e) if e.is_full() || e.is_rejection() => return Err(e),
                // Moved or removed since both were compared.
                Err(Trouble::Here(e)) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    tracing::warn!("not copied: {}: {e}", f.file);
                    failed += 1;
                    if failed > HOPELESS {
                        return Err(e);
                    }
                    problems.push(Refused { file: f.file.clone(), why: e.to_string() });
                }
            }
            bytes -= f.bytes;
            self.tell(|t| (t.files, t.bytes, t.file, t.sent) = (files.len(), bytes, None, 0));
        }
        self.copier.wanted.lock().unwrap().clear();
        Ok(true)
    }

    async fn send_one(&self, r: &mut Remote, ph: &Photos, place: &str, s: &Settings, f: &Found) -> Result<(), Trouble> {
        let path = ph.root().join(&f.file);
        let sha256 = {
            let path = path.clone();
            tokio::task::spawn_blocking(move || system::sha256_of(&path)).await.expect("reading a file ends")?
        };
        let modified = f.modified.to_string();
        let about = [("id", s.id.as_str()), ("file", &f.file), ("sha256", &sha256), ("modified", &modified)];
        let sent = Arc::new(AtomicU64::new(0));
        let url = format!("{place}/file");
        let mut sending = std::pin::pin!(r.send(&url, &about, &path, f.bytes as u64, sent.clone()));
        loop {
            match tokio::time::timeout(TELL, &mut sending).await {
                Ok(done) => return done,
                Err(_) => self.tell(|t| t.sent = sent.load(Ordering::Relaxed)),
            }
        }
    }

    /// Fetch files the library lost; false: something changed.
    async fn fetch(&self, r: &mut Remote, ph: &Arc<Photos>, place: &str, files: Vec<Found>) -> Result<bool, Trouble> {
        if files.is_empty() {
            return Ok(true);
        }
        let mut bytes: i64 = files.iter().map(|f| f.bytes).sum();
        tracing::info!("fetching {} files from the player ({} MB)", files.len(), bytes >> 20);
        self.tell(|t| {
            (t.files, t.bytes, t.question) = (files.len(), bytes, None);
            t.state = State::Fetching;
        });
        let mut left = files.len();
        for f in files {
            if self.copier.changed.load(Ordering::SeqCst) {
                return Ok(false);
            }
            self.tell(|t| (t.file, t.sent) = (Some(f.file.clone()), 0));
            let mut u = ph.upload(Some(f.bytes as u64)).map_err(here)?;
            let mut got = 0;
            let piece = |data: &[u8]| {
                got += data.len() as u64;
                self.tell(|t| t.sent = got);
                u.write(data)
            };
            let all = r.fetch(&format!("{place}/file"), &[("file", &f.file)], piece).await?;
            if all != f.bytes as u64 {
                return Err(Trouble::Away("a file broke off".into()));
            }
            let (ph, f2) = (ph.clone(), f.clone());
            let placed = tokio::task::spawn_blocking(move || ph.bring_back(u, &f2.file, f2.modified));
            placed.await.expect("writing a file ends").map_err(here)?;
            ph_came(self);
            (left, bytes) = (left - 1, bytes - f.bytes);
            self.tell(|t| (t.files, t.bytes, t.file, t.sent) = (left, bytes, None, 0));
        }
        ph.changed("albums", None);
        Ok(true)
    }
}

/// The clients see what came back.
fn ph_came(s: &Service) {
    if let Some(ph) = &s.photos {
        ph.came();
    }
}

fn here(e: UploadError) -> Trouble {
    Trouble::Here(match e {
        UploadError::Full => std::io::ErrorKind::StorageFull.into(),
        e => std::io::Error::other(e),
    })
}

/// A file of the library as it is now.
fn found(path: &std::path::Path, file: &str) -> Option<Found> {
    let md = std::fs::metadata(path).ok()?;
    let modified = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    Some(Found { file: file.into(), bytes: md.len() as i64, modified: modified.map_or(0, |d| d.as_secs() as i64) })
}

/// The files of the library that belong to its copy.
async fn list(ph: &Arc<Photos>, s: &Settings) -> Result<Vec<Found>, Trouble> {
    let (root, s) = (ph.root().to_path_buf(), s.clone());
    let all = tokio::task::spawn_blocking(move || library::files(&root, &|f| s.is_copied(f)));
    all.await.expect("looking through a folder ends").map_err(|e| Trouble::Library(e.to_string()))
}

/// The answer of `GET …/files`.
fn listed(v: &Value) -> Vec<Found> {
    let all = v["files"].as_array().into_iter().flatten();
    all.filter_map(|f| Some(Found { file: f[0].as_str()?.into(), bytes: f[1].as_i64()?, modified: f[2].as_i64()? }))
        .collect()
}

fn refused(v: &Value) -> Vec<Refused> {
    serde_json::from_value(v["refused"].clone()).unwrap_or_default()
}

/// Keep the copy like the library, for as long as the service runs.
pub async fn run(s: Arc<Service>) {
    let c = &s.copier;
    loop {
        c.hurry.store(false, Ordering::SeqCst);
        let wait = match s.round().await {
            Ok(End::Again) => Duration::from_secs(1),
            Ok(End::Off) => {
                s.state(State::Off);
                CHECK
            }
            Ok(End::Done) => {
                let now = c.status();
                s.state(if now.question.is_some() { State::Waiting } else { State::Done });
                if now.problems.is_empty() { CHECK } else { AGAIN }
            }
            Ok(End::Asks(q)) => {
                s.tell(|t| t.question = Some(q));
                s.state(State::Waiting);
                CHECK
            }
            Err(Trouble::Away(why)) => {
                tracing::debug!("{why}");
                s.state(State::Away);
                LOOK
            }
            Err(e) => {
                tracing::warn!("copying to the player: {e}");
                let (code, message) = e.told();
                s.tell(|t| {
                    (t.state, t.file, t.sent) = (State::Failed, None, 0);
                    t.error = Some(Fault { code: code.into(), message });
                });
                AGAIN
            }
        };
        // Something new, or time to look again.
        let _ = tokio::time::timeout(wait, c.wake.notified()).await;
        let until = Instant::now() + SETTLE;
        while !c.hurry.load(Ordering::SeqCst) {
            if tokio::time::timeout_at(until, c.wake.notified()).await.is_err() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests;
