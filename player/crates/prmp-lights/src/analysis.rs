//! What the lights react to, computed from the samples shortly before
//! they are heard: loudness, energy in three bands, onsets, and a beat grid
//! (tempo and phase) that predicts the next beats.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Sample rate the analysis assumes, in Hz (the engine's output rate).
pub const RATE: f32 = 48_000.0;
/// Analysis step: 10 ms.
pub const HOP: usize = 480;
const HOP_S: f32 = HOP as f32 / RATE;
/// Onset-strength history for the tempo estimate: 8 s.
const HISTORY: usize = 800;
/// Tempo range: 60–180 BPM (in hops per beat).
const MIN_LAG: usize = 33;
const MAX_LAG: usize = 100;
/// Onsets closer than this are one.
const MIN_ONSET_GAP: usize = 15;

/// Second-order IIR section (RBJ cookbook), direct form I.
#[derive(Clone, Copy, Debug)]
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
}

impl Biquad {
    fn new(kind: char, freq: f32, q: f32) -> Self {
        let w = 2.0 * std::f32::consts::PI * freq / RATE;
        let (s, c) = w.sin_cos();
        let alpha = s / (2.0 * q);
        let (b, a0, a) = match kind {
            'l' => ([(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0], 1.0 + alpha, [-2.0 * c, 1.0 - alpha]),
            'h' => ([(1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0], 1.0 + alpha, [-2.0 * c, 1.0 - alpha]),
            _ => ([alpha, 0.0, -alpha], 1.0 + alpha, [-2.0 * c, 1.0 - alpha]),
        };
        Biquad { b: b.map(|v| v / a0), a: a.map(|v| v / a0), x: [0.0; 2], y: [0.0; 2] }
    }

    fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1]
            - self.a[0] * self.y[0]
            - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

/// One 10 ms step, with the time it is heard.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    /// When this step is heard.
    pub at: Instant,
    /// Short-term level in dBFS (smoothed).
    pub loudness_db: f32,
    /// Band levels relative to the full signal, 0…1.
    pub bass: f32,
    /// Mid band (around 800 Hz), relative to the full signal, 0…1.
    pub mid: f32,
    /// High band (above 2.5 kHz), relative to the full signal, 0…1.
    pub high: f32,
    /// A note or drum hit starts here; its strength (0…1).
    pub onset: Option<f32>,
}

/// The beat grid: tempo and the time of a beat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    /// Time between beats.
    pub period: Duration,
    /// A beat (heard then); others are whole periods away.
    pub beat: Instant,
    /// 0…1: how regular the onsets are at this tempo.
    pub confidence: f32,
}

impl Grid {
    /// Tempo in beats per minute.
    pub fn bpm(&self) -> f32 {
        60.0 / self.period.as_secs_f32()
    }

    /// The first beat at or after `t`.
    pub fn next_after(&self, t: Instant) -> Instant {
        let p = self.period.as_secs_f64();
        if t <= self.beat {
            let back = ((self.beat - t).as_secs_f64() / p).floor();
            return self.beat - Duration::from_secs_f64(back * p);
        }
        let n = ((t - self.beat).as_secs_f64() / p).ceil();
        self.beat + Duration::from_secs_f64(n * p)
    }
}

/// Turns blocks of audio into [`Frame`]s and keeps the beat [`Grid`]. Expects
/// audio at [`RATE`]; owned by one task (not shared).
pub struct Analyzer {
    bass: Biquad,
    mid: Biquad,
    high: Biquad,
    acc: [f32; 4],
    n: usize,
    /// Time the next sample is heard.
    clock: Option<Instant>,
    loudness: f32,
    prev_log: [f32; 3],
    flux: VecDeque<f32>,
    /// Onset strength per hop (for the tempo estimate).
    env: VecDeque<f32>,
    since_onset: usize,
    /// Candidate peak waiting for the next hop (peak picking).
    pending: Option<(f32, Instant)>,
    hops: u64,
    grid: Option<Grid>,
    last_time: Option<Instant>,
}

impl Default for Analyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl Analyzer {
    /// An analyser without history.
    pub fn new() -> Self {
        Analyzer {
            bass: Biquad::new('l', 150.0, 0.707),
            mid: Biquad::new('b', 800.0, 0.6),
            high: Biquad::new('h', 2_500.0, 0.707),
            acc: [0.0; 4],
            n: 0,
            clock: None,
            loudness: -90.0,
            prev_log: [-20.0; 3],
            flux: VecDeque::new(),
            env: VecDeque::new(),
            since_onset: MIN_ONSET_GAP,
            pending: None,
            hops: 0,
            grid: None,
            last_time: None,
        }
    }

    /// Forget the history (a new track after a gap, a seek).
    pub fn reset(&mut self) {
        *self = Analyzer::new();
    }

    /// The beat grid, once a tempo has been found (with its confidence).
    pub fn grid(&self) -> Option<Grid> {
        self.grid
    }

