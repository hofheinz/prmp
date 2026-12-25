//! Information pages on the TV (0.8.40, see [`crate::info`]): over the
//! video or channel playing, drawn into its mpv as a picture, or, while
//! none plays (music, radio, nothing), in place of the black screen. Not
//! over a web page: the browser has the display then.
//!
//! While a page is shown the arrow keys choose an item, OK shows it in
//! full (then left and right go through its views, up and down through a
//! list or the map's sizes), Back goes back and closes, and the channel
//! keys turn to the next page. The key that opened the page closes it.
//! Volume and playback keys do what they always do; other keys close the
//! page first. It closes by itself some minutes after the last key, when
//! the TV goes off, and when something else is started.
//!
//! One task ([`Player::info_run`]) draws: it takes the page to wherever the
//! picture is (a video ends, the next begins), draws it anew when
//! something changed, and moves the radar.

use super::*;
use crate::info::Info;
use crate::video::mpv::{Mpv, MpvError};
use prmp_info::page::{Data, Key, Moved, Page, Spot};
use prmp_info::view::{self, Look, Scene, Target};
use std::path::PathBuf;

/// The id of mpv's bitmap overlay (the guide and the cards use another
/// kind).
const OVERLAY: u64 = 46;
/// Without a picture to draw on for this long (a video that does not
/// start, a TV that does not come on), the page is given up.
const PATIENCE: Duration = Duration::from_secs(45);
/// How often to look whether the picture is still the same.
const WATCH: Duration = Duration::from_secs(1);
/// While something moves on the page: a third of the time between two
/// radar pictures.
const MOVING: Duration = Duration::from_millis(100);

/// The page on the TV.
pub struct Shown {
    spot: Spot,
    /// Counts openings: a drawing task from an earlier one ends.
    id: u64,
    /// The last key.
    touched: Instant,
    message: Option<Message>,
}

/// A changed volume, a jump or a pause, over the page's lower edge.
#[derive(Clone, PartialEq)]
struct Message {
    label: String,
    text: String,
    level: Option<u8>,
    until: Instant,
}

/// What the page is drawn on.
#[derive(Clone)]
enum Surface {
    Video(Arc<Mpv>),
    Black,
}

impl Surface {
    fn is(&self, other: &Surface) -> bool {
        match (self, other) {
            (Surface::Video(a), Surface::Video(b)) => Arc::ptr_eq(a, b),
            (Surface::Black, Surface::Black) => true,
            _ => false,
        }
    }
}

/// How large to draw, and how large to show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Size {
    draw: (u32, u32),
    show: (u32, u32),
}

/// The size for a video's picture of `w` × `h` pixels, each `par` times as
/// wide as high: at most 1080 lines (mpv enlarges the picture for a 4K TV;
/// drawing it would take four times as long), at least 720 (it shrinks a
/// page over a DVD), square pixels. `exact`: as large as the video's, for
/// an mpv that cannot scale.
fn video_size(w: u32, h: u32, par: f64, exact: bool) -> Size {
    if exact {
        return Size { draw: (w, h), show: (w, h) };
    }
    let lines = h.clamp(720, 1080);
    let par = if (0.2..5.0).contains(&par) { par } else { 1.0 };
    let width = (lines as f64 * w as f64 * par / h as f64).round().clamp(320.0, 4096.0) as u32;
    Size { draw: (width, lines), show: (w, h) }
}

/// The size on the black screen: half that of a 4K mode, each pixel twice
/// as large.
fn black_size(w: u32, h: u32) -> Size {
    let k = if h > 1440 { 2 } else { 1 };
    Size { draw: (w / k, h / k), show: (w, h) }
}

/// A key of the remote (by CEC code) for the page shown, if it has a
/// meaning there.
fn info_key(code: u8, pages: usize) -> Option<Key> {
    Some(match code {
        key::UP => Key::Up,
        key::DOWN => Key::Down,
        key::LEFT => Key::Left,
        key::RIGHT => Key::Right,
        key::SELECT => Key::Ok,
        key::EXIT => Key::Back,
        // With one page, they change the channel.
        key::CHANNEL_UP if pages > 1 => Key::Next,
        key::CHANNEL_DOWN if pages > 1 => Key::Previous,
        _ => return None,
    })
}

