//! The titles of a Blu-ray image, read from its playlists
//! (`BDMV/PLAYLIST/*.mpls`): letting mpv open a disc to list them takes
//! seconds, and libbluray leaves out the titles of some discs (episodes on
//! discs of series among them), so only the whole disc could be played.
//!
//! A title here is a playlist; its id is the playlist's number, played as
//! `bd://mpls/<number>`. The image's UDF file system (1.02 to 2.60, with
//! the metadata partition of Blu-rays) is read just far enough to find the
//! playlists: the volume descriptors, the partition maps, the file set, and
//! the directories `BDMV` and `PLAYLIST`.

use super::dvd::{Segment, Title};
use std::io::{Read, Seek, SeekFrom};

const BLOCK: u64 = 2048;
/// The version of this reader and the DVD reader, kept with the titles
/// they read: titles read by an older one (or reported by mpv) are read
/// again. 2: with the segments of each title (0.6.12).
pub const READER: i64 = 2;
/// Playlists are a few kilobytes; directories rarely more.
const MAX_FILE: u64 = 1 << 20;
const MAX_PLAYLISTS: usize = 2000;
/// Shorter playlists are menus, logos and warnings.
const MIN_TITLE_MS: u64 = 20_000;
/// A playlist that plays the same clip more than this often is a loop or
/// one of the decoys some discs carry.
const MAX_REPEATS: usize = 2;

fn le16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn le32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn le64(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

fn be16(b: &[u8], at: usize) -> Option<u32> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?) as u32)
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// A partition as the partition maps of the volume name it.
#[derive(Debug, Clone)]
enum Part {
    /// Logical block n is sector `start + n`.
    Physical { start: u64 },
    /// Logical block n lies `n` blocks into the metadata file, whose
    /// extents are given as (first sector, bytes).
    Metadata { extents: Vec<(u64, u64)> },
}

/// Where a file's data is.
#[derive(Debug)]
enum Ads {
    Inline(Vec<u8>),
    /// (partition, block, bytes); no partition: not recorded (zeros).
    Extents(Vec<(Option<u16>, u32, u32)>),
}

#[derive(Debug)]
struct Entry {
    size: u64,
    ads: Ads,
}

#[derive(Debug, Clone, Copy)]
struct Icb {
    part: u16,
    block: u32,
}

struct Udf<'a, R> {
    r: &'a mut R,
    parts: Vec<Part>,
    root: Icb,
}

fn read_at<R: Read + Seek>(r: &mut R, sector: u64, len: usize) -> Option<Vec<u8>> {
    r.seek(SeekFrom::Start(sector.checked_mul(BLOCK)?)).ok()?;
    let mut buf = vec![0; len];
    r.read_exact(&mut buf).ok()?;
    Some(buf)
}

fn tag(b: &[u8]) -> Option<u16> {
    le16(b, 0)
}

/// A file entry (or extended file entry) in `b`, read from partition
/// `part` (short allocation descriptors point into it).
fn parse_entry(b: &[u8], part: u16) -> Option<(Entry, Vec<(u16, u32)>)> {
    let (ea, ads_at) = match tag(b)? {
        261 => (168, 176),
        266 => (208, 216),
        _ => return None,
    };
    let l_ea = le32(b, ea)? as usize;
    let l_ad = le32(b, ea + 4)? as usize;
    let start = ads_at + l_ea;
    let ads = b.get(start..start.checked_add(l_ad)?)?;
    let size = le64(b, 56)?;
    let mut more = Vec::new();
    let ads = match le16(b, 34)? & 7 {
        3 => Ads::Inline(ads.to_vec()),
        kind @ (0 | 1) => {
            let mut out = Vec::new();
            ad_list(ads, kind, part, &mut out, &mut more)?;
            Ads::Extents(out)
        }
        _ => return None,
    };
    Some((Entry { size, ads }, more))
}

/// Allocation descriptors (short: 0, long: 1); continuations (more
/// descriptors elsewhere) are collected in `more`.
#[allow(clippy::type_complexity)]
fn ad_list(
    b: &[u8],
    kind: u16,
    part: u16,
    out: &mut Vec<(Option<u16>, u32, u32)>,
    more: &mut Vec<(u16, u32)>,
) -> Option<()> {
    let size = if kind == 0 { 8 } else { 16 };
    for ad in b.chunks_exact(size) {
        let raw = le32(ad, 0)?;
        let (len, what) = (raw & 0x3fff_ffff, raw >> 30);
        if len == 0 {
            break;
        }
        let block = le32(ad, 4)?;
        let p = if kind == 0 { part } else { le16(ad, 8)? };
        match what {
            0 => out.push((Some(p), block, len)),
            3 => {
                more.push((p, block));
                break;
            }
            _ => out.push((None, 0, len)),
        }
    }
    Some(())
}

