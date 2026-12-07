//! MP4 audio (`.m4a`, `.m4b`, Audible `.aax`): a small demuxer for one AAC
//! track, iTunes-style tags, chapters, and AAX decryption.

use crate::aax::{self, FileKey};
use crate::source::{Source, push_stereo};
use crate::tags::{Found, freeform_key, image_mime};
use crate::{Chapter, Error, Format, MediaInfo, OpenOptions, Result};
use prmp_ogg::picture::Picture;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use symphonia::core::audio::{AudioBufferRef, SampleBuffer};
use symphonia::core::codecs::{CODEC_TYPE_AAC, CodecParameters, DecoderOptions};
use symphonia::core::formats::Packet;

/// Largest `moov` box we load (a 40-hour audiobook needs about 10 MB).
const MAX_MOOV: u64 = 128 * 1024 * 1024;
/// Largest single sample.
const MAX_SAMPLE: u32 = 1 << 20;

fn bad(what: &str) -> Error {
    Error::Format(format!("MP4: {what}"))
}

fn u16_at(b: &[u8], i: usize) -> Result<u16> {
    b.get(i..i + 2).map(|s| u16::from_be_bytes([s[0], s[1]])).ok_or_else(|| bad("truncated box"))
}

fn u32_at(b: &[u8], i: usize) -> Result<u32> {
    b.get(i..i + 4).map(|s| u32::from_be_bytes(s.try_into().unwrap())).ok_or_else(|| bad("truncated box"))
}

fn u64_at(b: &[u8], i: usize) -> Result<u64> {
    b.get(i..i + 8).map(|s| u64::from_be_bytes(s.try_into().unwrap())).ok_or_else(|| bad("truncated box"))
}

/// The child boxes of a box payload: `(type, payload)`.
fn children(mut b: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    std::iter::from_fn(move || {
        if b.len() < 8 {
            return None;
        }
        let size = u32::from_be_bytes(b[0..4].try_into().unwrap()) as u64;
        let kind: [u8; 4] = b[4..8].try_into().unwrap();
        let (hdr, size) = match size {
            0 => (8, b.len() as u64),
            1 => (16, u64::from_be_bytes(b.get(8..16)?.try_into().unwrap())),
            n => (8, n),
        };
        if size < hdr as u64 || size > b.len() as u64 {
            return None;
        }
        let payload = &b[hdr..size as usize];
        b = &b[size as usize..];
        Some((kind, payload))
    })
}

fn child<'a>(b: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    children(b).find(|(k, _)| k == kind).map(|(_, p)| p)
}

/// Follow a path of boxes, e.g. `mdia/minf/stbl`.
fn boxpath<'a>(mut b: &'a [u8], kinds: &[&[u8; 4]]) -> Option<&'a [u8]> {
    for k in kinds {
        b = child(b, k)?;
    }
    Some(b)
}

/// A track's sample table.
#[derive(Debug, Default)]
struct Samples {
    timescale: u32,
    sizes: Vec<u32>,
    offsets: Vec<u64>,
    /// `(count, delta)` runs from `stts`.
    stts: Vec<(u32, u32)>,
}

impl Samples {
    fn parse(trak: &[u8]) -> Result<(Self, &[u8])> {
        let mdia = child(trak, b"mdia").ok_or_else(|| bad("no mdia"))?;
        let mdhd = child(mdia, b"mdhd").ok_or_else(|| bad("no mdhd"))?;
        let timescale = if mdhd.first() == Some(&1) { u32_at(mdhd, 20)? } else { u32_at(mdhd, 12)? };
        let stbl = boxpath(mdia, &[b"minf", b"stbl"]).ok_or_else(|| bad("no stbl"))?;
        let stsz = child(stbl, b"stsz").ok_or_else(|| bad("no stsz"))?;
        let fixed = u32_at(stsz, 4)?;
        let count = u32_at(stsz, 8)? as usize;
        let sizes: Vec<u32> = if fixed != 0 {
            vec![fixed; count]
        } else {
            (0..count).map(|i| u32_at(stsz, 12 + 4 * i)).collect::<Result<_>>()?
        };
        let chunks: Vec<u64> = if let Some(stco) = child(stbl, b"stco") {
            (0..u32_at(stco, 4)? as usize).map(|i| u32_at(stco, 8 + 4 * i).map(u64::from)).collect::<Result<_>>()?
        } else if let Some(co64) = child(stbl, b"co64") {
            (0..u32_at(co64, 4)? as usize).map(|i| u64_at(co64, 8 + 8 * i)).collect::<Result<_>>()?
        } else {
            return Err(bad("no chunk offsets"));
        };
        let stsc = child(stbl, b"stsc").ok_or_else(|| bad("no stsc"))?;
        let runs: Vec<(u32, u32)> = (0..u32_at(stsc, 4)? as usize)
            .map(|i| Ok((u32_at(stsc, 8 + 12 * i)?, u32_at(stsc, 12 + 12 * i)?)))
            .collect::<Result<_>>()?;
        let mut offsets = Vec::with_capacity(count);
        let mut s = 0usize;
        for (ci, &off) in chunks.iter().enumerate() {
            let chunk_no = ci as u32 + 1;
            let per = runs.iter().rev().find(|(first, _)| *first <= chunk_no).map(|r| r.1).unwrap_or(0);
            let mut o = off;
            for _ in 0..per {
                if s >= count {
                    break;
                }
                offsets.push(o);
                o += sizes[s] as u64;
                s += 1;
            }
        }
        if offsets.len() != count {
            return Err(bad("sample table does not add up"));
        }
        let stts_box = child(stbl, b"stts").ok_or_else(|| bad("no stts"))?;
        let stts = (0..u32_at(stts_box, 4)? as usize)
            .map(|i| Ok((u32_at(stts_box, 8 + 8 * i)?, u32_at(stts_box, 12 + 8 * i)?)))
            .collect::<Result<_>>()?;
        Ok((Samples { timescale, sizes, offsets, stts }, stbl))
    }

