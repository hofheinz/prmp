//! Audio files for prmp: what is in them (format, length, tags, cover,
//! chapters) and decoding them sample-exactly.
//!
//! | Format | Container | Probe and tags | Decoding |
//! |--------|-----------|----------------|----------|
//! | Opus | Ogg | `prmp-ogg` | libopus |
//! | Vorbis, FLAC in Ogg | Ogg | Symphonia | Symphonia |
//! | FLAC | native | Symphonia | Symphonia |
//! | MP3 | ID3v2 + MPEG | own ID3v2 reader | Symphonia (gapless via LAME header) |
//! | AAC (`.m4a`, `.m4b`) | MP4 | own MP4 reader | Symphonia AAC-LC |
//! | Audible AAX | MP4, encrypted | own MP4 reader | AES-128-CBC with the activation bytes, then AAC-LC |
//!
//! Entry points: [`probe`] (format, length, tags, chapters), [`picture`]
//! (the embedded cover), [`open`] (a [`Decoder`] for a whole file or a
//! segment of it) and [`CueSheet`]. The file type is recognised from its
//! first bytes, not from its name; [`is_audio_name`] is only the scanner's
//! pre-filter.
//!
//! Decoders return interleaved stereo `f32` at the file's own sample rate
//! (more channels are mixed down); resampling to the output rate is the
//! player's job, so that it can run continuously across tracks. Positions
//! are in samples (frames) at that rate, so a track can be a *segment* of a
//! file (CUE sheets, audiobook chapters). Gains are not applied here: the
//! Opus header gain is reported in [`MediaInfo::output_gain_db`] for the
//! player to apply.
//!
//! Everything is synchronous and blocks on file I/O. Tags of every format
//! come back under Vorbis comment names (see [`MediaInfo::tags`]).

#![warn(missing_docs)]

mod aax;
mod cue;
#[cfg(test)]
mod fixtures;
mod id3;
mod mp4;
mod opus;
mod source;
mod sym;
mod tags;

pub use cue::{CueFile, CueSheet, CueTrack, decode_text as decode_cue_text};
pub use prmp_ogg::Tags;
pub use prmp_ogg::picture::Picture;
pub use source::Decoder;

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

/// Errors from probing, opening and decoding audio files.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The file could not be read.
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    /// Not a file prmp recognises, or its container is damaged; the text names
    /// the file or the problem.
    #[error("not a supported audio file: {0}")]
    Format(String),
    /// A recognised file with a codec or feature prmp does not play (for
    /// example multichannel Opus, or AAC other than AAC-LC).
    #[error("unsupported: {0}")]
    Unsupported(String),
    /// The decoder could not be set up. Corrupt audio data is concealed or
    /// skipped while decoding, not reported.
    #[error("decode error: {0}")]
    Decode(String),
    /// An Audible file without (matching) activation bytes.
    #[error("{0}")]
    Key(String),
}

/// Result with this crate's [`Error`].
pub type Result<T> = std::result::Result<T, Error>;

/// The audio format of a file (codec, and for AAX the encryption).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    /// Opus in Ogg.
    Opus,
    /// Vorbis in Ogg.
    Vorbis,
    /// FLAC, native or in Ogg.
    Flac,
    /// MPEG audio layer III.
    Mp3,
    /// AAC-LC in MP4 (`.m4a`, `.m4b`, `.mp4`).
    Aac,
    /// Audible AAX: AAC-LC in MP4, encrypted; needs the activation bytes.
    Aax,
}

impl Format {
    /// Lower-case name, as stored in the library index (`opus`, `flac`, …).
    pub fn as_str(self) -> &'static str {
        match self {
            Format::Opus => "opus",
            Format::Vorbis => "vorbis",
            Format::Flac => "flac",
            Format::Mp3 => "mp3",
            Format::Aac => "aac",
            Format::Aax => "aax",
        }
    }
}

/// File name extensions the scanner looks at (lower case).
pub const EXTENSIONS: &[&str] = &["opus", "ogg", "oga", "flac", "mp3", "m4a", "m4b", "mp4", "aax"];

/// True if `name` has one of [`EXTENSIONS`].
pub fn is_audio_name(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| EXTENSIONS.iter().any(|e| ext.eq_ignore_ascii_case(e)))
}

/// A chapter of an audiobook, in samples at [`MediaInfo::sample_rate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    /// Chapter title; the chapter number (from 1) if the file has none.
    pub title: String,
    /// First sample of the chapter.
    pub start: u64,
    /// End of the chapter (exclusive): the next chapter's start, or the end of
    /// the file. Always after `start`.
    pub end: u64,
}

/// What [`probe`] finds in a file, without decoding audio.
#[derive(Debug, Clone)]
pub struct MediaInfo {
    /// Codec (and container) of the audio.
    pub format: Format,
    /// Sample rate in Hz of the audio as decoded (48 000 for Opus).
    pub sample_rate: u32,
    /// Channel count in the file. Decoders always deliver stereo.
    pub channels: u16,
    /// Playable length in samples, if known.
    pub frames: Option<u64>,
    /// Tags under Vorbis comment names (`TITLE`, `MUSICBRAINZ_TRACKID`, …),
    /// whatever the file's own tag format.
    pub tags: Tags,
    /// Whether the file has an embedded picture (see [`picture`]).
    pub has_picture: bool,
    /// Opus header gain (always applied), else 0.
    pub output_gain_db: f32,
    /// Audiobook chapters (MP4 chapter tracks or Nero `chpl`); empty for other
    /// files.
    pub chapters: Vec<Chapter>,
}

