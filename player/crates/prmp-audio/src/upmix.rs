//! Stereo → 5.1 upmixer (DESIGN.md §2.4), in the frequency domain.
//!
//! Short-time Fourier transform (2048-point frames, 75 % overlap, √Hann
//! windows for analysis and synthesis, so that unprocessed signals are
//! reconstructed exactly). Per frequency bin, smoothed over time:
//!
//! - the inter-channel coherence φ (1 for a source panned between the
//!   speakers, low for reverb and ambience) and the balance b (−1…1);
//! - centre: the part of the mid signal `(L+R)/2` that is coherent and near
//!   the middle, weight `centre · φ² · (1−|b|)^width`; it is removed from the
//!   fronts and sent to the centre with √2 gain (same acoustic power);
//! - surrounds: the ambient part `√(1−φ)` of L and R, at `surround_db`,
//!   delayed by 12 ms and decorrelated with all-pass filters (time domain);
//! - LFE: the mid signal through a 2nd-order Butterworth low-pass at 100 Hz
//!   (magnitude, applied per bin), at `lfe_db`.
//!
//! The latency of the transform is compensated: output frame `i` belongs to
//! input frame `i`, and [`Upmixer::flush`] returns the tail, so track
//! positions and gapless playback are unaffected.

use realfft::num_complex::Complex32;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::collections::VecDeque;
use std::sync::Arc;

const N: usize = 2048;
const HOP: usize = N / 4;
const BINS: usize = N / 2 + 1;
/// Samples between input and the corresponding output of the transform.
const LATENCY: usize = N - HOP;
const RATE: f32 = 48_000.0;
/// Per-hop smoothing of the bin statistics (hop 10.7 ms → τ ≈ 50 ms).
const SMOOTH: f32 = 0.8;
const SURROUND_DELAY: usize = 576; // 12 ms

/// Upmix settings; see the presets in [`UpmixParams::preset`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UpmixParams {
    /// How much of the centred, coherent sound goes to the centre (0…1).
    pub centre: f32,
    /// How narrowly "centred" is understood (≥ 0; larger = narrower centre).
    pub width: f32,
    /// Level of the ambience in the surrounds, dB.
    pub surround_db: f32,
    /// LFE level, dB (the receiver usually adds +10 dB to the LFE channel).
    pub lfe_db: f32,
}

impl Default for UpmixParams {
    fn default() -> Self {
        Self::preset("natural").unwrap()
    }
}

impl UpmixParams {
    pub const PRESETS: [&'static str; 3] = ["natural", "wide", "vocal"];

    /// `natural` (default), `wide` (more room, less centre), `vocal` (strong
    /// centre for voices, little room).
    pub fn preset(name: &str) -> Option<Self> {
        Some(match name {
            "natural" => UpmixParams { centre: 0.8, width: 2.0, surround_db: -6.0, lfe_db: -10.0 },
            "wide" => UpmixParams { centre: 0.5, width: 3.0, surround_db: -3.0, lfe_db: -10.0 },
            "vocal" => UpmixParams { centre: 1.0, width: 1.0, surround_db: -9.0, lfe_db: -10.0 },
            _ => return None,
        })
    }
}

/// Schroeder all-pass, for decorrelating the surrounds.
struct AllPass {
    buf: Vec<f32>,
    pos: usize,
    g: f32,
}

impl AllPass {
    fn new(delay: usize, g: f32) -> Self {
        AllPass { buf: vec![0.0; delay], pos: 0, g }
    }

    fn process(&mut self, x: f32) -> f32 {
        let d = self.buf[self.pos];
        let w = x + self.g * d;
        self.buf[self.pos] = w;
        self.pos = (self.pos + 1) % self.buf.len();
        d - self.g * w
    }
}

/// Delay line plus two all-passes.
struct SurroundPath {
    delay: VecDeque<f32>,
    ap: [AllPass; 2],
}

impl SurroundPath {
    fn new(d1: usize, d2: usize) -> Self {
        SurroundPath {
            delay: std::iter::repeat_n(0.0, SURROUND_DELAY).collect(),
            ap: [AllPass::new(d1, 0.5), AllPass::new(d2, 0.5)],
        }
    }

