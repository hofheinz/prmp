//! The black screen, which mpv needs to take over for videos: only one
//! process can be DRM master. After mpv exits the kernel may still hold the
//! output for a moment (and shows its console), so taking it back is retried.
//! After a long idle time the picture is switched off altogether. While no
//! video plays, the information pages are drawn on it ([`Display::show`]).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long to keep trying to get the display back after mpv.
const RETRY_FOR: Duration = Duration::from_secs(10);
const RETRY_EVERY: Duration = Duration::from_millis(250);
/// What was drawn when the display was given up is taken off after this.
const DRAWN_FOR: Duration = Duration::from_secs(3);
/// Between tries while waiting for the display (see `acquire_settled`).
const RETRY_SHORT: Duration = Duration::from_millis(100);

#[derive(Default)]
struct Screen {
    black: Option<prmp_display::BlackScreen>,
    /// The picture is switched off (idle).
    blanked: bool,
    /// Given to mpv ([`Display::release`]) and not taken back since; the
    /// black screen is kept meanwhile (without the output).
    released: bool,
    /// The output was connected at the last [`Display::check_hotplug`].
    connected: bool,
}

pub struct Display {
    enabled: bool,
    connector: Option<String>,
    screen: Mutex<Screen>,
    /// Bumped by every acquire and release: a retry loop from an older
    /// acquire gives up.
    generation: AtomicU64,
    /// The black screen was shown at least once: the output works, so a
    /// failure right after mpv is the output still being busy.
    worked: AtomicBool,
}

impl Display {
    pub fn new(enabled: bool, connector: Option<String>) -> Self {
        let d = Display {
            enabled,
            connector,
            screen: Mutex::default(),
            generation: AtomicU64::new(0),
            worked: AtomicBool::new(false),
        };
        if let Err(e) = d.try_acquire(None)
            && d.enabled
        {
            tracing::warn!("black screen unavailable: {e}");
        }
        d
    }

    /// Take the output; with `generation`, only if no acquire or release
    /// came since (checked under the lock, which release holds too).
    fn try_acquire(&self, generation: Option<u64>) -> Result<(), prmp_display::Error> {
        if !self.enabled {
            return Ok(());
        }
        let mut s = self.screen.lock().unwrap();
        if generation.is_some_and(|g| g != self.generation.load(Ordering::SeqCst)) {
            return Ok(());
        }
        // Kept under mpv: the output back, without the TV resyncing. Busy
        // while mpv still holds it; another failure: a black screen anew,
        // as before.
        if s.released
            && let Some(b) = s.black.as_mut()
        {
            // What was drawn for the start (mpv may have ended at once).
            if let Err(e) = b.clear() {
                tracing::debug!("display: black after a video: {e}");
            }
            match b.take_back() {
                Ok(()) => {}
                // Never master on this device (EACCES): the kernel gives it
                // back only to a former master; a new one, below.
                Err(prmp_display::Error::Io(e)) if e.kind() != std::io::ErrorKind::PermissionDenied => {
                    return Err(e.into());
                }
                Err(e) => {
                    tracing::debug!("black screen back: {e}");
                    s.black = None;
                }
            }
        }
        s.released = false;
        if s.black.is_none() {
            s.black = Some(prmp_display::BlackScreen::new(self.connector.as_deref())?);
            s.blanked = false;
            s.connected = true;
            self.worked.store(true, Ordering::SeqCst);
        }
        Ok(())
    }

    /// Show black now, waiting (at most `limit`) while the output is still
    /// busy because the mpv that just exited has not let go of it yet:
    /// the next mpv would fail to start its video output meanwhile. False
    /// if the black screen could not be shown (no HDMI output found: no
    /// waiting then). Blocks; for switching from one video to the next.
    pub fn acquire_settled(&self, limit: Duration) -> bool {
        if !self.enabled {
            return true;
        }
        self.generation.fetch_add(1, Ordering::SeqCst);
        let start = std::time::Instant::now();
        loop {
            match self.try_acquire(None) {
                Ok(()) => {
                    if start.elapsed() >= RETRY_SHORT {
                        tracing::info!("the display was free again after {:?}", start.elapsed());
                    }
                    return true;
                }
                Err(prmp_display::Error::Io(e)) if start.elapsed() < limit && self.worked.load(Ordering::SeqCst) => {
                    tracing::debug!("display still busy: {e}");
                    std::thread::sleep(RETRY_SHORT);
                }
                Err(e) => {
                    tracing::warn!("black screen unavailable after {:?}: {e}", start.elapsed());
                    return false;
                }
            }
        }
    }

