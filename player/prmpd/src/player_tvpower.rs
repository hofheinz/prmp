//! The TV switched off and on again (0.7.25), as on an old TV: nothing
//! plays while it is off, and switching it on brings back live TV (or what
//! was on), never a paused live programme.
//!
//! Off: live TV and radio stop (nothing is received or cached); a film, a
//! recording or music pauses (or stops, or the TV is woken again:
//! `on_tv_standby`). On: [`comeback`] decides by `[cec] tv_on`, or, if
//! nothing was on before, by `[cec] tv_on_idle` (0.8.32).
//!
//! "On" is a TV that reports it is on. If the same messages say which input
//! it shows, that decides at once: ours, start; another, wait until the TV
//! selects ours. If they do not, start after `tv_on_wait_ms` unless another
//! device took the TV meanwhile.

use super::radio_ctl::RadioPick;
use super::tv_ctl::Pick;
use super::web_ctl::WebPick;
use super::{Player, PlayerError, Reaction, Status, TvWatch, standby_reaction};
use crate::config::{OnTvStandby, TvOn, TvOnIdle};
use serde_json::json;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What was on when the TV went off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WasOn {
    /// A live TV channel (playing or paused).
    Live,
    /// A radio station (playing or paused).
    Radio,
    /// A film, a recording or music.
    Stored,
    /// A web page (or its stream in mpv, §8.13zd).
    Web,
    /// Nothing (paused music counts as nothing), 0.8.32.
    Nothing,
}

/// What to start when the TV is on again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comeback {
    LiveTv,
    Radio,
    /// The web page opened last, afresh.
    Web,
    /// What was on waits, paused.
    Nothing,
    /// A blank screen: what still waits (a paused film) stops.
    Blank,
}

/// What starts, given what was on, `tv_on`, `tv_on_idle` (for when nothing
/// was) and whether live TV is enabled (without it, radio stays radio and
/// the rest waits).
pub fn comeback(was: WasOn, mode: TvOn, idle: TvOnIdle, live_tv: bool) -> Comeback {
    if was == WasOn::Nothing {
        return match idle {
            TvOnIdle::LiveTv if live_tv => Comeback::LiveTv,
            TvOnIdle::Radio => Comeback::Radio,
            TvOnIdle::LiveTv | TvOnIdle::Blank => Comeback::Nothing,
        };
    }
    match (mode, was) {
        (TvOn::Blank, _) => Comeback::Blank,
        (TvOn::LiveTv, WasOn::Radio) if !live_tv => Comeback::Radio,
        (TvOn::LiveTv, WasOn::Web) if !live_tv => Comeback::Web,
        (TvOn::LiveTv, _) if live_tv => Comeback::LiveTv,
        (_, WasOn::Live) if live_tv => Comeback::LiveTv,
        (TvOn::Resume, WasOn::Radio) => Comeback::Radio,
        (TvOn::Resume, WasOn::Web) => Comeback::Web,
        _ => Comeback::Nothing,
    }
}

/// A TV that comes on without naming its input: at least this long for
/// the messages that do (they come right after "on").
const GRACE: Duration = Duration::from_millis(300);
/// Standby reports this close together, without "on" between, are one
/// "off".
const REPEAT: Duration = Duration::from_secs(30);

/// So long after our `<Standby>` the TV may still say it is on, and
/// ignores being woken.
pub const GOING_OFF: Duration = Duration::from_secs(5);

/// Why the TV no longer shows us.
#[derive(Debug, Clone, Copy)]
pub enum Away {
    /// It went to standby. `Some`: what we saw of it, for `rewake`; `None`
    /// (it went dark after another device's standby): never woken again.
    Standby(Option<TvWatch>),
    /// It shows another input or one of its own apps (0.7.27).
    Input,
}

/// What was on when the TV went off, until the TV is on again.
#[derive(Debug, Default)]
pub struct TvBack {
    pub was: Option<WasOn>,
    /// When the TV last went off: its standby comes twice (the report and
    /// the broadcast), and another device's may follow.
    pub off_at: Option<Instant>,
    /// Counts "on" reports: a timer started by an older one does nothing.
    pub armed: u64,
}

