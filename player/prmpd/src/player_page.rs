//! Full-screen pages prmpd draws itself: the information pages
//! ([`super::info_ctl`]) and the illustrated TV guide
//! ([`super::guide_page_ctl`], 0.8.53). One at a time, over the video or
//! channel playing, into its mpv as a picture, or, while none plays, in
//! place of the black screen; not over a web page, which has the display to
//! itself.

use super::*;
use crate::video::mpv::{Mpv, MpvError, PICTURE_OVERLAY};
use prmp_info::canvas::Canvas;
use std::path::PathBuf;

/// Without a picture to draw on for this long (a video that does not
/// start, a TV that does not come on), the page is given up.
const PATIENCE: Duration = Duration::from_secs(45);
/// How often to look whether the picture is still the same.
pub(super) const WATCH: Duration = Duration::from_secs(1);

/// Until the next look, if there is no picture or it does not take the page.
const AGAIN: Duration = Duration::from_millis(250);

/// What the page is drawn on.
#[derive(Clone)]
pub(super) enum Surface {
    Video(Arc<Mpv>),
    Black,
}

impl Surface {
    pub fn is(&self, other: &Surface) -> bool {
        match (self, other) {
            (Surface::Video(a), Surface::Video(b)) => Arc::ptr_eq(a, b),
            (Surface::Black, Surface::Black) => true,
            _ => false,
        }
    }
}

/// How large to draw, and how large to show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Size {
    pub draw: (u32, u32),
    pub show: (u32, u32),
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
pub(super) fn black_size(w: u32, h: u32) -> Size {
    let k = if h > 1440 { 2 } else { 1 };
    Size { draw: (w / k, h / k), show: (w, h) }
}

/// Where a page's task draws: it follows the picture from one video to the
/// next, and leaves nothing behind.
pub(super) struct Output {
    /// For the log.
    name: &'static str,
    /// Where the page is now.
    on: Option<Surface>,
    /// This mpv cannot scale: draw as large as its picture.
    exact: bool,
    /// Nowhere to draw since.
    lost: Option<Instant>,
}

/// Where to draw now.
pub(super) enum Place {
    At(Surface, Size),
    /// Nowhere for the moment: look again.
    Wait,
    /// Not for long: the page is to close.
    Never,
}

/// Whether the page is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Put {
    Done,
    /// Not this time: look again where.
    Again,
    /// Not for long: the page is to close.
    Never,
}

impl Output {
    pub fn new(name: &'static str) -> Output {
        Output { name, on: None, exact: false, lost: None }
    }

    /// Whether the page is on the TV; it is not after its picture changed.
    pub fn is_on(&self) -> bool {
        self.on.is_some()
    }

    fn patience(&mut self) -> bool {
        self.lost.get_or_insert_with(Instant::now).elapsed() <= PATIENCE
    }

    /// Where to draw. The page is taken off the picture it was on before.
    pub async fn place(&mut self, p: &Player) -> Place {
        let Some((surface, size)) = p.page_surface(self.exact).await else {
            // A video that is over took the page with it.
            if matches!(&self.on, Some(Surface::Video(m)) if m.has_exited()) {
                self.on = None;
            }
            if !self.patience() {
                tracing::info!("{}: there is no picture to show it on", self.name);
                return Place::Never;
            }
            tokio::time::sleep(AGAIN).await;
            return Place::Wait;
        };
        if self.on.as_ref().is_some_and(|o| !o.is(&surface) || !p.page_there(o))
            && let Some(o) = self.on.take()
        {
            p.page_wipe(o).await;
        }
        Place::At(surface, size)
    }

    /// Bring the page to where [`Output::place`] said.
    pub async fn put(
        &mut self,
        p: &Arc<Player>,
        surface: &Surface,
        size: Size,
        picture: impl FnOnce() -> Canvas + Send + 'static,
    ) -> Put {
        match p.page_put(surface, size, picture).await {
            Ok(()) => {
                if self.on.is_none() {
                    p.page_cover(surface).await;
                }
                (self.on, self.lost) = (Some(surface.clone()), None);
                Put::Done
            }
            // An mpv that does not know the enlarged size.
            Err(MpvError::Command(e))
                if !self.exact && size.draw != size.show && matches!(surface, Surface::Video(_)) =>
            {
                tracing::info!("{}: {e}; drawn in the video's size", self.name);
                self.exact = true;
                Put::Again
            }
            Err(e) => {
                tracing::debug!("{}: {e}", self.name);
                if !self.patience() {
                    tracing::warn!("{}: {e}", self.name);
                    return Put::Never;
                }
                tokio::time::sleep(AGAIN).await;
                Put::Again
            }
        }
    }