/// Whether a key (`action`: what it is assigned to) does its work while the
/// page stays.
fn beside_the_page(code: u8, action: Option<&str>) -> bool {
    const ACTIONS: &[&str] = &[
        "none",
        "play_pause",
        "next",
        "previous",
        "volume_up",
        "volume_down",
        "mute",
        "tv_power",
        "shuffle",
        "repeat",
        "audio_track",
    ];
    match action {
        Some(a) => ACTIONS.contains(&a) || a.starts_with("seek_") || a.starts_with("info_page"),
        None => matches!(
            code,
            key::PLAY
                | key::PLAY_FUNCTION
                | key::PAUSE
                | key::PAUSE_PLAY_FUNCTION
                | key::FORWARD
                | key::FAST_FORWARD
                | key::BACKWARD
                | key::REWIND
                | key::POWER
                | key::POWER_OFF_FUNCTION
                | key::POWER_ON_FUNCTION
                | input::POWER_TOGGLE
        ),
    }
}

/// The page an action opens: `info_page` the first, `info_page_2` …
pub(super) fn action_page(action: &str) -> Option<usize> {
    match action.strip_prefix("info_page")? {
        "" => Some(0),
        n => n.strip_prefix('_')?.parse::<usize>().ok()?.checked_sub(1),
    }
}

/// The player's local time: seconds ahead of UTC at a Unix time.
fn local_offset(t: i64) -> i32 {
    let tt = t as libc::time_t;
    // SAFETY: a tm of zeros is valid, both pointers are, and localtime_r is
    // thread-safe.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&tt, &mut tm);
        tm.tm_gmtoff as i32
    }
}

/// The language of the pages.
pub fn info_lang(l: crate::screen_guide::Lang) -> prmp_info::Lang {
    match l {
        crate::screen_guide::Lang::De => prmp_info::Lang::De,
        crate::screen_guide::Lang::En => prmp_info::Lang::En,
    }
}

/// Draw a page as it is now. Takes a while: not on the runtime's threads.
pub fn draw(pages: &[Page], spot: &Spot, data: &[Data], lang: prmp_info::Lang, to: Target) -> Scene {
    let look = Look { lang, now: crate::state::now(), offset: &local_offset };
    view::page(pages, spot, data, &look, to)
}

impl Player {
    /// The information pages, if they are switched on.
    pub fn info(&self) -> Option<&Arc<Info>> {
        self.info.as_ref()
    }

    fn info_or(&self) -> Result<&Arc<Info>, PlayerError> {
        self.info.as_ref().ok_or_else(|| PlayerError::BadRequest("information pages are switched off".into()))
    }

    /// The words on the pages: German if the preferred languages say so.
    pub fn info_language(&self) -> prmp_info::Lang {
        info_lang(self.guide_lang())
    }

    /// The page on the TV (`{page, item, view, step}`, from 0; `item` null:
    /// all of them) or null.
    pub fn info_shown(&self) -> Value {
        match self.info_screen.lock().unwrap().as_ref() {
            Some(s) => json!({"page": s.spot.page, "item": s.spot.open, "view": s.spot.view, "step": s.spot.step}),
            None => Value::Null,
        }
    }

    pub fn info_open(&self) -> bool {
        self.info_screen.lock().unwrap().is_some()
    }