impl TvBack {
    /// Forget what was on: something was chosen to play. Timers waiting to
    /// start it do nothing any more.
    pub fn take(&mut self) -> Option<WasOn> {
        self.armed += 1;
        self.was.take()
    }

    /// Undo [`TvBack::take`], unless the TV went off again meanwhile.
    pub fn restore(&mut self, was: Option<WasOn>) {
        self.was = self.was.or(was);
    }

    /// The TV is being switched on by us, or to us: what was on, to come
    /// back once it is, and nothing from the TV's own messages meanwhile.
    /// Nothing noted: `now` is on; nothing (0.8.39: also if the TV was on
    /// already), so what `tv_on_idle` says is to start; or something, that
    /// the TV (`off`) went off with unseen, or that just goes on.
    fn switch_on(&mut self, off: bool, now: Option<WasOn>) -> Option<WasOn> {
        self.off_at = None;
        self.take().or(match now {
            None => Some(WasOn::Nothing),
            Some(_) => now.filter(|_| off),
        })
    }

    /// The TV went off (`standby`) or to another input, with `was` on, and
    /// `plays`: not paused. False: known already, nothing to do.
    fn away(&mut self, was: Option<WasOn>, plays: bool, standby: bool, now: Instant) -> bool {
        self.armed += 1;
        if standby && self.off_at.is_some_and(|t| now.saturating_duration_since(t) < REPEAT) {
            return false; // the same "off" again
        }
        if self.was.is_some() && !plays {
            return false; // away already (another input, then off): keep what was on
        }
        if standby {
            self.off_at = Some(now);
        }
        self.was = Some(was.unwrap_or(WasOn::Nothing));
        true
    }

    /// Nothing was on, and nothing is to start then: the TV being back
    /// settles it (or a later change of the setting would still count).
    fn settle(&mut self, idle: TvOnIdle) {
        if self.was == Some(WasOn::Nothing) && idle == TvOnIdle::Blank {
            self.was = None;
        }
    }

    /// The TV is on, its input not known yet: the number of the timer to
    /// start (`armed`), `None` if nothing is to start.
    fn on(&mut self, idle: TvOnIdle) -> Option<u64> {
        self.off_at = None;
        self.settle(idle);
        self.was?;
        self.armed += 1;
        Some(self.armed)
    }

    /// The TV shows our input (`ours`) or another one. True: something
    /// waits to start, at once or when the TV shows ours.
    fn input(&mut self, ours: bool, idle: TvOnIdle) -> bool {
        if ours {
            self.off_at = None;
            self.settle(idle);
        }
        // Either way, a timer has nothing more to decide.
        self.armed += 1;
        self.was.is_some_and(|w| w != WasOn::Nothing || idle != TvOnIdle::Blank)
    }

    /// What the timer `armed` starts, `other` being the other source the
    /// TV showed last (as far as known). Nothing was on: then the TV comes
    /// back on that source, and this waits until it selects the player.
    fn due(&self, armed: u64, other: Option<u16>) -> Due {
        match self.was {
            Some(_) if self.armed != armed => Due::No,
            None => Due::No,
            Some(WasOn::Nothing) if other.is_some() => Due::Wait,
            Some(_) => Due::Start,
        }
    }
}

/// See [`TvBack::due`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Due {
    Start,
    /// Once the TV shows our input.
    Wait,
    No,
}

impl Player {
    /// What is on now (a paused film counts; paused music does not: the
    /// screen shows nothing of it).
    pub(super) fn what_is_on(&self) -> Option<WasOn> {
        if self.web_session().is_some() {
            return Some(WasOn::Web);
        }
        if let Some(a) = self.active_video().filter(|a| !a.mpv.has_exited()) {
            return Some(if a.web.is_some() {
                WasOn::Web
            } else if a.channel.is_some() {
                WasOn::Live
            } else {
                WasOn::Stored
            });
        }
        if self.radio_session().is_some() {
            return Some(WasOn::Radio);
        }
        (self.state.lock().unwrap().status == Status::Playing).then_some(WasOn::Stored)
    }

    /// Whether the TV going off is to be noticed: something is on (a page
    /// over the black screen counts), or
    /// something is to start when the TV comes on.
    pub(super) fn tv_off_matters(&self) -> bool {
        self.what_is_on().is_some() || self.page_open() || self.tv_on_idle() != TvOnIdle::Blank
    }

