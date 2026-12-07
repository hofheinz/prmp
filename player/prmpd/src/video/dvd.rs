//! The titles of a DVD image, read from its IFO files: mpv lists DVD
//! titles only while it plays them (and some versions not at all), but the
//! app needs them beforehand to offer the episodes on a disc.
//!
//! `VIDEO_TS.IFO` is found by its signature at the start of a sector near
//! the beginning of the image (no file system code needed). Its title
//! table (TT_SRPT) names, per title, the title set and the sector where
//! that set's IFO starts (relative to `VIDEO_TS.IFO`); the set's PTT table maps the title to program
//! chains, whose playback times add up to the title's length.

use serde::Serialize;
use std::io::{Read, Seek, SeekFrom};

const SECTOR: u64 = 2048;
/// `VIDEO_TS.IFO` sits within the first few megabytes.
const SEARCH_SECTORS: u64 = 8192;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Title {
    /// As mpv counts them: `dvd://0` is the first title.
    pub id: i64,
    pub length_ms: Option<u64>,
    pub chapters: u32,
}

fn be16(b: &[u8], at: usize) -> Option<u32> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?) as u32)
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn read_at<R: Read + Seek>(r: &mut R, sector: u64, len: usize) -> Option<Vec<u8>> {
    r.seek(SeekFrom::Start(sector * SECTOR)).ok()?;
    let mut buf = vec![0; len];
    let mut got = 0;
    while got < len {
        match r.read(&mut buf[got..]) {
            Ok(0) => break,
            Ok(n) => got += n,
            Err(_) => return None,
        }
    }
    buf.truncate(got);
    Some(buf)
}

/// A PGC playback time (BCD hours, minutes, seconds, frames with the frame
/// rate in the top two bits) in milliseconds.
pub fn playback_ms(t: [u8; 4]) -> Option<u64> {
    let bcd = |b: u8| -> Option<u64> {
        let (hi, lo) = (b >> 4, b & 0xf);
        (hi < 10 && lo < 10).then_some((hi * 10 + lo) as u64)
    };
    let fps = match t[3] >> 6 {
        1 => 25.0,
        3 => 29.97,
        _ => 25.0,
    };
    let frames = bcd(t[3] & 0x3f)?;
    let ms = (bcd(t[0])? * 3600 + bcd(t[1])? * 60 + bcd(t[2])?) * 1000;
    Some(ms + (frames as f64 * 1000.0 / fps) as u64)
}

/// The IFO's tables can be anywhere in its first megabyte.
const IFO_READ: usize = 1 << 20;

fn find_vmg<R: Read + Seek>(r: &mut R) -> Option<u64> {
    // Read in chunks and look at every sector start.
    let chunk = 256u64;
    let mut s = 0;
    while s < SEARCH_SECTORS {
        let buf = read_at(r, s, (chunk * SECTOR) as usize)?;
        if buf.is_empty() {
            return None;
        }
        for (i, sec) in buf.chunks(SECTOR as usize).enumerate() {
            if sec.starts_with(b"DVDVIDEO-VMG") {
                return Some(s + i as u64);
            }
        }
        s += chunk;
    }
    None
}

/// Lengths of the titles of title set `vts` (indexed by VTS title number,
/// from 1), from the set's IFO starting at `sector`.
fn vts_titles<R: Read + Seek>(r: &mut R, sector: u64) -> Option<Vec<Option<u64>>> {
    let ifo = read_at(r, sector, IFO_READ)?;
    if !ifo.starts_with(b"DVDVIDEO-VTS") {
        return None;
    }
    let ptt = be32(&ifo, 0xC8)? as usize * SECTOR as usize;
    let pgci = be32(&ifo, 0xCC)? as usize * SECTOR as usize;
    let n_pgc = be16(&ifo, pgci)? as usize;
    let pgc_len = |n: usize| -> Option<u64> {
        // PGC numbers count from 1.
        let entry = pgci + 8 + (n.checked_sub(1)?) * 8;
        let off = pgci + be32(&ifo, entry + 4)? as usize;
        playback_ms(ifo.get(off + 4..off + 8)?.try_into().ok()?)
    };
    let n_titles = be16(&ifo, ptt)? as usize;
    let end = ptt + be32(&ifo, ptt + 4)? as usize + 1;
    let mut out = Vec::with_capacity(n_titles);
    for t in 0..n_titles {
        let start = ptt + be32(&ifo, ptt + 8 + t * 4)? as usize;
        let stop = if t + 1 < n_titles { ptt + be32(&ifo, ptt + 8 + (t + 1) * 4)? as usize } else { end };
        let mut pgcs: Vec<usize> = Vec::new();
        let mut at = start;
        while at + 4 <= stop.min(ifo.len()) {
            let pgcn = be16(&ifo, at)? as usize;
            if pgcn >= 1 && pgcn <= n_pgc && !pgcs.contains(&pgcn) {
                pgcs.push(pgcn);
            }
            at += 4;
        }
        let total: Option<u64> = pgcs.iter().map(|&n| pgc_len(n)).sum();
        out.push(total.filter(|ms| *ms > 0));
    }
    Some(out)
}

