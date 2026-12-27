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

use super::page_ctl::{Message, PATIENCE, Surface, WATCH, black_size};
use super::*;
use crate::info::Info;
use crate::video::mpv::MpvError;
use prmp_info::page::{Data, Key, Moved, Page, Spot};
use prmp_info::view::{self, Look, Scene, Target};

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

/// Whether an unassigned key does its work while the page stays.
pub(super) fn beside_the_page(m: &keys_ctl::Meaning) -> bool {
    m.act.is_none()
        && matches!(
            m.key,
            crate::keys::Key::Cec(
                key::PLAY
                    | key::PAUSE
                    | key::PAUSE_PLAY_FUNCTION
                    | key::FORWARD
                    | key::FAST_FORWARD
                    | key::BACKWARD
                    | key::REWIND
                    | key::POWER_OFF_FUNCTION
                    | key::POWER_ON_FUNCTION
                    | crate::keys::POWER_TOGGLE
            )
        )
}

/// A message on the black screen, in the style of the pages' own: a
/// heading, a text and perhaps a level for a bar. False: there is no black
/// screen now. Takes a while: not on the runtime's threads.
///
/// `readable`: see [`crate::display::Display::size`].
pub(super) fn draw_message(d: &crate::display::Display, card: &crate::video::card::Card, readable: bool) -> bool {
    let Some((w, h)) = d.size(readable) else { return false };
    let size = black_size(w, h);
    let (w, h) = size.draw;
    let mut c = prmp_info::canvas::Canvas::new(w, h, h as f32 / view::HEIGHT);
    match &card.badge {
        Some(digits) if card.number => {
            view::number(&mut c, card.kicker.as_deref().unwrap_or_default(), digits, &card.title)
        }
        _ => {
            let (heading, text, level) = card.brief();
            view::toast(&mut c, &heading, &text, level);
        }
    }
    let scale = (size.show.0 / w).max(1);
    d.show(prmp_display::Picture { width: w, height: h, scale, pixels: Arc::new(c.bgra()) })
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
        self.guide_page_hide();
        // The black screen stays on, and is there if it was switched off.
        let power = self.power.clone();
        let _ = tokio::task::spawn_blocking(move || power.playback_started()).await;
        let id = {
            let mut g = self.info_screen.lock().unwrap();
            let id = self.page_shows.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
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

    /// Whether a remote key (by CEC code) is for the page shown.
    pub(super) fn info_takes(&self, code: u8) -> bool {
        info_key(code, self.info.as_ref().map_or(0, |i| i.settings().pages.len())).is_some()
    }

    /// One of the page's keys, by CEC code.
    pub(super) fn info_remote(&self, code: u8) {
        if let Some(k) = info_key(code, self.info.as_ref().map_or(0, |i| i.settings().pages.len())) {
            self.info_key(k);
        }
    }

    /// A message for the page. False: no page is shown.
    pub(super) fn info_message(&self, m: &Message) -> bool {
        let mut g = self.info_screen.lock().unwrap();
        let Some(s) = g.as_mut() else { return false };
        s.message = Some(m.clone());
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

    /// Draw the page until it is closed.
    async fn info_run(self: Arc<Self>, id: u64, info: Arc<Info>) {
        // The task of a page closed just before cleans up first.
        let _one = self.page_running.lock().await;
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
            let Some((surface, size)) = self.page_surface(exact).await else {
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
                self.page_wipe(o).await;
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
                    let (of, m) = (scene.clone(), message.clone());
                    let picture = move || {
                        let mut c = of.frame(ms);
                        if let Some(m) = m {
                            view::toast(&mut c, &m.label, &m.text, m.level);
                        }
                        c
                    };
                    match self.page_put(&surface, size, picture).await {
                        Ok(()) => {
                            if on.is_none() {
                                self.page_cover(&surface).await;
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
                    if !self.page_there(&surface) || self.web_session().is_some() {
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
            self.page_wipe(o).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys() {
        assert_eq!(info_key(key::SELECT, 1), Some(Key::Ok));
        assert_eq!((info_key(key::CHANNEL_UP, 1), info_key(key::CHANNEL_UP, 2)), (None, Some(Key::Next)));
        assert_eq!(info_key(key::PLAY, 2), None);
        let m = |c: u8, a: Option<&str>| keys_ctl::Meaning {
            key: crate::keys::Key::Cec(c),
            act: a.map(|a| crate::actions::Do::parse(a).unwrap()),
        };
        assert!(beside_the_page(&m(key::PAUSE, None)) && !beside_the_page(&m(key::PAUSE, Some("guide"))));
        assert!(!beside_the_page(&m(key::STOP, None)) && !beside_the_page(&m(key::F2_RED, None)));
        // Assigned: as the list of actions says.
        for (a, stays) in [("seek_back", true), ("lights:Kitchen", true), ("guide", false), ("stop", false)] {
            assert_eq!(m(key::F2_RED, Some(a)).act.unwrap().action.beside, stays, "{a}");
        }
    }
}
