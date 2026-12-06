//! Opus decoding with exact pre-skip, end trimming and seeking.

use crate::{Error, Result};
use prmp_ogg::OpusReader;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

/// Maximum Opus frame: 120 ms at 48 kHz.
const MAX_FRAME: usize = 5760;

/// Decodes one Ogg Opus file into interleaved stereo `f32` at 48 kHz.
pub struct TrackDecoder {
    reader: OpusReader<BufReader<File>>,
    dec: opus::Decoder,
    channels: usize,
    /// First granule position to output (pre-skip + seek target).
    out_from: u64,
    pcm: Vec<f32>,
    /// Samples (per channel) output so far, counted from the start of the
    /// track (excluding pre-skip): the current position.
    position: u64,
}

impl TrackDecoder {
    /// Open `path` and position at `start_ms`.
    pub fn open(path: &Path, start_ms: u64) -> Result<Self> {
        let f = File::open(path).map_err(|e| Error::Open(path.display().to_string(), e.to_string()))?;
        let mut reader = OpusReader::open(BufReader::with_capacity(64 * 1024, f))
            .map_err(|e| Error::Open(path.display().to_string(), e.to_string()))?;
        let head = &reader.info.head;
        if head.mapping_family != 0 {
            return Err(Error::Unsupported("multichannel Opus (mapping family != 0)"));
        }
        let channels = head.channels as usize;
        let ch = if channels == 1 { opus::Channels::Mono } else { opus::Channels::Stereo };
        let dec = opus::Decoder::new(48_000, ch).map_err(|e| Error::Decode(e.to_string()))?;
        let target = start_ms * 48;
        let out_from = if target > 0 {
            reader.seek(target).map_err(|e| Error::Decode(e.to_string()))?
        } else {
            reader.pre_skip()
        };
        Ok(TrackDecoder { reader, dec, channels, out_from, pcm: vec![0.0; MAX_FRAME * 2], position: target })
    }

    /// Playable duration in milliseconds, if known.
    pub fn duration_ms(&self) -> Option<u64> {
        self.reader.info.duration_ms()
    }

    /// Current position (start of the next chunk) in samples per channel.
    pub fn position(&self) -> u64 {
        self.position
    }

    /// Decode the next chunk of interleaved stereo samples into `out`
    /// (appending). Returns `false` at the end of the track.
    pub fn next_chunk(&mut self, out: &mut Vec<f32>) -> Result<bool> {
        loop {
            let Some(pkt) = self.reader.next_packet().map_err(|e| Error::Decode(e.to_string()))? else {
                return Ok(false);
            };
            let n = match self.dec.decode_float(&pkt.data, &mut self.pcm[..MAX_FRAME * self.channels], false) {
                Ok(n) => n,
                Err(e) => {
                    // A corrupt packet: conceal it rather than abort the track.
                    tracing::debug!("decode error at {}: {e}", pkt.start);
                    let n = pkt.samples as usize;
                    self.pcm[..n * self.channels].fill(0.0);
                    n
                }
            };
            let keep = (pkt.keep as usize).min(n);
            let start = pkt.start;
            // Output range within this packet.
            let skip = self.out_from.saturating_sub(start).min(keep as u64) as usize;
            if skip >= keep {
                continue;
            }
            let frames = &self.pcm[skip * self.channels..keep * self.channels];
            if self.channels == 1 {
                out.reserve(frames.len() * 2);
                for &s in frames {
                    out.push(s);
                    out.push(s);
                }
            } else {
                out.extend_from_slice(frames);
            }
            self.position += (keep - skip) as u64;
            return Ok(true);
        }
    }
}
