//! The illustrated TV guide on the TV (0.8.53, see [`crate::guide_page`]):
//! opened with a key assigned to it (`guide_page`), with the blue key from
//! the guide that is a list, or from the app; over the channel or video
//! playing or in place of the black screen ([`super::page_ctl`]).
//!
//! While it is shown the arrow, OK and Back keys are the guide's, as are
//! the channel keys, the colour keys, the Record key, fast forward and
//! rewind. The key that opened it closes it; volume and playback keys do
//! what they always do; other keys close it first. It closes by itself
//! [`IDLE`] after the last key, when the TV goes off, and when something
//! else is started.
//!
//! One task ([`Player::guide_page_run`]) draws it and fetches its pictures:
//! a page is shown at once, and its pictures as they arrive.

use super::guide_ctl::{GuideKey, guide_key};
use super::page_ctl::{Message, PATIENCE, Size, Surface, WATCH};
use super::*;
use crate::guide_images::GuideImages;
use crate::guide_page::{Contents, Outcome, Page, Version, Wanted};
use crate::screen_guide::Key;
use crate::tv_guide::{Guide, Programme};
use crate::video::card::Card;
use crate::video::mpv::MpvError;
use prmp_info::canvas::Canvas;
use prmp_info::view;
use std::collections::HashSet;
use tokio::task::JoinSet;

/// The guide closes this long after the last key.
const IDLE: Duration = Duration::from_secs(300);
/// How often to look whether the guide, the channels or the recordings
/// changed.
const REFRESH: Duration = Duration::from_secs(5);
/// So many pictures are fetched at a time.
const FETCH: usize = 4;
/// So many are kept, for leafing back (a page has about 30).
const KEEP: usize = 240;
/// A running recording is stopped by the second press within this time.
const ASK: Duration = Duration::from_secs(8);
/// A recording just begun is watched for failures this long.
const WATCH_RECORDING_S: u32 = 15;

/// The guide on the TV.
pub struct Open {
    page: Page,
    /// Counts openings: a drawing task from an earlier one ends.
    id: u64,
    /// The last key.
    touched: Instant,
    message: Option<Message>,
    /// Look for changes at once.
    stale: bool,
}

/// What a finished picture shows: the page, the programme chosen, its
/// details, and the message.
type Drawn = (Option<crate::guide_page::Chosen>, Option<crate::guide_page::Details>, Option<Message>);

/// Fetch a picture and scale it to its place. Blocking.
fn picture(images: &GuideImages, guide: &Arc<Guide>, small: bool, w: &Wanted) -> Option<Canvas> {
    let data = images.data(guide, &w.url, small).ok()?;
    let rgb = prmp_library::filling(&data, w.width, w.height)
        .map_err(|e| tracing::debug!("tv guide: the picture {}: {e}", w.url))
        .ok()?;
    let mut c = Canvas::from_rgb(&rgb, w.width, w.height)?;
    c.round_corners(5.0);
    Some(c)
}

impl Player {
    /// The guide's pictures come from here (set once at the start).
    pub fn set_guide_images(&self, images: Arc<GuideImages>) {
        let _ = self.guide_images.set(images);
    }

    /// Whether the illustrated guide is on the TV.
    pub fn guide_page_open(&self) -> bool {
        self.guide_page.lock().unwrap().is_some()
    }

    /// The recordings planned and running; `None`: recording is off.
    pub(super) fn guide_planned(&self) -> Option<Vec<crate::guide_common::Planned>> {
        let rec = self.videos.as_ref()?.recorder.as_ref()?;
        Some(crate::guide_common::planned(rec.list().unwrap_or_default()))
    }

    /// Tell the apps, and the guide on the TV, that recordings changed.
    pub fn recordings_changed(&self) {
        self.emit(json!({"type": "recordings"}));
        if let Some(o) = self.guide_page.lock().unwrap().as_mut() {
            o.stale = true;
        }
        self.guide_page_poke.notify_one();
    }

