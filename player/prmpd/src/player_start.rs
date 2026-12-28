//! Starting something, and what ends for it: the one way that films,
//! channels, recordings, online videos, web pages (and the stream mpv takes
//! from one), the radio and music go.
//!
//! 1. What is to play is found first: a wrong request changes nothing.
//! 2. [`Player::take_over`]: the TV is on and shows the player (or the start
//!    is refused, and nothing has changed); then what plays ends.
//! 3. [`Player::play_in_mpv`] and [`Player::now_in_mpv`], or the browser, or
//!    the audio engine.
//! 4. What ends or fails: [`Player::back_to_music`].
//!
//! All of it with `op` held, the lock of whatever changes what plays. Only
//! the newest [`Wish`] has its turn: who taps around while a video takes its
//! time to start does not get all of it played one after the other.

use std::sync::atomic::{AtomicBool, Ordering};

use super::*;
use crate::video::card::Card;
use crate::video::mpv::{Mpv, MpvError, State};
use crate::video::picture::Plan;
use crate::video::{Active, Target, Videos};

/// The TV takes longer than this to come on: the apps show it for music and
/// radio, too (a video says so at once).
const TV_SLOW: Duration = Duration::from_millis(700);

/// What someone chose to play, or that they stop it. A newer one passes
/// it: it does not start any more if it still waits for `op`, nor if its
/// video is still looked up.
pub(super) struct Wish {
    no: u64,
    last: tokio::sync::watch::Receiver<u64>,
}

impl Wish {
    pub fn passed(&self) -> bool {
        *self.last.borrow() != self.no
    }

    /// Return once a newer one has come.
    pub async fn passes(&mut self) {
        let no = self.no;
        if self.last.wait_for(|n| *n != no).await.is_err() {
            std::future::pending().await
        }
    }
}

/// While something is being started (waking the TV, reading a disc, opening
/// a stream), the status says so in `starting`: `{kind, id, name, phase}`;
/// dropped (success or failure), it is gone.
pub(crate) struct Starting<'a> {
    player: &'a Player,
    what: Value,
    /// Only sound (music, the radio): shown while the TV is slow to come on.
    sound: bool,
    /// The status says so now.
    shown: AtomicBool,
}

impl Starting<'_> {
    /// What is started, by name.
    pub fn name(&self) -> &str {
        self.what["name"].as_str().unwrap_or_default()
    }

    /// Another one is started in its place.
    pub fn instead(&mut self, id: Value, name: &str) {
        self.what["id"] = id;
        self.what["name"] = json!(name);
        self.phase("opening");
    }

    /// The step under way: `preparing`, `tv` (switching the TV on) or `opening`.
    pub fn phase(&self, phase: &str) {
        let mut what = self.what.clone();
        what["phase"] = json!(phase);
        self.shown.store(true, Ordering::SeqCst);
        *self.player.starting.lock().unwrap() = Some(what);
        self.player.emit_status();
    }
}

impl Drop for Starting<'_> {
    fn drop(&mut self) {
        if self.shown.load(Ordering::SeqCst) {
            self.player.starting.lock().unwrap().take();
            self.player.emit_status();
        }
    }
}

/// What is on, the one answer to it ([`Player::on_now`]).
pub(super) enum OnNow {
    Web(Arc<super::web_ctl::WebSession>),
    /// A film, a recording, an online video or a channel.
    Video(Box<Active>),
    Radio(Arc<super::radio_ctl::RadioSession>),
    /// Nothing else, so the music queue: playing, paused or stopped.
    Music(Status),
}