    /// Show a page (from 0), or one item of it in full (with one of its
    /// views, and how far that is scrolled or zoomed), waking the TV if
    /// need be; what plays goes on. The guide and teletext close. `force`:
    /// also if the TV shows another source.
    pub async fn info_show(
        self: &Arc<Self>,
        page: usize,
        item: Option<(usize, Option<usize>, usize)>,
        force: bool,
    ) -> Result<(), PlayerError> {
        let info = self.info_or()?.clone();
        let pages = info.settings().pages.clone();
        if pages.is_empty() {
            return Err(PlayerError::BadRequest("no information page is set up (in the app's settings)".into()));
        }
        let p = pages.get(page).ok_or(PlayerError::NoSuchItem)?;
        let mut spot = Spot::page(page, &pages);
        if let Some((i, view, step)) = item {
            let it = p.items.get(i).ok_or(PlayerError::NoSuchItem)?;
            spot.open = Some(i);
            spot.view = view.unwrap_or_else(|| prmp_info::page::first_view(it));
            spot.step = step;
        }
        if self.web_session().is_some() {
            return Err(PlayerError::BadRequest("a web page is on the TV: close it first".into()));
        }
        if self.active_video().is_none() && !self.display.draws() {
            return Err(PlayerError::BadRequest(
                "without a video there is no picture to show it on ([display] black_screen = false)".into(),
            ));
        }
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
        // The black screen stays on, and is there if it was switched off.
        let power = self.power.clone();
        let _ = tokio::task::spawn_blocking(move || power.playback_started()).await;
        let id = {
            let mut g = self.info_screen.lock().unwrap();
            let id = self.info_shows.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
            // One open already: its task draws the new page.
            let (new, id) = g.as_ref().map_or((true, id), |s| (false, s.id));
            *g = Some(Shown { spot, id, touched: Instant::now(), message: None });
            new.then_some(id)
        };
        tracing::info!("information page {} on the TV", page + 1);
        self.guide_menu(true);
        self.emit_status();
        match id {
            Some(id) => drop(tokio::spawn(self.clone().info_run(id, info))),
            None => self.info_poke.notify_one(),
        }
        Ok(())
    }

    /// Close the page (if shown); the drawing task takes it off the
    /// picture.
    pub fn info_hide(&self) {
        if self.info_screen.lock().unwrap().take().is_none() {
            return;
        }
        self.info_poke.notify_one();
        self.guide_menu(false);
        // The idle time counts from now if nothing plays.
        if !self.something_plays() {
            self.power.playback_idle();
        }
        self.emit_status();
    }

    /// Show a page, or close it if it is the one shown.
    pub async fn info_toggle(self: &Arc<Self>, page: usize) -> Result<(), PlayerError> {
        let shown = self.info_screen.lock().unwrap().as_ref().map(|s| s.spot.page);
        if shown == Some(page) {
            self.info_hide();
            return Ok(());
        }
        self.info_show(page, None, true).await
    }

    /// A key for the page shown.
    pub fn info_key(&self, k: Key) {
        let Some(info) = &self.info else { return };
        let Some(spot) = self.info_screen.lock().unwrap().as_ref().map(|s| s.spot) else { return };
        let pages = info.settings().pages.clone();
        let data = pages.get(spot.page).map(|p| info.data(p, &spot)).unwrap_or_default();
        let moved = {
            let mut g = self.info_screen.lock().unwrap();
            let Some(s) = g.as_mut() else { return };
            s.touched = Instant::now();
            s.spot.key(k, &pages, &data, self.info_language())
        };
        match moved {
            Moved::Yes => {
                self.info_poke.notify_one();
                self.emit_status();
            }
            Moved::No => {}
            Moved::Close => self.info_hide(),
        }
    }

    /// A remote key (by CEC code) while a page is shown; false: not for
    /// the page, and it does what it always does (the page has closed,
    /// unless the key works beside it).
    pub(super) fn info_remote(&self, code: u8) -> bool {
        if !self.info_open() {
            return false;
        }
        let action = self.remote_action(code);
        // The key that opened it closes it, whichever key that is.
        if action.as_deref().is_some_and(|a| a.starts_with("info_page")) {
            return false;
        }
        let pages = self.info.as_ref().map_or(0, |i| i.settings().pages.len());
        if let Some(k) = info_key(code, pages) {
            self.info_key(k);
            return true;
        }
        if !beside_the_page(code, action.as_deref()) {
            self.info_hide();
        }
        false
    }