    /// Media time of sample `idx`.
    fn time_of(&self, idx: usize) -> u64 {
        let (mut t, mut i) = (0u64, idx as u64);
        for &(count, delta) in &self.stts {
            let n = (count as u64).min(i);
            t += n * delta as u64;
            i -= n;
            if i == 0 {
                break;
            }
        }
        t
    }

    /// The sample playing at media time `t` (the last one starting at or before it).
    fn index_at(&self, t: u64) -> usize {
        let (mut start, mut idx) = (0u64, 0usize);
        for &(count, delta) in &self.stts {
            let span = count as u64 * delta as u64;
            if t < start + span {
                return idx + ((t - start) / delta.max(1) as u64) as usize;
            }
            start += span;
            idx += count as usize;
        }
        idx
    }

    fn end_time(&self) -> u64 {
        self.stts.iter().map(|&(c, d)| c as u64 * d as u64).sum()
    }
}

/// Everything read from the `moov` box.
struct Movie {
    format: Format,
    rate: u32,
    channels: u16,
    /// AudioSpecificConfig.
    asc: Vec<u8>,
    adrm: Option<Vec<u8>>,
    samples: Samples,
    /// Encoder delay to skip, in media time.
    priming: u64,
    /// Playable length in samples (at `rate`).
    frames: Option<u64>,
    found: Found,
    chapters: Vec<Chapter>,
}

/// Read a descriptor length (up to four 7-bit groups).
fn desc_len(b: &[u8], i: &mut usize) -> Result<usize> {
    let mut n = 0usize;
    for _ in 0..4 {
        let c = *b.get(*i).ok_or_else(|| bad("truncated esds"))?;
        *i += 1;
        n = (n << 7) | (c & 0x7f) as usize;
        if c & 0x80 == 0 {
            break;
        }
    }
    Ok(n)
}

/// The AudioSpecificConfig from an `esds` payload.
fn esds_asc(esds: &[u8]) -> Result<Vec<u8>> {
    let b = esds.get(4..).ok_or_else(|| bad("short esds"))?;
    let mut i = 0;
    while i < b.len() {
        let tag = b[i];
        i += 1;
        let len = desc_len(b, &mut i)?;
        match tag {
            0x03 => {
                // ES_Descriptor: ES_ID, flags, optional fields, then nested descriptors.
                let flags = *b.get(i + 2).ok_or_else(|| bad("short ES descriptor"))?;
                i += 3;
                if flags & 0x80 != 0 {
                    i += 2;
                }
                if flags & 0x40 != 0 {
                    i += 1 + *b.get(i).unwrap_or(&0) as usize;
                }
                if flags & 0x20 != 0 {
                    i += 2;
                }
            }
            0x04 => {
                let object = *b.get(i).ok_or_else(|| bad("short decoder config"))?;
                if object != 0x40 && object != 0x67 {
                    return Err(Error::Unsupported(format!("MP4 audio object type 0x{object:02x}")));
                }
                i += 13; // the fixed part; DecoderSpecificInfo follows
            }
            0x05 => return b.get(i..i + len).map(<[u8]>::to_vec).ok_or_else(|| bad("short ASC")),
            _ => i += len,
        }
    }
    Err(bad("no AudioSpecificConfig"))
}

