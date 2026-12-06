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
    #[error("CEC: {0}")]
    Cec(#[from] prmp_cec::Error),
}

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
}

impl Power {
    pub fn new(cec: Option<Arc<Cec>>, cfg: CecConfig) -> Self {
        Power { cec, cfg, state: Mutex::new(PowerState { owned_tv: false, idle_since: Some(Instant::now()) }) }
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

    /// Make sure the TV is on and shows the Pi. Blocks for up to ~25 s when
    /// the TV has to be woken. Call from a blocking context.
    pub fn prepare_blocking(&self, force: bool) -> Result<(), PowerError> {
        let Some(cec) = &self.cec else { return Ok(()) };
        let tv = match cec.tv_power() {
            Ok(s) => s,
            Err(prmp_cec::Error::NotConnected) => {
                tracing::warn!("CEC not connected; playing without power control");
                return Ok(());
            }
            Err(e) => {
                tracing::warn!("TV power status unknown ({e}); trying to wake it");
                PowerStatus::Unknown
            }
        };
        if tv.is_on() {
            if !cec.state().we_are_active() {
                let _ = cec.request_active_source();
                std::thread::sleep(Duration::from_millis(800));
                if !cec.state().we_are_active() {
                    if !force {
                        return Err(PowerError::TvInUse);
                    }
                    cec.set_active_source()?;
                    std::thread::sleep(Duration::from_millis(1500));
                }
            }
            return Ok(());
        }
        tracing::info!("waking the TV");
        cec.wake_tv()?;
        self.state.lock().unwrap().owned_tv = true;
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            std::thread::sleep(Duration::from_millis(500));
            match cec.tv_power() {
                Ok(PowerStatus::On) => break,
                _ if Instant::now() > deadline => {
                    tracing::warn!("TV did not report \"on\" within 20 s; continuing");
                    break;
                }
                _ => {}
            }
        }
        // Re-assert: some TVs only switch inputs once fully on.
        let _ = cec.set_active_source();
        std::thread::sleep(Duration::from_millis(self.cfg.power_on_delay_ms));
        Ok(())
    }

    pub fn playback_started(&self) {
        self.state.lock().unwrap().idle_since = None;
    }

    pub fn playback_idle(&self) {
        let mut s = self.state.lock().unwrap();
        if s.idle_since.is_none() {
            s.idle_since = Some(Instant::now());
        }
    }

    /// Called periodically: switch off after the idle timeout.
    pub fn idle_tick_blocking(&self) {
        let Some(cec) = &self.cec else { return };
        if self.cfg.idle_standby_minutes == 0 {
            return;
        }
        let due = {
            let s = self.state.lock().unwrap();
            s.owned_tv
                && s.idle_since.is_some_and(|t| t.elapsed() >= Duration::from_secs(self.cfg.idle_standby_minutes * 60))
        };
        if !due {
            return;
        }
        let st = cec.state();
        if st.we_are_active() || st.active_source.is_none() {
            tracing::info!("idle for {} min: switching the TV off", self.cfg.idle_standby_minutes);
            if let Err(e) = cec.standby(LA_TV) {
                tracing::warn!("standby failed: {e}");
            }
        } else {
            tracing::info!("idle, but another source is active: leaving the TV on");
        }
        self.state.lock().unwrap().owned_tv = false;
    }

    /// The TV went to standby by itself or by the user: it is no longer ours.
    pub fn tv_went_off(&self) {
        self.state.lock().unwrap().owned_tv = false;
    }

    pub fn volume_blocking(&self, cmd: VolumeCmd) -> Result<(), PowerError> {
        let cec = self.cec.as_ref().ok_or(PowerError::Unavailable)?;
        let dest = match self.cfg.volume_target {
            VolumeTarget::Tv => LA_TV,
            VolumeTarget::AudioSystem => LA_AUDIO_SYSTEM,
        };
        match cmd {
            VolumeCmd::Up => cec.volume_up(dest)?,
            VolumeCmd::Down => cec.volume_down(dest)?,
            VolumeCmd::Mute => cec.mute(dest)?,
        }
        Ok(())
    }
}
