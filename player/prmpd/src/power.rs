//! TV/soundbar power and volume policy on top of CEC.
//!
//! - Before playing: wake the TV if needed (and remember that we did), or
//!   refuse with "TV in use" if it is on and showing another source, unless
//!   the client overrides.
//! - After a configurable idle time: switch it off if it shows the player,
//!   whoever switched it on. A TV that shows another source, or does not say
//!   what it shows, stays on.

use crate::config::{CecConfig, VolumeTarget};
use prmp_cec::{BusState, Cec, LA_AUDIO_SYSTEM, LA_TV, PowerStatus};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, thiserror::Error)]
pub enum PowerError {
    #[error("the TV is showing another source")]
    TvInUse,
    #[error("HDMI-CEC is not available")]
    Unavailable,
    #[error("neither the TV nor a soundbar takes volume commands over CEC (is CEC on in the TV's settings?)")]
    NoVolume,
    #[error("CEC: {0}")]
    Cec(#[from] prmp_cec::Error),
}

/// Waking a TV that does not report its power: this long before playing.
const SILENT_WAKE: Duration = Duration::from_secs(6);

/// After the idle `<Standby>`: this long for the TV to say it went off.
const IDLE_STANDBY_WAIT: Duration = Duration::from_secs(4);

/// What the idle switch-off does about the TV.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IdleDecision {
    /// It shows the player (or a receiver or soundbar the player is
    /// plugged into), or nothing else is known while prmp switched it on.
    Standby,
    /// It is in standby already.
    TvOff,
    /// It shows another source.
    Other,
    /// Not known: ask who is shown.
    Ask,
}

/// After this long without sound, whether the soundbar plays is noted
/// ([`Silence`]): it is still as it was then.
const NOTE_AFTER: Duration = Duration::from_secs(20);

/// Soundbars go to standby after some minutes without sound; when it comes
/// back sooner than this, there is nothing to look after.
const QUIET: Duration = Duration::from_secs(60);

/// What to do about the soundbar now ([`Silence::step`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Nothing,
    /// Note whether it plays the TV's sound ([`Power::sound_system_blocking`],
    /// then [`Silence::note`]).
    Note,
    /// It played before the silence: see that it does again
    /// ([`Power::sound_back_blocking`]).
    Wake,
}

/// How long nothing has been heard, and whether the soundbar was on when it
/// became silent. Many switch themselves off after some minutes without
/// sound (photos, a pause) and are woken only by the TV when that comes on:
/// what plays next is silent, and no volume key helps. One that was off or
/// did not play the TV's sound stays as it is: someone wants it so.
#[derive(Debug, Default)]
pub struct Silence {
    since: Option<Instant>,
    /// Whether it played; `None`: not noted yet in this silence.
    played: Option<bool>,
}

impl Silence {
    /// Once a second: whether something is heard, and whether the TV is off
    /// (coming on it wakes the soundbar itself, and the time counts from
    /// then).
    pub fn step(&mut self, heard: bool, tv_off: bool, now: Instant) -> Look {
        if heard || tv_off {
            let was = std::mem::take(self);
            let long = was.since.is_some_and(|t| now.saturating_duration_since(t) >= QUIET);
            return if heard && !tv_off && long && was.played == Some(true) { Look::Wake } else { Look::Nothing };
        }
        let since = *self.since.get_or_insert(now);
        if self.played.is_none() && now.saturating_duration_since(since) >= NOTE_AFTER {
            self.played = Some(false);
            return Look::Note;
        }
        Look::Nothing
    }

    pub fn note(&mut self, plays: bool) {
        self.played = Some(plays);
    }
}

fn tv_going_off(p: Option<PowerStatus>) -> bool {
    matches!(p, Some(PowerStatus::Standby | PowerStatus::ToStandby))
}