impl Player {
    /// Mark a video, channel or page as being started; see [`Starting`].
    /// Whoever chose it wants to see it: a page over the picture closes.
    pub(crate) fn starting(&self, kind: &str, id: Value, name: &str) -> Starting<'_> {
        self.layer_close();
        let s = self.starts(kind, id, name, false);
        s.phase("preparing");
        s
    }

    /// The same for something to listen to: a page on the TV stays, and
    /// only a TV slow to come on is worth showing.
    pub(super) fn starting_sound(&self, kind: &str, id: Value, name: &str) -> Starting<'_> {
        self.starts(kind, id, name, true)
    }

    /// The same for what follows by itself ([`Player::follow_on`]).
    pub(super) fn starting_next(&self, kind: &str, id: Value, name: &str) -> Starting<'_> {
        self.starts(kind, id, name, false)
    }

    fn starts(&self, kind: &str, id: Value, name: &str, sound: bool) -> Starting<'_> {
        let what = json!({"kind": kind, "id": id, "name": name});
        Starting { player: self, what, sound, shown: AtomicBool::new(false) }
    }

    /// Something new is asked for.
    pub(super) fn wish(&self) -> Wish {
        let mut no = 0;
        self.wishes.send_modify(|n| {
            *n += 1;
            no = *n;
        });
        Wish { no, last: self.wishes.subscribe() }
    }

    /// What was asked for last.
    pub(super) fn last_wish(&self) -> Wish {
        let last = self.wishes.subscribe();
        let no = *last.borrow();
        Wish { no, last }
    }

    /// `op`, for `wish`; `None`: a newer one came while it was waited for,
    /// and counts instead.
    pub(super) async fn turn(&self, wish: Wish) -> Option<tokio::sync::MutexGuard<'_, ()>> {
        let op = self.op.lock().await;
        if wish.passed() {
            tracing::info!("not started: something newer was asked for meanwhile");
            return None;
        }
        Some(op)
    }

    /// A video, a channel or a page is being started, and not yet there.
    pub(super) fn video_starting(&self) -> bool {
        const KINDS: [&str; 5] = ["video", "channel", "recording", "online", "web"];
        let starting = self.starting.lock().unwrap();
        starting.as_ref().and_then(|s| s["kind"].as_str()).is_some_and(|k| KINDS.contains(&k))
    }

    /// What is on, playing or paused.
    pub(super) fn on_now(&self) -> OnNow {
        if let Some(s) = self.web_session() {
            OnNow::Web(s)
        } else if let Some(a) = self.active_video() {
            OnNow::Video(Box::new(a))
        } else if let Some(r) = self.radio_session() {
            OnNow::Radio(r)
        } else {
            OnNow::Music(self.state.lock().unwrap().status)
        }
    }

    /// Follow one mpv run to its end: what it reports goes out as status
    /// events, at most ten a second, and if it is still `silent` after
    /// `patience`, it is given up, with `why` as the error.
    pub(super) async fn attend(
        self: &Arc<Self>,
        mpv: &Arc<Mpv>,
        patience: Duration,
        silent: impl Fn() -> bool + Send + 'static,
        why: &'static str,
    ) -> State {
        let (p, mut changes) = (self.clone(), mpv.changes());
        let news = tokio::spawn(async move {
            while changes.changed().await.is_ok() {
                p.emit_status();
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        });
        let m = mpv.clone();
        let stall = tokio::spawn(async move {
            tokio::time::sleep(patience).await;
            if !m.has_exited() && silent() {
                m.give_up(why).await;
            }
        });
        let end = mpv.wait().await;
        news.abort();
        stall.abort();
        end
    }

    /// Whether a video or page is on (or paused) or the radio plays, and the TV
    /// is not known to be off: the TV shows the player. One paused because the
    /// TV was switched off, or went to another input, does not count: what is
    /// chosen next has to wake the TV, or it would play unseen.
    pub(super) fn on_screen(&self) -> bool {
        let on = match self.on_now() {
            OnNow::Web(_) | OnNow::Video(_) => true,
            OnNow::Radio(_) => self.radio_active(),
            OnNow::Music(_) => false,
        };
        on && !self.power.tv_off() && !(self.cfg.cec.pause_on_source_change && self.power.tv_elsewhere())
    }

    /// Before something starts: the TV on and showing the player
    /// ([`crate::power::Power::prepare_blocking`]).
    ///
    /// Someone chose what to play: what the TV coming on (woken here) would
    /// start by itself is forgotten (it could follow, and replace what was
    /// chosen).
    pub(super) async fn prepare_tv(&self, force: bool) -> Result<(), PlayerError> {
        let was = self.tv_back.lock().unwrap().take();
        let power = self.power.clone();
        let r = tokio::task::spawn_blocking(move || power.prepare_blocking(force))
            .await
            .map_err(|e| PlayerError::BadRequest(e.to_string()))
            .and_then(|r| r.map_err(PlayerError::from));
        if r.is_err() {
            // Refused (the TV shows another source): as before.
            self.tv_back.lock().unwrap().restore(was);
        }
        r
    }

    /// Room for what `starting` stands for: the TV ready, unless it shows
    /// the player already (a refusal, "the TV shows another source", changes
    /// nothing); then what plays ends, and the music pauses. False: a newer
    /// wish came meanwhile (a TV takes its time to come on), so this one is
    /// given up.
    pub(super) async fn take_over(&self, starting: &Starting<'_>, force: bool) -> Result<bool, PlayerError> {
        let wish = self.last_wish();
        self.make_room(starting, force).await?;
        if self.state.lock().unwrap().status == Status::Playing {
            self.halt(Status::Paused);
            self.save();
        }
        if wish.passed() {
            self.give_up(starting);
            return Ok(false);
        }
        if !starting.sound {
            starting.phase("opening");
        }
        Ok(true)
    }

    /// `starting` does not start after all: it was stopped, or something
    /// newer was asked for.
    pub(super) fn give_up(&self, starting: &Starting<'_>) {
        tracing::info!("\"{}\" given up before it started: stopped, or something newer was asked for", starting.name());
        if starting.sound {
            // Kept open for the next station. (A page on the TV stays.)
            blocking(|| self.engine.stop());
        } else {
            self.display.clear();
        }
        self.back_to_music();
    }

    /// [`Player::take_over`] for the music, which goes on in its own queue.
    pub(super) async fn make_room(&self, starting: &Starting<'_>, force: bool) -> Result<(), PlayerError> {
        if !self.on_screen() {
            if !starting.sound {
                starting.phase("tv");
            }
            let ready = self.prepare_tv(force);
            tokio::pin!(ready);
            tokio::select! {
                r = &mut ready => r?,
                () = tokio::time::sleep(TV_SLOW) => {
                    if starting.sound {
                        starting.phase("tv");
                    }
                    ready.await?;
                }
            }
        }
        // A video: black until the next has the display.
        if let Some(v) = self.videos.clone()
            && self.video_end(&v).await
        {
            self.display_back().await;
        }
        if self.web_end().await {
            self.display_back().await;
        }
        // From one station to the next, the audio output stays open.
        self.radio_end(starting.what["kind"] != "radio").await;
        // The lights follow music and radio alike.
        if starting.sound {
            self.after_video();
        }
        Ok(())
    }

    /// After a video ended for the next: black until the next has the
    /// display, waiting until it is free (see
    /// [`crate::display::Display::acquire_settled`]); otherwise the next
    /// mpv may fail to start its video output.
    pub(super) async fn display_back(&self) {
        let d = self.display.clone();
        let _ = tokio::task::spawn_blocking(move || d.acquire_settled(DISPLAY_SETTLE)).await;
    }

    /// Give the display to mpv. A display mode change is made on the black
    /// screen first and the TV given time to follow (its HDMI link, and
    /// with it the audio it announces, drop for a moment), so that mpv
    /// starts in a settled mode.
    ///
    /// A file's disk is woken first (see [`crate::video::wake`]).
    async fn hand_over(&self, videos: &Videos, target: &Target, plan: &mut Plan) {
        if let Some(path) = target.local_path().map(|p| p.to_path_buf()) {
            let _ = tokio::task::spawn_blocking(move || crate::video::wake::wake(&path)).await;
        }
        if let Some(mode) = plan.picture.mode.clone() {
            let had_sink = videos.has_sink().await;
            let d = self.display.clone();
            if tokio::task::spawn_blocking(move || d.switch_mode(&mode)).await.unwrap_or(false) {
                videos.settle(had_sink).await;
                plan.switched = true;
            }
        }
        // A number just typed stays while mpv starts, and what starts.
        if self.number_on_black().await || self.start_on_black().await {
            self.display.release_drawn();
        } else {
            self.display.release();
        }
    }

    /// What is being started, on the black screen: an online video takes
    /// seconds to look up, and the TV would show nothing meanwhile. False:
    /// nothing that takes long, the picture is switched off, or there is no
    /// black screen.
    pub(super) async fn start_on_black(&self) -> bool {
        if self.videos.as_ref().is_some_and(|v| v.picture_off.load(Ordering::SeqCst)) {
            return false;
        }
        let name = {
            let starting = self.starting.lock().unwrap();
            starting.as_ref().filter(|s| s["kind"] == "online").and_then(|s| s["name"].as_str().map(str::to_string))
        };
        let Some(name) = name else { return false };
        let (d, card) = (self.display.clone(), Card::starts(&name, self.lang(), None));
        tokio::task::spawn_blocking(move || super::info_ctl::draw_message(&d, &card, false)).await.unwrap_or(false)
    }

    /// The same over mpv's still black picture, until it plays.
    fn show_start(&self, videos: &Videos, a: &Active) {
        if a.online.is_some() && !videos.picture_off.load(Ordering::SeqCst) {
            let mpv = a.mpv.clone();
            tokio::spawn(async move { mpv.show_start().await });
        }
    }

    /// Start mpv for `target`, planned beforehand (while the black screen
    /// still hides the console): the display is handed over, the lights
    /// leave the music. What the caller does with the mpv it gets:
    /// [`Player::now_in_mpv`].
    async fn launch(
        &self,
        videos: &Videos,
        target: &Target,
        start_ms: u64,
        mut plan: Plan,
    ) -> Result<Arc<Mpv>, MpvError> {
        if let Some(e) = plan.refused {
            self.display.clear();
            return Err(MpvError::Refused(e));
        }
        self.hand_over(videos, target, &mut plan).await;
        if let Some(l) = &self.lights {
            l.suspend(true);
        }
        // The guide's reader leaves the box its channel comes from.
        if let Some(t) = videos.channels.as_ref().map(|c| c.tuner.clone()).filter(|t| t.wanted()) {
            t.left().await;
        }
        videos.start_with(plan, target.clone(), start_ms, self.mpv_volume()).await
    }

    /// Play `target` in mpv, from `start_ms` on ([`Player::take_over`] made
    /// room for it). A disc image of the other kind than detected is tried
    /// as that; the target that plays is returned. `name`: for the error.
    pub(super) async fn play_in_mpv(
        &self,
        videos: &Videos,
        target: Target,
        start_ms: u64,
        plan: Plan,
        name: &str,
    ) -> Result<(Arc<Mpv>, Target), PlayerError> {
        let mut played = target.clone();
        let mut started = self.launch(videos, &target, start_ms, plan).await;
        if let (Err(MpvError::Exited(_)), Some(other)) = (&started, target.other_disc()) {
            tracing::info!("{name}: not playable as {target:?}; trying the other disc format");
            self.display_back().await;
            let plan = videos.plan(&other).await;
            started = self.launch(videos, &other, start_ms, plan).await;
            played = other;
        }
        match started {
            Ok(m) => Ok((m, played)),
            Err(e) => {
                self.back_to_music();
                Err(match e {
                    MpvError::Refused(e) => PlayerError::Online(name.to_string(), e),
                    e => PlayerError::Video(format!("{name}: {e}")),
                })
            }
        }
    }

    /// `a` is what plays now; follow it to its end. `start_ms`: where it
    /// started; `other_tried`: the other disc format was tried already.
    pub(super) fn now_in_mpv(self: &Arc<Self>, videos: Arc<Videos>, a: Active, start_ms: u64, other_tried: bool) {
        a.label_mpv(self.lang());
        self.show_start(&videos, &a);
        *videos.active.lock().unwrap() = Some(a.clone());
        self.power.playback_started();
        tokio::spawn(self.clone().video_watch(videos, a, start_ms, other_tried));
        self.emit_status();
    }

    /// Whether `a` is what plays (or is to play), and nobody ended it.
    pub(super) fn still_current(&self, a: &Active) -> bool {
        !a.stopping.load(Ordering::SeqCst) && self.active_video().is_some_and(|x| Arc::ptr_eq(&x.mpv, &a.mpv))
    }

    /// The next mpv run after `a` ended by itself (the next video of a
    /// list, the next episode, another try), named by `starting`: black
    /// while it is planned, for an online video's lookup takes seconds. `op`
    /// is taken only to begin and to start it: someone may stop or choose
    /// something else meanwhile, and that counts (`None`). An error: mpv did
    /// not start; `a` stays what is on. `next` says what plays.
    pub(super) async fn follow_on(
        self: &Arc<Self>,
        videos: &Videos,
        a: &Active,
        starting: &Starting<'_>,
        target: Target,
        start_ms: u64,
        next: impl FnOnce(Active) -> Active,
    ) -> Option<Result<Active, MpvError>> {
        {
            let _op = self.op.lock().await;
            if !self.still_current(a) {
                return None;
            }
            starting.phase("opening");
            self.display_back().await;
            self.start_on_black().await;
        }
        let plan = loop {
            let mut wish = self.last_wish();
            tokio::select! {
                plan = videos.plan(&target) => break plan,
                () = wish.passes() => {}
            }
            // Someone ends it: no need to look further. (Or tried to.)
            let _op = self.op.lock().await;
            if !self.still_current(a) {
                return None;
            }
        };
        let _op = self.op.lock().await;
        if !self.still_current(a) {
            return None;
        }
        let mpv = match self.launch(videos, &target, start_ms, plan).await {
            Ok(m) => m,
            Err(e) => {
                tracing::warn!("{}: {e}", starting.name());
                return Some(Err(e));
            }
        };
        let run = next(Active { mpv, target, ..a.clone() });
        run.label_mpv(self.lang());
        self.show_start(videos, &run);
        *videos.active.lock().unwrap() = Some(run.clone());
        Some(Ok(run))
    }

    /// Music (or nothing) again after a video or a page: the lights may
    /// follow it, and the next video starts with its picture.
    pub(super) fn after_video(&self) {
        if let Some(l) = &self.lights {
            l.suspend(false);
        }
        if let Some(v) = &self.videos {
            v.picture_off.store(false, Ordering::SeqCst);
        }
    }

    /// A video or page is over, or did not start: the display is black, the
    /// idle time begins.
    pub(super) fn back_to_music(&self) {
        self.display.acquire();
        self.after_video();
        self.power.playback_idle();
        self.emit_status();
    }
}
