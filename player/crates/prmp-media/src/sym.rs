//! FLAC, Ogg Vorbis (and FLAC in Ogg) and MP3 through Symphonia.

use crate::source::{Role, Source, push_stereo};
use crate::tags::{Found, image_mime};
use crate::{Error, Format, MediaInfo, Result};
use prmp_ogg::picture::Picture;
use std::fs::File;
use std::path::Path;
use symphonia::core::audio::{Channels, SampleBuffer};
use symphonia::core::codecs::{CODEC_TYPE_FLAC, CODEC_TYPE_MP3, CODEC_TYPE_NULL, CODEC_TYPE_VORBIS, DecoderOptions};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::{MetadataOptions, MetadataRevision, StandardVisualKey};
use symphonia::core::probe::Hint;

fn err(e: SymError) -> Error {
    match e {
        SymError::IoError(e) => Error::Io(e),
        SymError::Unsupported(s) => Error::Unsupported(s.to_string()),
        e => Error::Format(e.to_string()),
    }
}

struct Opened {
    reader: Box<dyn FormatReader>,
    /// Metadata found before the stream (ID3 in front of FLAC, …).
    early: Option<MetadataRevision>,
    track: u32,
}

fn open_reader(path: &Path) -> Result<Opened> {
    let mss = MediaSourceStream::new(Box::new(File::open(path)?), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let opts = FormatOptions { enable_gapless: true, ..Default::default() };
    let mut probed =
        symphonia::default::get_probe().format(&hint, mss, &opts, &MetadataOptions::default()).map_err(err)?;
    let early = probed.metadata.get().and_then(|m| m.current().cloned());
    let track = probed
        .format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| Error::Format("no audio track".into()))?
        .id;
    Ok(Opened { reader: probed.format, early, track })
}

fn format_of(codec: symphonia::core::codecs::CodecType) -> Result<Format> {
    Ok(match codec {
        c if c == CODEC_TYPE_FLAC => Format::Flac,
        c if c == CODEC_TYPE_VORBIS => Format::Vorbis,
        c if c == CODEC_TYPE_MP3 => Format::Mp3,
        _ => return Err(Error::Unsupported(format!("codec {codec}"))),
    })
}

/// Tags and pictures of the stream's own metadata (Vorbis comments, FLAC
/// pictures), with the keys as written in the file.
fn collect(found: &mut Found, rev: &MetadataRevision) {
    for t in rev.tags() {
        found.add(&t.key, &t.value.to_string());
    }
    for v in rev.visuals() {
        let kind = match v.usage {
            Some(StandardVisualKey::FrontCover) => 3,
            _ => 0,
        };
        let mime = if v.media_type.contains('/') { v.media_type.clone() } else { image_mime(&v.data).to_string() };
        found.pictures.push(Picture { kind, mime, data: v.data.to_vec() });
    }
}

fn metadata(o: &mut Opened) -> Found {
    let mut found = Found::default();
    if let Some(rev) = &o.early {
        collect(&mut found, rev);
    }
    if let Some(rev) = o.reader.metadata().skip_to_latest() {
        collect(&mut found, rev);
    }
    // `METADATA_BLOCK_PICTURE` in Vorbis comments is already a visual.
    found.entries.retain(|(k, _)| k != "METADATA_BLOCK_PICTURE");
    found
}

/// Count the frames of a stream without a length header (plain CBR MP3).
fn count_frames(o: &mut Opened) -> Option<u64> {
    let mut n = 0u64;
    loop {
        match o.reader.next_packet() {
            Ok(p) if p.track_id() == o.track => n += p.dur,
            Ok(_) => {}
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Some(n),
            Err(_) => return if n > 0 { Some(n) } else { None },
        }
    }
}

/// `tags`: tags read separately (ID3 for MP3); otherwise from the stream.
pub(crate) fn probe(path: &Path, tags: Option<Found>) -> Result<MediaInfo> {
    let mut o = open_reader(path)?;
    let params = o.reader.tracks().iter().find(|t| t.id == o.track).unwrap().codec_params.clone();
    let format = format_of(params.codec)?;
    let found = match tags {
        Some(f) => f,
        None => metadata(&mut o),
    };
    let frames = match params.n_frames {
        Some(n) => Some(n),
        None => count_frames(&mut o),
    };
    Ok(MediaInfo {
        format,
        sample_rate: params.sample_rate.ok_or_else(|| Error::Format("unknown sample rate".into()))?,
        channels: params.channels.map(|c| c.count() as u16).unwrap_or(2),
        frames,
        has_picture: !found.pictures.is_empty(),
        output_gain_db: 0.0,
        tags: found.into_tags(),
        chapters: Vec::new(),
    })
}