impl<'a, R: Read + Seek> Udf<'a, R> {
    fn open(r: &'a mut R) -> Option<Self> {
        let end = r.seek(SeekFrom::End(0)).ok()? / BLOCK;
        let avdp = [256, end.saturating_sub(257), end.saturating_sub(1)]
            .into_iter()
            .find_map(|s| read_at(r, s, BLOCK as usize).filter(|b| tag(b) == Some(2)))?;
        let (len, loc) = (le32(&avdp, 16)? as u64, le32(&avdp, 20)? as u64);
        let mut partitions = Vec::new();
        let mut lvd = None;
        for s in loc..loc + (len / BLOCK).min(64) {
            let b = read_at(r, s, BLOCK as usize)?;
            match tag(&b)? {
                5 => partitions.push((le16(&b, 22)?, le32(&b, 188)? as u64)),
                6 => lvd = Some(b),
                8 => break,
                _ => {}
            }
        }
        let lvd = lvd?;
        if le32(&lvd, 212)? as u64 != BLOCK {
            return None;
        }
        let fsd = Icb { block: le32(&lvd, 252)?, part: le16(&lvd, 256)? };
        let start_of = |n: u16| partitions.iter().find(|p| p.0 == n).map(|p| p.1);
        let mut parts = Vec::new();
        let mut metadata = Vec::new();
        let mut at = 440;
        for _ in 0..le32(&lvd, 268)?.min(16) {
            let (kind, len) = (*lvd.get(at)?, *lvd.get(at + 1)? as usize);
            match kind {
                1 => parts.push(Part::Physical { start: start_of(le16(&lvd, at + 4)?)? }),
                2 => {
                    let id = lvd.get(at + 5..at + 28)?;
                    let start = start_of(le16(&lvd, at + 38)?)?;
                    if id.starts_with(b"*UDF Metadata Partition") {
                        metadata.push((parts.len(), start, le32(&lvd, at + 40)?, le32(&lvd, at + 44)?));
                        parts.push(Part::Metadata { extents: Vec::new() });
                    } else if id.starts_with(b"*UDF Sparable Partition") {
                        // Spared blocks are not followed: pressed discs
                        // and images have none.
                        parts.push(Part::Physical { start });
                    } else {
                        return None;
                    }
                }
                _ => return None,
            }
            if len == 0 {
                break;
            }
            at += len;
        }
        // The metadata file (or its mirror) lies in the physical partition.
        for (i, start, file, mirror) in metadata {
            let extents = [file, mirror].into_iter().find_map(|f| {
                let b = read_at(r, start + f as u64, BLOCK as usize)?;
                let (e, _) = parse_entry(&b, 0)?;
                let Ads::Extents(x) = e.ads else { return None };
                let x: Vec<_> = x.iter().filter_map(|(p, b, l)| p.map(|_| (start + *b as u64, *l as u64))).collect();
                (!x.is_empty()).then_some(x)
            })?;
            parts[i] = Part::Metadata { extents };
        }
        let mut udf = Udf { r, parts, root: fsd };
        let b = udf.blocks(fsd, BLOCK as usize)?;
        if tag(&b)? != 256 {
            return None;
        }
        udf.root = Icb { block: le32(&b, 404)?, part: le16(&b, 408)? };
        Some(udf)
    }

    /// The sector of logical block `block` of partition `part`.
    fn sector(&self, part: u16, block: u32) -> Option<u64> {
        match self.parts.get(part as usize)? {
            Part::Physical { start } => Some(start + block as u64),
            Part::Metadata { extents } => {
                let mut off = block as u64 * BLOCK;
                for (first, len) in extents {
                    if off < *len {
                        return Some(first + off / BLOCK);
                    }
                    off -= len;
                }
                None
            }
        }
    }