    /// A changed volume while a page is shown: on the page, which covers
    /// mpv's own cards. False: no page is shown.
    pub(super) fn info_message(&self, label: &str, text: &str, level: Option<u8>, ms: u64) -> bool {
        let mut g = self.info_screen.lock().unwrap();
        let Some(s) = g.as_mut() else { return false };
        s.message = Some(Message {
            label: label.into(),
            text: text.into(),
            level,
            until: Instant::now() + Duration::from_millis(ms),
        });
        drop(g);
        self.info_poke.notify_one();
        true
    }

    /// Where the page of opening `id` is, and its message; `None`: closed.
    fn info_now(&self, id: u64) -> Option<(Spot, Instant, Option<Message>)> {
        let mut g = self.info_screen.lock().unwrap();
        let s = g.as_mut().filter(|s| s.id == id)?;
        if s.message.as_ref().is_some_and(|m| m.until <= Instant::now()) {
            s.message = None;
        }
        Some((s.spot, s.touched, s.message.clone()))
    }

    /// Where to draw now, and how large; `None`: nowhere at the moment (a
    /// video is starting, the TV is coming on).
    async fn info_surface(&self, exact: bool) -> Option<(Surface, Size)> {
        if let Some(a) = self.active_video() {
            if a.mpv.has_exited() {
                return None;
            }
            let d = a.mpv.command(json!(["get_property", "osd-dimensions"])).await.ok()?;
            let side = |k: &str| d[k].as_u64().filter(|n| (16..=8192).contains(n)).map(|n| n as u32);
            let size = video_size(side("w")?, side("h")?, d["par"].as_f64().unwrap_or(1.0), exact);
            return Some((Surface::Video(a.mpv), size));
        }
        let d = self.display.clone();
        let size = tokio::task::spawn_blocking(move || {
            d.size(true).or_else(|| {
                // Not there yet: the TV has only just come on.
                d.refresh();
                d.size(true)
            })
        });
        let (w, h) = size.await.ok()??;
        Some((Surface::Black, black_size(w, h)))
    }

    /// Whether the page is still where it was drawn.
    fn info_there(&self, s: &Surface) -> bool {
        match (s, self.active_video()) {
            (Surface::Video(m), Some(a)) => Arc::ptr_eq(m, &a.mpv) && !m.has_exited(),
            (Surface::Black, None) => self.display.shows_picture(),
            _ => false,
        }
    }

    /// The file a page is handed to mpv in: next to the admin socket, in
    /// memory (`/run`) and within the sandbox.
    fn info_file(&self) -> PathBuf {
        self.cfg.network.admin_socket.with_file_name("page.bgra")
    }

    /// Bring one picture of the page to the TV.
    async fn info_put(
        &self,
        surface: &Surface,
        size: Size,
        scene: &Arc<Scene>,
        ms: u64,
        message: Option<Message>,
    ) -> Result<(), MpvError> {
        let scene = scene.clone();
        let file = matches!(surface, Surface::Video(_)).then(|| self.info_file());
        let display = self.display.clone();
        let (w, h) = size.draw;
        let done = tokio::task::spawn_blocking(move || -> std::io::Result<bool> {
            let mut c = scene.frame(ms);
            if let Some(m) = message {
                view::toast(&mut c, &m.label, &m.text, m.level);
            }
            let pixels = c.bgra();
            match file {
                Some(f) => std::fs::write(f, pixels).map(|_| true),
                None => {
                    let scale = (size.show.0 / w).max(1);
                    Ok(display.show(prmp_display::Picture { width: w, height: h, scale, pixels: Arc::new(pixels) }))
                }
            }
        });
        let gone = |e: String| MpvError::Command(e);
        match done.await.map_err(|e| gone(e.to_string()))?.map_err(|e| gone(e.to_string()))? {
            true => {}
            false => return Err(gone("the display is not there".into())),
        }
        let Surface::Video(mpv) = surface else { return Ok(()) };
        let mut cmd = json!({
            "name": "overlay-add", "id": OVERLAY, "x": 0, "y": 0, "file": self.info_file(), "offset": 0,
            "fmt": "bgra", "w": w, "h": h, "stride": w * 4,
        });
        if size.draw != size.show {
            (cmd["dw"], cmd["dh"]) = (json!(size.show.0), json!(size.show.1));
        }
        mpv.command(cmd).await.map(|_| ())
    }