/// Sample rate and channels from an AudioSpecificConfig.
fn asc_info(asc: &[u8]) -> Result<(u32, u16)> {
    const RATES: [u32; 13] = [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350];
    let bits = u64::from_be_bytes({
        let mut b = [0u8; 8];
        let n = asc.len().min(8);
        b[..n].copy_from_slice(&asc[..n]);
        b
    });
    let mut pos = 0;
    let mut take = |n: u32| {
        let v = (bits >> (64 - pos - n)) & ((1 << n) - 1);
        pos += n;
        v
    };
    let mut object = take(5);
    if object == 31 {
        object = 32 + take(6);
    }
    let fi = take(4) as usize;
    let rate = if fi == 15 { take(24) as u32 } else { *RATES.get(fi).ok_or_else(|| bad("bad sample rate index"))? };
    let channels = take(4) as u16;
    if object != 2 {
        return Err(Error::Unsupported(format!("AAC object type {object} (only AAC-LC)")));
    }
    Ok((rate, channels.clamp(1, 2)))
}

fn ilst(found: &mut Found, ilst: &[u8]) {
    for (kind, item) in children(ilst) {
        let mut name = None;
        for (k, p) in children(item) {
            match &k {
                b"name" => name = p.get(4..).map(|s| String::from_utf8_lossy(s).into_owned()),
                b"data" => {
                    let (Ok(ty), Some(v)) = (u32_at(p, 0), p.get(8..)) else { continue };
                    let text = || String::from_utf8_lossy(v).into_owned();
                    let pair = |v: &[u8]| -> Option<String> {
                        let n = u16::from_be_bytes(v.get(2..4)?.try_into().ok()?);
                        let t = v.get(4..6).map(|t| u16::from_be_bytes(t.try_into().unwrap())).unwrap_or(0);
                        (n > 0).then(|| if t > 0 { format!("{n}/{t}") } else { n.to_string() })
                    };
                    let key = match &kind {
                        b"\xa9nam" => "TITLE",
                        b"\xa9ART" => "ARTIST",
                        b"aART" => "ALBUMARTIST",
                        b"\xa9alb" => "ALBUM",
                        b"\xa9day" => "DATE",
                        b"\xa9gen" => "GENRE",
                        b"\xa9wrt" => "COMPOSER",
                        b"soar" => "ARTISTSORT",
                        b"soaa" => "ALBUMARTISTSORT",
                        b"\xa9cmt" => "COMMENT",
                        b"desc" | b"ldes" | b"\xa9des" => "DESCRIPTION",
                        b"\xa9nrt" => "NARRATOR",
                        b"\xa9pub" => "PUBLISHER",
                        b"cprt" => "COPYRIGHT",
                        b"\xa9lyr" => "LYRICS",
                        b"trkn" => {
                            if let Some(s) = pair(v) {
                                found.add("TRACKNUMBER", &s);
                            }
                            continue;
                        }
                        b"disk" => {
                            if let Some(s) = pair(v) {
                                found.add("DISCNUMBER", &s);
                            }
                            continue;
                        }
                        b"covr" => {
                            let mime = match ty {
                                14 => "image/png",
                                13 => "image/jpeg",
                                _ => image_mime(v),
                            };
                            found.pictures.push(Picture { kind: 3, mime: mime.into(), data: v.to_vec() });
                            continue;
                        }
                        b"----" => {
                            if let Some(n) = &name {
                                found.add(&freeform_key(n), &text());
                            }
                            continue;
                        }
                        _ => continue,
                    };
                    if ty == 1 || ty == 0 {
                        found.add(key, &text());
                    }
                }
                _ => {}
            }
        }
    }
}

/// `iTunSMPB`: " 00000000 PRIMING PADDING TOTAL …" in hex.
fn itunsmpb(v: &str) -> Option<(u64, u64)> {
    let f: Vec<u64> = v.split_whitespace().filter_map(|s| u64::from_str_radix(s, 16).ok()).collect();
    Some((*f.get(1)?, *f.get(3)?))
}

/// The `meta` box is a full box in MP4 files but not in QuickTime ones.
fn meta_children(meta: &[u8]) -> &[u8] {
    if meta.get(4..8) == Some(b"hdlr") { meta } else { meta.get(4..).unwrap_or(&[]) }
}