    /// `len` bytes from block `at.block` of partition `at.part` on.
    fn blocks(&mut self, at: Icb, len: usize) -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity(len);
        let mut block = at.block;
        while out.len() < len {
            let s = self.sector(at.part, block)?;
            let b = read_at(self.r, s, BLOCK as usize)?;
            let take = (len - out.len()).min(BLOCK as usize);
            out.extend_from_slice(&b[..take]);
            block = block.checked_add(1)?;
        }
        Some(out)
    }

    fn entry(&mut self, icb: Icb) -> Option<Entry> {
        let b = self.blocks(icb, BLOCK as usize)?;
        let (mut e, mut more) = parse_entry(&b, icb.part)?;
        // Allocation descriptors continued in extent descriptors (tag 258).
        let kind = le16(&b, 34)? & 7;
        for _ in 0..64 {
            let Some((part, block)) = more.pop() else { break };
            let b = self.blocks(Icb { part, block }, BLOCK as usize)?;
            if tag(&b)? != 258 {
                return None;
            }
            let l = le32(&b, 20)? as usize;
            let Ads::Extents(out) = &mut e.ads else { return None };
            ad_list(b.get(24..24 + l)?, kind, icb.part, out, &mut more)?;
        }
        Some(e)
    }

    fn data(&mut self, e: &Entry) -> Option<Vec<u8>> {
        if e.size > MAX_FILE {
            return None;
        }
        let size = e.size as usize;
        let mut out = match &e.ads {
            Ads::Inline(d) => d.clone(),
            Ads::Extents(x) => {
                let mut out = Vec::with_capacity(size);
                for (part, block, len) in x {
                    let want = (*len as usize).min(size.saturating_sub(out.len()));
                    if want == 0 {
                        break;
                    }
                    match part {
                        Some(part) => out.extend(self.blocks(Icb { part: *part, block: *block }, want)?),
                        None => out.resize(out.len() + want, 0),
                    }
                }
                out
            }
        };
        out.truncate(size);
        Some(out)
    }

    /// The entries of a directory: (name, is a directory, where).
    fn dir(&mut self, icb: Icb) -> Option<Vec<(String, bool, Icb)>> {
        let e = self.entry(icb)?;
        let d = self.data(&e)?;
        let mut out = Vec::new();
        let mut at = 0;
        while at + 38 <= d.len() {
            if tag(&d[at..])? != 257 {
                break;
            }
            let chars = d[at + 18];
            let l_fi = d[at + 19] as usize;
            let child = Icb { block: le32(&d, at + 24)?, part: le16(&d, at + 28)? };
            let l_iu = le16(&d, at + 36)? as usize;
            let name = d.get(at + 38 + l_iu..at + 38 + l_iu + l_fi)?;
            if chars & 0x0c == 0 {
                out.push((dstring(name), chars & 0x02 != 0, child));
            }
            at += (38 + l_iu + l_fi + 3) & !3;
        }
        Some(out)
    }

    fn find(&mut self, at: Icb, name: &str, want_dir: bool) -> Option<Icb> {
        self.dir(at)?.into_iter().find(|(n, d, _)| *d == want_dir && n.eq_ignore_ascii_case(name)).map(|e| e.2)
    }
}

/// A file identifier (OSTA compressed Unicode: 8 or 16 bits a character).
fn dstring(b: &[u8]) -> String {
    match b.split_first() {
        Some((8, rest)) => rest.iter().map(|&c| c as char).collect(),
        Some((16, rest)) => char::decode_utf16(rest.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])))
            .map(|c| c.unwrap_or('\u{fffd}'))
            .collect(),
        _ => String::new(),
    }
}

/// One playlist: the clips it plays (name, in, out at 45 kHz) and its
/// chapter marks.
#[derive(Debug, Clone, PartialEq)]
pub struct Playlist {
    pub number: u32,
    pub clips: Vec<(String, u32, u32)>,
    pub chapters: u32,
    /// The main video stream (of the first clip), if the playlist says.
    pub video: Option<StreamVideo>,
}

/// A Blu-ray video stream's attributes (from the playlist's stream table).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StreamVideo {
    /// 0x02 MPEG-2, 0x1B H.264, 0x24 HEVC, 0xEA VC-1.
    pub coding: u8,
    /// 1 480i, 2 576i, 3 480p, 4 1080i, 5 720p, 6 1080p, 7 576p, 8 2160p.
    pub format: u8,
    /// 1 23.976, 2 24, 3 25, 4 29.97, 6 50, 7 59.94.
    pub rate: u8,
    /// HEVC only: 0 SDR, 1 HDR10, 2 Dolby Vision, …
    pub dynamic_range: Option<u8>,
}

impl StreamVideo {
    pub fn source(&self) -> Option<super::picture::Source> {
        let (width, height, interlaced) = match self.format {
            1 => (720, 480, true),
            2 => (720, 576, true),
            3 => (720, 480, false),
            4 => (1920, 1080, true),
            5 => (1280, 720, false),
            6 => (1920, 1080, false),
            7 => (720, 576, false),
            8 => (3840, 2160, false),
            _ => return None,
        };
        let fps = match self.rate {
            1 => Some(24000.0 / 1001.0),
            2 => Some(24.0),
            3 => Some(25.0),
            4 => Some(30000.0 / 1001.0),
            6 => Some(50.0),
            7 => Some(60000.0 / 1001.0),
            _ => None,
        };
        let codec = match self.coding {
            0x01 | 0x02 => Some("mpeg2video"),
            0x1B => Some("h264"),
            0x24 => Some("hevc"),
            0xEA => Some("vc1"),
            _ => None,
        };
        Some(super::picture::Source {
            width,
            height,
            fps,
            interlaced,
            codec: codec.map(str::to_string),
            hdr: Some(self.dynamic_range.is_some_and(|d| d != 0)),
            // UHD discs: HDR10 or Dolby Vision, both PQ.
            hlg: false,
        })
    }
}

