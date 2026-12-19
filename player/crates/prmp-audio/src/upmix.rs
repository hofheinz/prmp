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
//!   fronts and sent to the centre with √2 gain (same acoustic power), plus
//!   the `centre_db` trim;
//! - fronts: what remains, with the side signal scaled by `front_width`, and
//!   `steer` times the ambient part taken out (it moves to the back);
//! - surrounds: the ambient part `√(1−φ)` of L and R times `ambience`, plus
//!   `direct` times L and R themselves, at `surround_db`, delayed by
//!   `surround_delay_ms` and decorrelated with all-pass filters;
//! - LFE: the mid signal through a 2nd-order Butterworth low-pass at
//!   `crossover_hz` (magnitude, applied per bin), at `lfe_db`;
//! - room: a synthetic reverb (an 8-line feedback delay network) fed with
//!   the front mix, with decay time `room_s`, `room_predelay_ms` and
//!   `room_damping`, at `room_db` into the surrounds and `room_front` times
//!   that into the fronts. Off at `room_db` ≤ −60.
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
/// Per-hop smoothing of the bin statistics (hop 10.7 ms → τ ≈ 150 ms; much
/// shorter makes the coherence of uncorrelated sound read too high).
const SMOOTH: f32 = 0.93;
const MAX_SURROUND_DELAY: usize = 48 * 40;
/// Levels at or below this count as off.
pub const OFF_DB: f32 = -60.0;

/// One adjustable upmix parameter: name, range, unit (for clients).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Field {
    /// Field name, as for [`UpmixParams::get`] and [`UpmixParams::set`].
    pub name: &'static str,
    /// Smallest value.
    pub min: f32,
    /// Largest value.
    pub max: f32,
    /// Step size for a slider.
    pub step: f32,
    /// `""`, `"dB"`, `"ms"`, `"s"`, `"Hz"`, `"%"` (0…1 shown as percent) or `"×"`.
    pub unit: &'static str,
}

/// Upmix settings; see the presets in [`UpmixParams::preset`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UpmixParams {
    /// How much of the centred, coherent sound goes to the centre (0…1).
    pub centre: f32,
    /// How narrowly "centred" is understood (larger = narrower centre).
    pub width: f32,
    /// Centre channel trim, dB.
    pub centre_db: f32,
    /// Stereo width of the fronts (1 = unchanged, 0 = mono, 2 = twice as wide).
    pub front_width: f32,
    /// Share of the ambience taken out of the fronts (0…1).
    pub steer: f32,
    /// Surround channel level, dB.
    pub surround_db: f32,
    /// Ambience extracted into the surrounds (×).
    pub ambience: f32,
    /// Plain L/R also sent to the surrounds (0…1; 1 = "all-channel stereo").
    pub direct: f32,
    /// Surround delay, ms (precedence: the sound still seems to come from the front).
    pub surround_delay_ms: f32,
    /// Synthetic room level in the surrounds, dB (≤ −60: off).
    pub room_db: f32,
    /// Room decay time (RT60), s.
    pub room_s: f32,
    /// Room pre-delay, ms.
    pub room_predelay_ms: f32,
    /// High-frequency damping of the room (0…1).
    pub room_damping: f32,
    /// Share of the room also in the fronts (0…1).
    pub room_front: f32,
    /// LFE level, dB (the receiver usually adds +10 dB to the LFE channel).
    pub lfe_db: f32,
    /// LFE low-pass corner, Hz.
    pub crossover_hz: f32,
}

impl Default for UpmixParams {
    fn default() -> Self {
        Self::preset("natural").unwrap()
    }
}

const BASE: UpmixParams = UpmixParams {
    centre: 0.8,
    width: 2.0,
    centre_db: 0.0,
    front_width: 1.0,
    steer: 0.3,
    surround_db: -4.0,
    ambience: 1.0,
    direct: 0.0,
    surround_delay_ms: 12.0,
    room_db: OFF_DB,
    room_s: 1.0,
    room_predelay_ms: 15.0,
    room_damping: 0.5,
    room_front: 0.0,
    lfe_db: -10.0,
    crossover_hz: 100.0,
};