    fn guide_page_contents(&self) -> Result<Contents, PlayerError> {
        let (rows, guide) = self.guide_rows()?;
        Ok(Contents {
            rows,
            guide,
            playing: self.guide_target().map(|t| t.0),
            planned: self.guide_planned(),
            pictures: self.guide_images.get().is_some_and(|i| i.fetches()),
            lang: self.guide_lang(),
        })
    }

    /// Show the illustrated guide, waking the TV if need be: what is on now,
    /// or at `at`; with `channel`, or the one playing. What plays goes on.
    pub async fn guide_page_show(
        self: &Arc<Self>,
        channel: Option<i64>,
        at: Option<i64>,
        force: bool,
    ) -> Result<(), PlayerError> {
        let contents = self.guide_page_contents()?;
        if contents.rows.is_empty() {
            return Err(PlayerError::BadRequest("no channels".into()));
        }
        self.page_possible()?;
        if !self.on_screen() {
            let _op = self.op.lock().await;
            self.prepare_tv(force).await?;
        }
        if self.screen_guide_open() {
            self.screen_guide_close().await;
        }
        if self.teletext_open() {
            self.teletext_hide().await;
        }
        self.info_hide();
        // The black screen stays on, and is there if it was switched off.
        let power = self.power.clone();
        let _ = tokio::task::spawn_blocking(move || power.playback_started()).await;
        let page = Page::new(contents, channel, at, crate::tv_guide::now());
        let id = {
            let mut g = self.guide_page.lock().unwrap();
            // One open already: its task draws the new page.
            let (new, id) = match g.as_ref() {
                Some(o) => (false, o.id),
                None => (true, self.page_shows.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1),
            };
            *g = Some(Open { page, id, touched: Instant::now(), message: None, stale: false });
            new.then_some(id)
        };
        tracing::info!("illustrated TV guide on the TV");
        self.guide_menu(true);
        self.emit_status();
        match id {
            Some(id) => drop(tokio::spawn(self.clone().guide_page_run(id))),
            None => self.guide_page_poke.notify_one(),
        }
        Ok(())
    }

    /// Close it (if shown); the drawing task takes it off the picture.
    pub fn guide_page_hide(&self) {
        if self.guide_page.lock().unwrap().take().is_none() {
            return;
        }
        self.guide_page_poke.notify_one();
        self.guide_menu(false);
        self.idle_from_now();
        self.emit_status();
    }

    /// Show it, or close it if it is shown.
    pub async fn guide_page_toggle(self: &Arc<Self>) -> Result<(), PlayerError> {
        if self.guide_page_open() {
            self.guide_page_hide();
            return Ok(());
        }
        self.guide_page_show(None, None, true).await
    }

    /// Whether a remote key (by CEC code) is for the guide shown.
    pub(super) fn guide_page_takes(&self, code: u8) -> bool {
        guide_key(code, self.records()).is_some()
    }

    /// One of its keys, by CEC code.
    pub(super) async fn guide_page_remote(self: &Arc<Self>, code: u8) {
        match guide_key(code, self.records()) {
            Some(GuideKey::Key(k)) => {
                if let Err(e) = self.guide_page_key(k).await {
                    tracing::info!("illustrated TV guide, key {code:#04x}: {e}");
                }
            }
            // The guide key closes this guide too (0.8.57; before, it opened
            // the list, for which it started live TV).
            Some(GuideKey::Toggle) => self.guide_page_hide(),
            None => {}
        }
    }

    /// A key for the guide shown.
    pub async fn guide_page_key(self: &Arc<Self>, k: Key) -> Result<(), PlayerError> {
        let (outcome, chosen) = {
            let mut g = self.guide_page.lock().unwrap();
            let Some(o) = g.as_mut() else { return Ok(()) };
            o.touched = Instant::now();
            let outcome = o.page.key(k, crate::tv_guide::now());
            let chosen = o.page.chosen().and_then(|c| Some((c.channel, o.page.programme()?.clone())));
            (outcome, chosen)
        };
        match outcome {
            Outcome::Redraw => self.guide_page_poke.notify_one(),
            Outcome::Nothing => {}
            Outcome::Close => self.guide_page_hide(),
            Outcome::Switch(id) => {
                self.guide_page_hide();
                self.tv_play(tv_ctl::Pick::Id(id), true).await?;
            }
            Outcome::Record => {
                if let Some((channel, p)) = chosen {
                    self.guide_record(channel, &p)?;
                }
            }
            // The list is drawn over a channel.
            Outcome::List(channel, at) => {
                if self.guide_target().is_some() {
                    self.screen_guide_show(Some((channel, at))).await?;
                }
            }
        }
        Ok(())
    }

