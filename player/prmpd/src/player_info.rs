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

use super::layer_ctl::Message;
use super::page_ctl::{Output, Place, Put, Surface, WATCH, black_size};
use super::*;
use crate::info::Info;
use prmp_info::page::{Data, Key, Moved, Page, Spot};
use prmp_info::view::{self, Look, Scene, Target};

/// While something moves on the page: a third of the time between two
/// radar pictures.
const MOVING: Duration = Duration::from_millis(100);

/// The page on the TV.
pub struct Shown {
    spot: Spot,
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
pub fn info_lang(l: crate::words::Lang) -> prmp_info::Lang {
    match l {
        crate::words::Lang::De => prmp_info::Lang::De,
        crate::words::Lang::En => prmp_info::Lang::En,
    }
}

/// Draw a page as it is now. Takes a while: not on the runtime's threads.
pub fn draw(pages: &[Page], spot: &Spot, data: &[Data], lang: prmp_info::Lang, to: Target) -> Scene {
    let look = Look { lang, now: crate::clock::now(), offset: &local_offset };
    view::page(pages, spot, data, &look, to)
}

impl Player {
    /// The information pages, if they are switched on.
    pub fn info(&self) -> Result<Arc<Info>, Off> {
        self.info.clone().ok_or(Off(Part::Info))
    }

    /// The words on the pages: German if the preferred languages say so.
    pub fn info_lang(&self) -> prmp_info::Lang {
        info_lang(self.lang())
    }

    /// The page on the TV (`{page, item, view, step}`, from 0; `item` null:
    /// all of them) or null.
    pub fn info_shown(&self) -> Value {
        self.layer_with(|s: &mut Shown, _| {
            json!({"page": s.spot.page, "item": s.spot.open, "view": s.spot.view, "step": s.spot.step})
        })
        .unwrap_or_default()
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
        let info = self.info()?.clone();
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
        self.page_ready(force).await?;
        if let Some(id) = self.layer_open(Shown { spot }) {
            tokio::spawn(self.clone().info_run(id, info));
        }
        Ok(())
    }

    /// Show a page, or close it if it is the one shown.
    pub async fn info_toggle(self: &Arc<Self>, page: usize) -> Result<(), PlayerError> {
        if self.layer_with(|s: &mut Shown, _| s.spot.page) == Some(page) {
            self.layer_close();
            return Ok(());
        }
        self.info_show(page, None, true).await
    }

    /// A key for the page shown.
    pub fn info_key(&self, k: Key) {
        let Some(info) = &self.info else { return };
        let Some(spot) = self.layer_with(|s: &mut Shown, _| s.spot) else { return };
        let pages = info.settings().pages.clone();
        let data = pages.get(spot.page).map(|p| info.data(p, &spot)).unwrap_or_default();
        let moved = self.layer_with(|s: &mut Shown, c| {
            c.touched = Instant::now();
            s.spot.key(k, &pages, &data, self.info_lang())
        });
        match moved {
            Some(Moved::Yes) => {
                self.layer_poke();
                self.emit_status();
            }
            Some(Moved::No) | None => {}
            Some(Moved::Close) => self.layer_close(),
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

    /// Where the page of opening `id` is, the time since the last key, and
    /// its message; `None`: closed.
    fn info_now(&self, id: u64) -> Option<(Spot, Duration, Option<Message>)> {
        self.layer_of(id, |s: &mut Shown, c| (s.spot, c.touched.elapsed(), c.message()))
    }

    /// Draw the page until it is closed.
    async fn info_run(self: Arc<Self>, id: u64, info: Arc<Info>) {
        // The task of a page closed just before cleans up first.
        let _one = self.layers.running.lock().await;
        let mut out = Output::new("information page");
        let began = Instant::now();
        let mut changes = info.changes();
        while let Some((mut spot, quiet, _)) = self.info_now(id) {
            changes.borrow_and_update();
            let settings = info.settings();
            let old = settings.close_after > 0 && quiet.as_secs() >= settings.close_after as u64 * 60;
            if old || settings.pages.is_empty() || self.web_session().is_some() {
                break;
            }
            let (surface, size) = match out.place(&self).await {
                Place::At(s, z) => (s, z),
                Place::Wait => continue,
                Place::Never => break,
            };
            // What: the settings may have changed under it.
            let lang = self.info_lang();
            let page = settings.pages.get(spot.page).cloned().unwrap_or_default();
            let mut data = info.data(&page, &spot);
            let before = spot;
            spot.settle(&settings.pages, &data, lang);
            if spot != before {
                let still = self.layer_of(id, |s: &mut Shown, _| (s.spot == before).then(|| s.spot = spot).is_some());
                if still != Some(true) {
                    continue;
                }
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
                break;
            };
            let time = crate::clock::now();
            let mut last: Option<(usize, Option<Message>)> = None;
            let mut tick = Instant::now();
            // Its frames, until there is something else to draw.
            let mut over = false;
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
                    match out.put(&self, &surface, size, picture).await {
                        Put::Done => {}
                        Put::Again => break,
                        Put::Never => {
                            over = true;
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
                    _ = self.layers.poke.notified() => continue,
                    _ = changes.changed() => break,
                    _ = tokio::time::sleep(wait) => {}
                }
                let now = crate::clock::now();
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
            if over {
                break;
            }
        }
        self.layer_end(id);
        out.finish(&self).await;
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
    }
}