    /// `[cec] tv_on_idle`, or what the app set instead.
    fn tv_on_idle(&self) -> TvOnIdle {
        self.state.lock().unwrap().tv_on_idle.unwrap_or(self.cfg.cec.tv_on_idle)
    }

    /// What is on (paused or not), by its name, for the log.
    pub(super) fn now_named(&self) -> Option<String> {
        if let Some(s) = self.web_session() {
            return Some(s.bookmark.as_ref().map_or("the web page".into(), |b| format!("the web page \"{}\"", b.name)));
        }
        if let Some(a) = self.active_video() {
            let kind = if a.channel.is_some() { "the channel" } else { "the video" };
            return Some(format!("{kind} \"{}\"", a.label()));
        }
        if let Some(r) = self.radio_session() {
            return Some(format!("the radio \"{}\"", r.station().name));
        }
        (self.state.lock().unwrap().status != Status::Stopped).then(|| "the music".into())
    }

    /// Something plays now (not paused): started by someone meanwhile.
    pub(super) fn something_plays(&self) -> bool {
        self.radio_active()
            || self.web_session().is_some()
            || self.state.lock().unwrap().status == Status::Playing
            || self.active_video().is_some_and(|a| a.mpv.state().started && !a.mpv.state().paused)
    }

    /// The TV went off or shows something else: the same for what plays,
    /// and the same comeback when it shows us again.
    pub(super) async fn on_tv_off(self: &Arc<Self>, away: Away) {
        self.page_hide();
        let was = self.what_is_on();
        let plays = self.something_plays();
        let standby = matches!(away, Away::Standby(_));
        if !self.tv_back.lock().unwrap().away(was, plays, standby, Instant::now()) {
            return;
        }
        let Some(was) = was else {
            self.emit_status();
            return;
        };
        let (code, tv) = match away {
            Away::Standby(tv) => ("tv_standby", tv),
            Away::Input => ("tv_input", None),
        };
        let mode = self.state.lock().unwrap().tv_standby.unwrap_or(self.cfg.cec.on_tv_standby);
        let reaction = match tv {
            Some(tv) => {
                let min_on = Duration::from_secs(self.cfg.cec.rewake_min_on_minutes * 60);
                standby_reaction(mode, tv, Instant::now(), min_on)
            }
            None if mode == OnTvStandby::Stop => Reaction::Stop,
            None => Reaction::Pause,
        };
        let live = was != WasOn::Stored;
        tracing::info!(
            "TV {} ({was:?} on): {}",
            if code == "tv_input" { "shows another input" } else { "went off" },
            if live { "stopping".to_string() } else { format!("{reaction:?}") }
        );
        let action = if live {
            self.stop("the TV").await;
            "stopped"
        } else if !self.something_plays() {
            // A paused film: it waits as it is.
            "paused"
        } else {
            match reaction {
                Reaction::Stop => {
                    self.stop("the TV").await;
                    "stopped"
                }
                Reaction::Pause | Reaction::Rewake => {
                    self.pause().await;
                    if reaction == Reaction::Rewake { "rewaking" } else { "paused" }
                }
            }
        };
        self.emit(json!({"type": "notice", "code": code, "action": action}));
        if reaction != Reaction::Rewake {
            return;
        }
        // The TV's automatic standby: wake it again, with what was on. The
        // stored one continues where it paused, a live one starts afresh.
        self.tv_back.lock().unwrap().was = None;
        self.tv.lock().unwrap().last_rewake = Some(Instant::now());
        // Give the TV time to finish going to standby; it ignores
        // <Image View On> while it is still shutting down.
        let p = self.clone();
        tokio::spawn(async move {
            for delay in [5, 15] {
                tokio::time::sleep(Duration::from_secs(delay)).await;
                // Someone else took over, or ended what was paused.
                let gone = was == WasOn::Stored
                    && p.active_video().is_none()
                    && p.state.lock().unwrap().status != Status::Paused;
                if p.something_plays() || gone {
                    return;
                }
                let result = match was {
                    WasOn::Live => p.tv_play(Pick::Last, true).await,
                    WasOn::Radio => p.radio_play(RadioPick::Last, true).await,
                    WasOn::Web => p.web_play(WebPick::Last, true).await,
                    WasOn::Stored => p.play(None, true).await,
                    WasOn::Nothing => Ok(()),
                };
                match result {
                    Ok(()) => return,
                    Err(e) => tracing::warn!("re-waking the TV failed: {e}"),
                }
            }
            p.emit(json!({"type": "notice", "code": "tv_standby", "action": "rewake_failed"}));
        });
    }

