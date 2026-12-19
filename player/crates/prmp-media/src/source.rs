//! Sample-exact segments on top of the format-specific sources.

use crate::Result;

/// A format-specific decoder: produces interleaved stereo chunks, each
/// labelled with the position (in samples) of its first frame.
pub(crate) trait Source: Send {
    fn sample_rate(&self) -> u32;
    /// Playable length of the whole file, if known.
    fn total(&self) -> Option<u64>;
    /// Prepare to decode from `target` (or somewhat earlier: chunks before
    /// it are discarded by position).
    fn seek(&mut self, target: u64) -> Result<()>;
    /// Append the next chunk to `out`; returns its start and frame count,
    /// or `None` at the end of the file.
    fn next(&mut self, out: &mut Vec<f32>) -> Result<Option<(u64, usize)>>;
}

/// A decoder for one track: a whole file or a segment of it, as returned by
/// [`open`](crate::open).
///
/// Output is interleaved stereo `f32` (nominally −1.0 to 1.0) at
/// [`sample_rate`](Self::sample_rate); positions and lengths count sample
/// frames from the start of the track. Calls read the file and so block:
/// run a decoder on its own thread, not in an async task.
pub trait Decoder: Send {
    /// Sample rate of the output (the file's own rate).
    fn sample_rate(&self) -> u32;
    /// Length of the track in samples, if known.
    fn frames(&self) -> Option<u64>;
    /// [`frames`](Self::frames) in milliseconds, rounded down.
    fn duration_ms(&self) -> Option<u64> {
        self.frames().map(|f| f * 1000 / self.sample_rate().max(1) as u64)
    }
    /// Position of the next output sample, in samples from the track start.
    fn position(&self) -> u64;
    /// Append the next chunk of interleaved stereo samples to `out`.
    /// Returns `false` at the end of the track.
    fn next_chunk(&mut self, out: &mut Vec<f32>) -> Result<bool>;
    /// Continue into the directly following segment `[current end, end)` of
    /// the same file, without reopening it (so the sound does not restart).
    /// Returns `false` if this is not possible (then open a new decoder).
    fn continue_to(&mut self, end: Option<u64>) -> bool;
}

pub(crate) struct Trimmed<S> {
    src: S,
    seg_start: u64,
    seg_end: Option<u64>,
    /// Position of the next sample to output.
    pos: u64,
    /// Decoded but not yet output: `pending[i]` is at `pending_start + i/2`.
    pending: Vec<f32>,
    pending_start: u64,
    pending_off: usize,
    eof: bool,
}

impl<S: Source + 'static> Trimmed<S> {
    pub(crate) fn open(mut src: S, seg_start: u64, seg_end: Option<u64>, start_ms: u64) -> Result<Box<dyn Decoder>> {
        let from = seg_start + start_ms * src.sample_rate() as u64 / 1000;
        if from > 0 {
            src.seek(from)?;
        }
        Ok(Box::new(Trimmed {
            src,
            seg_start,
            seg_end,
            pos: from,
            pending: Vec::new(),
            pending_start: 0,
            pending_off: 0,
            eof: false,
        }))
    }
}

impl<S: Source> Decoder for Trimmed<S> {
    fn sample_rate(&self) -> u32 {
        self.src.sample_rate()
    }

    fn frames(&self) -> Option<u64> {
        self.seg_end.or(self.src.total()).map(|e| e.saturating_sub(self.seg_start))
    }

    fn position(&self) -> u64 {
        self.pos.saturating_sub(self.seg_start)
    }