impl UpmixParams {
    /// Preset names, in the order clients list them (see [`preset`](Self::preset)).
    pub const PRESETS: [&'static str; 9] =
        ["natural", "direct", "small_room", "wide", "hall", "cathedral", "vocal", "all_channel", "night"];

    /// The adjustable fields, in the order clients show them.
    pub const FIELDS: [Field; 16] = [
        Field { name: "centre", min: 0.0, max: 1.0, step: 0.05, unit: "%" },
        Field { name: "width", min: 0.5, max: 4.0, step: 0.1, unit: "×" },
        Field { name: "centre_db", min: -12.0, max: 6.0, step: 0.5, unit: "dB" },
        Field { name: "front_width", min: 0.0, max: 2.0, step: 0.05, unit: "×" },
        Field { name: "steer", min: 0.0, max: 1.0, step: 0.05, unit: "%" },
        Field { name: "surround_db", min: -30.0, max: 6.0, step: 0.5, unit: "dB" },
        Field { name: "ambience", min: 0.0, max: 2.0, step: 0.05, unit: "×" },
        Field { name: "direct", min: 0.0, max: 1.0, step: 0.05, unit: "%" },
        Field { name: "surround_delay_ms", min: 0.0, max: 40.0, step: 1.0, unit: "ms" },
        Field { name: "room_db", min: OFF_DB, max: 0.0, step: 1.0, unit: "dB" },
        Field { name: "room_s", min: 0.2, max: 6.0, step: 0.1, unit: "s" },
        Field { name: "room_predelay_ms", min: 0.0, max: 100.0, step: 1.0, unit: "ms" },
        Field { name: "room_damping", min: 0.0, max: 1.0, step: 0.05, unit: "%" },
        Field { name: "room_front", min: 0.0, max: 1.0, step: 0.05, unit: "%" },
        Field { name: "lfe_db", min: OFF_DB, max: 0.0, step: 1.0, unit: "dB" },
        Field { name: "crossover_hz", min: 40.0, max: 200.0, step: 5.0, unit: "Hz" },
    ];

    /// The presets:
    /// - `natural` (default): centre for voices, room ambience behind;
    /// - `direct`: no upmix, stereo on the front speakers only (for comparing);
    /// - `small_room`: natural plus a short, dry room;
    /// - `wide`: wider front stage, less centre, more surround;
    /// - `hall`: a concert hall (2 s reverb behind and a little in front);
    /// - `cathedral`: a long, diffuse reverb;
    /// - `vocal`: strong, clear centre, little room;
    /// - `all_channel`: the music on all speakers ("party");
    /// - `night`: mostly front and centre, little bass and surround.
    pub fn preset(name: &str) -> Option<Self> {
        let b = BASE;
        Some(match name {
            "natural" => b,
            "direct" => {
                UpmixParams { centre: 0.0, steer: 0.0, surround_db: OFF_DB, ambience: 0.0, lfe_db: OFF_DB, ..b }
            }
            // Since 0.6.16 the presets differ more clearly: the rooms about
            // 8 dB louder (the hall's reverb tail was some 21 dB below the
            // dry sound, hardly noticed), wide wider, vocal drier.
            "small_room" => UpmixParams {
                surround_db: -3.0,
                room_db: -7.0,
                room_s: 0.6,
                room_predelay_ms: 8.0,
                room_damping: 0.55,
                room_front: 0.15,
                ..b
            },
            "wide" => UpmixParams {
                centre: 0.4,
                width: 3.0,
                front_width: 1.6,
                steer: 0.6,
                surround_db: 0.0,
                ambience: 1.6,
                direct: 0.3,
                surround_delay_ms: 15.0,
                ..b
            },
            "hall" => UpmixParams {
                centre: 0.7,
                surround_db: -3.0,
                ambience: 1.2,
                room_db: -1.0,
                room_s: 2.2,
                room_predelay_ms: 30.0,
                room_damping: 0.4,
                room_front: 0.35,
                ..b
            },
            "cathedral" => UpmixParams {
                centre: 0.6,
                surround_db: -4.0,
                ambience: 1.2,
                room_db: 0.0,
                room_s: 5.0,
                room_predelay_ms: 50.0,
                room_damping: 0.25,
                room_front: 0.5,
                ..b
            },
            "vocal" => UpmixParams {
                centre: 1.0,
                width: 1.0,
                centre_db: 5.0,
                front_width: 0.8,
                steer: 0.2,
                surround_db: -12.0,
                ..b
            },
            "all_channel" => UpmixParams {
                centre: 0.5,
                steer: 0.0,
                surround_db: -3.0,
                ambience: 0.5,
                direct: 1.0,
                surround_delay_ms: 5.0,
                lfe_db: -6.0,
                ..b
            },
            "night" => UpmixParams {
                centre: 1.0,
                width: 1.5,
                centre_db: 2.0,
                steer: 0.0,
                surround_db: -14.0,
                lfe_db: -24.0,
                ..b
            },
            _ => return None,
        })
    }

    /// Value of the field `name`; `None` for an unknown name.
    pub fn get(&self, name: &str) -> Option<f32> {
        Some(match name {
            "centre" => self.centre,
            "width" => self.width,
            "centre_db" => self.centre_db,
            "front_width" => self.front_width,
            "steer" => self.steer,
            "surround_db" => self.surround_db,
            "ambience" => self.ambience,
            "direct" => self.direct,
            "surround_delay_ms" => self.surround_delay_ms,
            "room_db" => self.room_db,
            "room_s" => self.room_s,
            "room_predelay_ms" => self.room_predelay_ms,
            "room_damping" => self.room_damping,
            "room_front" => self.room_front,
            "lfe_db" => self.lfe_db,
            "crossover_hz" => self.crossover_hz,
            _ => return None,
        })
    }

    /// Set one field, clamped to its range; false for an unknown name.
    pub fn set(&mut self, name: &str, v: f32) -> bool {
        let Some(f) = Self::FIELDS.iter().find(|f| f.name == name) else { return false };
        let v = if v.is_finite() { v.clamp(f.min, f.max) } else { return false };
        match name {
            "centre" => self.centre = v,
            "width" => self.width = v,
            "centre_db" => self.centre_db = v,
            "front_width" => self.front_width = v,
            "steer" => self.steer = v,
            "surround_db" => self.surround_db = v,
            "ambience" => self.ambience = v,
            "direct" => self.direct = v,
            "surround_delay_ms" => self.surround_delay_ms = v,
            "room_db" => self.room_db = v,
            "room_s" => self.room_s = v,
            "room_predelay_ms" => self.room_predelay_ms = v,
            "room_damping" => self.room_damping = v,
            "room_front" => self.room_front = v,
            "lfe_db" => self.lfe_db = v,
            "crossover_hz" => self.crossover_hz = v,
            _ => return false,
        }
        true
    }

    /// The preset these settings equal, if any.
    pub fn preset_name(&self) -> Option<&'static str> {
        Self::PRESETS.into_iter().find(|n| Self::preset(n).as_ref() == Some(self))
    }
}

