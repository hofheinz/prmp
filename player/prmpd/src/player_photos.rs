//! Slideshows on the TV: the photos of an album or a folder
//! ([`crate::photos`]), drawn on the black screen in the display's own
//! resolution. A video, a channel or a web page ends for them, as for
//! anything else to look at; music and the radio go on. Starting a video
//! closes them.
//!
//! While photos are shown, left and right go to the photo before and after,
//! OK stops at one and goes on, up and down show and hide its date and
//! place, and Back closes. The other keys do what they always do.
//!
//! One task ([`Player::photos_run`]) shows them. It reads the next photo
//! while one is on the TV, so that it is there in time, and lets one pass
//! into the other ([`crate::display::Display::fade`]).

use super::layer_ctl::Message;
use super::page_ctl::WATCH;
use super::*;
use crate::photos::{Photos, Slide, Slides, Source};
use prmp_display::Picture;
use prmp_info::Lang;
use prmp_photos::picture::{Fit, View};

/// One photo passes into the next in this time, and faster if a key asked
/// for it.
const FADE: Duration = Duration::from_millis(1200);
const FADE_KEY: Duration = Duration::from_millis(350);
/// Stopped at a photo for this long, the show closes: it would keep the TV
/// from being switched off as idle.
const STOPPED: Duration = Duration::from_secs(60 * 60);
/// Without a black screen for this long (a TV that does not come on) it
/// closes.
const PATIENCE: Duration = Duration::from_secs(45);

/// The slideshow on the TV.
pub struct Shown {
    source: Source,
    slides: Arc<Slides>,
    /// The places in `slides` in the order they are shown.
    order: Vec<usize>,
    at: usize,
    shuffle: bool,
    paused: Option<Instant>,
    /// The photo's date and place are shown.
    details: bool,
    /// A key or an app chose this photo.
    chosen: bool,
}

/// What to change about the show that is on, or to show from the start.
#[derive(Debug, Default)]
pub struct Change {
    pub index: Option<usize>,
    pub file: Option<String>,
    pub step: Option<i64>,
    pub paused: Option<bool>,
    pub shuffle: Option<bool>,
}

/// A key of the remote (by CEC code) for the photos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PhotoKey {
    Step(i64),
    Pause,
    Details,
    Close,
}

fn photo_key(code: u8) -> Option<PhotoKey> {
    Some(match code {
        key::LEFT => PhotoKey::Step(-1),
        key::RIGHT => PhotoKey::Step(1),
        key::SELECT => PhotoKey::Pause,
        key::UP | key::DOWN => PhotoKey::Details,
        key::EXIT => PhotoKey::Close,
        _ => return None,
    })
}

/// The places `0..n`, mixed up, `first` first.
fn mixed(n: usize, first: Option<usize>) -> Vec<usize> {
    let mut v: Vec<u64> = (0..n as u64).filter(|i| Some(*i as usize) != first).collect();
    super::shuffle(&mut v);
    first.into_iter().chain(v.into_iter().map(|i| i as usize)).collect()
}

impl Shown {
    fn new(source: Source, slides: Slides, shuffle: bool) -> Shown {
        let n = slides.slides.len();
        let order = if shuffle { mixed(n, None) } else { (0..n).collect() };
        Shown { source, slides: Arc::new(slides), order, at: 0, shuffle, paused: None, details: false, chosen: true }
    }

    fn slide(&self) -> Option<&Slide> {
        self.slides.slides.get(*self.order.get(self.at)?)
    }

    /// The one after it, round and round; `None` with a single photo.
    fn following(&self) -> Option<&Slide> {
        let n = self.order.len();
        (n > 1).then(|| &self.slides.slides[self.order[(self.at + 1) % n]])
    }

    fn step(&mut self, by: i64) {
        let n = self.order.len() as i64;
        if n > 0 {
            self.at = (self.at as i64 + by).rem_euclid(n) as usize;
        }
    }

    /// Go to the photo at `index` of the album or folder, or the nearest
    /// after it that is there.
    fn go(&mut self, index: usize) {
        let i = self.slides.slides.partition_point(|s| s.index < index).min(self.slides.slides.len().saturating_sub(1));
        self.at = self.order.iter().position(|o| *o == i).unwrap_or(0);
    }

    fn set_shuffle(&mut self, on: bool) {
        if on != self.shuffle {
            let now = self.order.get(self.at).copied();
            let n = self.slides.slides.len();
            (self.order, self.at) = if on { (mixed(n, now), 0) } else { ((0..n).collect(), now.unwrap_or(0)) };
            self.shuffle = on;
        }
    }

