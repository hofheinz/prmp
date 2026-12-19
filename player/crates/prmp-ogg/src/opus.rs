//! Ogg Opus (RFC 7845): headers, comments, packet durations, and a packet
//! stream that tracks exact sample positions, supports seeking and end trimming.

use crate::page::{self, Page, PageReader};
use std::io::{self, Read, Seek};

/// Errors from reading an Ogg Opus stream.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Reading or seeking the underlying file failed.
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    /// The data is not a valid or supported Ogg Opus stream; the text says
    /// what is wrong.
    #[error("not an Ogg Opus file: {0}")]
    Format(&'static str),
}

/// Result with this module's [`Error`].
pub type Result<T> = std::result::Result<T, Error>;

/// Sample rate of all Opus granule positions.
pub const RATE: u32 = 48_000;
/// Decoder pre-roll recommended by RFC 7845 when seeking (80 ms).
pub const SEEK_PREROLL: u64 = 3840;

/// The identification header (`OpusHead` packet, RFC 7845 §5.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpusHead {
    /// Version byte. Only major version 0 (upper nibble 0) is accepted.
    pub version: u8,
    /// Output channel count, at least 1 (at most 2 for mapping family 0).
    pub channels: u8,
    /// Samples (at 48 kHz) to drop from the start of the decoder output.
    pub pre_skip: u16,
    /// Sample rate of the original input in Hz, for information only (Opus
    /// always decodes at 48 kHz); may be 0.
    pub input_rate: u32,
    /// Q7.8 dB, to be applied to the decoded output.
    pub output_gain: i16,
    /// Channel mapping family: 0 = mono or stereo, 1 = Vorbis channel order
    /// (up to 8 channels), 255 = no defined order.
    pub mapping_family: u8,
    /// Number of Opus streams in each packet (1 for family 0).
    pub stream_count: u8,
    /// How many of those streams are coupled (stereo) streams.
    pub coupled_count: u8,
    /// Decoded channel index for each output channel (`channels` entries).
    pub mapping: Vec<u8>,
}

impl OpusHead {
    /// Parses an `OpusHead` packet. Fails with [`Error::Format`] if the magic,
    /// the version or the channel mapping is invalid; the mapping is not checked
    /// against `stream_count` (libopus does that).
    pub fn parse(p: &[u8]) -> Result<Self> {
        if p.len() < 19 || &p[0..8] != b"OpusHead" {
            return Err(Error::Format("missing OpusHead"));
        }
        let version = p[8];
        if version >> 4 != 0 {
            return Err(Error::Format("unsupported OpusHead version"));
        }
        let channels = p[9];
        if channels == 0 {
            return Err(Error::Format("zero channels"));
        }
        let mapping_family = p[18];
        let (stream_count, coupled_count, mapping) = if mapping_family == 0 {
            if channels > 2 {
                return Err(Error::Format("family 0 with more than 2 channels"));
            }
            (1, channels - 1, if channels == 1 { vec![0] } else { vec![0, 1] })
        } else {
            if p.len() < 21 + channels as usize {
                return Err(Error::Format("truncated channel mapping"));
            }
            (p[19], p[20], p[21..21 + channels as usize].to_vec())
        };
        Ok(OpusHead {
            version,
            channels,
            pre_skip: u16::from_le_bytes([p[10], p[11]]),
            input_rate: u32::from_le_bytes(p[12..16].try_into().unwrap()),
            output_gain: i16::from_le_bytes([p[16], p[17]]),
            mapping_family,
            stream_count,
            coupled_count,
            mapping,
        })
    }
}

/// Vorbis-style comments from the OpusTags packet. Keys are upper-cased.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tags {
    /// Encoder vendor string (lossy UTF-8); empty for tags not read from Opus.
    pub vendor: String,
    /// `(KEY, value)` pairs in file order. Keys are ASCII upper case; a key may
    /// occur more than once.
    pub entries: Vec<(String, String)>,
}