fn gain(db: f32) -> f32 {
    if db <= OFF_DB { 0.0 } else { 10f32.powf(db / 20.0) }
}

/// A feedback delay network reverb: 8 lines, Householder feedback, one-pole
/// damping per line. Mono in, two decorrelated outputs.
struct Room {
    lines: Vec<Vec<f32>>,
    pos: Vec<usize>,
    lp: [f32; 8],
    fb: [f32; 8],
    damp: f32,
    /// Output scale, so that the level hardly depends on the decay time.
    norm: f32,
    pre: VecDeque<f32>,
    /// Settings the lines were built for.
    built: (f32, f32, f32),
}

/// Line lengths in samples at 48 kHz (mutually prime, 29–83 ms).
const ROOM_LINES: [usize; 8] = [1399, 1601, 1867, 2083, 2399, 2731, 3089, 3989];

impl Room {
    fn new() -> Self {
        Room {
            lines: ROOM_LINES.iter().map(|&n| vec![0.0; n]).collect(),
            pos: vec![0; 8],
            lp: [0.0; 8],
            fb: [0.0; 8],
            damp: 0.0,
            norm: 1.0,
            pre: VecDeque::new(),
            built: (f32::NAN, f32::NAN, f32::NAN),
        }
    }

    fn configure(&mut self, rt60: f32, predelay_ms: f32, damping: f32) {
        if self.built == (rt60, predelay_ms, damping) {
            return;
        }
        self.built = (rt60, predelay_ms, damping);
        for (i, &n) in ROOM_LINES.iter().enumerate() {
            // −60 dB after rt60 seconds: per pass through a line of n samples.
            self.fb[i] = 10f32.powf(-3.0 * n as f32 / (rt60.max(0.05) * RATE));
        }
        self.damp = damping.clamp(0.0, 0.95);
        let mean_sq = self.fb.iter().map(|g| g * g).sum::<f32>() / 8.0;
        self.norm = (1.0 - mean_sq).max(0.0).sqrt() * 2.0;
        let pre = (predelay_ms.max(0.0) * 48.0) as usize;
        while self.pre.len() > pre {
            self.pre.pop_front();
        }
        while self.pre.len() < pre {
            self.pre.push_front(0.0);
        }
    }

