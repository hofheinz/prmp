//! Sample-rate conversion of stereo audio to 48 kHz: a rational polyphase
//! windowed-sinc filter (Kaiser window), streaming, so that it can run
//! across track boundaries without a click. 48 kHz input bypasses it.

/// Output rate of the engine.
pub const OUT_RATE: u32 = 48_000;
/// Zero crossings of the sinc on each side (at the lower of the two rates).
const ZEROS: f64 = 32.0;
/// Cut-off as a fraction of the lower Nyquist frequency.
const ROLLOFF: f64 = 0.94;
/// Kaiser β: about 90 dB stop-band attenuation.
const BETA: f64 = 9.0;

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Modified Bessel function I₀ (power series).
fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
    while term > 1e-12 * sum {
        term *= (x / (2.0 * k)).powi(2);
        sum += term;
        k += 1.0;
    }
    sum
}

/// Streaming resampler for interleaved stereo from one input rate to
/// [`OUT_RATE`]. Output is aligned with the input (no delay to compensate):
/// after [`flush`](Self::flush), `n` input frames have given `n · 48000 / rate`
/// output frames (rounded up).
pub struct Resampler {
    in_rate: u32,
    /// Upsampling and downsampling factors (`out = in · l / m`).
    l: usize,
    m: usize,
    half: usize,
    /// `l` phases of `2·half` taps.
    table: Vec<f32>,
    /// Input frames (stereo, interleaved) not yet fully used.
    buf: Vec<f32>,
    /// Next output position: input frame `base` plus `phase / l`.
    base: usize,
    phase: usize,
    in_count: u64,
    out_count: u64,
}

impl Resampler {
    /// A resampler from `in_rate` to [`OUT_RATE`], or `None` if they are equal.
    pub fn new(in_rate: u32) -> Option<Self> {
        if in_rate == OUT_RATE || in_rate == 0 {
            return None;
        }
        let g = gcd(in_rate as u64, OUT_RATE as u64);
        let (l, m) = ((OUT_RATE as u64 / g) as usize, (in_rate as u64 / g) as usize);
        // Cut-off relative to the input rate's Nyquist frequency.
        let c = (l as f64 / m as f64).min(1.0) * ROLLOFF;
        let half = (ZEROS / c).ceil() as usize;
        let taps = 2 * half;
        let i0b = bessel_i0(BETA);
        let mut table = vec![0f32; l * taps];
        for p in 0..l {
            let row = &mut table[p * taps..(p + 1) * taps];
            let mut sum = 0.0;
            let mut coefs = vec![0f64; taps];
            for (j, coef) in coefs.iter_mut().enumerate() {
                // Distance of tap j from the output position, in input frames.
                let t = p as f64 / l as f64 + half as f64 - 1.0 - j as f64;
                let x = t / half as f64;
                let w = if x.abs() >= 1.0 { 0.0 } else { bessel_i0(BETA * (1.0 - x * x).sqrt()) / i0b };
                let arg = std::f64::consts::PI * c * t;
                let sinc = if arg.abs() < 1e-12 { 1.0 } else { arg.sin() / arg };
                *coef = c * sinc * w;
                sum += *coef;
            }
            for (r, c) in row.iter_mut().zip(&coefs) {
                *r = (c / sum) as f32;
            }
        }
        Some(Resampler {
            in_rate,
            l,
            m,
            half,
            table,
            // Start with half a window of silence, so that output 0 lines up
            // with input 0.
            buf: vec![0.0; 2 * (half - 1)],
            base: half - 1,
            phase: 0,
            in_count: 0,
            out_count: 0,
        })
    }

    /// The input rate in Hz.
    pub fn in_rate(&self) -> u32 {
        self.in_rate
    }