    /// Do what is asked for; false: there is no such photo in it.
    fn change(&mut self, c: &Change) -> bool {
        if let Some(on) = c.shuffle {
            self.set_shuffle(on);
        }
        if let Some(f) = &c.file {
            let Some(s) = self.slides.slides.iter().find(|s| s.photo.file == *f) else { return false };
            self.go(s.index);
        } else if let Some(i) = c.index {
            if i >= self.slides.count.max(1) {
                return false;
            }
            self.go(i);
        }
        if let Some(by) = c.step {
            self.step(by);
        }
        if c.file.is_some() || c.index.is_some() || c.step.is_some() {
            self.chosen = true;
        }
        if let Some(p) = c.paused
            && p != self.paused.is_some()
        {
            self.paused = p.then(Instant::now);
        }
        true
    }

    /// The album or folder has changed: the same photo of what is in it
    /// now, or the one in its place.
    fn renew(&mut self, slides: Slides) {
        let (now, place) = match self.slide() {
            Some(s) => (s.photo.file.clone(), s.index),
            None => (String::new(), 0),
        };
        let same = slides.slides.iter().filter(|s| s.photo.file == now).min_by_key(|s| s.index.abs_diff(place));
        let place = same.map_or(place, |s| s.index);
        let n = slides.slides.len();
        self.slides = Arc::new(slides);
        if self.shuffle {
            let i = self.slides.slides.partition_point(|s| s.index < place).min(n.saturating_sub(1));
            (self.order, self.at) = (mixed(n, (n > 0).then_some(i)), 0);
        } else {
            self.order = (0..n).collect();
            self.go(place);
        }
    }
}

/// The pixels of a photo as it is to be on the screen.
#[derive(Clone, PartialEq)]
struct Want {
    file: String,
    fingerprint: String,
    view: View,
    size: (u32, u32),
}

impl Want {
    fn of(s: &Slide, size: (u32, u32)) -> Want {
        Want { file: s.photo.file.clone(), fingerprint: s.photo.fingerprint.clone(), view: s.view, size }
    }

    /// Read it, as large as the screen; takes some tenths of a second.
    fn read(&self, ph: &Photos) -> prmp_photos::Result<Arc<Vec<u8>>> {
        let (w, h) = self.size;
        Ok(Arc::new(ph.picture(&self.file, &self.view, Fit::Enlarged(w, h))?.on_screen(w, h)))
    }
}

/// A photo being read.
type Reading = tokio::task::JoinHandle<prmp_photos::Result<Arc<Vec<u8>>>>;

/// What is written on a photo.
#[derive(Clone, PartialEq, Default)]
struct Words {
    caption: String,
    details: String,
    message: Option<Message>,
}

/// The photo with the words on it.
fn written(pixels: &Arc<Vec<u8>>, (width, height): (u32, u32), words: &Words) -> Picture {
    let m = words.message.as_ref().map(|m| (m.label.as_str(), m.text.as_str(), m.level));
    let pixels = match prmp_info::view::photo::words(width, height, &words.caption, &words.details, m) {
        None => pixels.clone(),
        Some(strip) => {
            let mut out = pixels.to_vec();
            let from = out.len().saturating_sub(strip.data().len());
            for (o, p) in out[from..].as_chunks_mut::<4>().0.iter_mut().zip(strip.data().as_chunks::<4>().0) {
                // The strip's colours are multiplied by its opacity already.
                let under = 255 - p[3] as u16;
                for (o, p) in o.iter_mut().zip([p[2], p[1], p[0]]) {
                    *o = (p as u16 + *o as u16 * under / 255).min(255) as u8;
                }
            }
            Arc::new(out)
        }
    };
    Picture { width, height, scale: 1, pixels }
}

/// "12 July 2026, 12:39 · 3 / 48 · IMG_2031.jpg".
fn details(s: &Slide, count: usize, lang: Lang) -> String {
    // The camera's clock: as if it were UTC.
    let when = prmp_info::text::parse_iso(&format!("{}Z", s.photo.taken), |_| 0).map(|t| {
        let t = prmp_info::text::stamp(t, 0);
        format!("{} {}, {}", lang.date(&t), t.year, lang.time(&t))
    });
    let place = format!("{} / {count}", s.index + 1);
    [when, Some(place), Some(s.photo.name().to_string())].into_iter().flatten().collect::<Vec<_>>().join("  ·  ")
}