    /// Take the page off the picture.
    pub async fn finish(self, p: &Player) {
        if let Some(o) = self.on {
            p.page_wipe(o).await;
        }
    }
}

impl Player {
    /// Whether a page can be shown now: a web page has the display to
    /// itself, and without a video there has to be the black screen.
    pub(super) fn page_possible(&self) -> Result<(), PlayerError> {
        if self.web_session().is_some() {
            return Err(PlayerError::BadRequest("a web page is on the TV: close it first".into()));
        }
        if self.active_video().is_none() && !self.display.draws() {
            return Err(PlayerError::BadRequest(
                "without a video there is no picture to show it on ([display] black_screen = false)".into(),
            ));
        }
        Ok(())
    }

    /// Before a page opens: it can be shown, the TV is on and shows the
    /// player, and the black screen is there if it was switched off as
    /// idle. `force`: also if the TV shows another source.
    pub(super) async fn page_ready(&self, force: bool) -> Result<(), PlayerError> {
        self.page_possible()?;
        if !self.on_screen() {
            let _op = self.op.lock().await;
            self.prepare_tv(force).await?;
        }
        let power = self.power.clone();
        let _ = tokio::task::spawn_blocking(move || power.playback_started()).await;
        Ok(())
    }

    /// Where to draw now, and how large; `None`: nowhere at the moment (a
    /// video is starting, the TV is coming on).
    async fn page_surface(&self, exact: bool) -> Option<(Surface, Size)> {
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
        // Something about to play has set its own display mode, or will.
        let readable = self.starting.lock().unwrap().is_none();
        let size = tokio::task::spawn_blocking(move || {
            d.size(readable).or_else(|| {
                // Not there yet: the TV has only just come on.
                d.refresh();
                d.size(readable)
            })
        });
        let (w, h) = size.await.ok()??;
        Some((Surface::Black, black_size(w, h)))
    }

    /// Whether the page is still where it was drawn.
    pub(super) fn page_there(&self, s: &Surface) -> bool {
        match (s, self.active_video()) {
            (Surface::Video(m), Some(a)) => Arc::ptr_eq(m, &a.mpv) && !m.has_exited(),
            (Surface::Black, None) => self.display.shows_picture(),
            _ => false,
        }
    }

    /// The file a page is handed to mpv in: next to the admin socket, in
    /// memory (`/run`) and within the sandbox.
    fn page_file(&self) -> PathBuf {
        self.cfg.network.admin_socket.with_file_name("page.bgra")
    }

    /// Bring one picture of a page to the TV; `picture` draws it.
    async fn page_put(
        &self,
        surface: &Surface,
        size: Size,
        picture: impl FnOnce() -> Canvas + Send + 'static,
    ) -> Result<(), MpvError> {
        let file = matches!(surface, Surface::Video(_)).then(|| self.page_file());
        let display = self.display.clone();
        let (w, h) = size.draw;
        let done = tokio::task::spawn_blocking(move || -> std::io::Result<bool> {
            let pixels = picture().bgra();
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
            "name": "overlay-add", "id": PICTURE_OVERLAY, "x": 0, "y": 0, "file": self.page_file(), "offset": 0,
            "fmt": "bgra", "w": w, "h": h, "stride": w * 4,
        });
        if size.draw != size.show {
            (cmd["dw"], cmd["dh"]) = (json!(size.show.0), json!(size.show.1));
        }
        mpv.command(cmd).await.map(|_| ())
    }

    /// mpv draws its cards (a jump, a pause, another track) below the
    /// page: the page shows them.
    async fn page_cover(self: &Arc<Self>, s: &Surface) {
        let Surface::Video(mpv) = s else { return };
        let me = Arc::downgrade(self);
        let by = move |card: &crate::video::card::Card, ms: u64| {
            let (heading, text, level) = card.brief();
            me.upgrade().is_some_and(|me| me.page_message(&heading, &text, level, ms))
        };
        mpv.cover(Some(Arc::new(by))).await;
    }

    /// Take the page off the picture.
    async fn page_wipe(&self, s: Surface) {
        match s {
            Surface::Video(mpv) => {
                if !mpv.has_exited() {
                    mpv.cover(None).await;
                    let _ = mpv.command(json!(["overlay-remove", PICTURE_OVERLAY])).await;
                }
                let _ = std::fs::remove_file(self.page_file());
            }
            Surface::Black => {
                let d = self.display.clone();
                let _ = tokio::task::spawn_blocking(move || d.clear()).await;
            }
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
}