impl MediaInfo {
    /// [`frames`](Self::frames) in milliseconds, rounded down.
    pub fn duration_ms(&self) -> Option<u64> {
        self.frames.map(|f| f * 1000 / self.sample_rate.max(1) as u64)
    }
}

/// How to open files.
#[derive(Debug, Clone, Default)]
pub struct OpenOptions {
    /// Audible activation bytes, needed to play `.aax` files.
    pub activation_bytes: Option<[u8; 4]>,
}

/// Activation bytes as given in the configuration: 8 hex digits, such as
/// `1CEB00DA` (spaces and a `0x` prefix are ignored).
pub fn parse_activation_bytes(s: &str) -> Option<[u8; 4]> {
    let hex: String = s.trim().trim_start_matches("0x").chars().filter(|c| !c.is_whitespace()).collect();
    if hex.len() != 8 {
        return None;
    }
    let v = u32::from_str_radix(&hex, 16).ok()?;
    Some(v.to_be_bytes())
}

/// What kind of file this is, from its first bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    OggOpus,
    Ogg,
    Flac,
    Mp3,
    Mp4,
}

fn sniff(path: &Path) -> Result<Kind> {
    let mut f = File::open(path)?;
    let mut head = [0u8; 64];
    let mut n = 0;
    while n < head.len() {
        let r = f.read(&mut head[n..])?;
        if r == 0 {
            break;
        }
        n += r;
    }
    let h = &head[..n];
    if h.starts_with(b"OggS") {
        // The first page holds the codec's identification packet.
        let segs = *h.get(26).unwrap_or(&0) as usize;
        let body = h.get(27 + segs..).unwrap_or(&[]);
        return Ok(if body.starts_with(b"OpusHead") { Kind::OggOpus } else { Kind::Ogg });
    }
    if h.starts_with(b"fLaC") {
        return Ok(Kind::Flac);
    }
    if h.len() >= 8 && &h[4..8] == b"ftyp" {
        return Ok(Kind::Mp4);
    }
    if h.starts_with(b"ID3") || (h.len() >= 2 && h[0] == 0xff && h[1] & 0xe0 == 0xe0) {
        return Ok(Kind::Mp3);
    }
    // FLAC with a leading ID3 tag is caught by the ID3 case and then probed
    // as MP3; Symphonia sorts it out by content.
    Err(Error::Format(path.display().to_string()))
}

/// Read format, length, tags and chapters of a file.
pub fn probe(path: &Path) -> Result<MediaInfo> {
    match sniff(path)? {
        Kind::OggOpus => opus::probe(path),
        Kind::Ogg | Kind::Flac => sym::probe(path, None),
        Kind::Mp3 => sym::probe(path, Some(id3::read_file(path)?)),
        Kind::Mp4 => mp4::probe(path),
    }
}

/// The embedded cover (the front cover if marked, else the first picture).
pub fn picture(path: &Path) -> Result<Option<Picture>> {
    match sniff(path)? {
        Kind::OggOpus => {
            let info = prmp_ogg::probe(File::open(path)?).map_err(|e| Error::Format(e.to_string()))?;
            Ok(prmp_ogg::picture::best_picture(info.tags.get_all("METADATA_BLOCK_PICTURE")))
        }
        Kind::Ogg | Kind::Flac => sym::picture(path),
        Kind::Mp3 => Ok(tags::best(id3::read_file(path)?.pictures)),
        Kind::Mp4 => mp4::picture(path),
    }
}

/// Open a file for decoding the segment `[seg_start, seg_end)` (samples;
/// `None` = to the end of the file), starting `start_ms` into the segment.
pub fn open(
    path: &Path,
    opts: &OpenOptions,
    seg_start: u64,
    seg_end: Option<u64>,
    start_ms: u64,
) -> Result<Box<dyn Decoder>> {
    match sniff(path)? {
        Kind::OggOpus => source::Trimmed::open(opus::OpusSource::open(path)?, seg_start, seg_end, start_ms),
        Kind::Ogg | Kind::Flac | Kind::Mp3 => {
            source::Trimmed::open(sym::SymSource::open(path)?, seg_start, seg_end, start_ms)
        }
        Kind::Mp4 => source::Trimmed::open(mp4::Mp4Source::open(path, opts)?, seg_start, seg_end, start_ms),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activation_bytes() {
        assert_eq!(parse_activation_bytes("1CEB00DA"), Some([0x1c, 0xeb, 0x00, 0xda]));
        assert_eq!(parse_activation_bytes(" 0x1ceb00da\n"), Some([0x1c, 0xeb, 0x00, 0xda]));
        assert_eq!(parse_activation_bytes("1CEB00"), None);
        assert_eq!(parse_activation_bytes("1CEB00DX"), None);
    }

    #[test]
    fn names() {
        assert!(is_audio_name("a/b/01 Song.FLAC"));
        assert!(is_audio_name("book.aax"));
        assert!(!is_audio_name("cover.jpg"));
        assert!(!is_audio_name("flac"));
    }
}