impl Tags {
    /// Parses an `OpusTags` packet. Comments without `=` are skipped and invalid
    /// UTF-8 is replaced; fails with [`Error::Format`] if the packet is
    /// truncated.
    pub fn parse(p: &[u8]) -> Result<Self> {
        if p.len() < 16 || &p[0..8] != b"OpusTags" {
            return Err(Error::Format("missing OpusTags"));
        }
        let mut pos = 8;
        let rd_u32 = |pos: &mut usize| -> Result<u32> {
            let b = p.get(*pos..*pos + 4).ok_or(Error::Format("truncated OpusTags"))?;
            *pos += 4;
            Ok(u32::from_le_bytes(b.try_into().unwrap()))
        };
        let vlen = rd_u32(&mut pos)? as usize;
        let vendor = p.get(pos..pos + vlen).ok_or(Error::Format("truncated vendor"))?;
        let vendor = String::from_utf8_lossy(vendor).into_owned();
        pos += vlen;
        let count = rd_u32(&mut pos)? as usize;
        let mut entries = Vec::with_capacity(count.min(1024));
        for _ in 0..count {
            let len = rd_u32(&mut pos)? as usize;
            let raw = p.get(pos..pos + len).ok_or(Error::Format("truncated comment"))?;
            pos += len;
            let s = String::from_utf8_lossy(raw);
            if let Some((k, v)) = s.split_once('=') {
                entries.push((k.to_ascii_uppercase(), v.to_string()));
            }
        }
        Ok(Tags { vendor, entries })
    }

    /// First value for `key` (case-insensitive).
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.as_str())
    }

    /// All values for `key`.
    pub fn get_all<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.entries.iter().filter(move |(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.as_str())
    }

    /// An R128 gain tag (Q7.8 dB integer) as dB.
    pub fn r128_db(&self, key: &str) -> Option<f32> {
        self.get(key)?.trim().parse::<i32>().ok().map(|q| q as f32 / 256.0)
    }
}

/// Number of 48 kHz samples in an Opus packet (RFC 6716 §3.1), or `None` if
/// the packet is malformed.
pub fn packet_samples(p: &[u8]) -> Option<u32> {
    let toc = *p.first()?;
    let config = toc >> 3;
    let frame: u32 = match config {
        0..=11 => [480, 960, 1920, 2880][(config % 4) as usize],
        12..=15 => [480, 960][(config % 2) as usize],
        _ => [120, 240, 480, 960][(config % 4) as usize],
    };
    let frames: u32 = match toc & 3 {
        0 => 1,
        1 | 2 => 2,
        _ => (*p.get(1)? & 0x3f) as u32,
    };
    let n = frame * frames;
    if n == 0 || n > 5760 { None } else { Some(n) }
}

/// Header information of an Ogg Opus file.
#[derive(Debug, Clone)]
pub struct Info {
    /// Serial number of the Opus logical stream (the first one in the file).
    pub serial: u32,
    /// The identification header.
    pub head: OpusHead,
    /// The comment header.
    pub tags: Tags,
    /// Offset of the first audio page.
    pub data_offset: u64,
    /// Playable length in samples at 48 kHz (excluding pre-skip), if known.
    pub duration: Option<u64>,
}

impl Info {
    /// [`duration`](Self::duration) in milliseconds, rounded down.
    pub fn duration_ms(&self) -> Option<u64> {
        self.duration.map(|d| d * 1000 / RATE as u64)
    }
}

/// Read the two header packets of the first Opus stream. Returns the info and
/// the reader positioned at the first audio page.
fn read_headers<R: Read + Seek>(r: &mut PageReader<R>) -> Result<(u32, OpusHead, Tags, u64)> {
    // Find the BOS page of an Opus stream.
    let (serial, head) = loop {
        let pg = r.next_page()?.ok_or(Error::Format("no Opus stream"))?;
        if pg.bos() && pg.body.starts_with(b"OpusHead") {
            let segs = pg.segments();
            let (s, l, _) = *segs.first().ok_or(Error::Format("empty BOS page"))?;
            break (pg.serial, OpusHead::parse(&pg.body[s..s + l])?);
        }
    };
    // Gather the OpusTags packet (may span pages).
    let mut tags_buf = Vec::new();
    loop {
        let pg = r.next_page()?.ok_or(Error::Format("missing OpusTags"))?;
        if pg.serial != serial {
            continue;
        }
        let mut done = false;
        for (s, l, complete) in pg.segments() {
            tags_buf.extend_from_slice(&pg.body[s..s + l]);
            if complete {
                done = true;
                break;
            }
        }
        if tags_buf.len() > 16 * 1024 * 1024 {
            return Err(Error::Format("OpusTags too large"));
        }
        if done {
            let next = pg.offset + pg.len() as u64;
            return Ok((serial, head, Tags::parse(&tags_buf)?, next));
        }
    }
}