    fn process(&mut self, x: f32) -> f32 {
        self.delay.push_back(x);
        let y = self.delay.pop_front().unwrap_or(0.0);
        let y = self.ap[0].process(y);
        self.ap[1].process(y)
    }
}

pub struct Upmixer {
    params: UpmixParams,
    fft: Arc<dyn RealToComplex<f32>>,
    ifft: Arc<dyn ComplexToReal<f32>>,
    window: Vec<f32>,
    /// The last N input samples per channel.
    in_l: VecDeque<f32>,
    in_r: VecDeque<f32>,
    /// New input samples since the last frame.
    pending: usize,
    /// Overlap-add accumulators: FL FR LFE C SL SR.
    acc: [Vec<f32>; 6],
    /// Smoothed per-bin |L|², |R|², L·R*.
    pll: Vec<f32>,
    prr: Vec<f32>,
    plr: Vec<Complex32>,
    lowpass: Vec<f32>,
    /// Output samples still to drop (latency compensation).
    skip: usize,
    /// Input frames received / output frames produced (after the skip).
    frames_in: u64,
    frames_out: u64,
    surround: [SurroundPath; 2],
    // Scratch buffers.
    time: Vec<f32>,
    spec_l: Vec<Complex32>,
    spec_r: Vec<Complex32>,
    out_spec: [Vec<Complex32>; 6],
    scratch_f: Vec<Complex32>,
    scratch_i: Vec<Complex32>,
}

impl Upmixer {
    pub fn new(params: UpmixParams) -> Self {
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(N);
        let ifft = planner.plan_fft_inverse(N);
        let window =
            (0..N).map(|i| (0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / N as f32).cos()).sqrt()).collect();
        let fc = 100.0;
        let lowpass = (0..BINS)
            .map(|k| {
                let f = k as f32 * RATE / N as f32;
                1.0 / (1.0 + (f / fc).powi(4)).sqrt()
            })
            .collect();
        let scratch_f = fft.make_scratch_vec();
        let scratch_i = ifft.make_scratch_vec();
        Upmixer {
            params,
            window,
            in_l: std::iter::repeat_n(0.0, N).collect(),
            in_r: std::iter::repeat_n(0.0, N).collect(),
            pending: 0,
            acc: std::array::from_fn(|_| vec![0.0; N]),
            pll: vec![0.0; BINS],
            prr: vec![0.0; BINS],
            plr: vec![Complex32::new(0.0, 0.0); BINS],
            lowpass,
            skip: LATENCY,
            frames_in: 0,
            frames_out: 0,
            surround: [SurroundPath::new(113, 337), SurroundPath::new(149, 293)],
            time: vec![0.0; N],
            spec_l: fft.make_output_vec(),
            spec_r: fft.make_output_vec(),
            out_spec: std::array::from_fn(|_| fft.make_output_vec()),
            scratch_f,
            scratch_i,
            fft,
            ifft,
        }
    }

    /// Change the settings; takes effect with the next frame, without a gap.
    pub fn set_params(&mut self, p: UpmixParams) {
        self.params = p;
    }

    pub fn params(&self) -> UpmixParams {
        self.params
    }

    /// Process interleaved stereo; appends 6-channel frames (FL FR LFE FC RL
    /// RR) to `out`. Output lags input by the transform latency until
    /// [`flush`](Self::flush).
    pub fn process(&mut self, stereo: &[f32], out: &mut Vec<f32>) {
        for lr in stereo.chunks_exact(2) {
            self.in_l.pop_front();
            self.in_l.push_back(lr[0]);
            self.in_r.pop_front();
            self.in_r.push_back(lr[1]);
            self.frames_in += 1;
            self.pending += 1;
            if self.pending == HOP {
                self.pending = 0;
                self.frame(out, usize::MAX);
            }
        }
    }

    /// Return the remaining output, so that exactly as many frames came out
    /// as went in. The upmixer can be reused afterwards (it starts afresh).
    pub fn flush(&mut self, out: &mut Vec<f32>) {
        while self.frames_out < self.frames_in {
            let missing = (self.frames_in - self.frames_out) as usize;
            for _ in self.pending..HOP {
                self.in_l.pop_front();
                self.in_l.push_back(0.0);
                self.in_r.pop_front();
                self.in_r.push_back(0.0);
            }
            self.pending = 0;
            self.frame(out, missing);
        }
        let params = self.params;
        *self = Upmixer::new(params);
    }