/// What the task does next, as it finds it.
struct Now {
    slide: Slide,
    next: Option<Slide>,
    count: usize,
    paused: Option<Instant>,
    details: bool,
    chosen: bool,
    message: Option<Message>,
}

/// What is on the TV.
struct OnTv {
    want: Want,
    pixels: Arc<Vec<u8>>,
    words: Words,
    picture: Picture,
    since: Instant,
}

impl Player {
    /// The photos, if they are switched on.
    pub fn photos(&self) -> Result<Arc<Photos>, Off> {
        self.photos.clone().ok_or(Off(Part::Photos))
    }

    /// A phone uploaded a photo: the apps are told, once for all that come
    /// one after the other.
    pub fn photo_came(self: &Arc<Self>) {
        let Some(ph) = self.photos.clone() else { return };
        if ph.news.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        let me = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(2)).await;
            ph.news.store(false, std::sync::atomic::Ordering::SeqCst);
            me.emit(json!({"type": "photos", "what": "library"}));
            ph.tell();
        });
    }

    /// The slideshow on the TV, for the status, or null.
    pub(super) fn photos_shown(&self) -> Value {
        self.layer_with(|s: &mut Shown, _| {
            let of = |a: Option<&String>| a.cloned();
            let (album, folder) = match &s.source {
                Source::Album(a) => (of(Some(a)), None),
                Source::Folder(f) => (None, of(Some(f))),
            };
            json!({"title": s.slides.title, "album": album, "folder": folder, "index": s.slide().map(|s| s.index),
                   "count": s.slides.count, "paused": s.paused.is_some(), "shuffle": s.shuffle,
                   "photo": s.slide().map(|s| s.json())})
        })
        .unwrap_or_default()
    }

    /// Show an album or a folder, waking the TV if need be, or change the
    /// show that is on (`source` `None`; with none on, what was shown last
    /// is shown). `force`: also if the TV shows another source.
    pub async fn photos_show(
        self: &Arc<Self>,
        source: Option<Source>,
        change: Change,
        force: bool,
    ) -> Result<(), PlayerError> {
        let ph = self.photos()?;
        if source.is_none()
            && let Some(done) = self.layer_with(|s: &mut Shown, c| {
                c.touched = Instant::now();
                s.change(&change)
            })
        {
            self.layer_poke();
            self.emit_status();
            return if done { Ok(()) } else { Err(PlayerError::NoSuchItem) };
        }
        if !self.display.draws() {
            return Err(PlayerError::BadRequest(
                "photos are shown on the black screen, which is switched off ([display] black_screen = false)".into(),
            ));
        }
        let p = ph.clone();
        let found = tokio::task::spawn_blocking(move || {
            let source = source.unwrap_or_else(|| p.usual());
            p.slides(&source).map(|s| (source, s))
        });
        let (source, slides) = match found.await.map_err(|e| PlayerError::BadRequest(e.to_string()))? {
            Ok(f) => f,
            Err(prmp_photos::Error::NotFound) => return Err(PlayerError::NoSuchItem),
            Err(e) => return Err(PlayerError::BadRequest(e.to_string())),
        };
        if slides.slides.is_empty() {
            return Err(PlayerError::BadRequest("there are no photos in it".into()));
        }
        let shuffle = change.shuffle.unwrap_or(ph.settings().shuffle);
        let mut show = Shown::new(source.clone(), slides, false);
        let first = change.file.is_some() || change.index.is_some();
        if !show.change(&Change { shuffle: None, ..change }) {
            return Err(PlayerError::NoSuchItem);
        }
        // From the photo chosen on; without one, any is the first.
        if shuffle {
            show.set_shuffle(true);
            if !first {
                show.order = mixed(show.order.len(), None);
            }
        }
        if !self.photos_room(force).await? {
            return Ok(());
        }
        tracing::info!("photos: \"{}\", {} of them", show.slides.title, show.order.len());
        ph.shown(&source);
        if let Some(id) = self.layer_open(show) {
            tokio::spawn(self.clone().photos_run(id, ph));
        }
        Ok(())
    }

    /// The TV on and showing the player, and nothing else on it. False:
    /// something newer was asked for meanwhile.
    async fn photos_room(&self, force: bool) -> Result<bool, PlayerError> {
        let Some(_op) = self.turn(self.wish()).await else { return Ok(false) };
        let wish = self.last_wish();
        if !self.on_screen() {
            self.prepare_tv(force).await?;
        }
        let video = match self.videos.clone() {
            Some(v) => self.video_end(&v).await,
            None => false,
        };
        if video || self.web_end().await {
            self.display_back().await;
            self.after_video();
        }
        let power = self.power.clone();
        let _ = tokio::task::spawn_blocking(move || power.playback_started()).await;
        Ok(!wish.passed())
    }

    /// Show an album (`None`: what was shown last), or close it if it is
    /// the one shown.
    pub async fn photos_toggle(self: &Arc<Self>, source: Option<Source>) -> Result<(), PlayerError> {
        let on = self.layer_with(|s: &mut Shown, _| s.source.clone());
        if on.is_some_and(|on| source.as_ref().is_none_or(|s| *s == on)) {
            self.layer_close();
            return Ok(());
        }
        self.photos_show(source, Change::default(), true).await
    }

    /// Whether a remote key (by CEC code) is for the photos shown.
    pub(super) fn photos_take(&self, code: u8) -> bool {
        photo_key(code).is_some()
    }

    /// One of their keys, by CEC code.
    pub(super) fn photos_remote(&self, code: u8) {
        let Some(k) = photo_key(code) else { return };
        if k == PhotoKey::Close {
            return self.layer_close();
        }
        let paused = self.layer_with(|s: &mut Shown, c| {
            c.touched = Instant::now();
            match k {
                PhotoKey::Step(by) => {
                    s.change(&Change { step: Some(by), ..Default::default() });
                }
                PhotoKey::Details => s.details = !s.details,
                _ => {
                    s.paused = s.paused.is_none().then(Instant::now);
                    return Some(s.paused.is_some());
                }
            }
            None
        });
        if let Some(Some(paused)) = paused {
            let w = self.lang().words();
            self.page_message(w.photos, if paused { w.paused } else { w.goes_on }, None, 1500);
        }
        self.layer_poke();
        self.emit_status();
    }

    fn photos_now(&self, id: u64) -> Option<Now> {
        self.layer_of(id, |s: &mut Shown, c| {
            Some(Now {
                slide: s.slide()?.clone(),
                next: s.following().cloned(),
                count: s.slides.count,
                paused: s.paused,
                details: s.details,
                chosen: s.chosen,
                message: c.message(),
            })
        })
        .flatten()
    }

    /// Go on to the next photo, unless `want` is not the one shown any more.
    fn photos_next(&self, id: u64, file: &str) {
        let went = self.layer_of(id, |s: &mut Shown, _| {
            let same = s.slide().is_some_and(|s| s.photo.file == file);
            if same {
                s.step(1);
                s.chosen = false;
            }
            same
        });
        if went == Some(true) {
            self.emit_status();
        }
    }

    /// The size of the black screen; `None`: it is not there now.
    async fn photos_screen(&self) -> Option<(u32, u32)> {
        let d = self.display.clone();
        let size = move || {
            d.size(true).or_else(|| {
                // Not there yet: the TV has only just come on.
                d.refresh();
                d.size(true)
            })
        };
        tokio::task::spawn_blocking(size).await.ok()?
    }

    /// Show the photos until they are closed.
    async fn photos_run(self: Arc<Self>, id: u64, ph: Arc<Photos>) {
        // The task of what was closed just before cleans up first.
        let _one = self.layers.running.lock().await;
        let mut changes = ph.changes();
        let mut tv: Option<OnTv> = None;
        let mut ahead: Option<(Want, Reading)> = None;
        let (mut lost, mut failed) = (None::<Instant>, 0usize);
        let mut tick = Instant::now();
        while let Some(now) = self.photos_now(id) {
            if self.active_video().is_some()
                || self.web_session().is_some()
                || now.paused.is_some_and(|p| p.elapsed() > STOPPED)
            {
                break;
            }
            let Some(size) = self.photos_screen().await else {
                if lost.get_or_insert_with(Instant::now).elapsed() > PATIENCE {
                    tracing::info!("photos: there is no picture to show them on");
                    break;
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
                continue;
            };
            lost = None;
            let set = ph.settings();
            let words = Words {
                caption: if set.captions { now.slide.caption.clone() } else { String::new() },
                details: if now.details { details(&now.slide, now.count, self.info_lang()) } else { String::new() },
                message: now.message.clone(),
            };
            let want = Want::of(&now.slide, size);
            if tv.as_ref().is_none_or(|t| t.want != want) {
                // Another photo: read before, if it is the one after the last.
                let read = match ahead.take() {
                    Some((w, h)) if w == want => h,
                    _ => {
                        let (w, p) = (want.clone(), ph.clone());
                        tokio::task::spawn_blocking(move || w.read(&p))
                    }
                };
                let read = read.await.map_err(|e| e.to_string()).and_then(|r| r.map_err(|e| e.to_string()));
                let pixels = match read {
                    Ok(p) => p,
                    Err(e) => {
                        tracing::warn!("photos: {}: {e}", want.file);
                        failed += 1;
                        if failed >= now.count.min(20) {
                            self.emit(json!({"type": "error", "code": "photo_error",
                                             "message": format!("{}: {e}", want.file)}));
                            break;
                        }
                        self.photos_next(id, &want.file);
                        continue;
                    }
                };
                failed = 0;
                let me = self.clone();
                let (before, w, words2, p2) = (tv.take(), want.clone(), words.clone(), pixels.clone());
                let time = if now.chosen { FADE_KEY } else { FADE };
                let shown = tokio::task::spawn_blocking(move || {
                    let to = written(&p2, w.size, &words2);
                    // Someone went on, or closed it: no need to watch.
                    let still = || me.photos_now(id).is_some_and(|n| n.slide.photo.file == w.file);
                    if !still() {
                        return (true, to);
                    }
                    let from = before.map(|b| b.picture).filter(|b| (b.width, b.height) == w.size);
                    let done = match from.filter(|_| set.fade) {
                        Some(from) => me.display.fade(&from, to.clone(), time, still),
                        None => me.display.show(to.clone()),
                    };
                    (done, to)
                });
                let Ok((true, picture)) = shown.await else {
                    // The display went away: look for it again.
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    continue;
                };
                tv = Some(OnTv { want, pixels, words, picture, since: Instant::now() });
                ahead = now.next.map(|n| {
                    let (w, p) = (Want::of(&n, size), ph.clone());
                    (w.clone(), tokio::task::spawn_blocking(move || w.read(&p)))
                });
            } else if let Some(t) = tv.as_mut().filter(|t| t.words != words) {
                let (d, p, w) = (self.display.clone(), t.pixels.clone(), words.clone());
                let shown = tokio::task::spawn_blocking(move || {
                    let to = written(&p, size, &w);
                    d.show(to.clone()).then_some(to)
                });
                match shown.await {
                    Ok(Some(to)) => (t.words, t.picture) = (words, to),
                    _ => tv = None,
                }
            }
            let Some(t) = &tv else { continue };
            let due = (now.paused.is_none() && now.count > 1)
                .then(|| (t.since + Duration::from_secs(set.seconds as u64)).saturating_duration_since(Instant::now()));
            let mut wait = due.unwrap_or(WATCH).min(WATCH);
            if let Some(m) = &now.message {
                wait = wait.min(m.until.saturating_duration_since(Instant::now()));
            }
            let file = t.want.file.clone();
            tokio::select! {
                _ = self.layers.poke.notified() => continue,
                _ = changes.changed() => {
                    changes.borrow_and_update();
                    if !self.photos_renew(id, &ph).await {
                        break;
                    }
                    continue;
                }
                _ = tokio::time::sleep(wait) => {}
            }
            if due.is_some_and(|d| d <= wait) {
                self.photos_next(id, &file);
                // The next may be the very same photo.
                if let Some(t) = tv.as_mut() {
                    t.since = Instant::now();
                }
            }
            if tick.elapsed() >= WATCH {
                tick = Instant::now();
                // Its picture went with a TV that was off for a moment.
                if !self.display.shows_picture() {
                    tv = None;
                }
                self.power.keep_awake();
            }
        }
        self.layer_end(id);
        let d = self.display.clone();
        let _ = tokio::task::spawn_blocking(move || d.clear()).await;
    }

    /// Albums or photos have changed: the show goes on with what there is
    /// now. False: nothing is left of it.
    async fn photos_renew(&self, id: u64, ph: &Arc<Photos>) -> bool {
        let Some(source) = self.layer_of(id, |s: &mut Shown, _| s.source.clone()) else { return false };
        let p = ph.clone();
        let slides = tokio::task::spawn_blocking(move || p.slides(&source)).await;
        let Ok(Ok(slides)) = slides else { return false };
        if slides.slides.is_empty() {
            return false;
        }
        let changed = self.layer_of(id, |s: &mut Shown, _| {
            let other = *s.slides != slides;
            if other {
                s.renew(slides);
            }
            other
        });
        if changed == Some(true) {
            self.emit_status();
        }
        changed.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prmp_photos::album::State;
    use prmp_photos::library::Photo;

    fn slides(files: &[(usize, &str)], count: usize) -> Slides {
        let slide = |&(index, file): &(usize, &str)| Slide {
            index,
            photo: Photo {
                file: file.into(),
                width: 40,
                height: 30,
                taken: "2026-07-12T09:05:10".into(),
                modified: 0,
                fingerprint: file.into(),
            },
            view: View::default(),
            caption: String::new(),
            state: State::Ok,
        };
        Slides { title: "Trip".into(), slides: files.iter().map(slide).collect(), count }
    }

    fn at(s: &Shown) -> &str {
        &s.slide().unwrap().photo.file
    }

    #[test]
    fn going_through_an_album() {
        // The photo at 2 is missing.
        let all = slides(&[(0, "a"), (1, "b"), (3, "d"), (4, "e")], 5);
        let mut s = Shown::new(Source::Album("trip".into()), all, false);
        let go = |s: &mut Shown, c: Change| s.change(&c);
        let step = |n| Change { step: Some(n), ..Default::default() };
        assert_eq!((at(&s), s.following().unwrap().photo.file.as_str()), ("a", "b"));
        assert!(go(&mut s, step(-1)));
        assert_eq!((at(&s), s.following().unwrap().photo.file.as_str()), ("e", "a"));
        assert!(go(&mut s, Change { index: Some(2), ..Default::default() }));
        assert_eq!(at(&s), "d");
        assert!(!go(&mut s, Change { index: Some(5), ..Default::default() }));
        assert!(!go(&mut s, Change { file: Some("c".into()), ..Default::default() }));
        assert!(go(&mut s, Change { file: Some("b".into()), paused: Some(true), ..Default::default() }));
        assert!(at(&s) == "b" && s.paused.is_some());
        // Mixed up: goes on from the photo shown, and has every one once.
        assert!(go(&mut s, Change { shuffle: Some(true), ..Default::default() }));
        assert_eq!((at(&s), s.at), ("b", 0));
        let mut seen: Vec<String> = (0..4)
            .map(|_| {
                let f = at(&s).to_string();
                s.step(1);
                f
            })
            .collect();
        seen.sort();
        assert_eq!((seen.join(""), at(&s)), ("abde".to_string(), "b"));
        assert!(go(&mut s, Change { shuffle: Some(false), ..Default::default() }));
        assert_eq!((at(&s), s.following().unwrap().photo.file.as_str()), ("b", "d"));

        // It changes under the show: moved, then taken out.
        s.renew(slides(&[(0, "e"), (1, "d"), (2, "b")], 3));
        assert_eq!((at(&s), s.following().unwrap().photo.file.as_str()), ("b", "e"));
        s.renew(slides(&[(0, "e"), (1, "d")], 2));
        assert_eq!(at(&s), "d");
        s.renew(slides(&[(0, "e")], 1));
        assert!(at(&s) == "e" && s.following().is_none());
    }

    #[test]
    fn words_on_a_photo() {
        let all = slides(&[(2, "Trip/IMG_1.jpg")], 48);
        assert_eq!(details(&all.slides[0], 48, Lang::En), "12 July 2026, 9:05  ·  3 / 48  ·  IMG_1.jpg");
        assert_eq!(details(&all.slides[0], 48, Lang::De), "12. Juli 2026, 9:05  ·  3 / 48  ·  IMG_1.jpg");
        let size = (640, 360);
        let grey = Arc::new(vec![100u8; 640 * 360 * 4]);
        assert!(Arc::ptr_eq(&written(&grey, size, &Words::default()).pixels, &grey));
        let p = written(&grey, size, &Words { caption: "At the sea".into(), ..Default::default() });
        let (top, low) = p.pixels.split_at(640 * 4 * 240);
        assert!(top.iter().all(|v| *v == 100), "above the words nothing changes");
        let brightest = low.iter().max().unwrap();
        assert!(*brightest > 230 && low[low.len() - 4] < 50, "bright letters on a darker ground");
    }

    #[test]
    fn keys() {
        assert_eq!(photo_key(key::RIGHT), Some(PhotoKey::Step(1)));
        assert_eq!(photo_key(key::SELECT), Some(PhotoKey::Pause));
        assert_eq!((photo_key(key::PLAY), photo_key(key::CHANNEL_UP)), (None, None));
    }
}