    fn process(&mut self, x: f32) -> (f32, f32) {
        let x = if self.pre.is_empty() {
            x
        } else {
            self.pre.push_back(x);
            self.pre.pop_front().unwrap_or(0.0)
        };
        let mut out = [0f32; 8];
        for (i, o) in out.iter_mut().enumerate() {
            let y = self.lines[i][self.pos[i]];
            // Damping: one-pole low-pass in the loop.
            self.lp[i] = y * (1.0 - self.damp) + self.lp[i] * self.damp;
            *o = self.lp[i] * self.fb[i];
        }
        // Householder reflection: y − 2/N·Σy, lossless.
        let sum: f32 = out.iter().sum::<f32>() * (2.0 / 8.0);
        for ((line, pos), o) in self.lines.iter_mut().zip(self.pos.iter_mut()).zip(out) {
            line[*pos] = o - sum + x * 0.35;
            *pos = (*pos + 1) % line.len();
        }
        let l = out[0] - out[2] + out[4] - out[6] + out[1] * 0.5;
        let r = out[1] - out[3] + out[5] - out[7] + out[2] * 0.5;
        (l * 0.5 * self.norm, r * 0.5 * self.norm)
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

/// Delay line (variable, up to 40 ms) plus two all-passes.
struct SurroundPath {
    delay: VecDeque<f32>,
    ap: [AllPass; 2],
}

impl SurroundPath {
    fn new(d1: usize, d2: usize) -> Self {
        SurroundPath {
            delay: VecDeque::with_capacity(MAX_SURROUND_DELAY + 1),
            ap: [AllPass::new(d1, 0.5), AllPass::new(d2, 0.5)],
        }
    }

    fn process(&mut self, x: f32, delay: usize) -> f32 {
        self.delay.push_back(x);
        let mut y = 0.0;
        while self.delay.len() > delay {
            y = self.delay.pop_front().unwrap_or(0.0);
        }
        let y = self.ap[0].process(y);
        self.ap[1].process(y)
    }
}

/// The stereo → 5.1 upmixer described in the [module documentation](crate::upmix),
/// for 48 kHz input. One instance per stream: it keeps state across blocks.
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
    lowpass_hz: f32,
    room: Room,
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

fn lowpass(fc: f32) -> Vec<f32> {
    (0..BINS)
        .map(|k| {
            let f = k as f32 * RATE / N as f32;
            1.0 / (1.0 + (f / fc).powi(4)).sqrt()
        })
        .collect()
}

impl Upmixer {
    /// An upmixer with the settings `p`, starting from silence.
    pub fn new(params: UpmixParams) -> Self {
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(N);
        let ifft = planner.plan_fft_inverse(N);
        let window =
            (0..N).map(|i| (0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / N as f32).cos()).sqrt()).collect();
        let lowpass = lowpass(params.crossover_hz);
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
            lowpass_hz: params.crossover_hz,
            room: Room::new(),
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

    /// The settings in use.
    pub fn params(&self) -> UpmixParams {
        self.params
    }

    /// Process interleaved stereo; appends 6-channel frames (FL FR LFE FC RL
    /// RR) to `out`. Output lags input by the transform latency until
    /// [`flush`](Self::flush).
    pub fn process(&mut self, stereo: &[f32], out: &mut Vec<f32>) {
        for lr in stereo.as_chunks::<2>().0 {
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
        if p.crossover_hz != self.lowpass_hz {
            self.lowpass = lowpass(p.crossover_hz);
            self.lowpass_hz = p.crossover_hz;
        }
        let g_s = gain(p.surround_db);
        let g_lfe = gain(p.lfe_db);
        let g_c = std::f32::consts::SQRT_2 * gain(p.centre_db);
        let sw = p.front_width;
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
            // A bin that is (nearly) only in one channel is a panned source,
            // not ambience, even though its coherence is undefined (≈ 0).
            let direct_phi = phi + (1.0 - phi) * bal * bal;
            let a = (1.0 - direct_phi).max(0.0).sqrt();
            let mid = (l + r) * 0.5;
            // Fronts: centre and (steer ×) ambience out, then the width.
            let keep = 1.0 - p.steer * a;
            let fl = (l - mid * wc) * keep;
            let fr = (r - mid * wc) * keep;
            let (m, side) = ((fl + fr) * 0.5, (fl - fr) * 0.5 * sw);
            self.out_spec[0][k] = m + side;
            self.out_spec[1][k] = m - side;
            self.out_spec[2][k] = mid * (g_lfe * self.lowpass[k]);
            self.out_spec[3][k] = mid * (wc * g_c);
            let s = (a * p.ambience + p.direct) * g_s;
            self.out_spec[4][k] = l * s;
            self.out_spec[5][k] = r * s;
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
        let delay = ((p.surround_delay_ms.max(0.0) * 48.0) as usize).min(MAX_SURROUND_DELAY);
        let g_room = gain(p.room_db);
        if g_room > 0.0 {
            self.room.configure(p.room_s, p.room_predelay_ms, p.room_damping);
        }
        for i in start..start + n {
            let mut fl = self.acc[0][i];
            let mut fr = self.acc[1][i];
            let lfe = self.acc[2][i];
            let fc = self.acc[3][i];
            let mut sl = self.surround[0].process(self.acc[4][i], delay);
            let mut sr = self.surround[1].process(self.acc[5][i], delay);
            if g_room > 0.0 {
                let (rl, rr) = self.room.process((fl + fr) * 0.5 + fc * 0.35);
                sl += rl * g_room;
                sr += rr * g_room;
                fl += rl * g_room * p.room_front;
                fr += rr * g_room * p.room_front;
            }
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
        let frames: Vec<&[f32]> = out.as_chunks::<6>().0.iter().map(|f| f.as_slice()).collect();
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
        let p = UpmixParams::preset("direct").unwrap();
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
        let p = UpmixParams { centre: 1.0, width: 1.0, steer: 0.0, lfe_db: OFF_DB, ..UpmixParams::default() };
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
        assert!(r[4] < 0.02 && r[5] < 0.02, "not ambience {r:?}");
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
    fn front_width_and_direct() {
        let input: Vec<f32> = (0..48_000).flat_map(|i| [sine(1000.0, i) * 0.5, 0.0]).collect();
        let mono = UpmixParams { front_width: 0.0, centre: 0.0, ..UpmixParams::preset("direct").unwrap() };
        let r = rms(&run(mono, &input));
        assert!((r[0] - r[1]).abs() < 0.01 && r[0] > 0.1, "width 0: both fronts alike {r:?}");
        let all =
            UpmixParams { direct: 1.0, surround_db: 0.0, ambience: 0.0, ..UpmixParams::preset("direct").unwrap() };
        let r = rms(&run(all, &input));
        assert!((r[4] - r[0]).abs() < 0.03 && r[5] < 0.01, "direct: left in the left surround {r:?}");
    }

    #[test]
    fn room_adds_a_decaying_tail() {
        let p =
            UpmixParams { room_db: 0.0, room_s: 1.0, room_predelay_ms: 0.0, ..UpmixParams::preset("direct").unwrap() };
        // A short burst, then silence.
        let mut seed = 7u64;
        let mut input: Vec<f32> = (0..4800)
            .flat_map(|_| {
                let x = noise(&mut seed);
                [x, x]
            })
            .collect();
        input.extend(std::iter::repeat_n(0.0, 2 * 96_000));
        let out = run(p, &input);
        let energy = |from: usize, to: usize| -> f32 {
            out.as_chunks::<6>().0.iter().skip(from).take(to - from).map(|f| f[4] * f[4] + f[5] * f[5]).sum::<f32>()
                / (to - from) as f32
        };
        let early = energy(9_600, 19_200); // 0.2–0.4 s
        let late = energy(52_800, 62_400); // 1.1–1.3 s (≈ RT60 later)
        assert!(early > 1e-5, "reverb heard: {early}");
        assert!(late < early / 300.0, "decays by ~ −30 dB or more: {early} → {late}");
        // Fronts untouched (room_front 0).
        assert!(out.as_chunks::<6>().0.iter().skip(9_600).take(9_600).all(|f| f[0].abs() < 1e-3), "fronts dry");
    }

    #[test]
    fn every_preset_is_stable() {
        let mut seed = 3u64;
        let input: Vec<f32> = (0..96_000).flat_map(|_| [noise(&mut seed), noise(&mut seed)]).collect();
        for name in UpmixParams::PRESETS {
            let p = UpmixParams::preset(name).unwrap();
            assert_eq!(p.preset_name(), Some(name));
            let out = run(p, &input);
            assert!(out.iter().all(|x| x.is_finite() && x.abs() < 4.0), "{name}");
        }
    }

    #[test]
    fn fields_get_and_set() {
        let mut p = UpmixParams::default();
        for f in UpmixParams::FIELDS {
            let v = p.get(f.name).unwrap();
            assert!(v >= f.min && v <= f.max, "{} default in range", f.name);
            assert!(p.set(f.name, f.max + 100.0));
            assert_eq!(p.get(f.name), Some(f.max));
        }
        assert!(!p.set("nope", 1.0));
        assert!(!p.set("centre", f32::NAN));
        assert_eq!(p.preset_name(), None);
    }

    /// `cargo test --release -p prmp-audio -- --ignored --nocapture speed`
    #[test]
    #[ignore]
    fn speed() {
        let mut seed = 5u64;
        let input: Vec<f32> = (0..48_000 * 60).flat_map(|_| [noise(&mut seed), noise(&mut seed)]).collect();
        for name in ["natural", "cathedral"] {
            let t = std::time::Instant::now();
            let out = run(UpmixParams::preset(name).unwrap(), &input);
            let dt = t.elapsed().as_secs_f32();
            println!("{name}: 60 s of audio in {dt:.2} s ({:.0}× real time), {} samples", 60.0 / dt, out.len());
        }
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

/// How clearly the presets differ, on a pulsed, music-like signal (a source
/// a little left of centre, some uncorrelated ambience; 200 ms on, 300 ms
/// off, so that the room's tail shows in the gaps).
#[cfg(test)]
mod measure {
    use super::*;

    struct Levels {
        /// Energy per channel (FL FR LFE C SL SR), dB relative to FL + FR.
        channels: [f64; 6],
        /// Surround energy in the gaps, dB relative to the fronts and centre while on.
        tail_back: f64,
        tail_front: f64,
        peak: f32,
    }

    fn db(x: f64) -> f64 {
        10.0 * x.max(1e-20).log10()
    }

    fn measure(name: &str, secs: usize) -> Levels {
        let mut seed = 1u32;
        let mut rnd = move || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
        };
        let n = 48_000 * secs;
        let mut input = Vec::with_capacity(n * 2);
        let mut lp = 0.0f32;
        for i in 0..n {
            let on = (i % 24_000) < 9_600;
            lp = lp * 0.7 + rnd() * 0.3;
            let src = if on { lp * 0.5 } else { 0.0 };
            let (a, b) = if on { (rnd() * 0.05, rnd() * 0.05) } else { (0.0, 0.0) };
            input.push(src * 0.6 + a);
            input.push(src * 0.4 + b);
        }
        let mut u = Upmixer::new(UpmixParams::preset(name).unwrap());
        let mut out = Vec::new();
        u.process(&input, &mut out);
        let frames = out.len() / 6;
        let mut e = [0f64; 6];
        let (mut on_front, mut off_back, mut off_front, mut n_on, mut n_off) = (0f64, 0f64, 0f64, 0f64, 0f64);
        // From the second second on (the long rooms have filled up).
        for f in 48_000..frames {
            let s = &out[f * 6..f * 6 + 6];
            for c in 0..6 {
                e[c] += (s[c] as f64).powi(2);
            }
            let ph = f % 24_000;
            if ph < 9_600 {
                on_front += (s[0] as f64).powi(2) + (s[1] as f64).powi(2) + (s[3] as f64).powi(2);
                n_on += 1.0;
            } else if ph > 12_000 {
                off_back += (s[4] as f64).powi(2) + (s[5] as f64).powi(2);
                off_front += (s[0] as f64).powi(2) + (s[1] as f64).powi(2);
                n_off += 1.0;
            }
        }
        let total = e[0] + e[1];
        Levels {
            channels: e.map(|x| db(x / total)),
            tail_back: db((off_back / n_off) / (on_front / n_on)),
            tail_front: db((off_front / n_off) / (on_front / n_on)),
            peak: out.iter().fold(0f32, |m, x| m.max(x.abs())),
        }
    }

    /// The rooms are clearly audible (0.6.16: about 8 dB more than before,
    /// when the hall's tail was 21 dB below the dry sound).
    #[test]
    fn presets_differ_clearly() {
        let natural = measure("natural", 3);
        let small = measure("small_room", 3);
        let hall = measure("hall", 3);
        let cathedral = measure("cathedral", 3);
        let wide = measure("wide", 3);
        assert!(natural.tail_back < -45.0, "natural has no room: {}", natural.tail_back);
        assert!(small.tail_back > -32.0, "small room: {}", small.tail_back);
        assert!(hall.tail_back > -16.0, "hall: {}", hall.tail_back);
        assert!(cathedral.tail_back > hall.tail_back, "cathedral {} vs hall {}", cathedral.tail_back, hall.tail_back);
        assert!(hall.tail_front > natural.tail_front + 12.0, "hall in front: {}", hall.tail_front);
        // Wide: the surrounds clearly louder than with natural.
        assert!(wide.channels[4] > natural.channels[4] + 6.0, "wide surround: {:?}", wide.channels);
        // Not louder than the limiter can take quietly.
        for l in [&natural, &small, &hall, &cathedral, &wide] {
            assert!(l.peak < 0.5, "peak {}", l.peak);
        }
    }

    /// The levels of every preset (`cargo test --release -p prmp-audio preset_levels -- --ignored --nocapture`).
    #[test]
    #[ignore]
    fn preset_levels() {
        println!("preset        FL    FR    LFE   C     SL    SR  | tail back/front, dB vs dry | peak");
        for name in UpmixParams::PRESETS {
            let l = measure(name, 12);
            let ch: Vec<String> = l.channels.iter().map(|x| format!("{x:5.1}")).collect();
            println!("{name:12} {} | {:6.1} {:6.1} | {:.2}", ch.join(" "), l.tail_back, l.tail_front, l.peak);
        }
    }
}