    /// Whether the player records.
    pub(super) fn records(&self) -> bool {
        self.videos.as_ref().is_some_and(|v| v.recorder.is_some())
    }

    /// Record a programme chosen in one of the guides on the TV, or no
    /// longer.
    pub(super) fn guide_record(self: &Arc<Self>, channel: i64, p: &Programme) -> Result<(), PlayerError> {
        if p.stop <= crate::tv_guide::now() {
            return Ok(());
        }
        let guide = self.channels()?.guide.get();
        let l = guide.channels.get(&channel).map_or(&[][..], Vec::as_slice);
        let planned = self.guide_planned().unwrap_or_default();
        self.record_press(channel, p, crate::guide_common::recording(&planned, channel, p, l))
    }

    /// The record key for programme `p`, whose recording is `found`:
    /// record it; one planned: no longer; one running: stop it, after the
    /// key was pressed again (what is missed cannot be recorded later).
    /// Says so on the TV.
    pub(super) fn record_press(
        self: &Arc<Self>,
        channel: i64,
        p: &Programme,
        found: Option<&crate::guide_common::Planned>,
    ) -> Result<(), PlayerError> {
        let rec = self.videos.as_ref().and_then(|v| v.recorder.clone());
        let rec = rec.ok_or_else(|| PlayerError::BadRequest("recording is switched off".into()))?;
        let err = |e: anyhow::Error| PlayerError::BadRequest(e.to_string());
        let now = crate::tv_guide::now();
        let w = self.guide_lang().words();
        let (title, detail) = match found {
            Some(r) if r.running => {
                let asked = self.record_asked.lock().unwrap().take();
                if asked.is_some_and(|(id, t)| id == r.id && t.elapsed() < ASK) {
                    rec.stop(r.id).map_err(err)?;
                    (r.title.clone(), w.recording_ends.to_string())
                } else {
                    *self.record_asked.lock().unwrap() = Some((r.id, Instant::now()));
                    (r.title.clone(), w.record_stop_ask.to_string())
                }
            }
            Some(r) => {
                rec.stop(r.id).map_err(err)?;
                (r.title.clone(), w.recording_cancelled.to_string())
            }
            None => {
                let about: Vec<&str> = [p.subtitle.as_deref(), p.desc.as_deref()].into_iter().flatten().collect();
                let desc = (!about.is_empty()).then(|| about.join("\n"));
                let r = rec.add(channel, p.start, p.stop, Some(p.title.clone()), desc).map_err(err)?;
                let hm = crate::screen_guide::local_hm;
                if p.start <= now {
                    self.record_watch(&rec, r.id, r.title.clone());
                }
                let when = if p.start <= now {
                    format!("{} {}", w.recording_until, hm(p.stop))
                } else {
                    format!("{}  {}–{}", w.recording_planned, hm(p.start), hm(p.stop))
                };
                (r.title, when)
            }
        };
        let card = Card { kicker: Some(w.recording.into()), title, detail: Some(detail), ..Default::default() };
        self.show_notice(&card, keys_ctl::NOTICE_MS);
        Ok(())
    }

    /// A recording begun from the TV: say so there if it fails within the
    /// first seconds (no room on the disk, no stream).
    pub(super) fn record_watch(self: &Arc<Self>, rec: &Arc<crate::recordings::Recorder>, id: i64, title: String) {
        let (p, rec) = (self.clone(), rec.clone());
        tokio::spawn(async move {
            for _ in 0..WATCH_RECORDING_S {
                tokio::time::sleep(Duration::from_secs(1)).await;
                let Ok(Some(r)) = rec.get(id) else { return };
                if r.state == "failed" {
                    let w = p.guide_lang().words();
                    let failed = w.recording_failed;
                    let detail = r.error.map_or(failed.to_string(), |e| format!("{failed}: {e}"));
                    let card =
                        Card { kicker: Some(w.recording.into()), title, detail: Some(detail), ..Default::default() };
                    p.show_notice(&card, 2 * keys_ctl::NOTICE_MS);
                    return;
                }
            }
        });
    }