/// The first video stream in the stream table of the play item at `at`.
fn stream_video(b: &[u8], at: usize) -> Option<StreamVideo> {
    let multi_angle = (be16(b, at + 11)? >> 4) & 1 == 1;
    let mut stn = at + 34;
    if multi_angle {
        let angles = *b.get(stn)? as usize;
        stn += 2 + angles.saturating_sub(1) * 10;
    }
    if *b.get(stn + 4)? == 0 {
        return None;
    }
    let entry = stn + 16;
    let attrs = entry + 1 + *b.get(entry)? as usize;
    let len = *b.get(attrs)? as usize;
    let a = b.get(attrs + 1..attrs + 1 + len)?;
    let coding = *a.first()?;
    let fr = *a.get(1)?;
    Some(StreamVideo {
        coding,
        format: fr >> 4,
        rate: fr & 0x0f,
        dynamic_range: if coding == 0x24 { a.get(2).map(|d| d >> 4) } else { None },
    })
}

impl Playlist {
    pub fn length_ms(&self) -> u64 {
        self.clips.iter().map(|(_, i, o)| o.saturating_sub(*i) as u64).sum::<u64>() / 45
    }

    /// The parts of clips it plays.
    pub fn segments(&self) -> Vec<Segment> {
        self.clips
            .iter()
            .map(|(name, i, o)| {
                // Clips are named by five digits; anything else by its bytes.
                let src = name.parse().unwrap_or_else(|_| {
                    name.bytes().fold(1u64 << 32, |h, b| h.wrapping_mul(31).wrapping_add(b as u64) | 1 << 32)
                });
                Segment { src, start: *i as u64, end: (*o).max(*i) as u64, ms: o.saturating_sub(*i) as u64 / 45 }
            })
            .collect()
    }
}

/// Read an `.mpls` file.
pub fn parse_mpls(number: u32, b: &[u8]) -> Option<Playlist> {
    if b.get(0..4)? != b"MPLS" {
        return None;
    }
    let list = be32(b, 8)? as usize;
    let marks = be32(b, 12)? as usize;
    let n = be16(b, list + 6)?;
    let mut clips = Vec::with_capacity(n as usize);
    let mut at = list + 10;
    let mut video = None;
    for i in 0..n {
        if i == 0 {
            video = stream_video(b, at);
        }
        let len = be16(b, at)? as usize;
        let name = std::str::from_utf8(b.get(at + 2..at + 7)?).ok()?.to_string();
        clips.push((name, be32(b, at + 14)?, be32(b, at + 18)?));
        at += 2 + len;
    }
    // Entry marks (type 1) are the chapters.
    let chapters = match be16(b, marks + 4) {
        Some(n) => (0..n as usize).filter(|i| b.get(marks + 6 + i * 14 + 1) == Some(&1)).count() as u32,
        None => 0,
    };
    Some(Playlist { number, clips, chapters, video })
}

/// The playlists of a Blu-ray image, by number; `None` if the image is
/// not one we can read.
pub fn playlists<R: Read + Seek>(r: &mut R) -> Option<Vec<Playlist>> {
    let mut udf = Udf::open(r)?;
    let bdmv = udf.find(udf.root, "BDMV", true)?;
    let dir = udf.find(bdmv, "PLAYLIST", true)?;
    let mut files: Vec<(u32, Icb)> = udf
        .dir(dir)?
        .into_iter()
        .filter(|(n, d, _)| !d && n.len() == 10 && n.to_ascii_lowercase().ends_with(".mpls"))
        .filter_map(|(n, _, at)| Some((n[..5].parse().ok()?, at)))
        .collect();
    files.sort_by_key(|f| f.0);
    files.truncate(MAX_PLAYLISTS);
    let mut out = Vec::new();
    for (number, at) in files {
        let Some(e) = udf.entry(at) else { continue };
        if let Some(p) = udf.data(&e).and_then(|d| parse_mpls(number, &d)) {
            out.push(p);
        }
    }
    Some(out)
}

/// What the picture of playlist `number` (else of the longest one) is.
pub fn source(path: &std::path::Path, number: Option<u32>) -> Option<super::picture::Source> {
    let mut f = std::io::BufReader::new(std::fs::File::open(path).ok()?);
    let lists = playlists(&mut f)?;
    let list = match number {
        Some(n) => lists.iter().find(|p| p.number == n),
        None => lists.iter().max_by_key(|p| p.length_ms()),
    }?;
    list.video?.source()
}

/// The titles worth offering: long enough, without loops, each clip
/// sequence once (the lowest playlist number of equal ones).
pub fn titles_of(playlists: &[Playlist]) -> Vec<Title> {
    let mut seen = std::collections::HashSet::new();
    playlists
        .iter()
        .filter(|p| p.length_ms() >= MIN_TITLE_MS)
        .filter(|p| {
            let mut count = std::collections::HashMap::new();
            p.clips.iter().all(|c| {
                let n = count.entry(&c.0).or_insert(0);
                *n += 1;
                *n <= MAX_REPEATS
            })
        })
        .filter(|p| seen.insert(p.clips.clone()))
        .map(|p| Title {
            id: p.number as i64,
            length_ms: Some(p.length_ms()),
            chapters: p.chapters,
            segments: p.segments(),
        })
        .collect()
}

