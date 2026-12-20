//! The TV switched off and on again (0.7.25), as on an old TV: nothing
//! plays while it is off, and switching it on brings back live TV (or what
//! was on), never a paused live programme.
//!
//! Off: live TV and radio stop (nothing is received or cached); a film, a
//! recording or music pauses (or stops, or the TV is woken again:
//! `on_tv_standby`). On: [`comeback`] decides by `[cec] tv_on`.
//!
//! "On" is a TV that reports it is on. If the same messages say which input
//! it shows, that decides at once: ours, start; another, wait until the TV
//! selects ours. If they do not, start after `tv_on_wait_ms` unless another
//! device took the TV meanwhile.

use super::radio_ctl::RadioPick;
use super::tv_ctl::Pick;
use super::web_ctl::WebPick;
use super::{Player, Reaction, Status, TvWatch, standby_reaction};
use crate::config::{OnTvStandby, TvOn};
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

/// What starts again, given what was on, `tv_on` and whether live TV is
/// enabled (without it, radio stays radio and the rest waits).
pub fn comeback(was: WasOn, mode: TvOn, live_tv: bool) -> Comeback {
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

    /// Something plays now (not paused): started by someone meanwhile.
    fn something_plays(&self) -> bool {
        self.radio_active()
            || self.web_session().is_some()
            || self.state.lock().unwrap().status == Status::Playing
            || self.active_video().is_some_and(|a| a.mpv.state().started && !a.mpv.state().paused)
    }

    /// The TV went off or shows something else: the same for what plays,
    /// and the same comeback when it shows us again.
    pub(super) async fn on_tv_off(self: &Arc<Self>, away: Away) {
        let was = self.what_is_on();
        let plays = self.something_plays();
        {
            let mut b = self.tv_back.lock().unwrap();
            b.armed += 1;
            let now = Instant::now();
            if matches!(away, Away::Standby(_)) && b.off_at.is_some_and(|t| now.saturating_duration_since(t) < REPEAT) {
                return; // the same "off" again
            }
            if b.was.is_some() && !plays {
                return; // away already (another input, then off): keep what was on
            }
            if matches!(away, Away::Standby(_)) {
                b.off_at = Some(now);
            }
            b.was = was;
        }
        let Some(was) = was else { return };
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
            self.stop().await;
            "stopped"
        } else if !self.something_plays() {
            // A paused film: it waits as it is.
            "paused"
        } else {
            match reaction {
                Reaction::Stop => {
                    self.stop().await;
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
                let taken = match was {
                    WasOn::Stored => p.state.lock().unwrap().status != Status::Paused,
                    WasOn::Live | WasOn::Radio | WasOn::Web => p.something_plays(),
                };
                if taken {
                    return; // someone else took over
                }
                let result = match was {
                    WasOn::Live => p.tv_play(Pick::Last, true).await,
                    WasOn::Radio => p.radio_play(RadioPick::Last, true).await,
                    WasOn::Web => p.web_play(WebPick::Last, true).await,
                    WasOn::Stored => p.play(None, true).await,
                };
                match result {
                    Ok(()) => return,
                    Err(e) => tracing::warn!("re-waking the TV failed: {e}"),
                }
            }
            p.emit(json!({"type": "notice", "code": "tv_standby", "action": "rewake_failed"}));
        });
    }

    /// The TV reported it is on: start what [`comeback`] says, at once if
    /// the TV shows our input, else after the wait (unless another device
    /// takes the TV meanwhile).
    pub(super) fn on_tv_on(self: &Arc<Self>) {
        let armed = {
            let mut b = self.tv_back.lock().unwrap();
            b.off_at = None;
            if b.was.is_none() {
                return;
            }
            b.armed += 1;
            b.armed
        };
        let wait = Duration::from_millis(self.cfg.cec.tv_on_wait_ms).max(GRACE);
        let p = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(wait).await;
            if p.tv_back.lock().unwrap().armed == armed {
                p.tv_comeback().await;
            }
        });
    }

    /// The TV shows our input (`ours`) or another one.
    pub(super) async fn on_tv_input(self: &Arc<Self>, ours: bool) {
        {
            let mut b = self.tv_back.lock().unwrap();
            if ours {
                b.off_at = None;
            }
            if b.was.is_none() {
                return;
            }
            // Either way, the timer has nothing more to decide.
            b.armed += 1;
        }
        if ours {
            self.tv_comeback().await;
        } else {
            tracing::info!("TV on, showing another input: starting once it shows ours");
        }
    }

    /// Start what was on, as `tv_on` says.
    async fn tv_comeback(self: &Arc<Self>) {
        let Some(was) = self.tv_back.lock().unwrap().was.take() else { return };
        if self.something_plays() {
            tracing::info!("TV on: something plays already; leaving it");
            return;
        }
        let what = comeback(was, self.state.lock().unwrap().tv_on.unwrap_or(self.cfg.cec.tv_on), self.tv_enabled());
        tracing::info!("TV on ({was:?} was on): {what:?}");
        let result = match what {
            Comeback::LiveTv => self.tv_play(Pick::Last, true).await,
            Comeback::Radio => self.radio_play(RadioPick::Last, true).await,
            Comeback::Web => self.web_play(WebPick::Last, true).await,
            Comeback::Nothing => Ok(()),
            Comeback::Blank => {
                if self.what_is_on().is_some() {
                    self.stop().await;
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
            assert_eq!(comeback(was, TvOn::LiveTv, true), C::LiveTv, "{was:?}");
        }
        // "resume": what was on, live ones fresh, stored ones paused.
        assert_eq!(comeback(Live, TvOn::Resume, true), C::LiveTv);
        assert_eq!(comeback(Radio, TvOn::Resume, true), C::Radio);
        assert_eq!(comeback(Stored, TvOn::Resume, true), C::Nothing);
        // Without live TV: radio stays radio, the rest waits.
        assert_eq!(comeback(Radio, TvOn::LiveTv, false), C::Radio);
        assert_eq!(comeback(Stored, TvOn::LiveTv, false), C::Nothing);
        assert_eq!(comeback(Live, TvOn::Resume, false), C::Nothing);
        // A web page: like the radio.
        assert_eq!(comeback(Web, TvOn::LiveTv, true), C::LiveTv);
        assert_eq!(comeback(Web, TvOn::LiveTv, false), C::Web);
        assert_eq!(comeback(Web, TvOn::Resume, true), C::Web);
        // "blank": never anything.
        for was in [Live, Radio, Stored, Web] {
            assert_eq!(comeback(was, TvOn::Blank, true), C::Blank, "{was:?}");
        }
    }
}