    /// A message for the guide. False: it is not shown.
    pub(super) fn guide_page_message(&self, m: &Message) -> bool {
        let mut g = self.guide_page.lock().unwrap();
        let Some(o) = g.as_mut() else { return false };
        o.message = Some(m.clone());
        drop(g);
        self.guide_page_poke.notify_one();
        true
    }

    /// What the guide of opening `id` shows now, for a screen of this
    /// shape; `None`: closed.
    fn guide_page_now(&self, id: u64, size: Size) -> Option<(Page, Option<Message>)> {
        let mut g = self.guide_page.lock().unwrap();
        let o = g.as_mut().filter(|o| o.id == id)?;
        if o.message.as_ref().is_some_and(|m| m.until <= Instant::now()) {
            o.message = None;
        }
        let (w, h) = size.draw;
        o.page.resize(crate::guide_page::look::HEIGHT * w as f32 / h as f32);
        Some((o.page.clone(), o.message.clone()))
    }

    /// Take over what changed in the guide, the channels or the recordings.
    fn guide_page_refresh(&self, id: u64) {
        let contents = self.guide_page_contents();
        let mut g = self.guide_page.lock().unwrap();
        if let Some(o) = g.as_mut().filter(|o| o.id == id) {
            o.stale = false;
            if let Ok(c) = contents {
                o.page.refresh(c);
            }
        }
    }

    /// Whether the guide of opening `id` is to look for changes, and has
    /// had no key for long; `None`: closed.
    fn guide_page_state(&self, id: u64) -> Option<(bool, bool)> {
        let g = self.guide_page.lock().unwrap();
        g.as_ref().filter(|o| o.id == id).map(|o| (o.stale, o.touched.elapsed() >= IDLE))
    }