/// The titles of the Blu-ray image at `path` (none: not readable, or no
/// playlist long enough).
pub fn read_titles(path: &std::path::Path) -> Option<Vec<Title>> {
    let mut f = std::io::BufReader::new(std::fs::File::open(path).ok()?);
    let t = titles_of(&playlists(&mut f)?);
    (!t.is_empty()).then_some(t)
}

/// Building images for tests: a UDF 2.50 volume with a metadata partition
/// (as on Blu-rays), files given by path.
#[cfg(test)]
pub(crate) mod image {
    const B: usize = 2048;
    const PART: usize = 300;
    const META_BLOCKS: usize = 64;
    /// The metadata partition's content starts at this physical block.
    const META_AT: usize = 2;

    fn crc(data: &[u8]) -> u16 {
        let mut c: u16 = 0;
        for &b in data {
            c ^= (b as u16) << 8;
            for _ in 0..8 {
                c = if c & 0x8000 != 0 { (c << 1) ^ 0x1021 } else { c << 1 };
            }
        }
        c
    }

    fn put16(b: &mut [u8], at: usize, v: u16) {
        b[at..at + 2].copy_from_slice(&v.to_le_bytes());
    }

    fn put32(b: &mut [u8], at: usize, v: u32) {
        b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }

    /// Finish a descriptor of `len` bytes: tag id, location, CRC, checksum.
    fn seal(d: &mut [u8], id: u16, location: u32, len: usize) {
        put16(d, 0, id);
        put16(d, 2, 3);
        put32(d, 12, location);
        let c = crc(&d[16..len]);
        put16(d, 8, c);
        put16(d, 10, (len - 16) as u16);
        d[4] = 0;
        d[4] = d[..16].iter().fold(0u8, |s, b| s.wrapping_add(*b));
    }

    fn entity(d: &mut [u8], at: usize, id: &str, suffix: &[u8]) {
        d[at + 1..at + 1 + id.len()].copy_from_slice(id.as_bytes());
        d[at + 24..at + 24 + suffix.len()].copy_from_slice(suffix);
    }

    pub enum Node {
        Dir(Vec<(String, Node)>),
        File(Vec<u8>),
    }

    struct Builder {
        img: Vec<u8>,
        /// Next free block of the metadata partition / of the physical one.
        meta_next: u32,
        phys_next: u32,
        /// Vary how entries are written, to read every kind.
        n: u32,
    }

    impl Builder {
        fn meta_block(&mut self, block: u32) -> &mut [u8] {
            let s = (PART + META_AT + block as usize) * B;
            &mut self.img[s..s + B]
        }

        fn phys_block(&mut self, block: u32) -> &mut [u8] {
            let s = (PART + block as usize) * B;
            &mut self.img[s..s + B]
        }

        /// A file entry at metadata block `at` for `data`: inline, in the
        /// metadata partition (short descriptors) or in the physical
        /// partition (long descriptors).
        fn entry(&mut self, at: u32, data: &[u8], dir: bool) {
            self.n += 1;
            let extended = self.n.is_multiple_of(2);
            let (ea, ads_at) = if extended { (208, 216) } else { (168, 176) };
            let mut d = vec![0u8; B];
            put16(&mut d, 20, 4);
            d[27] = if dir { 4 } else { 5 };
            put32(&mut d, 56, data.len() as u32);
            let ads: Vec<u8> = if data.len() <= 1000 && self.n.is_multiple_of(3) {
                put16(&mut d, 34, 3);
                data.to_vec()
            } else if dir {
                put16(&mut d, 34, 0);
                let mut ads = Vec::new();
                for chunk in data.chunks(B) {
                    let b = self.meta_next;
                    self.meta_next += 1;
                    self.meta_block(b)[..chunk.len()].copy_from_slice(chunk);
                    ads.extend((chunk.len() as u32).to_le_bytes());
                    ads.extend(b.to_le_bytes());
                }
                ads
            } else {
                put16(&mut d, 34, 1);
                let mut ads = Vec::new();
                // One extent per block, to read several.
                for chunk in data.chunks(B) {
                    let b = self.phys_next;
                    self.phys_next += 1;
                    self.phys_block(b)[..chunk.len()].copy_from_slice(chunk);
                    let mut ad = [0u8; 16];
                    put32(&mut ad, 0, chunk.len() as u32);
                    put32(&mut ad, 4, b);
                    put16(&mut ad, 8, 0);
                    ads.extend(ad);
                }
                ads
            };
            put32(&mut d, ea, 0);
            put32(&mut d, ea + 4, ads.len() as u32);
            d[ads_at..ads_at + ads.len()].copy_from_slice(&ads);
            seal(&mut d, if extended { 266 } else { 261 }, at, ads_at + ads.len());
            self.meta_block(at).copy_from_slice(&d);
        }

