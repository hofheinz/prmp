//! Signal processing between decoder and output: gain, peak limiter, and
//! channel layout. The stereo→5.1 upmixer will plug in here (milestone M4).

/// Output channel layouts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Layout {
    #[default]
    Stereo,
    /// 5.1 in HDMI (CEA-861) order as used by vc4-hdmi: FL FR LFE FC RL RR
    /// (confirmed with speaker-test in the M0 hardware test). Until the
    /// upmixer exists, stereo goes to FL/FR and the other channels are silent.
    Surround51,
}

impl Layout {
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

/// The processing chain for one playback session.
#[derive(Debug, Clone)]
pub struct Chain {
    pub layout: Layout,
    gain: f32,
    limiter: Limiter,
}

impl Chain {
    pub fn new(layout: Layout) -> Self {
        Chain { layout, gain: 1.0, limiter: Limiter::new(db_to_lin(-0.3), 80.0) }
    }

    /// Set the gain (dB) for the following samples, e.g. at a track change.
    pub fn set_gain_db(&mut self, db: f32) {
        self.gain = db_to_lin(db.clamp(-40.0, 20.0));
    }

    /// Process interleaved stereo `input` into `out` in the output layout.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        let ch = self.layout.channels();
        let start = out.len();
        out.reserve(input.len() / 2 * ch);
        for lr in input.chunks_exact(2) {
            let (l, r) = (lr[0] * self.gain, lr[1] * self.gain);
            match self.layout {
                Layout::Stereo => out.extend_from_slice(&[l, r]),
                Layout::Surround51 => out.extend_from_slice(&[l, r, 0.0, 0.0, 0.0, 0.0]),
            }
        }
        self.limiter.process(&mut out[start..], ch);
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
        let mut c = Chain::new(Layout::Surround51);
        c.set_gain_db(-6.0206);
        let mut out = Vec::new();
        c.process(&[0.5, -0.5], &mut out);
        assert_eq!(out.len(), 6);
        assert!((out[0] - 0.25).abs() < 1e-3 && (out[1] + 0.25).abs() < 1e-3);
        assert_eq!(&out[2..], &[0.0; 4]);
    }
}