/// Read header info and duration of an Ogg Opus file without decoding.
/// Reads the first few pages and a small window at the end of the file.
pub fn probe<R: Read + Seek>(mut f: R) -> Result<Info> {
    let mut r = PageReader::new(&mut f);
    let (serial, head, tags, data_offset) = read_headers(&mut r)?;
    drop(r);
    let duration =
        page::last_granule(&mut f, serial, 1 << 20)?.map(|p| (p.granule as u64).saturating_sub(head.pre_skip as u64));
    Ok(Info { serial, head, tags, data_offset, duration })
}

/// An audio packet with its position in the granule (pre-skip-inclusive)
/// timeline.
#[derive(Debug, Clone)]
pub struct Packet {
    /// The raw Opus packet, as passed to the decoder.
    pub data: Vec<u8>,
    /// Granule position of the first sample of this packet.
    pub start: u64,
    /// Samples (per channel) the packet decodes to.
    pub samples: u32,
    /// Samples to keep after end trimming (≤ `samples`).
    pub keep: u32,
}

/// Streams Opus packets of one logical stream with exact positions.
pub struct OpusReader<R> {
    pages: PageReader<R>,
    /// Header information read by [`open`](Self::open).
    pub info: Info,
    file_len: u64,
    /// Fragment of a packet continued from the previous page.
    partial: Vec<u8>,
    /// True if `partial` started on a page we did not see (after a seek).
    partial_orphan: bool,
    /// Position of the next packet's first sample, once known.
    next_pos: Option<u64>,
    /// Packets collected but not yet positioned (waiting for a granule).
    pending: Vec<Vec<u8>>,
    ready: std::collections::VecDeque<Packet>,
    done: bool,
    /// True until the first audio page after open/rewind has been processed.
    at_start: bool,
}

impl<R: Read + Seek> OpusReader<R> {
    /// Opens an Ogg Opus stream: reads the headers and the duration (see
    /// [`probe`]) and positions the reader at the first audio packet.
    /// Blocking; seeks to the end of the file and back.
    pub fn open(mut f: R) -> Result<Self> {
        let file_len = f.seek(io::SeekFrom::End(0))?;
        f.seek(io::SeekFrom::Start(0))?;
        let info = probe(&mut f)?;
        let mut pages = PageReader::new(f);
        pages.seek(info.data_offset)?;
        Ok(OpusReader {
            pages,
            info,
            file_len,
            partial: Vec::new(),
            partial_orphan: false,
            next_pos: None,
            pending: Vec::new(),
            ready: Default::default(),
            done: false,
            at_start: true,
        })
    }

    /// Samples at 48 kHz the caller must drop from the decoder output at the
    /// start of the stream ([`OpusHead::pre_skip`]).
    pub fn pre_skip(&self) -> u64 {
        self.info.head.pre_skip as u64
    }

    fn reset_state(&mut self) {
        self.at_start = false;
        self.partial.clear();
        self.partial_orphan = false;
        self.next_pos = None;
        self.pending.clear();
        self.ready.clear();
        self.done = false;
    }

    /// Process one page into `ready`.
    fn take_page(&mut self, pg: Page, first_page_of_stream: bool) {
        let mut complete: Vec<Vec<u8>> = Vec::new();
        for (i, (s, l, done)) in pg.segments().into_iter().enumerate() {
            let data = &pg.body[s..s + l];
            if i == 0 && pg.continued() {
                if self.partial.is_empty() {
                    // We seeked into the middle of a packet: drop the tail.
                    self.partial_orphan = true;
                }
            } else if i == 0 {
                self.partial.clear();
                self.partial_orphan = false;
            }
            self.partial.extend_from_slice(data);
            if done {
                let pkt = std::mem::take(&mut self.partial);
                if !self.partial_orphan && !pkt.is_empty() {
                    complete.push(pkt);
                }
                self.partial_orphan = false;
            }
        }
        self.pending.extend(complete);
        if pg.granule == -1 {
            return;
        }
        let granule = pg.granule as u64;
        let durs: Vec<u32> = self.pending.iter().map(|p| packet_samples(p).unwrap_or(0)).collect();
        let total: u64 = durs.iter().map(|&d| d as u64).sum();
        let start = match self.next_pos {
            Some(p) => p,
            None => {
                if pg.eos() && first_page_of_stream {
                    0
                } else {
                    granule.saturating_sub(total)
                }
            }
        };
        let mut pos = start;
        // End trimming: only on the final page is the granule allowed to be
        // smaller than the sum of the packet durations.
        let limit = if pg.eos() { Some(granule) } else { None };
        for (data, dur) in self.pending.drain(..).zip(durs) {
            let keep = match limit {
                Some(l) => l.saturating_sub(pos).min(dur as u64) as u32,
                None => dur,
            };
            self.ready.push_back(Packet { data, start: pos, samples: dur, keep });
            pos += dur as u64;
        }
        self.next_pos = Some(if pg.eos() { pos } else { granule });
        if pg.eos() {
            self.done = true;
        }
    }