        fn fid(name: Option<&str>, dir: bool, parent: bool, icb: u32, out: &mut Vec<u8>) {
            let name: Vec<u8> = match name {
                Some(n) => std::iter::once(8u8).chain(n.bytes()).collect(),
                None => Vec::new(),
            };
            let len = (38 + name.len() + 3) & !3;
            let mut d = vec![0u8; len];
            put16(&mut d, 16, 1);
            d[18] = (if dir { 2 } else { 0 }) | (if parent { 8 } else { 0 });
            d[19] = name.len() as u8;
            put32(&mut d, 20, B as u32);
            put32(&mut d, 24, icb);
            put16(&mut d, 28, 1);
            d[38..38 + name.len()].copy_from_slice(&name);
            seal(&mut d, 257, icb, 38 + name.len());
            out.extend(d);
        }

        fn node(&mut self, node: &Node, parent: u32) -> u32 {
            let at = self.meta_next;
            self.meta_next += 1;
            match node {
                Node::File(data) => self.entry(at, data, false),
                Node::Dir(children) => {
                    let mut fids = Vec::new();
                    Self::fid(None, true, true, parent, &mut fids);
                    for (name, child) in children {
                        let icb = self.node(child, at);
                        Self::fid(Some(name), matches!(child, Node::Dir(_)), false, icb, &mut fids);
                    }
                    self.entry(at, &fids, true);
                }
            }
            at
        }
    }

    /// A UDF 2.50 image holding `root`.
    pub fn udf(root: &Node) -> Vec<u8> {
        let phys_blocks = 600;
        let mut b = Builder {
            img: vec![0; (PART + phys_blocks + 300) * B],
            meta_next: 1,
            phys_next: (META_AT + META_BLOCKS) as u32,
            n: 0,
        };
        for (i, id) in ["BEA01", "NSR03", "TEA01"].iter().enumerate() {
            let s = (16 + i) * B;
            b.img[s + 1..s + 6].copy_from_slice(id.as_bytes());
            b.img[s + 6] = 1;
        }
        // The file set and the tree, in the metadata partition.
        let root_icb = b.node(root, 0);
        let mut fsd = vec![0u8; B];
        put32(&mut fsd, 400, B as u32);
        put32(&mut fsd, 404, root_icb);
        put16(&mut fsd, 408, 1);
        seal(&mut fsd, 256, 0, 512);
        b.meta_block(0).copy_from_slice(&fsd);
        // The metadata file and its mirror, in the physical partition.
        for (block, kind) in [(0u32, 250u8), (1, 251)] {
            let mut d = vec![0u8; B];
            put16(&mut d, 20, 4);
            d[27] = kind;
            put32(&mut d, 56, (META_BLOCKS * B) as u32);
            put32(&mut d, 212, 8);
            put32(&mut d, 216, (META_BLOCKS * B) as u32);
            put32(&mut d, 220, META_AT as u32);
            seal(&mut d, 266, block, 224);
            b.phys_block(block).copy_from_slice(&d);
        }
        // Volume descriptors at 32: partition, logical volume, terminator.
        let mut pd = vec![0u8; B];
        put16(&mut pd, 22, 0);
        entity(&mut pd, 24, "+NSR03", &[]);
        put32(&mut pd, 184, 1);
        put32(&mut pd, 188, PART as u32);
        put32(&mut pd, 192, phys_blocks as u32);
        seal(&mut pd, 5, 32, 512);
        let mut lvd = vec![0u8; B];
        put32(&mut lvd, 212, B as u32);
        entity(&mut lvd, 216, "*OSTA UDF Compliant", &[0x50, 0x02]);
        put32(&mut lvd, 248, B as u32);
        put32(&mut lvd, 252, 0);
        put16(&mut lvd, 256, 1);
        put32(&mut lvd, 264, 6 + 64);
        put32(&mut lvd, 268, 2);
        lvd[440] = 1;
        lvd[441] = 6;
        put16(&mut lvd, 442, 1);
        put16(&mut lvd, 444, 0);
        let m = 446;
        lvd[m] = 2;
        lvd[m + 1] = 64;
        entity(&mut lvd, m + 4, "*UDF Metadata Partition", &[0x50, 0x02]);
        put16(&mut lvd, m + 36, 1);
        put16(&mut lvd, m + 38, 0);
        put32(&mut lvd, m + 40, 0);
        put32(&mut lvd, m + 44, 1);
        put32(&mut lvd, m + 48, u32::MAX);
        put32(&mut lvd, m + 52, 32);
        put16(&mut lvd, m + 56, 1);
        seal(&mut lvd, 6, 33, m + 64);
        let mut td = vec![0u8; B];
        seal(&mut td, 8, 34, 512);
        for (s, d) in [(32, pd), (33, lvd), (34, td)] {
            b.img[s * B..(s + 1) * B].copy_from_slice(&d);
        }
        let mut avdp = vec![0u8; B];
        put32(&mut avdp, 16, (3 * B) as u32);
        put32(&mut avdp, 20, 32);
        put32(&mut avdp, 24, (3 * B) as u32);
        put32(&mut avdp, 28, 32);
        seal(&mut avdp, 2, 256, 512);
        b.img[256 * B..257 * B].copy_from_slice(&avdp);
        b.img
    }

