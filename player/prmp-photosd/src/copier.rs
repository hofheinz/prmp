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
//!
//! Before it copies anything it fetches what phones have left on the player
//! for this library ([`Service::empty_inbox`]), and takes over what was
//! changed there about its albums ([`Service::take_albums`]); every two
//! minutes it looks whether there is something.

use crate::home::{Home, Settings};
use crate::plan::{Plan, is_many, plan, same};
use crate::remote::{Remote, Trouble, encoded};
use crate::service::Service;
use axum::http::Method;
use prmp_photos::album::{Elsewhere, Merged};
use prmp_photos::library::{self, Found, within};
use prmp_serve::db::Db;
use prmp_serve::files::{self, Keep};
use prmp_serve::photos::copies::{ALBUMS, Arrived, Changed, Changes, Refused, Seen, Settled};
use prmp_serve::photos::{About, Photos, UploadError};
use prmp_serve::system;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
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
/// So often the player is asked whether a phone has left something there.
const INBOX: Duration = Duration::from_secs(120);
/// So many files of the inbox are fetched before the player hears of it.
const MAIL: usize = 25;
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
    /// Photos that a phone left on the player come into the library.
    Receiving,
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
    /// Albums of which there are two versions now.
    pub both: Vec<Both>,
}

/// An album that was changed here and on the player: both versions are kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Both {
    /// What it is called here.
    pub title: String,
    /// What the album is called that is the other version.
    pub other: String,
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