    /// Draw the guide until it is closed.
    async fn guide_page_run(self: Arc<Self>, id: u64) {
        // The task of a page closed just before cleans up first.
        let _one = self.page_running.lock().await;
        let mut on: Option<Surface> = None;
        let mut exact = false;
        let mut lost: Option<Instant> = None;
        let mut refreshed = Instant::now();
        // The page without what is chosen, and what it was drawn from.
        let mut base: Option<((Version, i64, Size), Arc<Canvas>)> = None;
        let mut last: Option<Drawn> = None;
        let mut pictures = std::mem::take(&mut *self.guide_page_pictures.lock().unwrap());
        let mut wanted: Vec<Wanted> = vec![];
        let mut busy: HashSet<Wanted> = HashSet::new();
        let mut fetching: JoinSet<(Wanted, Option<Canvas>)> = JoinSet::new();
        while let Some((stale, idle)) = self.guide_page_state(id) {
            if idle || self.web_session().is_some() {
                self.guide_page_hide();
                break;
            }
            if stale || refreshed.elapsed() >= REFRESH {
                refreshed = Instant::now();
                self.guide_page_refresh(id);
                // Keep the TV from being switched off as idle.
                self.power.keep_awake();
            }
            // Where: the picture may have moved on to another video.
            let Some((surface, size)) = self.page_surface(exact).await else {
                (on, base, last) = (None, None, None);
                if lost.get_or_insert_with(Instant::now).elapsed() > PATIENCE {
                    tracing::info!("illustrated TV guide: there is no picture to show it on");
                    self.guide_page_hide();
                    break;
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
                continue;
            };
            if on.as_ref().is_some_and(|o| !o.is(&surface) || !self.page_there(o))
                && let Some(o) = on.take()
            {
                last = None;
                self.page_wipe(o).await;
            }
            let Some((page, message)) = self.guide_page_now(id, size) else { break };
            let now = crate::tv_guide::now();
            // The page itself, when it is another one, or a minute has gone.
            let of = (page.version(), now / 60, size);
            if base.as_ref().is_none_or(|b| b.0 != of) {
                let (p, all, (w, h)) = (page.clone(), pictures.clone(), size.draw);
                let begun = Instant::now();
                let Ok(c) = tokio::task::spawn_blocking(move || p.base(&all, now, w, h)).await else {
                    tracing::warn!("illustrated TV guide: could not be drawn");
                    self.guide_page_hide();
                    break;
                };
                tracing::debug!("illustrated TV guide: a page drawn in {} ms", begun.elapsed().as_millis());
                (base, last) = (Some((of, Arc::new(c))), None);
            }
            let Some((_, ground)) = base.as_mut() else { continue };
            let drawn: Drawn = (page.chosen(), page.details(), message.clone());
            if last.as_ref() != Some(&drawn) {
                let (p, all, b) = (page.clone(), pictures.clone(), ground.clone());
                let picture = move || {
                    let mut c = p.paint(&b, &all, now);
                    if let Some(m) = message {
                        // Over the channels' names, not the programme it is
                        // about.
                        let y = (crate::guide_page::look::ABOVE - view::TOAST) / 2.0;
                        view::toast_at(&mut c, y, &m.label, &m.text, m.level);
                    }
                    c
                };
                match self.page_put(&surface, size, picture).await {
                    Ok(()) => {
                        if on.is_none() {
                            self.page_cover(&surface).await;
                        }
                        (on, lost, last) = (Some(surface.clone()), None, Some(drawn.clone()));
                    }
                    // An mpv that does not know the enlarged size.
                    Err(MpvError::Command(e))
                        if !exact && size.draw != size.show && matches!(surface, Surface::Video(_)) =>
                    {
                        tracing::info!("illustrated TV guide: {e}; drawn in the video's size");
                        exact = true;
                        continue;
                    }
                    Err(e) => {
                        tracing::debug!("illustrated TV guide: {e}");
                        if lost.get_or_insert_with(Instant::now).elapsed() > PATIENCE {
                            tracing::warn!("illustrated TV guide: {e}");
                            self.guide_page_hide();
                        }
                        tokio::time::sleep(Duration::from_millis(250)).await;
                        continue;
                    }
                }
            }
            // The pictures of this page, a few at a time.
            wanted = page.wanted(size.draw.1 as f32 / crate::guide_page::look::HEIGHT);
            if pictures.len() > KEEP {
                pictures.retain(|w, _| wanted.contains(w));
            }
            if let (Some(images), Ok(ch)) = (self.guide_images.get(), self.channels()) {
                let small = images.on(ch);
                for w in &wanted {
                    if busy.len() >= FETCH {
                        break;
                    }
                    if pictures.contains_key(w) || !busy.insert(w.clone()) {
                        continue;
                    }
                    let (images, guide, w) = (images.clone(), ch.guide.get(), w.clone());
                    fetching.spawn_blocking(move || {
                        let c = picture(&images, &guide, small, &w);
                        (w, c)
                    });
                }
            }
            let left = drawn.2.map(|m| m.until.saturating_duration_since(Instant::now()));
            let wait = left.map_or(WATCH, |l| l.min(WATCH));
            let first = tokio::select! {
                _ = self.guide_page_poke.notified() => None,
                Some(done) = fetching.join_next(), if !fetching.is_empty() => Some(done),
                _ = tokio::time::sleep(wait) => None,
            };
            // Those that have arrived go onto the page as it is.
            let more = std::iter::from_fn(|| fetching.try_join_next());
            for done in first.into_iter().chain(more).collect::<Vec<_>>() {
                let Ok((w, c)) = done else {
                    busy.clear();
                    continue;
                };
                busy.remove(&w);
                let c = c.map(Arc::new);
                if let Some(i) = &c {
                    page.add_picture(Arc::make_mut(ground), &w, i, now);
                    last = None;
                }
                pictures.insert(w, c);
            }
        }
        pictures.retain(|w, c| c.is_some() && wanted.contains(w));
        *self.guide_page_pictures.lock().unwrap() = pictures;
        if let Some(o) = on {
            self.page_wipe(o).await;
        }
    }
}