    /// An `.mpls` file playing `clips` (name, in, out at 45 kHz) with
    /// `chapters` entry marks.
    pub fn mpls(clips: &[(&str, u32, u32)], chapters: u16) -> Vec<u8> {
        let mut items = Vec::new();
        for (name, i, o) in clips {
            let mut it = vec![0u8; 2 + 20];
            it[0..2].copy_from_slice(&20u16.to_be_bytes());
            it[2..7].copy_from_slice(name.as_bytes());
            it[7..11].copy_from_slice(b"M2TS");
            it[14..18].copy_from_slice(&i.to_be_bytes());
            it[18..22].copy_from_slice(&o.to_be_bytes());
            items.extend(it);
        }
        let list = 58usize;
        let marks = list + 10 + items.len();
        let mut b = vec![0u8; marks + 6 + chapters as usize * 14];
        b[0..8].copy_from_slice(b"MPLS0200");
        b[8..12].copy_from_slice(&(list as u32).to_be_bytes());
        b[12..16].copy_from_slice(&(marks as u32).to_be_bytes());
        b[list + 6..list + 8].copy_from_slice(&(clips.len() as u16).to_be_bytes());
        b[list + 10..list + 10 + items.len()].copy_from_slice(&items);
        b[marks + 4..marks + 6].copy_from_slice(&chapters.to_be_bytes());
        for c in 0..chapters as usize {
            b[marks + 6 + c * 14 + 1] = 1;
        }
        b
    }

