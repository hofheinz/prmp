//! Ogg Opus through `prmp-ogg` and libopus (exact pre-skip and end trimming).

use crate::source::{Role, Source, push_stereo};
use crate::{Error, Format, MediaInfo, Result};
use prmp_ogg::OpusReader;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

/// Maximum Opus frame: 120 ms at 48 kHz.
const MAX_FRAME: usize = 5760;

fn fmt(e: prmp_ogg::opus::Error) -> Error {
    match e {
        prmp_ogg::opus::Error::Io(e) => Error::Io(e),
        e => Error::Format(e.to_string()),
    }
}

pub(crate) fn probe(path: &Path) -> Result<MediaInfo> {
    let info = prmp_ogg::probe(File::open(path)?).map_err(fmt)?;
    Ok(MediaInfo {
        format: Format::Opus,
        sample_rate: 48_000,
        channels: info.head.channels as u16,
        frames: info.duration,
        has_picture: info.tags.get("METADATA_BLOCK_PICTURE").is_some(),
        output_gain_db: info.head.output_gain as f32 / 256.0,
        tags: info.tags,
        chapters: Vec::new(),
    })
}

pub(crate) struct OpusSource {
    reader: OpusReader<BufReader<File>>,
    dec: opus::Decoder,
    channels: usize,
    pcm: Vec<f32>,
}

fn decoder(channels: usize) -> Result<opus::Decoder> {
    let ch = if channels == 1 { opus::Channels::Mono } else { opus::Channels::Stereo };
    opus::Decoder::new(48_000, ch).map_err(|e| Error::Decode(e.to_string()))
}

impl OpusSource {
    pub(crate) fn open(path: &Path) -> Result<Self> {
        let f = File::open(path)?;
        let reader = OpusReader::open(BufReader::with_capacity(64 * 1024, f)).map_err(fmt)?;
        let head = &reader.info.head;
        if head.mapping_family != 0 {
            return Err(Error::Unsupported("multichannel Opus (mapping family != 0)".into()));
        }
        let channels = head.channels as usize;
        Ok(OpusSource { dec: decoder(channels)?, reader, channels, pcm: vec![0.0; MAX_FRAME * 2] })
    }
}

impl Source for OpusSource {
    fn sample_rate(&self) -> u32 {
        48_000
    }

    fn total(&self) -> Option<u64> {
        self.reader.info.duration
    }

    fn seek(&mut self, target: u64) -> Result<()> {
        // Starts the packets early enough for the decoder pre-roll; the
        // early samples are discarded by position.
        self.reader.seek(target).map_err(fmt)?;
        self.dec = decoder(self.channels)?;
        Ok(())
    }

    fn next(&mut self, out: &mut Vec<f32>) -> Result<Option<(u64, usize)>> {
        let pre_skip = self.reader.pre_skip();
        loop {
            let Some(pkt) = self.reader.next_packet().map_err(fmt)? else { return Ok(None) };
            let n = match self.dec.decode_float(&pkt.data, &mut self.pcm[..MAX_FRAME * self.channels], false) {
                Ok(n) => n,
                Err(e) => {
                    // A corrupt packet: conceal it rather than abort the track.
                    tracing::debug!("decode error at {}: {e}", pkt.start);
                    let n = (pkt.samples as usize).min(MAX_FRAME);
                    self.pcm[..n * self.channels].fill(0.0);
                    n
                }
            };
            let keep = (pkt.keep as usize).min(n);
            // Positions exclude the pre-skip.
            let skip = pre_skip.saturating_sub(pkt.start).min(keep as u64) as usize;
            if skip >= keep {
                continue;
            }
            let start = (pkt.start + skip as u64) - pre_skip;
            push_stereo(out, &self.pcm[skip * self.channels..keep * self.channels], self.channels, &[Role::Other; 0]);
            return Ok(Some((start, keep - skip)));
        }
    }
}