    /// Feed interleaved samples (`channels` per frame; the first two are
    /// front left and right) heard from `heard_at` on. Appends the frames
    /// completed to `out`.
    pub fn push(&mut self, samples: &[f32], channels: usize, heard_at: Instant, out: &mut Vec<Frame>) {
        if channels == 0 {
            return;
        }
        // Keep our own clock while the stated times agree within 20 ms
        // (they jitter with the sound card's delay reports).
        let ok = self.clock.is_some_and(|c| {
            let d = if c > heard_at { c - heard_at } else { heard_at - c };
            d < Duration::from_millis(20)
        });
        if !ok {
            self.clock = Some(heard_at);
        }
        for f in samples.chunks_exact(channels) {
            let x = if channels > 1 { 0.5 * (f[0] + f[1]) } else { f[0] };
            let (b, m, h) = (self.bass.run(x), self.mid.run(x), self.high.run(x));
            self.acc[0] += x * x;
            self.acc[1] += b * b;
            self.acc[2] += m * m;
            self.acc[3] += h * h;
            self.n += 1;
            if self.n == HOP {
                let at = self.clock.unwrap();
                out.extend(self.hop(at));
                self.n = 0;
                self.acc = [0.0; 4];
                self.clock = Some(at + Duration::from_secs_f32(HOP_S));
            }
        }
    }

    fn hop(&mut self, at: Instant) -> Option<Frame> {
        self.hops += 1;
        let e = self.acc.map(|v| v / HOP as f32);
        let db = 10.0 * (e[0] + 1e-10).log10();
        // Fast attack, slow release, like a VU meter.
        let k = if db > self.loudness { 0.3 } else { 0.03 };
        self.loudness += k * (db - self.loudness);
        let logs = [e[1], e[2], e[3]].map(|v| 10.0 * (v + 1e-10).log10());
        let weights = [1.0, 0.6, 0.35];
        let mut flux = 0.0;
        for i in 0..3 {
            // Rises only; ignore the quiet bands' noise.
            if logs[i] > -70.0 {
                flux += weights[i] * (logs[i] - self.prev_log[i]).max(0.0);
            }
        }
        self.prev_log = logs;
        self.flux.push_back(flux);
        if self.flux.len() > 50 {
            self.flux.pop_front();
        }
        self.env.push_back(flux);
        if self.env.len() > HISTORY {
            self.env.pop_front();
        }
        // Adaptive threshold: above the recent mean by 1.5 standard deviations
        // and an absolute minimum (6 dB rise in the bass, or the like).
        let n = self.flux.len() as f32;
        let mean = self.flux.iter().sum::<f32>() / n;
        let var = self.flux.iter().map(|f| (f - mean).powi(2)).sum::<f32>() / n;
        let thr = (mean + 1.5 * var.sqrt()).max(4.0);
        self.since_onset += 1;
        let mut onset = None;
        // Peak picking: report a candidate when the next hop is lower.
        if let Some((s, _)) = self.pending.take() {
            if flux <= s {
                onset = Some((s / (3.0 * thr)).clamp(0.2, 1.0));
                self.since_onset = 1;
            } else if flux > thr {
                self.pending = Some((flux, at));
            }
        } else if flux > thr && self.since_onset >= MIN_ONSET_GAP {
            self.pending = Some((flux, at));
        }
        if self.hops.is_multiple_of(50) && self.env.len() >= 400 {
            self.grid = self.estimate(at);
        }
        let total = e[1] + e[2] + e[3] + 1e-12;
        self.last_time = Some(at);
        Some(Frame {
            at,
            loudness_db: self.loudness,
            bass: e[1] / total,
            mid: e[2] / total,
            high: e[3] / total,
            // The onset was in the previous hop.
            onset,
        })
    }