/// A file that a phone left on the player for this library.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Mail {
    /// Where it is there: `Phone/2026-07/a.jpg`.
    file: String,
    bytes: u64,
    modified: i64,
    fingerprint: String,
}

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
    /// Files of the inbox something was not possible with: no reason to look
    /// at it again so soon.
    stuck: Mutex<HashSet<Mail>>,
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
            stuck: Mutex::default(),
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
                let file = album_file(id);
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
            // Not without what was changed there.
            if self.copier.there.lock().unwrap().is_some() && !list(&ph, &s).await?.is_empty() {
                let albums = changed_there(&mut r, &place).await?;
                self.take_albums(&mut r, &ph, &place, &s, albums, &mut vec![]).await?;
            }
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
        // What becomes of an album that was changed there is not to be seen
        // from the files.
        let albums = changed_there(&mut r, &place).await?;
        let open: HashSet<String> = albums.iter().map(|a| album_file(&a.album)).collect();
        let kept_here = |f: &Found| s.here_only.iter().any(|h| within(&f.file, h));
        let there: Vec<Found> = there.into_iter().filter(|f| !kept_here(f) && !open.contains(&f.file)).collect();
        let is_empty = here.is_empty();
        let here: Vec<Found> = here.into_iter().filter(|f| !open.contains(&f.file)).collect();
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
        // (While it is asked what is to become of the library, what seems to
        // be deleted may not be.)
        if question.is_none() && self.empty_inbox(&mut r, &ph, &place, &s, &mut problems).await? {
            return Ok(End::Again);
        }
        // (An empty library is one that is not there, perhaps.)
        if question.is_none() && !is_empty && self.take_albums(&mut r, &ph, &place, &s, albums, &mut problems).await? {
            return Ok(End::Again);
        }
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
        let mut looked = Instant::now();
        while !files.is_empty() {
            if self.is_old(began) {
                return Ok(false);
            }
            // The first copy of a library may take hours.
            if looked.elapsed() > INBOX {
                looked = Instant::now();
                if self.has_mail().await {
                    return Ok(false);
                }
            }
            let wanted: HashSet<String> = self.copier.wanted.lock().unwrap().iter().cloned().collect();
            let next = files.iter().position(|f| wanted.contains(&f.file)).unwrap_or(0);
            let f = files.remove(next).expect("there is one");
            self.tell(|t| (t.file, t.sent) = (Some(f.file.clone()), 0));
            match self.send_one(r, ph, place, s, &f).await {
                Ok(sent) => {
                    failed = 0;
                    if let Some(t) = self.copier.there.lock().unwrap().as_mut() {
                        t.insert(sent.file, (sent.bytes, sent.modified));
                    }
                }
                Err(e @ (Trouble::Away(_) | Trouble::Stranger)) => return Err(e),
                Err(e) if e.is_full() || e.is_rejection() => return Err(e),
                // Changed there since both were compared.
                Err(Trouble::Refused { code, .. }) if code == "album_changed" => return Ok(false),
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

    /// Send a file, and once more if it changed meanwhile, as an album does
    /// that is being arranged. What was sent.
    async fn send_one(
        &self,
        r: &mut Remote,
        ph: &Photos,
        place: &str,
        s: &Settings,
        f: &Found,
    ) -> Result<Found, Trouble> {
        let path = ph.root().join(&f.file);
        let url = format!("{place}/file");
        let mut refused: Option<(String, Trouble)> = None;
        loop {
            let f = found(&path, &f.file).ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))?;
            let sha256 = {
                let path = path.clone();
                tokio::task::spawn_blocking(move || system::sha256_of(&path)).await.expect("reading a file ends")?
            };
            let again = match refused.take() {
                Some((before, why)) if before == sha256 => return Err(why),
                before => before.is_some(),
            };
            let modified = f.modified.to_string();
            let about = [("id", s.id.as_str()), ("file", &f.file), ("sha256", &sha256), ("modified", &modified)];
            let sent = Arc::new(AtomicU64::new(0));
            let done = {
                let mut sending = std::pin::pin!(r.send(&url, &about, &path, f.bytes as u64, sent.clone()));
                loop {
                    match tokio::time::timeout(TELL, &mut sending).await {
                        Ok(done) => break done,
                        Err(_) => self.tell(|t| t.sent = sent.load(Ordering::Relaxed)),
                    }
                }
            };
            match done {
                Err(e @ Trouble::Refused { .. }) if !again => refused = Some((sha256, e)),
                done => return done.map(|()| f),
            }
        }
    }

    // ---- the inbox ----

    /// Take what phones have left on the player into the library, and let the
    /// player know what became of it: whether anything was done.
    async fn empty_inbox(
        &self,
        r: &mut Remote,
        ph: &Arc<Photos>,
        place: &str,
        s: &Settings,
        problems: &mut Vec<Refused>,
    ) -> Result<bool, Trouble> {
        let all = if ph.takes_uploads() { waiting(r, place).await? } else { vec![] };
        self.copier.stuck.lock().unwrap().clear();
        if !all.is_empty() {
            // Where a photo was moved just now, not that it is gone. (What is
            // known is told after it.)
            ph.scan();
        }
        let (mut files, mut bytes) = (all.len(), all.iter().map(|m| m.bytes as i64).sum::<i64>());
        let (mut done, mut fetched) = (false, 0);
        for part in all.chunks(MAIL) {
            if self.copier.changed.load(Ordering::SeqCst) {
                return Ok(true);
            }
            let prints = part.iter().map(|m| m.fingerprint.clone()).collect();
            let known = {
                let ph = ph.clone();
                tokio::task::spawn_blocking(move || ph.known(prints)).await.expect("asking a database ends")
            };
            let known = known.map_err(|e| Trouble::Library(e.to_string()))?;
            let known: HashMap<String, Option<String>> = known.into_iter().map(|k| (k.fingerprint, k.file)).collect();
            let mut result = Settled { id: s.id.clone(), ..Settled::default() };
            for m in part {
                let file = match known.get(&m.fingerprint) {
                    Some(Some(file)) => file.clone(),
                    // It came once, and was deleted since.
                    Some(None) => {
                        result.remove.push(m.file.clone());
                        continue;
                    }
                    None => {
                        self.tell(|t| {
                            (t.state, t.files, t.bytes) = (State::Receiving, files, bytes);
                            (t.file, t.sent) = (Some(m.file.clone()), 0);
                        });
                        match self.receive(r, ph, place, m).await {
                            Ok(file) => {
                                fetched += 1;
                                file
                            }
                            Err(Trouble::Library(why)) => {
                                tracing::warn!("not taken into the library: {}: {why}", m.file);
                                self.stuck(m, why, problems);
                                continue;
                            }
                            Err(e) => return Err(e),
                        }
                    }
                };
                (files, bytes) = (files - 1, bytes - m.bytes as i64);
                let modified = found(&ph.root().join(&file), &file).map_or(m.modified, |f| f.modified);
                result.arrived.push(Arrived {
                    file: m.file.clone(),
                    to: s.is_copied(&file).then_some(file),
                    fingerprint: m.fingerprint.clone(),
                    modified,
                });
            }
            let sure = result.arrived.len() + result.remove.len();
            if sure > 0 {
                let no = refused(&r.json(Method::PUT, &format!("{place}/inbox"), Some(&result)).await?);
                done |= no.len() < sure;
                for no in no {
                    tracing::info!("still in the inbox: {}: {}", no.file, no.why);
                    // The copy is made right first, or it has just changed.
                    self.copier.stuck.lock().unwrap().extend(part.iter().find(|m| m.file == no.file).cloned());
                }
            }
        }
        if fetched > 0 {
            tracing::info!("{fetched} photos from phones are in the library now");
        }
        Ok(done)
    }

    fn stuck(&self, m: &Mail, why: String, problems: &mut Vec<Refused>) {
        self.copier.stuck.lock().unwrap().insert(m.clone());
        problems.push(Refused { file: m.file.clone(), why });
    }

    /// Fetch a file of the inbox and put it where new photos go: its place in
    /// the library. [`Trouble::Library`]: it cannot be there.
    async fn receive(&self, r: &mut Remote, ph: &Arc<Photos>, place: &str, m: &Mail) -> Result<String, Trouble> {
        let mut u = ph.upload(Some(m.bytes)).map_err(here)?;
        let mut got = 0;
        let piece = |data: &[u8]| {
            got += data.len() as u64;
            self.tell(|t| t.sent = got);
            u.write(data)
        };
        let all = r.fetch(&format!("{place}/inbox/file"), &[("file", &m.file)], piece).await?;
        if all != m.bytes {
            return Err(Trouble::Away("a file broke off".into()));
        }
        let (sender, name) = (m.file.split('/').next(), m.file.rsplit('/').next());
        let (sender, name) = (sender.unwrap_or_default().to_string(), name.unwrap_or_default().to_string());
        let about = About { name, taken: Some(system::local_time(m.modified)), ..About::default() };
        let ph = ph.clone();
        let placed = tokio::task::spawn_blocking(move || {
            let hash = u.sha256();
            ph.place(u, &hash, &sender, &about)
        });
        match placed.await.expect("writing a file ends") {
            Ok(p) => {
                ph_came(self);
                Ok(p.file)
            }
            Err(UploadError::Full) => Err(here(UploadError::Full)),
            Err(e) => Err(Trouble::Library(e.to_string())),
        }
    }

    /// Whether a phone has left something on the player since the last look,
    /// or changed an album there.
    async fn has_mail(&self) -> bool {
        let s = self.settings();
        let (Some(at), Some(_)) = (s.player, &self.photos) else { return false };
        let place = format!("/photos/libraries/{}", encoded(&s.name));
        let mut r = Remote::new(at);
        let there = waiting(&mut r, &place).await.unwrap_or_default();
        if there.iter().any(|m| !self.copier.stuck.lock().unwrap().contains(m)) {
            return true;
        }
        changed_there(&mut r, &place).await.is_ok_and(|a| !a.is_empty())
    }

    // ---- albums that were changed on the player ----

    /// Take over what became of this library's albums on the player, and let
    /// it know: whether anything was done.
    async fn take_albums(
        &self,
        r: &mut Remote,
        ph: &Arc<Photos>,
        place: &str,
        s: &Settings,
        albums: Vec<Changed>,
        problems: &mut Vec<Refused>,
    ) -> Result<bool, Trouble> {
        let mut done = false;
        for a in albums {
            let (p, b) = (ph.clone(), a.clone());
            let merged = tokio::task::spawn_blocking(move || {
                p.merge_album(&Elsewhere {
                    id: &b.album,
                    before: b.before.as_deref(),
                    now: b.now.as_deref(),
                    modified: SystemTime::UNIX_EPOCH + Duration::from_secs(b.modified.max(0) as u64),
                    device: &b.device,
                })
            });
            match merged.await.expect("writing a file ends") {
                Ok(Merged::Same) => {}
                Ok(Merged::Taken) => tracing::info!("the album {:?} is now as {} left it", a.album, a.device),
                Ok(Merged::Stays) => tracing::info!("the album {:?} was changed here: it stays", a.album),
                Ok(Merged::Both(b)) => {
                    tracing::info!("the album {:?} was changed here and on {}: both are kept", a.album, a.device);
                    let title = ph.album(&a.album).map_or(a.album.clone(), |a| a.title().to_string());
                    self.tell(|t| {
                        let other = b.title().to_string();
                        t.both.retain(|b| b.other != other);
                        t.both.push(Both { title, other });
                    });
                }
                Err(e) => {
                    tracing::warn!("the album {:?} cannot be taken over from the player: {e}", a.album);
                    problems.push(Refused { file: album_file(&a.album), why: e.to_string() });
                    continue;
                }
            }
            let seen = Seen { id: s.id.clone(), album: a.album, now: a.now };
            r.json(Method::PUT, &format!("{place}/albums"), Some(&seen)).await?;
            done = true;
        }
        Ok(done)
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

/// What phones have left on the player for this library.
async fn waiting(r: &mut Remote, place: &str) -> Result<Vec<Mail>, Trouble> {
    let v = match r.json(Method::GET, &format!("{place}/inbox"), None::<&()>).await {
        Ok(v) => v,
        // It takes no uploads, or is from before 1.4.
        Err(Trouble::Refused { status: 404, .. }) => return Ok(vec![]),
        Err(e) => return Err(e),
    };
    let one = |f: &Value| {
        let text = |i: usize| f[i].as_str().map(str::to_string);
        Some(Mail { file: text(0)?, bytes: f[1].as_u64()?, modified: f[2].as_i64()?, fingerprint: text(3)? })
    };
    Ok(v["files"].as_array().into_iter().flatten().filter_map(one).collect())
}

/// The library's albums that were changed on the player.
async fn changed_there(r: &mut Remote, place: &str) -> Result<Vec<Changed>, Trouble> {
    match r.json(Method::GET, &format!("{place}/albums"), None::<&()>).await {
        Ok(mut v) => {
            serde_json::from_value(v["albums"].take()).map_err(|e| Trouble::Here(std::io::Error::other(e.to_string())))
        }
        // It is from before 1.5: there they cannot be changed.
        Err(Trouble::Refused { status: 404, .. }) => Ok(vec![]),
        Err(e) => Err(e),
    }
}

/// The file of an album in the library.
fn album_file(id: &str) -> String {
    format!("{ALBUMS}/{id}.toml")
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
        let again = Instant::now() + wait;
        loop {
            // (When something is wrong or to be decided, the inbox waits, too.)
            let looks = c.status().state == State::Done;
            let next = if looks { again.min(Instant::now() + INBOX) } else { again };
            if tokio::time::timeout_at(next, c.wake.notified()).await.is_ok() || Instant::now() >= again {
                break;
            }
            if s.has_mail().await {
                c.hurry.store(true, Ordering::SeqCst);
                break;
            }
        }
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