    fn next_chunk(&mut self, out: &mut Vec<f32>) -> Result<bool> {
        let end = self.seg_end.unwrap_or(u64::MAX);
        loop {
            if self.pos >= end {
                return Ok(false);
            }
            let avail = (self.pending.len() - self.pending_off) / 2;
            if avail > 0 {
                let chunk_start = self.pending_start + (self.pending_off / 2) as u64;
                let chunk_end = chunk_start + avail as u64;
                if chunk_end <= self.pos {
                    self.pending.clear();
                    self.pending_off = 0;
                    continue;
                }
                // Skip to `pos` (a gap in the source's positions is output
                // from where the source is).
                let lo = self.pos.max(chunk_start);
                if lo >= end {
                    // The source jumped past the end of the segment: it is
                    // over, and the chunk stays for a following segment.
                    self.pos = end;
                    return Ok(false);
                }
                let hi = chunk_end.min(end);
                let a = self.pending_off + 2 * (lo - chunk_start) as usize;
                let b = self.pending_off + 2 * (hi - chunk_start) as usize;
                out.extend_from_slice(&self.pending[a..b]);
                self.pending_off = b;
                self.pos = hi;
                return Ok(true);
            }
            if self.eof {
                return Ok(false);
            }
            self.pending.clear();
            self.pending_off = 0;
            match self.src.next(&mut self.pending)? {
                Some((start, _)) => self.pending_start = start,
                None => self.eof = true,
            }
        }
    }

    fn continue_to(&mut self, end: Option<u64>) -> bool {
        let Some(cur) = self.seg_end else { return false };
        if self.pos != cur || end.is_some_and(|e| e <= cur) {
            return false;
        }
        if self.eof && self.pending.len() == self.pending_off {
            return false;
        }
        self.seg_start = cur;
        self.seg_end = end;
        true
    }
}

/// Append `frames` frames of `channels`-channel audio as stereo. `layout`
/// gives each channel's role for more than two channels (see [`Role`]).
pub(crate) fn push_stereo(out: &mut Vec<f32>, data: &[f32], channels: usize, layout: &[Role]) {
    match channels {
        0 => {}
        1 => {
            out.reserve(data.len() * 2);
            for &s in data {
                out.push(s);
                out.push(s);
            }
        }
        2 => out.extend_from_slice(data),
        n => {
            // ITU-style downmix, scaled so that full-scale inputs cannot clip.
            let (mut wl, mut wr) = ([0f32; 8], [0f32; 8]);
            for (i, r) in layout.iter().take(8).enumerate() {
                (wl[i], wr[i]) = match r {
                    Role::Left => (1.0, 0.0),
                    Role::Right => (0.0, 1.0),
                    Role::Centre => (0.707, 0.707),
                    Role::SurroundLeft => (0.707, 0.0),
                    Role::SurroundRight => (0.0, 0.707),
                    Role::Lfe | Role::Other => (0.0, 0.0),
                };
            }
            let norm = 1.0 / wl.iter().sum::<f32>().max(wr.iter().sum::<f32>()).max(1.0);
            out.reserve(data.len() / n * 2);
            for f in data.chunks_exact(n) {
                let (mut l, mut r) = (0.0, 0.0);
                for (i, &s) in f.iter().take(8).enumerate() {
                    l += s * wl[i];
                    r += s * wr[i];
                }
                out.push(l * norm);
                out.push(r * norm);
            }
        }
    }
}