    /// Next audio packet, or `None` at the end of the stream.
    pub fn next_packet(&mut self) -> Result<Option<Packet>> {
        loop {
            if let Some(p) = self.ready.pop_front() {
                return Ok(Some(p));
            }
            if self.done {
                return Ok(None);
            }
            let first = self.at_start;
            match self.pages.next_page()? {
                None => {
                    // Truncated file without EOS: flush what we can position.
                    self.done = true;
                    if let Some(mut pos) = self.next_pos {
                        for data in self.pending.drain(..) {
                            let dur = packet_samples(&data).unwrap_or(0);
                            self.ready.push_back(Packet { data, start: pos, samples: dur, keep: dur });
                            pos += dur as u64;
                        }
                    }
                }
                Some(pg) if pg.serial != self.info.serial => {
                    if pg.bos() && self.next_pos.is_some() {
                        // Chained stream: we only play the first link.
                        self.done = true;
                    }
                }
                Some(pg) => {
                    self.take_page(pg, first);
                    self.at_start = false;
                }
            }
        }
    }

    /// Granule position (pre-skip inclusive) of the first page at or after `offset`.
    fn granule_at(&mut self, offset: u64) -> Result<Option<(u64, i64)>> {
        self.pages.seek(offset)?;
        loop {
            match self.pages.next_page()? {
                None => return Ok(None),
                Some(pg) if pg.serial == self.info.serial && pg.granule != -1 => {
                    return Ok(Some((pg.offset, pg.granule)));
                }
                Some(_) => {}
            }
        }
    }

    /// Seek so that the following packets start at or before `target` (a
    /// sample offset excluding pre-skip) minus the decoder pre-roll. Returns
    /// the granule position the caller should start *outputting* from
    /// (`target + pre_skip`). The caller must reset its decoder.
    pub fn seek(&mut self, target: u64) -> Result<u64> {
        let out_from = target + self.pre_skip();
        let want = out_from.saturating_sub(SEEK_PREROLL);
        let mut lo = self.info.data_offset;
        let mut hi = self.file_len;
        // Bisection on byte offset: find a page offset `lo` whose granule is
        // below `want` (packets after it start at or before `want`).
        while hi - lo > 64 * 1024 {
            let mid = lo + (hi - lo) / 2;
            match self.granule_at(mid)? {
                Some((off, g)) if (g as u64) < want => lo = off,
                _ => hi = mid,
            }
        }
        // Linear refinement from `lo`.
        let mut best = self.info.data_offset;
        let mut best_is_start = true;
        self.pages.seek(lo)?;
        while let Some(pg) = self.pages.next_page()? {
            if pg.serial != self.info.serial || pg.granule == -1 {
                continue;
            }
            if (pg.granule as u64) < want {
                best = pg.offset + pg.len() as u64;
                best_is_start = false;
            } else {
                break;
            }
        }
        self.reset_state();
        if best_is_start {
            self.at_start = true;
            self.pages.seek(self.info.data_offset)?;
        } else {
            self.pages.seek(best)?;
        }
        Ok(out_from)
    }