    /// Show black (again), if configured; retried in the background while
    /// the output is still busy (mpv just exited).
    pub fn acquire(self: &Arc<Self>) {
        if !self.enabled {
            return;
        }
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        if self.try_acquire(None).is_ok() {
            return;
        }
        let d = self.clone();
        std::thread::spawn(move || {
            let start = std::time::Instant::now();
            loop {
                std::thread::sleep(RETRY_EVERY);
                if d.generation.load(Ordering::SeqCst) != generation {
                    return; // released or acquired again meanwhile
                }
                match d.try_acquire(Some(generation)) {
                    Ok(()) => {
                        tracing::debug!("black screen back after {:?}", start.elapsed());
                        return;
                    }
                    Err(e) if start.elapsed() >= RETRY_FOR => {
                        tracing::warn!("black screen unavailable: {e}");
                        return;
                    }
                    Err(_) => {}
                }
            }
        });
    }

    /// Give the display up (for mpv, or the browser), keeping the black
    /// screen: see [`prmp_display::BlackScreen::yield_output`].
    pub fn release(&self) {
        self.give_up(false);
    }

    /// The same with what is drawn on the black screen: it stays on the TV
    /// until mpv is there, and is black again by the time mpv ends, which
    /// shows this screen once more.
    pub fn release_drawn(self: &Arc<Self>) {
        let generation = self.give_up(true);
        let d = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(DRAWN_FOR);
            let mut s = d.screen.lock().unwrap();
            if d.generation.load(Ordering::SeqCst) == generation
                && let Some(Err(e)) = s.black.as_mut().map(|b| b.clear())
            {
                tracing::debug!("display: black under a video: {e}");
            }
        });
    }

    fn give_up(&self, drawn: bool) -> u64 {
        let mut s = self.screen.lock().unwrap();
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        if let Some(b) = s.black.as_mut() {
            // The TV shows this again for a moment when mpv ends.
            if !drawn && let Err(e) = b.clear() {
                tracing::debug!("display: black before a video: {e}");
            }
            b.yield_output();
        }
        s.blanked = false;
        s.released = true;
        generation
    }

    /// Show black in display mode `name` (one of the TV's, as
    /// `prmp_display::Mode::name` gives it), before mpv takes the display
    /// in that mode: the TV then switches while black, and mpv finds the
    /// mode set. False if nothing changed (the mode is shown already, or
    /// there is no black screen).
    pub fn switch_mode(&self, name: &str) -> bool {
        let mut s = self.screen.lock().unwrap();
        if s.blanked || s.released {
            return false;
        }
        let Some(d) = s.black.as_mut() else { return false };
        match d.set_mode(name) {
            Ok(changed) => changed,
            Err(e) => {
                tracing::debug!("display mode {name}: {e}");
                false
            }
        }
    }

    /// Re-set the mode after the TV came back (HDMI hot-plug); not while
    /// the picture is switched off. No black screen yet (the TV was off,
    /// without hotplug, when prmpd started, or did not come back after a
    /// video): shown now, unless the display is mpv's.
    pub fn refresh(&self) {
        let mut s = self.screen.lock().unwrap();
        if s.blanked {
            return;
        }
        let released = s.released;
        match s.black.as_mut() {
            Some(_) if released => {}
            Some(d) => {
                if let Err(e) = d.refresh() {
                    tracing::debug!("display refresh: {e}");
                }
            }
            None if self.enabled && !released => match prmp_display::BlackScreen::new(self.connector.as_deref()) {
                Ok(b) => {
                    s.black = Some(b);
                    s.connected = true;
                    self.worked.store(true, Ordering::SeqCst);
                    tracing::info!("black screen shown (the TV is there now)");
                }
                Err(e) => tracing::debug!("black screen: {e}"),
            },
            None => {}
        }
    }

    /// Called every half minute: show black once a TV is plugged in or
    /// switched on, and again when it comes back after dropping hotplug.
    /// With CEC, the bus says so sooner ([`Display::refresh`]); this is for
    /// displays and set-ups without it. Does nothing while mpv has the
    /// output or the picture is off.
    pub fn check_hotplug(&self) {
        let mut s = self.screen.lock().unwrap();
        if !self.enabled || s.released || s.blanked {
            return;
        }
        let was = s.connected;
        s.connected = match s.black.as_mut() {
            None => match prmp_display::BlackScreen::new(self.connector.as_deref()) {
                Ok(b) => {
                    s.black = Some(b);
                    self.worked.store(true, Ordering::SeqCst);
                    tracing::info!("black screen shown (a display is connected now)");
                    true
                }
                Err(e) => {
                    tracing::trace!("black screen: {e}");
                    false
                }
            },
            Some(d) => {
                let now = d.connected();
                if now && !was {
                    match d.refresh() {
                        Ok(()) => tracing::info!("the display is back: black screen again"),
                        Err(e) => tracing::debug!("display refresh: {e}"),
                    }
                }
                now
            }
        };
    }

    /// Switch the picture off (idle): the TV sees no signal.
    pub fn blank(&self) {
        let mut s = self.screen.lock().unwrap();
        if s.blanked || s.released {
            return;
        }
        if let Some(d) = s.black.as_mut() {
            match d.blank() {
                Ok(()) => {
                    s.blanked = true;
                    tracing::info!("display off");
                }
                Err(e) => tracing::warn!("could not switch the display off: {e}"),
            }
        }
    }

    /// The black picture again after [`Display::blank`].
    pub fn wake(&self) {
        let mut s = self.screen.lock().unwrap();
        if !s.blanked || s.released {
            return;
        }
        if let Some(d) = s.black.as_mut() {
            match d.refresh() {
                Ok(()) => {
                    s.blanked = false;
                    tracing::info!("display on");
                }
                Err(e) => tracing::warn!("could not switch the display on: {e}"),
            }
        }
    }

    /// Whether pages can be drawn on the black screen at all (`[display]
    /// black_screen`).
    pub fn draws(&self) -> bool {
        self.enabled
    }

    /// The size of the display mode, if a picture can be shown now: the
    /// black screen is there, on, and not given to mpv. With `readable`, a
    /// mode too small for text (left over from a DVD) gives way to a
    /// larger one first. Blocks.
    pub fn size(&self, readable: bool) -> Option<(u32, u32)> {
        let mut s = self.screen.lock().unwrap();
        if s.blanked || s.released {
            return None;
        }
        let b = s.black.as_mut()?;
        if readable
            && let Some(mode) = b.text_mode()
            && let Err(e) = b.set_mode(&mode)
        {
            tracing::debug!("display mode {mode}: {e}");
        }
        Some(b.size())
    }

    /// Show a picture in place of the black. False if there is no black
    /// screen to draw on now. Blocks.
    pub fn show(&self, picture: prmp_display::Picture) -> bool {
        let mut s = self.screen.lock().unwrap();
        if s.blanked || s.released {
            return false;
        }
        let Some(b) = s.black.as_mut() else { return false };
        if let Err(e) = b.show(picture) {
            tracing::debug!("display: picture: {e}");
            return false;
        }
        true
    }

    /// Let the picture `from`, which is shown, pass into `to` within
    /// `time`; at once as soon as `go_on` says no. Both as large as the
    /// screen. False if there is no black screen to draw on. Blocks that
    /// long.
    pub fn fade(
        &self,
        from: &prmp_display::Picture,
        to: prmp_display::Picture,
        time: Duration,
        go_on: impl Fn() -> bool,
    ) -> bool {
        let began = std::time::Instant::now();
        let mut steps = 0u32;
        while go_on() {
            let t = began.elapsed().as_secs_f32() / time.as_secs_f32().max(0.01);
            if t >= 1.0 {
                break;
            }
            // Slow at both ends.
            let share = (t * t * (3.0 - 2.0 * t) * 256.0) as u16;
            {
                let mut s = self.screen.lock().unwrap();
                if s.blanked || s.released {
                    return false;
                }
                let Some(b) = s.black.as_mut() else { return false };
                if let Err(e) = b.mix(from, &to, share) {
                    tracing::debug!("display: fading: {e}");
                    return false;
                }
            }
            steps += 1;
            // No more often than the TV shows a picture.
            let next = Duration::from_millis(16) * steps;
            std::thread::sleep(next.saturating_sub(began.elapsed()));
        }
        tracing::debug!("display: faded in {steps} steps, {:?}", began.elapsed());
        self.show(to)
    }

    /// Whether the picture of [`Display::show`] is still there (not after
    /// a video, or a change of mode).
    pub fn shows_picture(&self) -> bool {
        self.screen.lock().unwrap().black.as_ref().is_some_and(|b| b.shows_picture())
    }

    /// Black again after [`Display::show`]. Blocks.
    pub fn clear(&self) {
        let mut s = self.screen.lock().unwrap();
        if let Some(b) = s.black.as_mut()
            && let Err(e) = b.clear()
        {
            tracing::debug!("display: black after a picture: {e}");
        }
    }
}