    /// mpv draws its cards (a jump, a pause, another track) below the
    /// page: the page shows them.
    async fn info_cover(self: &Arc<Self>, s: &Surface) {
        let Surface::Video(mpv) = s else { return };
        let me = Arc::downgrade(self);
        let by = move |card: &crate::video::card::Card, ms: u64| {
            let (heading, text, level) = card.brief();
            me.upgrade().is_some_and(|me| me.info_message(&heading, &text, level, ms))
        };
        mpv.cover(Some(Arc::new(by))).await;
    }

    /// Take the page off the picture.
    async fn info_wipe(&self, s: Surface) {
        match s {
            Surface::Video(mpv) => {
                if !mpv.has_exited() {
                    mpv.cover(None).await;
                    let _ = mpv.command(json!(["overlay-remove", OVERLAY])).await;
                }
                let _ = std::fs::remove_file(self.info_file());
            }
            Surface::Black => {
                let d = self.display.clone();
                let _ = tokio::task::spawn_blocking(move || d.clear()).await;
            }
        }
    }

    /// Draw the page until it is closed.
    async fn info_run(self: Arc<Self>, id: u64, info: Arc<Info>) {
        // The task of a page closed just before cleans up first.
        let _one = self.info_running.lock().await;
        let mut on: Option<Surface> = None;
        let mut exact = false;
        let mut lost: Option<Instant> = None;
        let began = Instant::now();
        let mut changes = info.changes();
        while let Some((mut spot, touched, _)) = self.info_now(id) {
            changes.borrow_and_update();
            let settings = info.settings();
            let old = settings.close_after > 0 && touched.elapsed().as_secs() >= settings.close_after as u64 * 60;
            if old || settings.pages.is_empty() || self.web_session().is_some() {
                self.info_hide();
                break;
            }
            // Where: the picture may have moved on to another video.
            let Some((surface, size)) = self.info_surface(exact).await else {
                on = None;
                if lost.get_or_insert_with(Instant::now).elapsed() > PATIENCE {
                    tracing::info!("information page: there is no picture to show it on");
                    self.info_hide();
                    break;
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
                continue;
            };
            if on.as_ref().is_some_and(|o| !o.is(&surface))
                && let Some(o) = on.take()
            {
                self.info_wipe(o).await;
            }
            // What: the settings may have changed under it.
            let lang = self.info_language();
            let page = settings.pages.get(spot.page).cloned().unwrap_or_default();
            let mut data = info.data(&page, &spot);
            let before = spot;
            spot.settle(&settings.pages, &data, lang);
            if spot != before {
                let mut g = self.info_screen.lock().unwrap();
                match g.as_mut().filter(|s| s.id == id && s.spot == before) {
                    Some(s) => s.spot = spot,
                    None => continue,
                }
                drop(g);
                self.emit_status();
                data = settings.pages.get(spot.page).map(|p| info.data(p, &spot)).unwrap_or_default();
            }
            let to = Target {
                width: size.draw.0,
                height: size.draw.1,
                over: matches!(surface, Surface::Video(_)),
                keys: self.cfg_remote_keys(),
            };
            let s = settings.clone();
            let drawn = tokio::task::spawn_blocking(move || Arc::new(draw(&s.pages, &spot, &data, lang, to))).await;
            let Ok(scene) = drawn else {
                tracing::warn!("information page: could not be drawn");
                self.info_hide();
                break;
            };
            let time = crate::state::now();
            let mut last: Option<(usize, Option<Message>)> = None;
            let mut tick = Instant::now();
            // Its frames, until there is something else to draw.
            while let Some((now_at, _, message)) = self.info_now(id) {
                if now_at != spot {
                    break;
                }
                let ms = began.elapsed().as_millis() as u64;
                let frame = (scene.step(ms), message.clone());
                if last.as_ref() != Some(&frame) {
                    match self.info_put(&surface, size, &scene, ms, message.clone()).await {
                        Ok(()) => {
                            if on.is_none() {
                                self.info_cover(&surface).await;
                            }
                            (on, lost) = (Some(surface.clone()), None);
                        }
                        // An mpv that does not know the enlarged size.
                        Err(MpvError::Command(e)) if !exact && size.draw != size.show && to.over => {
                            tracing::info!("information page: {e}; drawn in the video's size");
                            exact = true;
                            break;
                        }
                        Err(e) => {
                            tracing::debug!("information page: {e}");
                            if lost.get_or_insert_with(Instant::now).elapsed() > PATIENCE {
                                tracing::warn!("information page: {e}");
                                self.info_hide();
                            }
                            tokio::time::sleep(Duration::from_millis(250)).await;
                            break;
                        }
                    }
                    last = Some(frame);
                }
                let mut wait = if scene.moves() { MOVING } else { WATCH };
                if let Some(m) = &message {
                    wait = wait.min(m.until.saturating_duration_since(Instant::now()));
                }
                tokio::select! {
                    _ = self.info_poke.notified() => continue,
                    _ = changes.changed() => break,
                    _ = tokio::time::sleep(wait) => {}
                }
                let now = crate::state::now();
                if now / 60 != time / 60 || scene.turns.is_some_and(|n| now / n != time / n) {
                    break;
                }
                if tick.elapsed() >= WATCH {
                    tick = Instant::now();
                    if !self.info_there(&surface) || self.web_session().is_some() {
                        break;
                    }
                    // Ask for what is due, and keep the TV from being
                    // switched off as idle.
                    info.data(&page, &spot);
                    self.power.keep_awake();
                }
            }
        }
        if let Some(o) = on {
            self.info_wipe(o).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        let s = |w, h, par| video_size(w, h, par, false);
        assert_eq!(s(1920, 1080, 1.0), Size { draw: (1920, 1080), show: (1920, 1080) });
        assert_eq!(s(3840, 2160, 1.0), Size { draw: (1920, 1080), show: (3840, 2160) });
        // A DVD's mode: pixels wider than high.
        assert_eq!(s(720, 576, 64.0 / 45.0), Size { draw: (1280, 720), show: (720, 576) });
        assert_eq!(video_size(720, 576, 1.4, true).draw, (720, 576));
        assert_eq!(s(1920, 1080, f64::NAN).draw, (1920, 1080));
        assert_eq!(black_size(3840, 2160), Size { draw: (1920, 1080), show: (3840, 2160) });
        assert_eq!(black_size(1280, 720).draw, (1280, 720));
    }

    #[test]
    fn keys() {
        assert_eq!(info_key(key::SELECT, 1), Some(Key::Ok));
        assert_eq!((info_key(key::CHANNEL_UP, 1), info_key(key::CHANNEL_UP, 2)), (None, Some(Key::Next)));
        assert_eq!(info_key(key::PLAY, 2), None);
        assert!(beside_the_page(key::PAUSE, None) && !beside_the_page(key::PAUSE, Some("guide")));
        assert!(beside_the_page(key::F2_RED, Some("seek_back")) && !beside_the_page(key::F2_RED, None));
        assert!(!beside_the_page(key::STOP, None));
        let pages: Vec<_> = ["info_page", "info_page_2", "info_page_4", "info", "info_page_0", "info_pagex"]
            .iter()
            .map(|a| action_page(a))
            .collect();
        assert_eq!(pages, [Some(0), Some(1), Some(3), None, None, None]);
        for n in 1..=prmp_info::page::MAX_PAGES {
            let a = if n == 1 { "info_page".to_string() } else { format!("info_page_{n}") };
            assert!(remote_ctl::ACTIONS.contains(&a.as_str()) && action_page(&a) == Some(n - 1));
        }
    }
}
