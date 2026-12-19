//! Signal processing between decoder and output: gain, the stereo→5.1
//! upmixer ([`crate::upmix`]), peak limiter.

use crate::upmix::{UpmixParams, Upmixer};
use std::sync::{Arc, Mutex};

/// Output channel layouts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Layout {
    /// Two channels, front left and right.
    #[default]
    Stereo,
    /// 5.1 upmixed from stereo, in HDMI (CEA-861) order as used by
    /// vc4-hdmi: FL FR LFE FC RL RR (confirmed with speaker-test in M0).
    Surround51,
}

impl Layout {
    /// Number of output channels: 2 or 6.
    pub fn channels(self) -> usize {
        match self {
            Layout::Stereo => 2,
            Layout::Surround51 => 6,
        }
    }
}

/// Convert dB to a linear factor.
pub fn db_to_lin(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// A sample-peak limiter: instant attack, exponential release. Keeps the
/// output at or below `ceiling` after normalisation gain has been applied.
#[derive(Debug, Clone)]
pub struct Limiter {
    ceiling: f32,
    release: f32,
    env: f32,
}

impl Limiter {
    /// `ceiling` linear (e.g. 0.966 = −0.3 dBFS), release time in ms at 48 kHz.
    pub fn new(ceiling: f32, release_ms: f32) -> Self {
        let release = (-1.0 / (release_ms * 48.0)).exp();
        Limiter { ceiling, release, env: 0.0 }
    }

    /// Process interleaved frames with `channels` channels in place.
    pub fn process(&mut self, buf: &mut [f32], channels: usize) {
        for frame in buf.chunks_exact_mut(channels) {
            let peak = frame.iter().fold(0f32, |m, &s| m.max(s.abs()));
            self.env = if peak > self.env { peak } else { peak.max(self.env * self.release) };
            if self.env > self.ceiling {
                let g = self.ceiling / self.env;
                for s in frame {
                    *s *= g;
                }
            }
        }
    }
}

/// Upmix settings shared between the engine and running sessions, so that a
/// preset change is heard without restarting playback.
pub type SharedUpmix = Arc<Mutex<UpmixParams>>;

/// The processing chain for one playback session.
pub struct Chain {
    /// Output layout, fixed for the chain's life.
    pub layout: Layout,
    gain: f32,
    limiter: Limiter,
    upmix: Option<(Upmixer, SharedUpmix)>,
}

impl Chain {
    /// A chain for `layout` with the default upmix settings (used only for 5.1)
    /// and a gain of 0 dB.
    pub fn new(layout: Layout) -> Self {
        Self::with_upmix(layout, Arc::new(Mutex::new(UpmixParams::default())))
    }

    /// A chain for `layout` that follows the shared upmix settings, looked at
    /// for every block (ignored for stereo); gain 0 dB.
    pub fn with_upmix(layout: Layout, params: SharedUpmix) -> Self {
        let upmix = (layout == Layout::Surround51).then(|| {
            let p = *params.lock().unwrap();
            (Upmixer::new(p), params)
        });
        Chain { layout, gain: 1.0, limiter: Limiter::new(db_to_lin(-0.3), 80.0), upmix }
    }

    /// Set the gain (dB) for the following samples, e.g. at a track change.
    /// Clamped to −40…+20 dB; the limiter catches what goes over −0.3 dBFS.
    pub fn set_gain_db(&mut self, db: f32) {
        self.gain = db_to_lin(db.clamp(-40.0, 20.0));
    }

    /// Process interleaved stereo `input` into `out` in the output layout.
    /// With the upmixer, output lags input until [`flush`](Self::flush).
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        let ch = self.layout.channels();
        let start = out.len();
        let g = self.gain;
        match &mut self.upmix {
            None => {
                out.reserve(input.len());
                out.extend(input.iter().map(|s| s * g));
            }
            Some((u, shared)) => {
                let p = *shared.lock().unwrap();
                if p != u.params() {
                    u.set_params(p);
                }
                let scaled: Vec<f32> = input.iter().map(|s| s * g).collect();
                u.process(&scaled, out);
            }
        }
        self.limiter.process(&mut out[start..], ch);
    }

    /// Return the audio still inside the chain (end of the stream).
    pub fn flush(&mut self, out: &mut Vec<f32>) {
        if let Some((u, _)) = &mut self.upmix {
            let start = out.len();
            u.flush(out);
            self.limiter.process(&mut out[start..], self.layout.channels());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limiter_caps_peaks() {
        let mut l = Limiter::new(0.5, 50.0);
        let mut buf = vec![0.2, -0.2, 1.0, -0.9, 0.3, 0.3];
        l.process(&mut buf, 2);
        assert!(buf.iter().all(|s| s.abs() <= 0.5 + 1e-6));
        assert!((buf[0] - 0.2).abs() < 1e-6, "below ceiling: untouched");
        assert!(buf[4] < 0.3, "still in release after a peak");
    }

    #[test]
    fn chain_gain_and_layout() {
        let mut c = Chain::new(Layout::Stereo);
        c.set_gain_db(-6.0206);
        let mut out = Vec::new();
        c.process(&[0.5, -0.5], &mut out);
        assert_eq!(out.len(), 2);
        assert!((out[0] - 0.25).abs() < 1e-3 && (out[1] + 0.25).abs() < 1e-3);
        c.flush(&mut out);
        assert_eq!(out.len(), 2);

        let mut c = Chain::new(Layout::Surround51);
        let mut out = Vec::new();
        c.process(&[0.5, -0.5].repeat(3000), &mut out);
        c.flush(&mut out);
        assert_eq!(out.len(), 3000 * 6, "as many frames out as in");
    }
}