/// Speaker role of a channel, for the downmix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    Left,
    Right,
    Centre,
    Lfe,
    SurroundLeft,
    SurroundRight,
    Other,
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A source producing a ramp: sample `i` has value `i` on both channels,
    /// in chunks of 100.
    pub(crate) struct Ramp {
        pub len: u64,
        pub at: u64,
    }

    impl Source for Ramp {
        fn sample_rate(&self) -> u32 {
            1000
        }
        fn total(&self) -> Option<u64> {
            Some(self.len)
        }
        fn seek(&mut self, target: u64) -> Result<()> {
            self.at = target / 100 * 100;
            Ok(())
        }
        fn next(&mut self, out: &mut Vec<f32>) -> Result<Option<(u64, usize)>> {
            if self.at >= self.len {
                return Ok(None);
            }
            let start = self.at;
            let n = (self.len - start).min(100);
            for i in start..start + n {
                out.push(i as f32);
                out.push(i as f32);
            }
            self.at += n;
            Ok(Some((start, n as usize)))
        }
    }

    fn drain(d: &mut dyn Decoder) -> Vec<f32> {
        let mut out = Vec::new();
        while d.next_chunk(&mut out).unwrap() {}
        out.chunks(2).map(|c| c[0]).collect()
    }

    #[test]
    fn segments_are_exact_and_continue() {
        // Segment [250, 420), starting 20 ms (= 20 samples) in.
        let mut d = Trimmed::open(Ramp { len: 1000, at: 0 }, 250, Some(420), 20).unwrap();
        assert_eq!(d.frames(), Some(170));
        assert_eq!(d.position(), 20);
        let got = drain(d.as_mut());
        assert_eq!(got.first(), Some(&270.0));
        assert_eq!(got.last(), Some(&419.0));
        assert_eq!(got.len(), 150);
        // The next segment continues without a gap.
        assert!(d.continue_to(Some(600)));
        assert_eq!(d.position(), 0);
        assert_eq!(d.frames(), Some(180));
        let got = drain(d.as_mut());
        assert_eq!((got[0], got.len()), (420.0, 180));
        // To the end of the file; then nothing follows.
        assert!(d.continue_to(None));
        assert_eq!(drain(d.as_mut()).len(), 400);
        assert!(!d.continue_to(None));
    }

    /// A source with a gap: samples 0…99, then 500…599 (as after a damaged
    /// frame or a timestamp jump).
    struct Gap {
        at: u64,
    }

    impl Source for Gap {
        fn sample_rate(&self) -> u32 {
            1000
        }
        fn total(&self) -> Option<u64> {
            Some(600)
        }
        fn seek(&mut self, _target: u64) -> Result<()> {
            Ok(())
        }
        fn next(&mut self, out: &mut Vec<f32>) -> Result<Option<(u64, usize)>> {
            let start = match self.at {
                0 => 0,
                100 => 500,
                _ => return Ok(None),
            };
            out.extend((start..start + 100).flat_map(|i| [i as f32, i as f32]));
            self.at += 100;
            Ok(Some((start, 100)))
        }
    }

    #[test]
    fn a_gap_past_the_segment_end_ends_it() {
        let mut d = Trimmed::open(Gap { at: 0 }, 0, Some(300), 0).unwrap();
        let got = drain(d.as_mut());
        assert_eq!(got, (0..100).map(|i| i as f32).collect::<Vec<_>>());
        // The next segment starts with what the source has.
        assert!(d.continue_to(None));
        assert_eq!(drain(d.as_mut()), (500..600).map(|i| i as f32).collect::<Vec<_>>());
    }

    #[test]
    fn whole_file() {
        let mut d = Trimmed::open(Ramp { len: 250, at: 0 }, 0, None, 0).unwrap();
        let got = drain(d.as_mut());
        assert_eq!(got, (0..250).map(|i| i as f32).collect::<Vec<_>>());
        assert!(!d.continue_to(Some(300)), "no segment end to continue from");
    }

    #[test]
    fn downmix() {
        let mut out = Vec::new();
        push_stereo(&mut out, &[0.5, -0.5], 1, &[]);
        assert_eq!(out, [0.5, 0.5, -0.5, -0.5]);
        out.clear();
        // 5.1 (FL FR C LFE SL SR): full scale everywhere stays within ±1.
        let roles = [Role::Left, Role::Right, Role::Centre, Role::Lfe, Role::SurroundLeft, Role::SurroundRight];
        push_stereo(&mut out, &[1.0; 6], 6, &roles);
        assert!(out.iter().all(|&s| s > 0.9 && s <= 1.0), "{out:?}");
        out.clear();
        push_stereo(&mut out, &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0], 6, &roles);
        assert_eq!(out, [0.0, 0.0], "LFE is dropped");
    }
}