    /// prmpd just switched the idle TV off ([`crate::power::Power`]): not
    /// every TV says so on the bus (0.8.32).
    pub async fn tv_idle_off(self: &Arc<Self>) {
        if self.what_is_on().is_none() && self.starting.lock().unwrap().is_none() {
            self.on_tv_off(Away::Standby(None)).await;
        }
    }

    /// Once after prmpd's start: is the TV off? Then its coming on counts
    /// (0.8.32). A TV that is on is left as it is: a restart of prmpd
    /// starts nothing.
    pub async fn tv_at_start(self: &Arc<Self>) {
        // The kernel takes a moment to claim an address.
        tokio::time::sleep(Duration::from_secs(5)).await;
        let Some(cec) = self.power.cec().cloned() else { return };
        let r = tokio::task::spawn_blocking(move || cec.tv_power()).await;
        let off = match r {
            Ok(Ok(s)) => matches!(s, prmp_cec::PowerStatus::Standby | prmp_cec::PowerStatus::ToStandby),
            // No address: the TV is off and took the hotplug line down.
            Ok(Err(prmp_cec::Error::NotConnected)) => true,
            _ => false,
        };
        if off {
            tracing::info!("the TV is off");
            self.tv_idle_off().await;
        }
    }

    /// The TV reported it is on: start what [`comeback`] says, at once if
    /// the TV shows our input, else after the wait (unless another device
    /// takes the TV meanwhile).
    ///
    /// Nothing was on before: then the TV may well have shown something
    /// else, and comes back on that. If another source is known to have
    /// been shown, this waits until the TV selects the player.
    pub(super) fn on_tv_on(self: &Arc<Self>) {
        let idle = self.tv_on_idle();
        let Some(armed) = self.tv_back.lock().unwrap().on(idle) else { return };
        let wait = Duration::from_millis(self.cfg.cec.tv_on_wait_ms).max(GRACE);
        let p = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(wait).await;
            let other = p.power.cec().and_then(|c| c.state().other_source());
            let due = p.tv_back.lock().unwrap().due(armed, other);
            match due {
                Due::No => {}
                Due::Wait => tracing::info!(
                    "TV on, last on another input ({}): starting once it shows ours",
                    other.map_or("unknown".into(), prmp_cec::pa_string)
                ),
                Due::Start => p.tv_comeback().await,
            }
        });
    }

    /// The TV shows our input (`ours`) or another one. Starts in a task of
    /// its own: the bus is read meanwhile (0.8.57).
    pub(super) fn on_tv_input(self: &Arc<Self>, ours: bool) {
        let idle = self.tv_on_idle();
        if !self.tv_back.lock().unwrap().input(ours, idle) {
            return;
        }
        if ours {
            let p = self.clone();
            tokio::spawn(async move { p.tv_comeback().await });
        } else {
            tracing::info!("TV on, showing another input: starting once it shows ours");
        }
    }

    /// Switch the TV on after `wait` (it was `off`, or shows another
    /// input), and start what its coming on starts: here at once, as the
    /// player is shown for sure (0.8.34; before, once the TV said it was
    /// on). Until it is on, the apps show that (`starting`); pressed again
    /// meanwhile, nothing happens. If it does not come on, nothing starts,
    /// and what was on comes back the next time.
    pub(super) async fn tv_switch_on(self: &Arc<Self>, off: bool, wait: Duration) -> Result<(), PlayerError> {
        if self.starting.lock().unwrap().is_some() {
            return Ok(());
        }
        tracing::info!("switching the TV on, as asked");
        let starting = self.starting("tv", serde_json::Value::Null, "");
        starting.phase("tv");
        let now = self.what_is_on();
        let was = self.tv_back.lock().unwrap().switch_on(off, now);
        tokio::time::sleep(wait).await;
        let power = self.power.clone();
        if let Ok(Err(e)) = tokio::task::spawn_blocking(move || power.prepare_blocking(true)).await {
            tracing::warn!("switching the TV on: {e}");
        }
        drop(starting);
        if self.power.tv_off() {
            self.tv_back.lock().unwrap().restore(was);
            return Err(PlayerError::Video("CEC: the TV did not come on".into()));
        }
        if let Some(was) = was {
            let p = self.clone();
            tokio::spawn(async move { p.come_back(was).await });
        }
        Ok(())
    }

    /// Start what was on, as `tv_on` says, or `tv_on_idle` if nothing was.
    async fn tv_comeback(self: &Arc<Self>) {
        let was = self.tv_back.lock().unwrap().was.take();
        if let Some(was) = was {
            self.come_back(was).await;
        }
    }

    async fn come_back(self: &Arc<Self>, was: WasOn) {
        if self.something_plays() || self.starting.lock().unwrap().is_some() {
            tracing::info!("TV on: something plays or starts already; leaving it");
            return;
        }
        let mode = self.state.lock().unwrap().tv_on.unwrap_or(self.cfg.cec.tv_on);
        let what = comeback(was, mode, self.tv_on_idle(), self.tv_enabled());
        tracing::info!("TV on ({was:?} was on): {what:?}");
        let result = match what {
            Comeback::LiveTv => self.tv_play(Pick::Last, true).await,
            Comeback::Radio => match self.radio_play(RadioPick::Last, true).await {
                // None played yet: the first favourite.
                Err(PlayerError::NoSuchItem) => self.radio_play(RadioPick::Number(1), true).await,
                r => r,
            },
            Comeback::Web => self.web_play(WebPick::Last, true).await,
            Comeback::Nothing => Ok(()),
            Comeback::Blank => {
                if self.what_is_on().is_some() {
                    self.stop("the TV").await;
                }
                Ok(())
            }
        };
        if let Err(e) = result {
            tracing::warn!("TV on: starting {what:?} failed: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_comes_back() {
        use Comeback as C;
        use WasOn::*;
        // "live_tv": live TV, whatever was on.
        for was in [Live, Radio, Stored] {
            assert_eq!(comeback(was, TvOn::LiveTv, TvOnIdle::Blank, true), C::LiveTv, "{was:?}");
        }
        // "resume": what was on, live ones fresh, stored ones paused.
        assert_eq!(comeback(Live, TvOn::Resume, TvOnIdle::Blank, true), C::LiveTv);
        assert_eq!(comeback(Radio, TvOn::Resume, TvOnIdle::Blank, true), C::Radio);
        assert_eq!(comeback(Stored, TvOn::Resume, TvOnIdle::Blank, true), C::Nothing);
        // Without live TV: radio stays radio, the rest waits.
        assert_eq!(comeback(Radio, TvOn::LiveTv, TvOnIdle::Blank, false), C::Radio);
        assert_eq!(comeback(Stored, TvOn::LiveTv, TvOnIdle::Blank, false), C::Nothing);
        assert_eq!(comeback(Live, TvOn::Resume, TvOnIdle::Blank, false), C::Nothing);
        // A web page: like the radio.
        assert_eq!(comeback(Web, TvOn::LiveTv, TvOnIdle::Blank, true), C::LiveTv);
        assert_eq!(comeback(Web, TvOn::LiveTv, TvOnIdle::Blank, false), C::Web);
        assert_eq!(comeback(Web, TvOn::Resume, TvOnIdle::Blank, true), C::Web);
        // "blank": never anything.
        for was in [Live, Radio, Stored, Web] {
            assert_eq!(comeback(was, TvOn::Blank, TvOnIdle::Blank, true), C::Blank, "{was:?}");
        }
    }

    #[test]
    fn nothing_was_on() {
        use Comeback as C;
        // By `tv_on_idle` alone, whatever `tv_on` says.
        for on in [TvOn::LiveTv, TvOn::Resume, TvOn::Blank] {
            let c = |idle, live_tv| comeback(WasOn::Nothing, on, idle, live_tv);
            assert_eq!(c(TvOnIdle::Blank, true), C::Nothing);
            assert_eq!(c(TvOnIdle::LiveTv, true), C::LiveTv);
            assert_eq!(c(TvOnIdle::LiveTv, false), C::Nothing, "no live TV: black");
            assert_eq!(c(TvOnIdle::Radio, false), C::Radio);
        }
        // It changes nothing when something was on.
        assert_eq!(comeback(WasOn::Stored, TvOn::Resume, TvOnIdle::LiveTv, true), C::Nothing);
    }

    #[test]
    fn off_and_on_with_nothing_on() {
        use TvOnIdle::{Blank, LiveTv};
        let t = Instant::now();
        let mut b = TvBack::default();
        // prmpd started with the TV on: a status report starts nothing.
        assert_eq!(b.on(LiveTv), None);
        assert!(!b.input(true, LiveTv));
        // Off (said twice) and on, no other source known: starts.
        assert!(b.away(None, false, true, t));
        assert!(!b.away(None, false, true, t + Duration::from_secs(1)), "the same off");
        let armed = b.on(LiveTv).unwrap();
        assert_eq!(b.due(armed, None), Due::Start);
        // The TV last showed another source: not before it shows ours.
        assert_eq!(b.due(armed, Some(0x2000)), Due::Wait);
        assert!(b.input(false, LiveTv));
        assert_eq!(b.due(armed, None), Due::No, "it said so meanwhile");
        assert!(b.input(true, LiveTv));
        // To another input and off there: still one absence.
        let mut b = TvBack::default();
        assert!(b.away(None, false, false, t));
        assert!(!b.away(None, false, true, t));
        assert_eq!(b.was, Some(WasOn::Nothing));
        // What was on starts whatever the TV showed last, as before.
        let mut b = TvBack::default();
        assert!(b.away(Some(WasOn::Live), true, true, t));
        let armed = b.on(Blank).unwrap();
        assert_eq!(b.due(armed, Some(0x2000)), Due::Start);
        // "blank": nothing starts, and changing the setting while the TV
        // is on starts nothing later either.
        let mut b = TvBack::default();
        assert!(b.away(None, false, true, t));
        assert!(!b.input(false, Blank));
        assert_eq!(b.on(Blank), None);
        assert!(!b.input(true, LiveTv));
        // Changed while the TV is off: it counts.
        assert!(b.away(None, false, true, t));
        assert!(b.on(LiveTv).is_some());
    }

    #[test]
    fn switched_on_by_us() {
        let t = Instant::now();
        let mut b = TvBack::default();
        assert!(b.away(Some(WasOn::Live), true, true, t));
        assert_eq!(b.switch_on(true, None), Some(WasOn::Live));
        // The TV says it is on, and shows ours: started by us already.
        assert_eq!(b.on(TvOnIdle::LiveTv), None);
        assert!(!b.input(true, TvOnIdle::LiveTv));
        // Off again right after: a new "off", not the one before repeated.
        assert!(b.away(Some(WasOn::Live), true, true, t + Duration::from_secs(8)));
        // Its going off was not seen (or prmpd started since).
        assert_eq!(TvBack::default().switch_on(true, None), Some(WasOn::Nothing));
        // Off unseen with a paused film: that was on.
        assert_eq!(TvBack::default().switch_on(true, Some(WasOn::Stored)), Some(WasOn::Stored));
        // On, on another input or a black screen, and nothing on (0.8.39):
        // as when it comes on. Something on: that goes on.
        assert_eq!(TvBack::default().switch_on(false, None), Some(WasOn::Nothing));
        assert_eq!(TvBack::default().switch_on(false, Some(WasOn::Radio)), None);
    }

    #[test]
    fn choosing_something_forgets_what_was_on() {
        let mut b = TvBack { was: Some(WasOn::Live), off_at: None, armed: 3 };
        // The timer of the TV coming on (armed 3) no longer applies.
        let was = b.take();
        assert_eq!((was, b.was, b.armed), (Some(WasOn::Live), None, 4));
        b.restore(was);
        assert_eq!(b.was, Some(WasOn::Live), "refused: as before");
        // Off again meanwhile: what was on then counts.
        b.was = Some(WasOn::Radio);
        b.restore(Some(WasOn::Live));
        assert_eq!(b.was, Some(WasOn::Radio));
    }
}