    /// Tempo by autocorrelation of the onset strength, phase by the best
    /// fitting comb.
    fn estimate(&self, now: Instant) -> Option<Grid> {
        let env: Vec<f32> = self.env.iter().copied().collect();
        let n = env.len();
        let mean = env.iter().sum::<f32>() / n as f32;
        let x: Vec<f32> = env.iter().map(|v| v - mean).collect();
        let r0: f32 = x.iter().map(|v| v * v).sum();
        if r0 <= 1e-6 {
            return None;
        }
        let mut best = (0usize, 0f32, 0f32);
        for lag in MIN_LAG..=MAX_LAG {
            let r: f32 = (lag..n).map(|i| x[i] * x[i - lag]).sum::<f32>() / r0;
            // Prefer tempos near 120 BPM (50 hops): a gentle log-Gaussian.
            let w = (-(((lag as f32) / 50.0).ln() / 0.7).powi(2) / 2.0).exp();
            if r * w > best.1 {
                best = (lag, r * w, r);
            }
        }
        let (lag, _, r) = best;
        if lag == 0 || r < 0.1 {
            return None;
        }
        // Refine the period with the neighbours (parabolic interpolation).
        let ac = |l: usize| (l..n).map(|i| x[i] * x[i - l]).sum::<f32>();
        let (a, b, c) = (ac(lag - 1), ac(lag), ac(lag + 1));
        let shift = if a - 2.0 * b + c != 0.0 { 0.5 * (a - c) / (a - 2.0 * b + c) } else { 0.0 };
        let period = (lag as f32 + shift.clamp(-0.5, 0.5)) * HOP_S;
        // Phase: the offset whose comb over the last 4 s collects most.
        let mut phase = (0usize, f32::MIN);
        for off in 0..lag {
            let mut s = 0.0;
            let mut i = n as isize - 1 - off as isize;
            while i >= (n as isize - 400).max(0) {
                s += env[i as usize];
                i -= lag as isize;
            }
            if s > phase.1 {
                phase = (off, s);
            }
        }
        let beat = now - Duration::from_secs_f32(phase.0 as f32 * HOP_S);
        Some(Grid { period: Duration::from_secs_f32(period), beat, confidence: r.clamp(0.0, 1.0) })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A drum loop: a decaying low thump every `period_s` and quiet noise.
    pub(crate) fn clicks(seconds: f32, period_s: f32) -> Vec<f32> {
        let n = (seconds * RATE) as usize;
        let mut seed = 1u32;
        let mut out = Vec::with_capacity(2 * n);
        for i in 0..n {
            let t = i as f32 / RATE;
            let since = t % period_s;
            let thump = (2.0 * std::f32::consts::PI * 70.0 * since).sin() * (-since * 30.0).exp() * 0.8;
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = ((seed >> 9) as f32 / (1 << 23) as f32 - 1.0) * 0.01;
            let v = thump + noise;
            out.extend([v, v]);
        }
        out
    }

    #[test]
    fn onsets_and_tempo() {
        let mut a = Analyzer::new();
        let t0 = Instant::now();
        let pcm = clicks(12.0, 0.5); // 120 BPM
        let mut frames = Vec::new();
        for (k, chunk) in pcm.chunks(2 * 1024).enumerate() {
            a.push(chunk, 2, t0 + Duration::from_secs_f32(k as f32 * 1024.0 / RATE), &mut frames);
        }
        assert_eq!(frames.len(), 1200);
        let onsets: Vec<f32> = frames.iter().filter(|f| f.onset.is_some()).map(|f| (f.at - t0).as_secs_f32()).collect();
        assert!((22..=25).contains(&onsets.len()), "{} onsets: {onsets:?}", onsets.len());
        for t in &onsets[1..] {
            let off = (t + 0.25) % 0.5 - 0.25;
            assert!(off.abs() < 0.03, "onset {t:.3} s is {off:.3} s from the beat");
        }
        let g = a.grid().expect("a tempo");
        assert!((g.bpm() - 120.0).abs() < 2.0, "{} BPM", g.bpm());
        assert!(g.confidence > 0.3, "confidence {}", g.confidence);
        // The predicted beats fall on the clicks.
        let next = g.next_after(t0 + Duration::from_secs(13));
        let off = ((next - t0).as_secs_f32() + 0.25) % 0.5 - 0.25;
        assert!(off.abs() < 0.03, "predicted beat {:.3} s off", off);
        // Loudness of the loop (thumps at −2 dBFS peak): around −15 dB.
        let l = frames[600..].iter().map(|f| f.loudness_db).fold(f32::MIN, f32::max);
        assert!((-30.0..-5.0).contains(&l), "{l} dB");
        assert!(frames[600].bass > 0.5);
    }

    #[test]
    fn silence_and_steady_tone_have_no_onsets() {
        let mut a = Analyzer::new();
        let t0 = Instant::now();
        let mut frames = Vec::new();
        a.push(&vec![0.0; 2 * 48_000 * 3], 2, t0, &mut frames);
        let tone: Vec<f32> = (0..48_000 * 5)
            .flat_map(|i| [0.3 * (i as f32 * 2.0 * std::f32::consts::PI * 440.0 / RATE).sin(); 2])
            .collect();
        a.push(&tone, 2, t0 + Duration::from_secs(3), &mut frames);
        let onsets = frames.iter().filter(|f| f.onset.is_some()).count();
        assert!(onsets <= 1, "{onsets} onsets (the tone's start may count)");
        assert!(a.grid().is_none());
    }

    #[test]
    fn grid_arithmetic() {
        let t0 = Instant::now() + Duration::from_secs(100);
        let g = Grid { period: Duration::from_millis(500), beat: t0, confidence: 1.0 };
        assert_eq!(g.next_after(t0 + Duration::from_millis(10)), t0 + Duration::from_millis(500));
        assert_eq!(g.next_after(t0 - Duration::from_millis(1600)), t0 - Duration::from_millis(1500));
        assert_eq!(g.next_after(t0), t0);
    }
}