    /// Seek back to the start of the audio data.
    pub fn rewind(&mut self) -> Result<()> {
        self.reset_state();
        self.at_start = true;
        self.pages.seek(self.info.data_offset)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::{FLAG_BOS, FLAG_EOS, build_page};
    use std::io::Cursor;

    fn head(pre_skip: u16) -> Vec<u8> {
        let mut h = b"OpusHead".to_vec();
        h.push(1);
        h.push(2);
        h.extend_from_slice(&pre_skip.to_le_bytes());
        h.extend_from_slice(&44100u32.to_le_bytes());
        h.extend_from_slice(&(-256i16).to_le_bytes());
        h.push(0);
        h
    }

    fn tags(entries: &[&str]) -> Vec<u8> {
        let mut t = b"OpusTags".to_vec();
        t.extend_from_slice(&3u32.to_le_bytes());
        t.extend_from_slice(b"lib");
        t.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        for e in entries {
            t.extend_from_slice(&(e.len() as u32).to_le_bytes());
            t.extend_from_slice(e.as_bytes());
        }
        t
    }

    /// A 20 ms CELT fullband packet (config 31, code 0): 960 samples.
    fn pkt(tag: u8) -> Vec<u8> {
        vec![(31 << 3), tag, tag]
    }

    fn file(n_pages: u32, per_page: u32, pre_skip: u16, end_trim: u64) -> Vec<u8> {
        let mut f = build_page(FLAG_BOS, 0, 9, 0, &[&head(pre_skip)], false);
        f.extend(build_page(
            0,
            0,
            9,
            1,
            &[&tags(&["title=Hello", "R128_TRACK_GAIN=-512", "Artist=A", "ARTIST=B"])],
            false,
        ));
        let mut g = 0u64;
        for i in 0..n_pages {
            let pk: Vec<Vec<u8>> = (0..per_page).map(|j| pkt((i * per_page + j) as u8)).collect();
            let refs: Vec<&[u8]> = pk.iter().map(|v| v.as_slice()).collect();
            g += 960 * per_page as u64;
            let last = i == n_pages - 1;
            let gran = if last { g - end_trim } else { g };
            f.extend(build_page(if last { FLAG_EOS } else { 0 }, gran as i64, 9, 2 + i, &refs, false));
        }
        f
    }

    #[test]
    fn packet_durations() {
        assert_eq!(packet_samples(&[31 << 3]), Some(960));
        assert_eq!(packet_samples(&[(31 << 3) | 1]), Some(1920));
        assert_eq!(packet_samples(&[(3 << 3) | 3, 3]), None); // 3 x 60 ms > 120 ms
        assert_eq!(packet_samples(&[(16 << 3) | 3, 4]), Some(480));
        assert_eq!(packet_samples(&[]), None);
    }

    #[test]
    fn probe_reads_head_tags_duration() {
        let info = probe(Cursor::new(file(3, 5, 312, 100))).unwrap();
        assert_eq!(info.head.channels, 2);
        assert_eq!(info.head.pre_skip, 312);
        assert_eq!(info.head.output_gain, -256);
        assert_eq!(info.tags.get("TITLE"), Some("Hello"));
        assert_eq!(info.tags.get_all("artist").collect::<Vec<_>>(), vec!["A", "B"]);
        assert_eq!(info.tags.r128_db("r128_track_gain"), Some(-2.0));
        assert_eq!(info.duration, Some(3 * 5 * 960 - 100 - 312));
    }

    #[test]
    fn packets_positions_and_end_trim() {
        let mut r = OpusReader::open(Cursor::new(file(3, 5, 312, 100))).unwrap();
        let mut n = 0;
        let mut last = None;
        while let Some(p) = r.next_packet().unwrap() {
            assert_eq!(p.start, n * 960);
            assert_eq!(p.data[1], n as u8);
            n += 1;
            last = Some(p);
        }
        assert_eq!(n, 15);
        assert_eq!(last.unwrap().keep, 860);
    }

    #[test]
    fn seek_lands_before_target() {
        // 200 pages * 10 packets = 2000 packets, enough for bisection.
        let data = file(200, 10, 312, 0);
        let mut r = OpusReader::open(Cursor::new(data)).unwrap();
        for target in [0u64, 5000, 960 * 1000 + 17, 960 * 1990] {
            let out_from = r.seek(target).unwrap();
            assert_eq!(out_from, target + 312);
            let p = r.next_packet().unwrap().unwrap();
            assert!(p.start + SEEK_PREROLL <= out_from || p.start == 0, "start {} target {}", p.start, out_from);
            assert!(out_from - p.start < SEEK_PREROLL + 960 * 20, "too far back: {} vs {}", p.start, out_from);
            assert_eq!(p.data[1], (p.start / 960) as u8);
        }
        r.rewind().unwrap();
        assert_eq!(r.next_packet().unwrap().unwrap().start, 0);
    }
}