    /// Resample interleaved stereo `input`, appending to `out`.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        self.in_count += input.len() as u64 / 2;
        self.buf.extend_from_slice(input);
        self.run(out);
    }

    fn run(&mut self, out: &mut Vec<f32>) {
        let taps = 2 * self.half;
        let frames = self.buf.len() / 2;
        while self.base + self.half < frames {
            let first = self.base + 1 - self.half;
            let coefs = &self.table[self.phase * taps..(self.phase + 1) * taps];
            let src = &self.buf[2 * first..2 * (first + taps)];
            let (mut a, mut b) = (0f32, 0f32);
            for (k, &c) in coefs.iter().enumerate() {
                a += src[2 * k] * c;
                b += src[2 * k + 1] * c;
            }
            out.push(a);
            out.push(b);
            self.out_count += 1;
            self.phase += self.m;
            self.base += self.phase / self.l;
            self.phase %= self.l;
        }
        // Drop input that no future output needs.
        let keep_from = (self.base + 1).saturating_sub(self.half);
        if keep_from > 0 {
            self.buf.drain(..2 * keep_from);
            self.base -= keep_from;
        }
    }

    /// Emit the rest at the end of the stream: exactly `in · l / m`
    /// (rounded up) frames in total.
    pub fn flush(&mut self, out: &mut Vec<f32>) {
        let want = (self.in_count * self.l as u64).div_ceil(self.m as u64);
        self.buf.extend(std::iter::repeat_n(0.0, 2 * (self.half + 1)));
        let before = out.len();
        self.run(out);
        let extra = self.out_count.saturating_sub(want) as usize;
        out.truncate((out.len() - 2 * extra).max(before));
        self.out_count -= extra as u64;
        self.buf.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: u32, freq: f64, frames: usize) -> Vec<f32> {
        (0..frames)
            .flat_map(|i| {
                let v = (2.0 * std::f64::consts::PI * freq * i as f64 / rate as f64).sin() as f32 * 0.5;
                [v, -v]
            })
            .collect()
    }

    fn run(rate: u32, input: &[f32], chunk: usize) -> Vec<f32> {
        let mut r = Resampler::new(rate).unwrap();
        let mut out = Vec::new();
        for c in input.chunks(chunk * 2) {
            r.process(c, &mut out);
        }
        r.flush(&mut out);
        out
    }

    #[test]
    fn rates_lengths_and_accuracy() {
        for &rate in &[44_100u32, 22_050, 96_000, 88_200, 32_000, 192_000] {
            let frames = rate as usize; // one second
            let input = sine(rate, 1000.0, frames);
            let out = run(rate, &input, 4096);
            assert_eq!(out.len(), 2 * 48_000, "{rate}: one second in, one second out");
            // Compare with the ideal 48 kHz sine away from the edges.
            let ideal = sine(48_000, 1000.0, 48_000);
            let (mut err, mut sig) = (0f64, 0f64);
            for i in 2000..46_000 {
                err += ((out[2 * i] - ideal[2 * i]) as f64).powi(2);
                sig += (ideal[2 * i] as f64).powi(2);
                assert_eq!(out[2 * i], -out[2 * i + 1], "channels stay separate");
            }
            let snr = 10.0 * (sig / err).log10();
            assert!(snr > 80.0, "{rate}: SNR {snr:.1} dB");
        }
    }

    #[test]
    fn chunking_does_not_matter() {
        let input = sine(44_100, 440.0, 20_000);
        assert_eq!(run(44_100, &input, 4096), run(44_100, &input, 37));
    }

    #[test]
    fn rejects_high_frequencies_when_downsampling() {
        // 30 kHz at 96 kHz cannot be represented at 48 kHz: it must vanish.
        let out = run(96_000, &sine(96_000, 30_000.0, 96_000), 4096);
        let rms = (out[4000..90_000].iter().map(|s| s * s).sum::<f32>() / 86_000.0).sqrt();
        assert!(rms < 1e-4, "aliasing: rms {rms}");
    }

    #[test]
    fn same_rate_is_bypassed() {
        assert!(Resampler::new(48_000).is_none());
    }
}