fn read_moov(f: &mut File) -> Result<(Vec<u8>, [u8; 4])> {
    let len = f.metadata()?.len();
    let mut pos = 0u64;
    let mut brand = [0u8; 4];
    while pos + 8 <= len {
        f.seek(SeekFrom::Start(pos))?;
        let mut h = [0u8; 16];
        f.read_exact(&mut h[..8])?;
        let mut size = u32::from_be_bytes(h[0..4].try_into().unwrap()) as u64;
        let kind: [u8; 4] = h[4..8].try_into().unwrap();
        let mut hdr = 8;
        if size == 1 {
            f.read_exact(&mut h[8..16])?;
            size = u64::from_be_bytes(h[8..16].try_into().unwrap());
            hdr = 16;
        } else if size == 0 {
            size = len - pos;
        }
        if size < hdr {
            break;
        }
        match &kind {
            b"ftyp" => {
                f.read_exact(&mut brand)?;
            }
            b"moov" => {
                if size > MAX_MOOV {
                    return Err(bad("moov box too large"));
                }
                let mut b = vec![0u8; (size - hdr) as usize];
                f.read_exact(&mut b)?;
                return Ok((b, brand));
            }
            _ => {}
        }
        pos += size;
    }
    Err(bad("no moov box"))
}

fn read_movie(path: &Path, f: &mut File) -> Result<Movie> {
    let (moov, brand) = read_moov(f)?;
    let mvhd = child(&moov, b"mvhd").ok_or_else(|| bad("no mvhd"))?;
    let movie_ts = if mvhd.first() == Some(&1) { u32_at(mvhd, 20)? } else { u32_at(mvhd, 12)? };
    let traks: Vec<&[u8]> = children(&moov).filter(|(k, _)| k == b"trak").map(|(_, p)| p).collect();
    let handler =
        |t: &[u8]| boxpath(t, &[b"mdia", b"hdlr"]).and_then(|h| h.get(8..12)).map(|h| [h[0], h[1], h[2], h[3]]);
    let track_id = |t: &[u8]| -> Option<u32> {
        let tkhd = child(t, b"tkhd")?;
        u32_at(tkhd, if tkhd.first() == Some(&1) { 20 } else { 12 }).ok()
    };
    let audio = *traks.iter().find(|t| handler(t) == Some(*b"soun")).ok_or_else(|| bad("no audio track"))?;
    let (samples, stbl) = Samples::parse(audio)?;
    let stsd = child(stbl, b"stsd").ok_or_else(|| bad("no stsd"))?;
    let (entry_kind, entry) = children(stsd.get(8..).unwrap_or(&[])).next().ok_or_else(|| bad("empty stsd"))?;
    let format = match &entry_kind {
        b"mp4a" => Format::Aac,
        b"aavd" => Format::Aax,
        k => return Err(Error::Unsupported(format!("MP4 codec {}", String::from_utf8_lossy(k)))),
    };
    let skip = match u16_at(entry, 8)? {
        0 => 28,
        1 => 44,
        2 => 64,
        _ => return Err(bad("unknown sound description version")),
    };
    let boxes = entry.get(skip..).unwrap_or(&[]);
    let esds = child(boxes, b"esds").or_else(|| boxpath(boxes, &[b"wave", b"esds"])).ok_or_else(|| bad("no esds"))?;
    let asc = esds_asc(esds)?;
    let (rate, channels) = asc_info(&asc)?;
    let adrm = child(boxes, b"adrm").map(<[u8]>::to_vec);
    if format == Format::Aax && adrm.is_none() {
        return Err(bad("encrypted audio without adrm box"));
    }

    let mut found = Found::default();
    if let Some(meta) = boxpath(&moov, &[b"udta", b"meta"]) {
        if let Some(list) = child(meta_children(meta), b"ilst") {
            ilst(&mut found, list);
        }
    }
    if let Some(meta) = boxpath(audio, &[b"udta", b"meta"]) {
        if let Some(list) = child(meta_children(meta), b"ilst") {
            ilst(&mut found, list);
        }
    }

    // Encoder delay and length: edit list, else iTunSMPB, else the samples.
    let to_rate = |t: u64, ts: u32| t * rate as u64 / ts.max(1) as u64;
    let elst = boxpath(audio, &[b"edts", b"elst"]).and_then(|e| {
        let v1 = e.first() == Some(&1);
        let n = u32_at(e, 4).ok()? as usize;
        (0..n).find_map(|i| {
            let (dur, media) = if v1 {
                (u64_at(e, 8 + 20 * i).ok()?, u64_at(e, 16 + 20 * i).ok()? as i64)
            } else {
                (u32_at(e, 8 + 12 * i).ok()? as u64, u32_at(e, 12 + 12 * i).ok()? as i32 as i64)
            };
            (media >= 0).then_some((dur, media as u64))
        })
    });
    let smpb = found.entries.iter().find(|(k, _)| k == "ITUNSMPB").and_then(|(_, v)| itunsmpb(v));
    let total_media = samples.end_time();
    let (priming, frames) = match (elst, smpb) {
        (Some((dur, media)), _) if dur > 0 => (media, Some(to_rate(dur, movie_ts))),
        (Some((_, media)), _) => (media, Some(to_rate(total_media.saturating_sub(media), samples.timescale))),
        (None, Some((p, total))) => (p * samples.timescale as u64 / rate as u64, Some(total)),
        (None, None) => (0, Some(to_rate(total_media, samples.timescale))),
    };
    found.entries.retain(|(k, _)| k != "ITUNSMPB");

    // Chapters: a text track referenced by `tref/chap`, else Nero `chpl`.
    let mut starts: Vec<(u64, String)> = Vec::new();
    let chap_ids: Vec<u32> = boxpath(audio, &[b"tref", b"chap"])
        .map(|c| c.chunks_exact(4).map(|b| u32::from_be_bytes(b.try_into().unwrap())).collect())
        .unwrap_or_default();
    if let Some(text) = traks.iter().find(|t| track_id(t).is_some_and(|id| chap_ids.contains(&id))) {
        if let Ok((ts, _)) = Samples::parse(text) {
            for i in 0..ts.sizes.len() {
                let size = ts.sizes[i].min(4096) as usize;
                let mut b = vec![0u8; size];
                f.seek(SeekFrom::Start(ts.offsets[i]))?;
                if f.read_exact(&mut b).is_err() || b.len() < 2 {
                    continue;
                }
                let n = (u16::from_be_bytes([b[0], b[1]]) as usize).min(b.len() - 2);
                let raw = &b[2..2 + n];
                let title = if raw.starts_with(&[0xfe, 0xff]) {
                    let u: Vec<u16> = raw[2..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
                    String::from_utf16_lossy(&u)
                } else {
                    String::from_utf8_lossy(raw).into_owned()
                };
                starts.push((to_rate(ts.time_of(i), ts.timescale), title.trim().to_string()));
            }
        }
    } else if let Some(chpl) = boxpath(&moov, &[b"udta", b"chpl"]) {
        let mut i = if chpl.first() == Some(&1) { 8 } else { 4 };
        let n = *chpl.get(i).unwrap_or(&0) as usize;
        i += 1;
        for _ in 0..n {
            let (Ok(t), Some(&len)) = (u64_at(chpl, i), chpl.get(i + 8)) else { break };
            let Some(title) = chpl.get(i + 9..i + 9 + len as usize) else { break };
            starts.push((t * rate as u64 / 10_000_000, String::from_utf8_lossy(title).trim().to_string()));
            i += 9 + len as usize;
        }
    }
    let end = frames.unwrap_or(0);
    let chapters = starts
        .iter()
        .enumerate()
        .map(|(i, (s, t))| Chapter {
            title: if t.is_empty() { format!("{}", i + 1) } else { t.clone() },
            start: *s,
            end: starts.get(i + 1).map(|n| n.0).unwrap_or(end),
        })
        .filter(|c| c.end > c.start)
        .collect();
    tracing::trace!("{}: brand {:?}", path.display(), String::from_utf8_lossy(&brand));
    Ok(Movie { format, rate, channels, asc, adrm, samples, priming, frames, found, chapters })
}

pub(crate) fn probe(path: &Path) -> Result<MediaInfo> {
    let mut f = File::open(path)?;
    let m = read_movie(path, &mut f)?;
    Ok(MediaInfo {
        format: m.format,
        sample_rate: m.rate,
        channels: m.channels,
        frames: m.frames,
        has_picture: !m.found.pictures.is_empty(),
        output_gain_db: 0.0,
        tags: m.found.into_tags(),
        chapters: m.chapters,
    })
}

pub(crate) fn picture(path: &Path) -> Result<Option<Picture>> {
    let mut f = File::open(path)?;
    Ok(crate::tags::best(read_movie(path, &mut f)?.found.pictures))
}

pub(crate) struct Mp4Source {
    file: File,
    m: Movie,
    key: Option<FileKey>,
    dec: Box<dyn symphonia::core::codecs::Decoder>,
    next: usize,
    buf: Vec<u8>,
    pcm: Option<SampleBuffer<f32>>,
}

fn aac_decoder(asc: &[u8], rate: u32) -> Result<Box<dyn symphonia::core::codecs::Decoder>> {
    let mut p = CodecParameters::new();
    p.for_codec(CODEC_TYPE_AAC).with_sample_rate(rate).with_extra_data(asc.to_vec().into_boxed_slice());
    symphonia::default::get_codecs().make(&p, &DecoderOptions::default()).map_err(|e| Error::Unsupported(e.to_string()))
}

impl Mp4Source {
    pub(crate) fn open(path: &Path, opts: &OpenOptions) -> Result<Self> {
        let mut file = File::open(path)?;
        let m = read_movie(path, &mut file)?;
        let key = match &m.adrm {
            None => None,
            Some(adrm) => {
                let act = opts.activation_bytes.ok_or_else(|| {
                    Error::Key("Audible file: set the activation bytes in prmp.toml ([audible])".into())
                })?;
                Some(aax::file_key(adrm, act)?)
            }
        };
        let dec = aac_decoder(&m.asc, m.rate)?;
        Ok(Mp4Source { file, m, key, dec, next: 0, buf: Vec::new(), pcm: None })
    }

    fn position_of(&self, idx: usize) -> i64 {
        let s = &self.m.samples;
        let t = s.time_of(idx) as i64 - self.m.priming as i64;
        t * self.m.rate as i64 / s.timescale.max(1) as i64
    }
}

impl Source for Mp4Source {
    fn sample_rate(&self) -> u32 {
        self.m.rate
    }

    fn total(&self) -> Option<u64> {
        self.m.frames
    }

    fn seek(&mut self, target: u64) -> Result<()> {
        let s = &self.m.samples;
        let t = target * s.timescale as u64 / self.m.rate as u64 + self.m.priming;
        // One frame early: AAC frames overlap their neighbours.
        self.next = s.index_at(t).saturating_sub(1);
        self.dec.reset();
        Ok(())
    }

    fn next(&mut self, out: &mut Vec<f32>) -> Result<Option<(u64, usize)>> {
        loop {
            let i = self.next;
            if i >= self.m.samples.sizes.len() {
                return Ok(None);
            }
            self.next += 1;
            let size = self.m.samples.sizes[i];
            if size > MAX_SAMPLE {
                return Err(bad("sample too large"));
            }
            self.buf.resize(size as usize, 0);
            self.file.seek(SeekFrom::Start(self.m.samples.offsets[i]))?;
            if let Err(e) = self.file.read_exact(&mut self.buf) {
                if e.kind() == std::io::ErrorKind::UnexpectedEof {
                    return Ok(None); // truncated file
                }
                return Err(e.into());
            }
            if let Some(k) = &self.key {
                aax::decrypt(k, &mut self.buf);
            }
            let start = self.position_of(i);
            let pkt = Packet::new_from_slice(0, i as u64, 1024, &self.buf);
            let decoded: AudioBufferRef = match self.dec.decode(&pkt) {
                Ok(d) => d,
                Err(e) => {
                    tracing::debug!("AAC decode error in sample {i}: {e}");
                    continue;
                }
            };
            let frames = decoded.frames();
            let spec = *decoded.spec();
            if self.pcm.as_ref().is_none_or(|b| b.capacity() < decoded.capacity() * spec.channels.count()) {
                self.pcm = Some(SampleBuffer::new(decoded.capacity() as u64, spec));
            }
            let pcm = self.pcm.as_mut().unwrap();
            pcm.copy_interleaved_ref(decoded);
            let ch = spec.channels.count();
            // Samples before the start of the stream (encoder delay) go.
            let skip = (-start).clamp(0, frames as i64) as usize;
            if skip == frames {
                continue;
            }
            push_stereo(out, &pcm.samples()[skip * ch..frames * ch], ch, &[]);
            return Ok(Some(((start + skip as i64) as u64, frames - skip)));
        }
    }
}

/// Writes small MP4/AAX files for tests (from raw AAC frames).
#[cfg(test)]
pub(crate) mod writer {
    use super::*;

    fn bx(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut v = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
        v.extend_from_slice(kind);
        v.extend_from_slice(payload);
        v
    }

    fn full(kind: &[u8; 4], version: u8, payload: &[u8]) -> Vec<u8> {
        let mut p = vec![version, 0, 0, 0];
        p.extend_from_slice(payload);
        bx(kind, &p)
    }

    fn cat(parts: &[Vec<u8>]) -> Vec<u8> {
        parts.concat()
    }

    fn be32(v: u32) -> [u8; 4] {
        v.to_be_bytes()
    }

    /// Raw AAC frames and the AudioSpecificConfig from an ADTS stream.
    pub(crate) fn from_adts(adts: &[u8]) -> (Vec<Vec<u8>>, Vec<u8>, u32) {
        const RATES: [u32; 13] =
            [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350];
        let mut frames = Vec::new();
        let mut i = 0;
        let mut asc = Vec::new();
        let mut rate = 0;
        while i + 7 <= adts.len() {
            let h = &adts[i..];
            assert!(h[0] == 0xff && h[1] & 0xf0 == 0xf0, "ADTS sync");
            let protection_absent = h[1] & 1 == 1;
            let profile = (h[2] >> 6) as u16;
            let fi = ((h[2] >> 2) & 0xf) as u16;
            let ch = (((h[2] & 1) << 2) | (h[3] >> 6)) as u16;
            let len = (((h[3] & 3) as usize) << 11) | ((h[4] as usize) << 3) | (h[5] as usize >> 5);
            let hdr = if protection_absent { 7 } else { 9 };
            frames.push(h[hdr..len].to_vec());
            let v = ((profile + 1) << 11) | (fi << 7) | (ch << 3);
            asc = v.to_be_bytes().to_vec();
            rate = RATES[fi as usize];
            i += len;
        }
        (frames, asc, rate)
    }

    pub(crate) struct Spec<'a> {
        pub frames: &'a [Vec<u8>],
        pub asc: &'a [u8],
        pub rate: u32,
        pub channels: u16,
        /// `adrm` payload: write an encrypted (AAX) file.
        pub adrm: Option<&'a [u8]>,
        pub chapters: &'a [(u64, &'a str)],
        pub tags: &'a [(&'a [u8; 4], &'a str)],
        /// Encoder delay as an edit list.
        pub priming: u32,
    }

    fn esds(asc: &[u8]) -> Vec<u8> {
        let dsi = cat(&[vec![0x05, asc.len() as u8], asc.to_vec()]);
        let mut dcd = vec![0x40, 0x15, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        dcd.extend_from_slice(&dsi);
        let dcd = cat(&[vec![0x04, dcd.len() as u8], dcd]);
        let mut es = vec![0, 1, 0];
        es.extend_from_slice(&dcd);
        es.extend_from_slice(&[0x06, 1, 2]);
        full(b"esds", 0, &cat(&[vec![0x03, es.len() as u8], es]))
    }

    fn stbl(entry: Vec<u8>, sizes: &[u32], first_offset: u32, durations: &[u32]) -> Vec<u8> {
        let mut stts = Vec::new();
        let mut runs: Vec<(u32, u32)> = Vec::new();
        for &d in durations {
            match runs.last_mut() {
                Some((c, dd)) if *dd == d => *c += 1,
                _ => runs.push((1, d)),
            }
        }
        stts.extend_from_slice(&be32(runs.len() as u32));
        for (c, d) in runs {
            stts.extend_from_slice(&be32(c));
            stts.extend_from_slice(&be32(d));
        }
        let mut stsz = cat(&[be32(0).to_vec(), be32(sizes.len() as u32).to_vec()]);
        for s in sizes {
            stsz.extend_from_slice(&be32(*s));
        }
        // One chunk with all samples.
        let stsc = cat(&[be32(1).to_vec(), be32(1).to_vec(), be32(sizes.len() as u32).to_vec(), be32(1).to_vec()]);
        let stco = cat(&[be32(1).to_vec(), be32(first_offset).to_vec()]);
        bx(
            b"stbl",
            &cat(&[
                full(b"stsd", 0, &cat(&[be32(1).to_vec(), entry])),
                full(b"stts", 0, &stts),
                full(b"stsc", 0, &stsc),
                full(b"stsz", 0, &stsz),
                full(b"stco", 0, &stco),
            ]),
        )
    }

    fn trak(id: u32, handler: &[u8; 4], timescale: u32, duration: u32, stbl: Vec<u8>, extra: Vec<u8>) -> Vec<u8> {
        let mut tkhd = vec![0u8; 80];
        tkhd[8..12].copy_from_slice(&be32(id));
        let mut mdhd = vec![0u8; 20];
        mdhd[8..12].copy_from_slice(&be32(timescale));
        mdhd[12..16].copy_from_slice(&be32(duration));
        let mut hdlr = vec![0u8; 4];
        hdlr.extend_from_slice(handler);
        hdlr.extend_from_slice(&[0u8; 13]);
        let dinf = bx(b"dinf", &full(b"dref", 0, &cat(&[be32(1).to_vec(), full(b"url ", 0, &[])])));
        let minf = bx(b"minf", &cat(&[dinf, stbl]));
        let mdia = bx(b"mdia", &cat(&[full(b"mdhd", 0, &mdhd), full(b"hdlr", 0, &hdlr), minf]));
        bx(b"trak", &cat(&[full(b"tkhd", 0, &tkhd), extra, mdia]))
    }

    /// Build the file. Encrypts the frames when `adrm` is set, using `key`.
    pub(crate) fn write(s: &Spec, key: Option<&FileKey>) -> Vec<u8> {
        let ftyp =
            bx(b"ftyp", if s.adrm.is_some() { b"aax \0\0\0\x01aax M4A " } else { b"M4A \0\0\0\x01M4A mp42isom" });
        // mdat: audio frames, then chapter texts.
        let mut data = Vec::new();
        let mut sizes = Vec::new();
        for f in s.frames {
            let mut f = f.clone();
            if let Some(k) = key {
                crate::aax::testing::encrypt(k, &mut f);
            }
            sizes.push(f.len() as u32);
            data.extend(f);
        }
        let audio_off = ftyp.len() as u32 + 8;
        let text_off = audio_off + data.len() as u32;
        let mut text_sizes = Vec::new();
        for (_, t) in s.chapters {
            let mut v = (t.len() as u16).to_be_bytes().to_vec();
            v.extend_from_slice(t.as_bytes());
            text_sizes.push(v.len() as u32);
            data.extend(v);
        }
        let mdat = bx(b"mdat", &data);
        let n = s.frames.len() as u32;
        let total = n * 1024;

        let mut entry = vec![0u8; 28];
        entry[7] = 1;
        entry[16..18].copy_from_slice(&s.channels.to_be_bytes());
        entry[18..20].copy_from_slice(&16u16.to_be_bytes());
        entry[24..28].copy_from_slice(&(s.rate << 16).to_be_bytes());
        entry.extend(esds(s.asc));
        if let Some(a) = s.adrm {
            entry.extend(bx(b"adrm", a));
        }
        let entry = bx(if s.adrm.is_some() { b"aavd" } else { b"mp4a" }, &entry);
        let mut extra = Vec::new();
        if !s.chapters.is_empty() {
            extra.extend(bx(b"tref", &bx(b"chap", &be32(2))));
        }
        if s.priming > 0 {
            let mut e = be32(1).to_vec();
            e.extend_from_slice(&be32(total - s.priming));
            e.extend_from_slice(&be32(s.priming));
            e.extend_from_slice(&be32(0x0001_0000));
            extra.extend(bx(b"edts", &full(b"elst", 0, &e)));
        }
        let audio = trak(1, b"soun", s.rate, total, stbl(entry, &sizes, audio_off, &vec![1024; n as usize]), extra);
        let mut traks = audio;
        if !s.chapters.is_empty() {
            let mut durs = Vec::new();
            for (i, (start, _)) in s.chapters.iter().enumerate() {
                let next = s.chapters.get(i + 1).map(|c| c.0).unwrap_or(total as u64);
                durs.push((next - start) as u32);
            }
            let text_entry = bx(b"text", &[0u8; 8]);
            traks.extend(trak(2, b"text", s.rate, total, stbl(text_entry, &text_sizes, text_off, &durs), vec![]));
        }
        let mut items = Vec::new();
        for (k, v) in s.tags {
            let mut d = be32(1).to_vec();
            d.extend_from_slice(&[0, 0, 0, 0]);
            d.extend_from_slice(v.as_bytes());
            items.extend(bx(k, &bx(b"data", &d)));
        }
        let mut hdlr = vec![0u8; 4];
        hdlr.extend_from_slice(b"mdir");
        hdlr.extend_from_slice(b"appl");
        hdlr.extend_from_slice(&[0u8; 9]);
        let udta = bx(b"udta", &full(b"meta", 0, &cat(&[full(b"hdlr", 0, &hdlr), bx(b"ilst", &items)])));
        let mut mvhd = vec![0u8; 96];
        mvhd[8..12].copy_from_slice(&be32(s.rate));
        mvhd[12..16].copy_from_slice(&be32(total - s.priming));
        mvhd[16..20].copy_from_slice(&be32(0x0001_0000));
        mvhd[20] = 1;
        mvhd[92..96].copy_from_slice(&be32(3));
        let moov = bx(b"moov", &cat(&[full(b"mvhd", 0, &mvhd), traks, udta]));
        cat(&[ftyp, mdat, moov])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asc_and_smpb() {
        assert_eq!(asc_info(&[0x12, 0x10]).unwrap(), (44100, 2));
        assert_eq!(asc_info(&[0x13, 0x88]).unwrap(), (22050, 1));
        assert!(asc_info(&[0x2b, 0x92, 0x08, 0x00]).is_err(), "HE-AAC is refused");
        assert_eq!(itunsmpb(" 00000000 00000840 000001CA 00000000003F31F6 00000000 00000000"), Some((0x840, 0x3f31f6)));
    }
}
