//! TV/soundbar power and volume policy on top of CEC.
//!
//! - Before playing: wake the TV if needed (and remember that we did), or
//!   refuse with "TV in use" if it is on and showing another source, unless
//!   the client overrides.
//! - After a configurable idle time: switch off only what we switched on, and
//!   only while the Pi is still the active source.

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

#[derive(Debug, Clone, Copy)]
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
    /// Status>` while being woken (0.7.19): waking waits a short while
    /// instead of up to 20 s for an answer that does not come.
    tv_silent: bool,
    /// Where volume commands went last time it worked (0.7.19): the
    /// configured target, or the other one when that did not acknowledge.
    volume_to: Option<u8>,
    /// We have had a CEC address at some point (0.8.6). A display that
    /// never gives one (a monitor, a DVI adapter, a TV whose HDMI port
    /// has no CEC) is not "off" for lack of it.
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
        PowerStatusJson {
            cec: self.cec.is_some(),
            tv: st.as_ref().and_then(|s| s.tv_power),
            active_source: st.as_ref().is_some_and(|s| s.we_are_active()),
            switched_on_by_us: self.state.lock().unwrap().owned_tv,
        }
    }

    /// The TV is known to be off: it said it went to standby (or reported
    /// standby) and has not said otherwise since, or it dropped hotplug
    /// (no CEC address, after there was one). A video or the radio paused
    /// then is not on the screen, so the TV must be woken before anything
    /// plays (0.7.17). A display that has never given an address (no CEC
    /// at all) is never "off" (0.8.6): waking it cannot work anyway.
    pub fn tv_off(&self) -> bool {
        let Some(cec) = &self.cec else { return false };
        if !cec.has_address() {
            return self.state.lock().unwrap().seen_address;
        }
        self.address_seen();
        matches!(cec.state().tv_power, Some(PowerStatus::Standby | PowerStatus::ToStandby))
    }

    /// Note that the bus has given us an address (see [`Power::tv_off`]).
    pub fn address_seen(&self) {
        self.state.lock().unwrap().seen_address = true;
    }

    /// Make sure the TV is on and shows the Pi. Blocks for up to ~25 s when
    /// the TV has to be woken. Call from a blocking context. Fails only
    /// when the TV shows another source (and not `force`): a TV that does
    /// not take part in CEC (switched off in its settings: Anynet+,
    /// SimpLink, Bravia Sync, …) or a CEC error leaves the TV as it is,
    /// and playback goes on (0.7.19; before, it was refused).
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
                // again, but nothing waits for it (0.8.6).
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
                    // TV says nothing then (0.7.6; before, it asked).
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

    pub fn playback_idle(&self) {
        let mut s = self.state.lock().unwrap();
        if s.idle_since.is_none() {
            s.idle_since = Some(Instant::now());
            s.idle_done = false;
        }
    }

    /// Called periodically: after the idle time, stop the picture (the TV
    /// sees no signal) and put the TV in standby if it shows prmp, whoever
    /// switched it on; another active source is left alone.
    pub fn idle_tick_blocking(&self) {
        let minutes = self.idle_off_minutes;
        if minutes == 0 {
            return;
        }
        let owned = {
            let mut s = self.state.lock().unwrap();
            let due = !s.idle_done && s.idle_since.is_some_and(|t| t.elapsed() >= Duration::from_secs(minutes * 60));
            if !due {
                return;
            }
            s.idle_done = true;
            std::mem::take(&mut s.owned_tv)
        };
        tracing::info!("idle for {minutes} min: switching the display off");
        self.display.blank();
        let Some(cec) = &self.cec else { return };
        let st = cec.state();
        if st.we_are_active() || (owned && st.active_source.is_none()) {
            if let Err(e) = cec.standby(LA_TV) {
                tracing::warn!("standby failed: {e}");
            }
        } else if st.active_source.is_some() {
            tracing::info!("idle, but another source is active: leaving the TV on");
        }
    }

    /// The TV went to standby by itself or by the user: it is no longer ours.
    pub fn tv_went_off(&self) {
        self.state.lock().unwrap().owned_tv = false;
    }

    /// Volume up/down/mute by CEC: to the configured target (the TV, or the
    /// soundbar); if nothing acknowledges there, to the other one (a TV
    /// with a soundbar that takes them itself, or a TV without a soundbar
    /// while the target is the soundbar), which is then kept (0.7.19).
    pub fn volume_blocking(&self, cmd: VolumeCmd) -> Result<(), PowerError> {
        let cec = self.cec.as_ref().ok_or(PowerError::Unavailable)?;
        let configured = match self.cfg.volume_target {
            VolumeTarget::Tv => LA_TV,
            VolumeTarget::AudioSystem => LA_AUDIO_SYSTEM,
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
}

fn la_name(la: u8) -> &'static str {
    if la == LA_TV { "the TV" } else { "the soundbar" }
}