    /// One STFT frame over the last N inputs; emits up to HOP finished output
    /// frames (at most `limit`).
    fn frame(&mut self, out: &mut Vec<f32>, limit: usize) {
        for (i, (t, x)) in self.time.iter_mut().zip(self.in_l.iter()).enumerate() {
            *t = x * self.window[i];
        }
        self.fft.process_with_scratch(&mut self.time, &mut self.spec_l, &mut self.scratch_f).ok();
        for (i, (t, x)) in self.time.iter_mut().zip(self.in_r.iter()).enumerate() {
            *t = x * self.window[i];
        }
        self.fft.process_with_scratch(&mut self.time, &mut self.spec_r, &mut self.scratch_f).ok();

        let p = self.params;
        let g_s = 10f32.powf(p.surround_db / 20.0);
        let g_lfe = 10f32.powf(p.lfe_db / 20.0);
        for k in 0..BINS {
            let l = self.spec_l[k];
            let r = self.spec_r[k];
            self.pll[k] = SMOOTH * self.pll[k] + (1.0 - SMOOTH) * l.norm_sqr();
            self.prr[k] = SMOOTH * self.prr[k] + (1.0 - SMOOTH) * r.norm_sqr();
            self.plr[k] = self.plr[k] * SMOOTH + l * r.conj() * (1.0 - SMOOTH);
            let sum = self.pll[k] + self.prr[k];
            let (phi, bal) = if sum > 1e-12 {
                (
                    (self.plr[k].norm() / (self.pll[k] * self.prr[k]).sqrt().max(1e-12)).min(1.0),
                    (self.pll[k] - self.prr[k]) / sum,
                )
            } else {
                (1.0, 0.0)
            };
            let wc = (p.centre * phi * phi * (1.0 - bal.abs()).max(0.0).powf(p.width)).clamp(0.0, 1.0);
            let amb = (1.0 - phi).max(0.0).sqrt() * g_s;
            let mid = (l + r) * 0.5;
            self.out_spec[0][k] = l - mid * wc;
            self.out_spec[1][k] = r - mid * wc;
            self.out_spec[2][k] = mid * (g_lfe * self.lowpass[k]);
            self.out_spec[3][k] = mid * (wc * std::f32::consts::SQRT_2);
            self.out_spec[4][k] = l * amb;
            self.out_spec[5][k] = r * amb;
        }
        // DC and Nyquist bins must be real for the inverse real FFT.
        for s in &mut self.out_spec {
            s[0].im = 0.0;
            s[BINS - 1].im = 0.0;
        }

        // Inverse transforms, synthesis window, overlap-add. Overall scale:
        // 1/N for the unnormalised inverse FFT, 1/2 for the summed windows.
        let scale = 0.5 / N as f32;
        for c in 0..6 {
            self.ifft.process_with_scratch(&mut self.out_spec[c], &mut self.time, &mut self.scratch_i).ok();
            for (i, a) in self.acc[c].iter_mut().enumerate() {
                *a += self.time[i] * self.window[i] * scale;
            }
        }

        // The first HOP accumulated samples are complete.
        let mut n = HOP;
        let mut start = 0;
        if self.skip > 0 {
            let s = self.skip.min(HOP);
            self.skip -= s;
            start = s;
            n -= s;
        }
        let n = n.min(limit);
        for i in start..start + n {
            let fl = self.acc[0][i];
            let fr = self.acc[1][i];
            let lfe = self.acc[2][i];
            let fc = self.acc[3][i];
            let sl = self.surround[0].process(self.acc[4][i]);
            let sr = self.surround[1].process(self.acc[5][i]);
            out.extend_from_slice(&[fl, fr, lfe, fc, sl, sr]);
        }
        self.frames_out += n as u64;
        for a in &mut self.acc {
            a.copy_within(HOP.., 0);
            a[N - HOP..].fill(0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(f: f32, i: usize) -> f32 {
        (2.0 * std::f32::consts::PI * f * i as f32 / RATE).sin()
    }

    /// A deterministic pseudo-random sequence in −0.5…0.5.
    fn noise(seed: &mut u64) -> f32 {
        *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((*seed >> 40) as f32 / (1u64 << 24) as f32) - 0.5
    }

    fn run(p: UpmixParams, input: &[f32]) -> Vec<f32> {
        let mut u = Upmixer::new(p);
        let mut out = Vec::new();
        for chunk in input.chunks(2 * 1000) {
            u.process(chunk, &mut out);
        }
        u.flush(&mut out);
        out
    }

    /// RMS per output channel over the second half (after the smoothing settled).
    fn rms(out: &[f32]) -> [f32; 6] {
        let frames: Vec<&[f32]> = out.chunks_exact(6).collect();
        let half = &frames[frames.len() / 2..];
        let mut r = [0f32; 6];
        for f in half {
            for c in 0..6 {
                r[c] += f[c] * f[c];
            }
        }
        r.map(|x| (x / half.len() as f32).sqrt())
    }

    #[test]
    fn frame_count_and_alignment() {
        // No processing: centre, surrounds and LFE off. The fronts must then
        // reproduce the input exactly, without delay, frame for frame.
        let p = UpmixParams { centre: 0.0, width: 1.0, surround_db: -200.0, lfe_db: -200.0 };
        let n = 10_007;
        let input: Vec<f32> = (0..n).flat_map(|i| [sine(440.0, i) * 0.5, sine(660.0, i) * 0.3]).collect();
        let out = run(p, &input);
        assert_eq!(out.len(), n * 6);
        for i in 0..n {
            assert!((out[i * 6] - input[i * 2]).abs() < 1e-4, "FL at {i}");
            assert!((out[i * 6 + 1] - input[i * 2 + 1]).abs() < 1e-4, "FR at {i}");
        }
    }

    #[test]
    fn centred_mono_goes_to_the_centre() {
        let p = UpmixParams { centre: 1.0, width: 1.0, surround_db: -6.0, lfe_db: -200.0 };
        let input: Vec<f32> = (0..48_000).flat_map(|i| [sine(1000.0, i) * 0.5; 2]).collect();
        let r = rms(&run(p, &input));
        let mono = 0.5 / std::f32::consts::SQRT_2;
        assert!((r[3] - mono * std::f32::consts::SQRT_2).abs() < 0.02, "centre {r:?}");
        assert!(r[0] < 0.01 && r[1] < 0.01, "fronts {r:?}");
        assert!(r[4] < 0.01 && r[5] < 0.01, "surrounds {r:?}");
    }

    #[test]
    fn hard_panned_stays_in_front() {
        let input: Vec<f32> = (0..48_000).flat_map(|i| [sine(1000.0, i) * 0.5, 0.0]).collect();
        let r = rms(&run(UpmixParams::default(), &input));
        assert!((r[0] - 0.5 / std::f32::consts::SQRT_2).abs() < 0.02, "FL {r:?}");
        assert!(r[1] < 0.01 && r[3] < 0.01, "FR/C {r:?}");
    }

    #[test]
    fn uncorrelated_goes_to_the_surrounds() {
        let (mut a, mut b) = (1u64, 2u64);
        let input: Vec<f32> = (0..96_000).flat_map(|_| [noise(&mut a), noise(&mut b)]).collect();
        let p = UpmixParams { surround_db: 0.0, ..UpmixParams::default() };
        let r = rms(&run(p, &input));
        assert!(r[4] > 0.1 && r[5] > 0.1, "surrounds {r:?}");
        assert!(r[3] < r[4] * 0.5, "little centre {r:?}");
    }

    #[test]
    fn lfe_only_gets_the_bass() {
        let p = UpmixParams { lfe_db: 0.0, ..UpmixParams::default() };
        let low: Vec<f32> = (0..48_000).flat_map(|i| [sine(40.0, i) * 0.5; 2]).collect();
        let high: Vec<f32> = (0..48_000).flat_map(|i| [sine(2000.0, i) * 0.5; 2]).collect();
        let lo = rms(&run(p, &low))[2];
        let hi = rms(&run(p, &high))[2];
        assert!(lo > 0.3, "40 Hz in the LFE: {lo}");
        assert!(hi < 0.01, "2 kHz not in the LFE: {hi}");
    }

    #[test]
    fn flush_resets_and_presets_exist() {
        for name in UpmixParams::PRESETS {
            assert!(UpmixParams::preset(name).is_some());
        }
        assert!(UpmixParams::preset("nope").is_none());
        let mut u = Upmixer::new(UpmixParams::default());
        let mut out = Vec::new();
        u.process(&[0.1; 200], &mut out);
        u.flush(&mut out);
        assert_eq!(out.len(), 100 * 6);
        out.clear();
        u.flush(&mut out);
        assert!(out.is_empty());
    }
}