pub(crate) fn picture(path: &Path) -> Result<Option<Picture>> {
    let mut o = open_reader(path)?;
    Ok(crate::tags::best(metadata(&mut o).pictures))
}

fn roles(ch: Channels) -> Vec<Role> {
    ch.iter()
        .map(|c| match c {
            Channels::FRONT_LEFT => Role::Left,
            Channels::FRONT_RIGHT => Role::Right,
            Channels::FRONT_CENTRE => Role::Centre,
            Channels::LFE1 | Channels::LFE2 => Role::Lfe,
            Channels::REAR_LEFT | Channels::SIDE_LEFT => Role::SurroundLeft,
            Channels::REAR_RIGHT | Channels::SIDE_RIGHT => Role::SurroundRight,
            _ => Role::Other,
        })
        .collect()
}

pub(crate) struct SymSource {
    reader: Box<dyn FormatReader>,
    dec: Box<dyn symphonia::core::codecs::Decoder>,
    track: u32,
    rate: u32,
    total: Option<u64>,
    buf: Option<SampleBuffer<f32>>,
    roles: Vec<Role>,
    /// Samples to start decoding before a seek target: lossy codecs need a
    /// packet or two before their output is complete.
    preroll: u64,
}

impl SymSource {
    pub(crate) fn open(path: &Path) -> Result<Self> {
        let o = open_reader(path)?;
        let params = o.reader.tracks().iter().find(|t| t.id == o.track).unwrap().codec_params.clone();
        let preroll = if format_of(params.codec)? == Format::Flac { 0 } else { 8192 };
        let dec = symphonia::default::get_codecs().make(&params, &DecoderOptions::default()).map_err(err)?;
        Ok(SymSource {
            rate: params.sample_rate.ok_or_else(|| Error::Format("unknown sample rate".into()))?,
            total: params.n_frames,
            roles: params.channels.map(roles).unwrap_or_default(),
            reader: o.reader,
            dec,
            track: o.track,
            buf: None,
            preroll,
        })
    }
}

impl Source for SymSource {
    fn sample_rate(&self) -> u32 {
        self.rate
    }

    fn total(&self) -> Option<u64> {
        self.total
    }

    fn seek(&mut self, target: u64) -> Result<()> {
        let to = SeekTo::TimeStamp { ts: target.saturating_sub(self.preroll), track_id: self.track };
        match self.reader.seek(SeekMode::Accurate, to) {
            Ok(_) => {}
            // Past the end: nothing to play.
            Err(SymError::SeekError(_)) => {}
            Err(e) => return Err(err(e)),
        }
        self.dec.reset();
        Ok(())
    }

    fn next(&mut self, out: &mut Vec<f32>) -> Result<Option<(u64, usize)>> {
        loop {
            let pkt = match self.reader.next_packet() {
                Ok(p) => p,
                Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
                Err(SymError::ResetRequired) => {
                    self.dec.reset();
                    continue;
                }
                Err(SymError::SeekError(_)) => return Ok(None),
                Err(e) => return Err(err(e)),
            };
            if pkt.track_id() != self.track {
                continue;
            }
            let decoded = match self.dec.decode(&pkt) {
                Ok(d) => d,
                Err(SymError::DecodeError(e)) => {
                    tracing::debug!("decode error at {}: {e}", pkt.ts);
                    continue;
                }
                Err(e) => return Err(err(e)),
            };
            let frames = decoded.frames();
            if frames == 0 {
                continue;
            }
            let spec = *decoded.spec();
            if self.buf.as_ref().is_none_or(|b| b.capacity() < decoded.capacity() * spec.channels.count()) {
                self.buf = Some(SampleBuffer::new(decoded.capacity() as u64, spec));
            }
            let buf = self.buf.as_mut().unwrap();
            buf.copy_interleaved_ref(decoded);
            if self.roles.len() != spec.channels.count() {
                self.roles = roles(spec.channels);
            }
            push_stereo(out, buf.samples(), spec.channels.count(), &self.roles);
            return Ok(Some((pkt.ts, frames)));
        }
    }
}