    /// A playlist: number, clips (name, in, out at 45 kHz), chapters.
    pub type List<'a> = (u32, Vec<(&'a str, u32, u32)>, u16);

    /// A Blu-ray image with these playlists.
    pub fn bluray(lists: &[List]) -> Vec<u8> {
        let files = lists.iter().map(|(n, c, ch)| (format!("{n:05}.mpls"), Node::File(mpls(c, *ch)))).collect();
        udf(&Node::Dir(vec![(
            "BDMV".into(),
            Node::Dir(vec![
                ("index.bdmv".into(), Node::File(b"INDX0200".to_vec())),
                ("PLAYLIST".into(), Node::Dir(files)),
            ]),
        )]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    const MIN: u32 = 45_000 * 60;

    fn series() -> Vec<u8> {
        image::bluray(&[
            // Play all, the four episodes, a decoy copy, a menu loop,
            // an extra.
            (
                0,
                vec![("00001", 0, 44 * MIN), ("00002", 0, 45 * MIN), ("00003", 0, 43 * MIN), ("00004", 0, 44 * MIN)],
                24,
            ),
            (1, vec![("00001", 0, 44 * MIN)], 6),
            (2, vec![("00002", 0, 45 * MIN)], 6),
            (3, vec![("00003", 0, 43 * MIN)], 6),
            (4, vec![("00004", 0, 44 * MIN)], 6),
            (5, vec![("00004", 0, 44 * MIN)], 6),
            (6, vec![("00009", 0, MIN / 2); 5], 0),
            (7, vec![("00010", 0, MIN / 4)], 0),
            (800, vec![("00011", 450_000, 450_000 + 12 * MIN)], 2),
        ])
    }

    #[test]
    fn mpls_lengths_and_chapters() {
        let p = parse_mpls(7, &image::mpls(&[("00001", 45_000, 45_000 * 61), ("00002", 0, 45_000 * 30)], 5)).unwrap();
        assert_eq!(p.clips, vec![("00001".into(), 45_000, 45_000 * 61), ("00002".into(), 0, 45_000 * 30)]);
        assert_eq!((p.length_ms(), p.chapters), (90_000, 5));
        assert_eq!(parse_mpls(1, b"MOVIEOBJ"), None);
    }

    #[test]
    fn stream_table_video() {
        // One play item (34 bytes before its stream table), then a stream
        // table with one HEVC 2160p 23.976 HDR10 video stream.
        let mut item = vec![0u8; 34];
        item[0..2].copy_from_slice(&((34 - 2 + 16 + 10 + 5) as u16).to_be_bytes());
        item[2..7].copy_from_slice(b"00001");
        item[7..11].copy_from_slice(b"M2TS");
        item[14..18].copy_from_slice(&0u32.to_be_bytes());
        item[18..22].copy_from_slice(&(45_000u32 * 60).to_be_bytes());
        let mut stn = vec![0u8; 16];
        stn[4] = 1;
        item.extend(stn);
        item.extend([9, 1, 0x10, 0x11, 0, 0, 0, 0, 0, 0]); // stream entry
        item.extend([4, 0x24, 0x81, 0x12, 0]); // coding, format/rate, HDR10
        let list = 58usize;
        let marks = list + 10 + item.len();
        let mut b = vec![0u8; marks + 6];
        b[0..8].copy_from_slice(b"MPLS0300");
        b[8..12].copy_from_slice(&(list as u32).to_be_bytes());
        b[12..16].copy_from_slice(&(marks as u32).to_be_bytes());
        b[list + 6..list + 8].copy_from_slice(&1u16.to_be_bytes());
        b[list + 10..marks].copy_from_slice(&item);
        let p = parse_mpls(1, &b).unwrap();
        let v = p.video.unwrap();
        assert_eq!((v.coding, v.format, v.rate, v.dynamic_range), (0x24, 8, 1, Some(1)));
        let s = v.source().unwrap();
        assert_eq!((s.width, s.height, s.codec.as_deref(), s.hdr), (3840, 2160, Some("hevc"), Some(true)));
        assert!((s.fps.unwrap() - 23.976).abs() < 0.001);
        // H.264 1080i 29.97: interlaced, shown at 59.94.
        let at = list + 10 + 34 + 16 + 10 + 1;
        b[at..at + 2].copy_from_slice(&[0x1B, 0x44]);
        let s = parse_mpls(1, &b).unwrap().video.unwrap().source().unwrap();
        assert_eq!((s.height, s.interlaced, s.hdr), (1080, true, Some(false)));
        assert!((s.picture_rate().unwrap() - 59.94).abs() < 0.01);
        // The test images' items have no stream table.
        assert_eq!(parse_mpls(7, &image::mpls(&[("00001", 0, 45_000)], 0)).unwrap().video, None);
    }

    #[test]
    fn playlists_from_udf() {
        let p = playlists(&mut Cursor::new(series())).unwrap();
        assert_eq!(p.iter().map(|p| p.number).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5, 6, 7, 800]);
        assert_eq!(p[2].clips, vec![("00002".into(), 0, 45 * MIN)]);
        let t = titles_of(&p);
        let min = 60_000;
        assert_eq!(
            t.iter().map(|t| (t.id, t.length_ms, t.chapters)).collect::<Vec<_>>(),
            vec![
                (0, Some(176 * min), 24),
                (1, Some(44 * min), 6),
                (2, Some(45 * min), 6),
                (3, Some(43 * min), 6),
                (4, Some(44 * min), 6),
                (800, Some(12 * min), 2),
            ]
        );
        let seg = |src, start: u32, end: u32| Segment {
            src,
            start: start as u64,
            end: end as u64,
            ms: (end - start) as u64 / 45,
        };
        assert_eq!(t[2].segments, [seg(2, 0, 45 * MIN)]);
        assert_eq!(t[5].segments, [seg(11, 450_000, 450_000 + 12 * MIN)]);
        assert_eq!(t[0].segments.len(), 4);
    }

    #[test]
    fn not_a_bluray() {
        assert!(playlists(&mut Cursor::new(vec![0u8; 600 * 2048])).is_none());
        assert!(playlists(&mut Cursor::new(crate::video::dvd::test_image(&[&[1]], &[[0, 0x45, 0, 0x40]]))).is_none());
        let no_bdmv = image::udf(&image::Node::Dir(vec![("VIDEO_TS".into(), image::Node::Dir(vec![]))]));
        assert!(playlists(&mut Cursor::new(no_bdmv)).is_none());
    }

    /// With `PRMP_WRITE_BLURAY` naming a file, write the test image there
    /// (to check it with other UDF readers).
    #[test]
    fn write_image() {
        if let Ok(p) = std::env::var("PRMP_WRITE_BLURAY") {
            std::fs::write(p, series()).unwrap();
        }
    }

    /// With `PRMP_TEST_BLURAY` pointing at an image, print its playlists
    /// (or, if it has none, the root directory).
    #[test]
    fn real_image() {
        let Ok(p) = std::env::var("PRMP_TEST_BLURAY") else { return };
        let mut f = std::io::BufReader::new(std::fs::File::open(&p).unwrap());
        match playlists(&mut f) {
            Some(lists) => {
                for l in &lists {
                    eprintln!(
                        "{:05}.mpls {} ms, {} chapters, {} clips",
                        l.number,
                        l.length_ms(),
                        l.chapters,
                        l.clips.len()
                    );
                }
                eprintln!("titles: {:?}", titles_of(&lists));
            }
            None => {
                let mut udf = Udf::open(&mut f).expect("UDF volume");
                let root = udf.root;
                eprintln!("root: {:?}", udf.dir(root).expect("root directory"));
            }
        }
    }
}