/// The titles of a DVD image, or `None` if it is not one we can read.
pub fn titles<R: Read + Seek>(r: &mut R) -> Option<Vec<Title>> {
    let vmg = find_vmg(r)?;
    let ifo = read_at(r, vmg, IFO_READ)?;
    let tt = be32(&ifo, 0xC4)? as usize * SECTOR as usize;
    let n = be16(&ifo, tt)? as usize;
    let mut sets: std::collections::HashMap<u64, Option<Vec<Option<u64>>>> = Default::default();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let e = tt + 8 + i * 12;
        let chapters = be16(&ifo, e + 2)?;
        let vts_ttn = *ifo.get(e + 7)? as usize;
        // The title set's start, counted from VIDEO_TS.IFO (some tools
        // write it from the start of the disc).
        let vts_sector = be32(&ifo, e + 8)? as u64;
        let lens = sets
            .entry(vts_sector)
            .or_insert_with(|| vts_titles(r, vmg + vts_sector).or_else(|| vts_titles(r, vts_sector)));
        let length_ms = lens.as_ref().and_then(|l| l.get(vts_ttn.checked_sub(1)?).copied().flatten());
        out.push(Title { id: i as i64, length_ms, chapters });
    }
    Some(out)
}

/// The titles of the DVD image at `path`.
pub fn read_titles(path: &std::path::Path) -> Option<Vec<Title>> {
    let mut f = std::io::BufReader::new(std::fs::File::open(path).ok()?);
    titles(&mut f)
}

/// A tiny DVD image for tests: VMG at sector 5, one title set at sector
/// 10; `titles` lists the PGCs each title plays, `times` the PGC lengths.
#[cfg(test)]
pub(crate) fn test_image(titles: &[&[u16]], times: &[[u8; 4]]) -> Vec<u8> {
    fn put16(b: &mut [u8], at: usize, v: u16) {
        b[at..at + 2].copy_from_slice(&v.to_be_bytes());
    }
    fn put32(b: &mut [u8], at: usize, v: u32) {
        b[at..at + 4].copy_from_slice(&v.to_be_bytes());
    }
    let s = SECTOR as usize;
    let mut img = vec![0u8; 20 * s];
    // What the file system's directory would show.
    img[s..s + 8].copy_from_slice(b"VIDEO_TS");
    let vmg = 5 * s;
    img[vmg..vmg + 12].copy_from_slice(b"DVDVIDEO-VMG");
    put32(&mut img, vmg + 0xC4, 1);
    let tt = vmg + s;
    put16(&mut img, tt, titles.len() as u16);
    for (i, t) in titles.iter().enumerate() {
        let e = tt + 8 + i * 12;
        put16(&mut img, e + 2, t.len() as u16);
        img[e + 6] = 1;
        img[e + 7] = i as u8 + 1;
        put32(&mut img, e + 8, 5);
    }
    let vts = 10 * s;
    img[vts..vts + 12].copy_from_slice(b"DVDVIDEO-VTS");
    put32(&mut img, vts + 0xC8, 1);
    put32(&mut img, vts + 0xCC, 2);
    let ptt = vts + s;
    put16(&mut img, ptt, titles.len() as u16);
    let mut off = 8 + 4 * titles.len();
    for (t, l) in titles.iter().enumerate() {
        put32(&mut img, ptt + 8 + t * 4, off as u32);
        for (k, pgc) in l.iter().enumerate() {
            put16(&mut img, ptt + off + k * 4, *pgc);
            put16(&mut img, ptt + off + k * 4 + 2, 1);
        }
        off += l.len() * 4;
    }
    put32(&mut img, ptt + 4, off as u32 - 1);
    let pgci = vts + 2 * s;
    put16(&mut img, pgci, times.len() as u16);
    for (i, t) in times.iter().enumerate() {
        let pgc_off = 0x100 + i * 0x40;
        put32(&mut img, pgci + 8 + i * 8 + 4, pgc_off as u32);
        img[pgci + pgc_off + 4..pgci + pgc_off + 8].copy_from_slice(t);
    }
    img
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn image() -> Vec<u8> {
        // 44:30.12 at 25 fps, 45:00.00, 43:05.00 (BCD)
        let times = [[0x00, 0x44, 0x30, 0x40 | 0x12], [0x00, 0x45, 0x00, 0x40], [0x00, 0x43, 0x05, 0x40]];
        test_image(&[&[1, 2, 3], &[1], &[2], &[3]], &times)
    }

    #[test]
    fn bcd_times() {
        assert_eq!(playback_ms([0x01, 0x02, 0x03, 0x40]), Some(3_723_000));
        assert_eq!(playback_ms([0x00, 0x00, 0x01, 0x40 | 0x12]), Some(1_480));
        assert_eq!(playback_ms([0x0a, 0, 0, 0x40]), None);
    }

    #[test]
    fn titles_from_ifo() {
        let t = titles(&mut Cursor::new(image())).unwrap();
        let ep = [2_670_480, 2_700_000, 2_585_000];
        assert_eq!(
            t,
            vec![
                Title { id: 0, length_ms: Some(ep.iter().sum()), chapters: 3 },
                Title { id: 1, length_ms: Some(ep[0]), chapters: 1 },
                Title { id: 2, length_ms: Some(ep[1]), chapters: 1 },
                Title { id: 3, length_ms: Some(ep[2]), chapters: 1 },
            ]
        );
        assert_eq!(titles(&mut Cursor::new(vec![0u8; 50_000])), None);
    }

    /// With `PRMP_TEST_DVD` pointing at a real image, print its titles.
    #[test]
    fn real_image() {
        let Ok(p) = std::env::var("PRMP_TEST_DVD") else { return };
        let t = read_titles(std::path::Path::new(&p)).expect("titles");
        eprintln!("{t:?}");
        assert!(!t.is_empty());
    }
}