/// The idle switch-off's decision from what is known of the bus.
fn idle_decision(st: &BusState, owned: bool) -> IdleDecision {
    if tv_going_off(st.tv_power) {
        return IdleDecision::TvOff;
    }
    if st.we_are_active() {
        return IdleDecision::Standby;
    }
    match st.active_source {
        // A route through a soundbar or receiver to the player counts as
        // the player (`other_source` filters those).
        Some(_) if st.other_source().is_none() => IdleDecision::Standby,
        Some(_) => IdleDecision::Other,
        None if owned && st.other_source().is_none() => IdleDecision::Standby,
        None => IdleDecision::Ask,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeCmd {
    Up,
    Down,
    Mute,
}

#[derive(Debug, Default)]
struct PowerState {
    /// We switched the TV on and have not switched it off since.
    owned_tv: bool,
    /// Playback has been idle since then (`None` while playing).
    idle_since: Option<Instant>,
    /// The idle switch-off has happened for this idle period.
    idle_done: bool,
    /// The TV acknowledges but has not answered `<Give Device Power
    /// Status>` while being woken: waking waits a short while instead of up
    /// to 20 s for an answer that does not come.
    tv_silent: bool,
    /// Where volume commands went last time it worked: the configured
    /// target, or the other one when that did not acknowledge.
    volume_to: Option<u8>,
    /// The volume level by CEC: how often in a row the TV and the soundbar
    /// did not say it, and whether one has.
    level_misses: [u8; 2],
    level_known: bool,
    /// We have had a CEC address at some point. A display that never gives
    /// one (a monitor, a DVI adapter, a TV whose HDMI port has no CEC) is
    /// not "off" for lack of it.
    seen_address: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PowerStatusJson {
    pub cec: bool,
    pub tv: Option<PowerStatus>,
    pub active_source: bool,
    pub switched_on_by_us: bool,
}

pub struct Power {
    cec: Option<Arc<Cec>>,
    cfg: CecConfig,
    state: Mutex<PowerState>,
    display: Arc<crate::display::Display>,
    /// Minutes without playback before the picture and the TV go off (0 = never).
    idle_off_minutes: u64,
}

impl Power {
    pub fn new(
        cec: Option<Arc<Cec>>,
        cfg: CecConfig,
        display: Arc<crate::display::Display>,
        idle_off_minutes: u64,
    ) -> Self {
        Power {
            cec,
            cfg,
            state: Mutex::new(PowerState {
                owned_tv: false,
                idle_since: Some(Instant::now()),
                idle_done: false,
                tv_silent: false,
                volume_to: None,
                level_misses: [0; 2],
                level_known: false,
                seen_address: false,
            }),
            display,
            idle_off_minutes,
        }
    }

    pub fn cec(&self) -> Option<&Arc<Cec>> {
        self.cec.as_ref()
    }

    pub fn status(&self) -> PowerStatusJson {
        let st: Option<BusState> = self.cec.as_ref().map(|c| c.state());
        // Off as well if it dropped hotplug without a word.
        let tv = st.as_ref().and_then(|s| s.tv_power);
        let tv = if self.tv_off() && !tv_going_off(tv) { Some(PowerStatus::Standby) } else { tv };
        PowerStatusJson {
            cec: self.cec.is_some(),
            tv,
            active_source: st.as_ref().is_some_and(|s| s.we_are_active()),
            switched_on_by_us: self.state.lock().unwrap().owned_tv,
        }
    }

    /// The TV is known to be off: it said it went to standby (or reported
    /// standby) and has not said otherwise since, or it dropped hotplug (no
    /// CEC address, after there was one). A video or the radio paused then
    /// is not on the screen, so the TV must be woken before anything plays.
    /// A display that has never given an address (no CEC at all) is never
    /// "off": waking it cannot work anyway.
    pub fn tv_off(&self) -> bool {
        let Some(cec) = &self.cec else { return false };
        if !cec.has_address() {
            return self.state.lock().unwrap().seen_address;
        }
        self.address_seen();
        matches!(cec.state().tv_power, Some(PowerStatus::Standby | PowerStatus::ToStandby))
    }

    /// The TV is known to be on: it said so, or prmpd woke it.
    pub fn tv_on(&self) -> bool {
        self.cec.as_ref().is_some_and(|c| c.has_address() && c.state().tv_power.is_some_and(|p| p.is_on()))
    }

    /// Whether the TV shows another device or one of its own sources, as
    /// far as it said so.
    pub fn tv_elsewhere(&self) -> bool {
        self.cec.as_ref().is_some_and(|c| c.state().shows_other())
    }

    /// Note that the bus has given us an address (see [`Power::tv_off`]).
    pub fn address_seen(&self) {
        self.state.lock().unwrap().seen_address = true;
    }

    /// Make sure the TV is on and shows the Pi. Blocks for up to ~25 s when
    /// the TV has to be woken. Call from a blocking context. Fails only
    /// when the TV shows another source (and not `force`): a TV that does
    /// not take part in CEC (switched off in its settings: Anynet+,
    /// SimpLink, Bravia Sync, …) or a CEC error leaves the TV as it is, and
    /// playback goes on.
    pub fn prepare_blocking(&self, force: bool) -> Result<(), PowerError> {
        let Some(cec) = &self.cec else { return Ok(()) };
        let tv = match cec.tv_power() {
            Ok(s) => {
                let mut st = self.state.lock().unwrap();
                st.tv_silent = false;
                st.seen_address = true;
                s
            }
            Err(prmp_cec::Error::NotConnected) => {
                // No address: usually a TV in standby that dropped hotplug.
                // A display that has never given one and did not after
                // being woken either has no CEC (a monitor): it is asked
                // again, but nothing waits for it.
                let no_cec = {
                    let st = self.state.lock().unwrap();
                    st.tv_silent && !st.seen_address
                };
                if no_cec {
                    let _ = cec.wake_tv_unregistered();
                    return Ok(());
                }
                tracing::info!("waking the TV (no CEC address yet: TV in standby?)");
                if let Err(e) = cec.wake_tv_unregistered() {
                    tracing::warn!("CEC: cannot wake the TV ({e}); playing without power control");
                    return Ok(());
                }
                self.state.lock().unwrap().owned_tv = true;
                let wait = Duration::from_secs(20);
                // The TV turns on, raises hotplug, the kernel claims our
                // address; then switch it to us.
                let deadline = Instant::now() + wait;
                while !cec.has_address() {
                    if Instant::now() > deadline {
                        tracing::warn!(
                            "CEC: no address {} s after waking the TV (no CEC on this display?); continuing",
                            wait.as_secs()
                        );
                        self.state.lock().unwrap().tv_silent = true;
                        return Ok(());
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
                self.address_seen();
                let _ = cec.set_active_source();
                std::thread::sleep(Duration::from_millis(self.cfg.power_on_delay_ms));
                if cec.tv_power().is_err() {
                    cec.assume_tv(PowerStatus::On);
                }
                return Ok(());
            }
            Err(e) => {
                tracing::info!("TV power status unknown ({e}); waking it");
                PowerStatus::Unknown
            }
        };
        if tv.is_on() {
            if !cec.state().we_are_active() {
                let _ = cec.request_active_source();
                std::thread::sleep(Duration::from_millis(800));
                let st = cec.state();
                if !st.we_are_active() {
                    // Ask only when another device is known to be shown (or
                    // to have been, before the TV went to standby). Nobody
                    // answering is the usual case when the TV shows the
                    // player but was switched to it by its own remote: the
                    // TV says nothing then.
                    match st.other_source() {
                        Some(pa) if !force => {
                            tracing::info!("the TV shows another source ({}): asking first", prmp_cec::pa_string(pa));
                            return Err(PowerError::TvInUse);
                        }
                        Some(pa) => tracing::info!("taking the TV over from {}", prmp_cec::pa_string(pa)),
                        None => tracing::info!("the TV is on and shows no other known source: claiming it"),
                    }
                    match cec.set_active_source() {
                        Ok(()) => std::thread::sleep(Duration::from_millis(1500)),
                        Err(e) => tracing::warn!("CEC: cannot switch the TV to the player ({e}); playing anyway"),
                    }
                }
            }
            return Ok(());
        }
        tracing::info!("waking the TV");
        if let Err(e) = cec.wake_tv() {
            // Nobody acknowledges at the TV's address: CEC is off on the
            // TV (or there is none). Whatever it shows stays.
            tracing::warn!("CEC: cannot wake the TV ({e}: CEC off on the TV?); playing without power control");
            return Ok(());
        }
        self.state.lock().unwrap().owned_tv = true;
        // A TV that did not answer the last time: a short wait only.
        let silent = self.state.lock().unwrap().tv_silent;
        let deadline = Instant::now() + if silent { SILENT_WAKE } else { Duration::from_secs(20) };
        let mut answered = false;
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let r = cec.tv_power();
            answered |= r.is_ok();
            match r {
                Ok(PowerStatus::On) => break,
                _ if Instant::now() > deadline => {
                    if !answered {
                        tracing::info!("the TV does not report its power: waiting less next time");
                        self.state.lock().unwrap().tv_silent = true;
                    } else {
                        tracing::warn!("TV did not report \"on\" within 20 s; continuing");
                    }
                    break;
                }
                _ => {}
            }
        }
        if answered {
            self.state.lock().unwrap().tv_silent = false;
        } else {
            // It took the wake-up, and it does not say what it does.
            cec.assume_tv(PowerStatus::On);
        }
        // Re-assert: some TVs only switch inputs once fully on.
        let _ = cec.set_active_source();
        std::thread::sleep(Duration::from_millis(self.cfg.power_on_delay_ms));
        Ok(())
    }

    pub fn playback_started(&self) {
        {
            let mut s = self.state.lock().unwrap();
            s.idle_since = None;
            s.idle_done = false;
        }
        self.display.wake();
    }

    /// Something is on the screen though nothing plays (an information
    /// page): the idle time does not run.
    pub fn keep_awake(&self) {
        let mut s = self.state.lock().unwrap();
        s.idle_since = None;
        s.idle_done = false;
    }

    pub fn playback_idle(&self) {
        let mut s = self.state.lock().unwrap();
        if s.idle_since.is_none() {
            s.idle_since = Some(Instant::now());
            s.idle_done = false;
        }
    }

    /// Called periodically: after the idle time, put the TV in standby if
    /// it shows prmp, whoever switched it on (another active source is
    /// left alone), then stop the picture (a TV left on sees no signal).
    ///
    /// The standby goes out while the picture is still there: some TVs seem to take `<Standby>`
    /// only from the source they show, and one without a signal is not shown any more; before, the
    /// picture went off first and such a TV stayed on with "no signal". The TV is asked first who
    /// it shows when that is not known to be the player, and whether it went off afterwards; a TV
    /// still on is asked once more. True: the TV was switched off now.
    pub fn idle_tick_blocking(&self) -> bool {
        let minutes = self.idle_off_minutes;
        if minutes == 0 {
            return false;
        }
        let owned = {
            let mut s = self.state.lock().unwrap();
            let due = !s.idle_done && s.idle_since.is_some_and(|t| t.elapsed() >= Duration::from_secs(minutes * 60));
            if !due {
                return false;
            }
            s.idle_done = true;
            std::mem::take(&mut s.owned_tv)
        };
        tracing::info!("idle for {minutes} min: switching the TV and the picture off");
        let went_off = self.cec.as_ref().is_some_and(|cec| self.idle_standby(cec, owned));
        // Something may have started meanwhile (the standby takes seconds).
        if self.state.lock().unwrap().idle_since.is_none() {
            return false;
        }
        self.display.blank();
        went_off
    }

    /// True: the TV went to standby (or does not say, and is taken to).
    fn idle_standby(&self, cec: &Cec, owned: bool) -> bool {
        if !cec.has_address() {
            tracing::info!("idle: no CEC address (the TV is off or has no CEC): picture off only");
            return false;
        }
        let mut st = cec.state();
        if idle_decision(&st, owned) == IdleDecision::Ask {
            // Whoever is shown says so; the player answers itself when it
            // is (its own receive thread does).
            let _ = cec.request_active_source();
            std::thread::sleep(Duration::from_millis(1000));
            st = cec.state();
        }
        let decision = idle_decision(&st, owned);
        tracing::info!(
            "idle: CEC {decision:?} (shown: {}, last route: {}, player: {}, TV: {:?}, switched on by prmp: {owned})",
            st.active_source.map_or("unknown".into(), prmp_cec::pa_string),
            st.last_route.map_or("unknown".into(), prmp_cec::pa_string),
            st.phys_addr.map_or("none".into(), prmp_cec::pa_string),
            st.tv_power,
        );
        match decision {
            IdleDecision::Standby => {}
            IdleDecision::TvOff => return false,
            IdleDecision::Other | IdleDecision::Ask => {
                tracing::info!("idle: the TV may show another source: leaving it on");
                return false;
            }
        }
        for attempt in 1..=2 {
            if let Err(e) = cec.standby(LA_TV) {
                tracing::warn!("idle: CEC standby failed: {e}");
            }
            // The TV says it goes off (`<Standby>`, or its power status),
            // or drops hotplug and with it our address.
            let deadline = Instant::now() + IDLE_STANDBY_WAIT;
            while Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(500));
                if !cec.has_address() || tv_going_off(cec.state().tv_power) {
                    tracing::info!("idle: the TV went to standby");
                    return true;
                }
            }
            match cec.tv_power() {
                Ok(s) if s.is_on() => {
                    tracing::warn!("idle: the TV is still on after <Standby> (attempt {attempt})");
                }
                Ok(s) if tv_going_off(Some(s)) => {
                    tracing::info!("idle: the TV went to standby");
                    return true;
                }
                Ok(_) => return false,
                Err(prmp_cec::Error::NotConnected) => return true,
                // A TV that does not report its power: nothing to check.
                Err(e) => {
                    tracing::info!("idle: the TV does not report its power ({e}); assuming it went off");
                    return true;
                }
            }
        }
        false
    }

    /// The TV went to standby by itself or by the user: it is no longer ours.
    pub fn tv_went_off(&self) {
        let mut st = self.state.lock().unwrap();
        st.owned_tv = false;
        // The next time it is on, its level is asked for again.
        st.level_misses = [0; 2];
    }

    /// Whether a soundbar (or receiver) is on and plays the TV's sound.
    /// Blocks up to 2 s.
    pub fn sound_system_blocking(&self) -> bool {
        let Some(cec) = &self.cec else { return false };
        let (plays, says) = match cec.power_of(LA_AUDIO_SYSTEM) {
            Ok(p) if p.is_on() => match cec.system_audio_mode() {
                Ok(false) => (false, "is on, but does not play the TV's sound".into()),
                _ => (true, "is on".into()),
            },
            Ok(_) => (false, "is in standby".into()),
            Err(prmp_cec::Error::Nack | prmp_cec::Error::NotConnected) => {
                tracing::debug!("CEC: nothing is heard now; no soundbar answers");
                return false;
            }
            Err(e) => (false, format!("does not say whether it is on ({e})")),
        };
        tracing::info!("CEC: nothing is heard now; the soundbar {says}");
        plays
    }

    /// Sound again after a silence before which the soundbar played: if it
    /// has gone to standby, or lets the TV play, it is asked to come back.
    /// Blocks up to about 15 s.
    pub fn sound_back_blocking(&self) {
        let Some(cec) = &self.cec else { return };
        let begun = Instant::now();
        let trouble = || match cec.power_of(LA_AUDIO_SYSTEM) {
            Ok(p) if p.is_on() && cec.system_audio_mode().unwrap_or(true) => None,
            Ok(p) if p.is_on() => Some("is on, but does not play the TV's sound"),
            Ok(_) => Some("went to standby"),
            Err(_) => Some("does not answer"),
        };
        // The sound itself may wake it, or the TV.
        std::thread::sleep(Duration::from_millis(1500));
        match trouble() {
            None => return tracing::info!("CEC: sound after a silence: the soundbar is on"),
            Some(why) => tracing::info!("CEC: sound after a silence: the soundbar {why}; asking it to play"),
        }
        let ask: [(&str, &dyn Fn() -> prmp_cec::Result<()>); 2] = [
            ("<System Audio Mode Request>", &|| cec.request_system_audio()),
            ("the key Power On", &|| cec.press_key(LA_AUDIO_SYSTEM, prmp_cec::key::POWER_ON_FUNCTION)),
        ];
        for (what, send) in ask {
            if let Err(e) = send() {
                tracing::info!("CEC: {what} to the soundbar: {e}");
                continue;
            }
            for _ in 0..4 {
                std::thread::sleep(Duration::from_secs(1));
                if trouble().is_none() {
                    tracing::info!("CEC: the soundbar plays after {:.1} s, by {what}", begun.elapsed().as_secs_f64());
                    return;
                }
            }
        }
        tracing::warn!("CEC: the soundbar did not come back; its own remote control, or the TV off and on, may help");
    }

    /// Volume up/down/mute by CEC: to the configured target (the TV, or the
    /// soundbar); if nothing acknowledges there, to the other one (a TV
    /// with a soundbar that takes them itself, or a TV without a soundbar
    /// while the target is the soundbar), which is then kept.
    pub fn volume_blocking(&self, cmd: VolumeCmd) -> Result<(), PowerError> {
        let cec = self.cec.as_ref().ok_or(PowerError::Unavailable)?;
        let configured = match self.cfg.volume_target {
            VolumeTarget::Tv => LA_TV,
            VolumeTarget::AudioSystem => LA_AUDIO_SYSTEM,
            // A Panasonic TV acknowledges volume keys from a player and
            // ignores them, so the soundbar never got them.
            VolumeTarget::Auto if cec.state().tv_vendor == Some(prmp_cec::vendor::PANASONIC) => LA_AUDIO_SYSTEM,
            VolumeTarget::Auto => LA_TV,
        };
        let first = self.state.lock().unwrap().volume_to.unwrap_or(configured);
        let other = if first == LA_TV { LA_AUDIO_SYSTEM } else { LA_TV };
        for dest in [first, other] {
            let r = match cmd {
                VolumeCmd::Up => cec.volume_up(dest),
                VolumeCmd::Down => cec.volume_down(dest),
                VolumeCmd::Mute => cec.mute(dest),
            };
            match r {
                Ok(()) => {
                    let mut st = self.state.lock().unwrap();
                    if st.volume_to.unwrap_or(configured) != dest {
                        tracing::info!("CEC volume: no answer from {}; sending to {}", la_name(first), la_name(dest));
                    } else if st.volume_to.is_none() {
                        tracing::info!("CEC volume: to {}", la_name(dest));
                    }
                    st.volume_to = Some(dest);
                    return Ok(());
                }
                Err(prmp_cec::Error::Nack) => continue,
                Err(e) => return Err(e.into()),
            }
        }
        Err(PowerError::NoVolume)
    }

    /// Whether the volume level can be had by CEC: `None` until a device
    /// was asked or while it may still answer.
    pub fn volume_level_expected(&self) -> Option<bool> {
        let st = self.state.lock().unwrap();
        let mut asked = level_sources(st.volume_to?).iter();
        if asked.all(|la| st.level_misses[miss(*la)] >= LEVEL_MISSES) {
            Some(false)
        } else {
            st.level_known.then_some(true)
        }
    }

    /// The volume level and mute, from the device that took the last volume
    /// key, or from the soundbar when that was the TV and the soundbar
    /// plays its sound. `None` if neither says: one that refuses or
    /// repeatedly does not answer is not asked again until the TV was off.
    /// Blocks up to 1 s for each device.
    pub fn volume_level_blocking(&self) -> Option<(u8, bool)> {
        let cec = self.cec.as_ref()?;
        let to = self.state.lock().unwrap().volume_to?;
        for &la in level_sources(to) {
            if self.state.lock().unwrap().level_misses[miss(la)] >= LEVEL_MISSES {
                continue;
            }
            let r = if la == to {
                cec.audio_status(la)
            } else {
                match cec.system_audio_mode() {
                    Ok(true) => cec.audio_status(la),
                    // The TV plays its sound itself.
                    Ok(false) => return None,
                    Err(e) => Err(e),
                }
            };
            let mut st = self.state.lock().unwrap();
            match r {
                // 127: the device does not know.
                Ok((level, muted)) if level <= 100 => {
                    if !st.level_known {
                        tracing::info!("CEC volume: {} says its level", la_name(la));
                    }
                    st.level_misses[miss(la)] = 0;
                    st.level_known = true;
                    return Some((level, muted));
                }
                Ok(_) => st.level_misses[miss(la)] += 1,
                Err(e) => {
                    tracing::debug!("CEC volume: no level from {}: {e}", la_name(la));
                    st.level_misses[miss(la)] += match e {
                        prmp_cec::Error::FeatureAbort | prmp_cec::Error::Nack => LEVEL_MISSES,
                        _ => 1,
                    };
                }
            }
        }
        None
    }
}

/// A device that has not said its volume level this often in a row is not
/// asked any more.
const LEVEL_MISSES: u8 = 2;

/// Which devices may know the volume level when `to` takes the keys.
fn level_sources(to: u8) -> &'static [u8] {
    if to == LA_TV { &[LA_TV, LA_AUDIO_SYSTEM] } else { &[LA_AUDIO_SYSTEM] }
}

/// Its place in [`PowerState::level_misses`].
fn miss(la: u8) -> usize {
    usize::from(la != LA_TV)
}

fn la_name(la: u8) -> &'static str {
    if la == LA_TV { "the TV" } else { "the soundbar" }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bus(active: Option<u16>, last: Option<u16>) -> BusState {
        BusState {
            phys_addr: Some(0x1000),
            log_addr: Some(4),
            active_source: active,
            last_route: last,
            tv_power: Some(PowerStatus::On),
            ..Default::default()
        }
    }

    #[test]
    fn idle_standby_when_the_tv_shows_the_player() {
        assert_eq!(idle_decision(&bus(Some(0x1000), Some(0x1000)), false), IdleDecision::Standby);
        // Behind a receiver: its route leads to the player.
        let mut st = bus(Some(0x1000), None);
        st.phys_addr = Some(0x1100);
        assert_eq!(idle_decision(&st, false), IdleDecision::Standby);
    }

    #[test]
    fn soundbar_after_a_silence() {
        let t = Instant::now();
        let s = |n: u64| t + Duration::from_secs(n);
        // Seconds of silence from 100 on, noted as playing or not; what the
        // next sound asks for.
        let after = |silent: u64, plays: bool| {
            let mut q = Silence::default();
            assert_eq!(q.step(true, false, s(99)), Look::Nothing);
            for n in 0..silent {
                match q.step(false, false, s(100 + n)) {
                    Look::Note => {
                        assert_eq!(n, NOTE_AFTER.as_secs(), "once");
                        q.note(plays);
                    }
                    l => assert_eq!(l, Look::Nothing),
                }
            }
            q.step(true, false, s(100 + silent))
        };
        assert_eq!(after(5, true), Look::Nothing, "another channel");
        assert_eq!(after(30, true), Look::Nothing, "too short to go to standby");
        assert_eq!(after(800, true), Look::Wake);
        assert_eq!(after(800, false), Look::Nothing, "off or not in use: left so");
        // The TV off and on in between wakes it itself; from then on anew.
        let mut q = Silence::default();
        q.step(false, false, s(0));
        q.note(true);
        assert_eq!(q.step(false, true, s(500)), Look::Nothing);
        assert_eq!(q.step(false, false, s(501)), Look::Nothing);
        assert_eq!(q.step(false, false, s(521)), Look::Note);
        q.note(true);
        assert_eq!(q.step(true, false, s(600)), Look::Wake);
    }

    #[test]
    fn idle_leaves_another_source_alone() {
        assert_eq!(idle_decision(&bus(Some(0x2000), None), true), IdleDecision::Other);
        assert_eq!(idle_decision(&bus(Some(0x0000), None), true), IdleDecision::Other, "the TV's own tuner");
    }

    #[test]
    fn idle_unknown_source() {
        // Switched on by prmp and nothing else seen since: the player.
        assert_eq!(idle_decision(&bus(None, None), true), IdleDecision::Standby);
        assert_eq!(idle_decision(&bus(None, Some(0x1000)), true), IdleDecision::Standby);
        // Otherwise ask who is shown.
        assert_eq!(idle_decision(&bus(None, None), false), IdleDecision::Ask);
        assert_eq!(idle_decision(&bus(None, Some(0x2000)), true), IdleDecision::Ask);
    }

    #[test]
    fn idle_tv_already_off() {
        let mut st = bus(Some(0x1000), None);
        st.tv_power = Some(PowerStatus::Standby);
        assert_eq!(idle_decision(&st, true), IdleDecision::TvOff);
    }
}
