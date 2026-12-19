//! Ogg page parsing (RFC 3533), with CRC verification.

use std::io::{self, Read, Seek, SeekFrom};

/// Capture pattern every page starts with.
pub const CAPTURE: &[u8; 4] = b"OggS";
/// Header flag: the first packet on the page continues one from the previous page.
pub const FLAG_CONTINUED: u8 = 0x01;
/// Header flag: first page of a logical stream.
pub const FLAG_BOS: u8 = 0x02;
/// Header flag: last page of a logical stream.
pub const FLAG_EOS: u8 = 0x04;
/// Maximum size of a page: 27 header bytes + 255 lacing values + 255*255 body.
pub const MAX_PAGE: usize = 27 + 255 + 255 * 255;

/// One Ogg page.
#[derive(Debug, Clone)]
pub struct Page {
    /// File offset of the capture pattern.
    pub offset: u64,
    /// Header flags (`FLAG_*`).
    pub flags: u8,
    /// Granule position; `-1` means "no packet ends on this page".
    pub granule: i64,
    /// Serial number of the logical stream the page belongs to.
    pub serial: u32,
    /// Page sequence number within the logical stream.
    pub sequence: u32,
    /// Segment table: one length (0–255) per segment; a value below 255 ends a packet.
    pub lacing: Vec<u8>,
    /// The page payload (all segments, concatenated).
    pub body: Vec<u8>,
}

impl Page {
    /// Whether the first segment continues a packet from the previous page.
    pub fn continued(&self) -> bool {
        self.flags & FLAG_CONTINUED != 0
    }
    /// Whether this is the first page of its logical stream.
    pub fn bos(&self) -> bool {
        self.flags & FLAG_BOS != 0
    }
    /// Whether this is the last page of its logical stream.
    pub fn eos(&self) -> bool {
        self.flags & FLAG_EOS != 0
    }
    /// Total size of the page on disk.
    pub fn len(&self) -> usize {
        27 + self.lacing.len() + self.body.len()
    }
    /// Whether the page has no payload.
    pub fn is_empty(&self) -> bool {
        self.body.is_empty()
    }

    /// Split the body into segments: returns (start, len, completes_packet).
    pub fn segments(&self) -> Vec<(usize, usize, bool)> {
        let mut out = Vec::new();
        let mut pos = 0usize;
        let mut cur_start = 0usize;
        let mut cur_len = 0usize;
        for &l in &self.lacing {
            cur_len += l as usize;
            pos += l as usize;
            if l < 255 {
                out.push((cur_start, cur_len, true));
                cur_start = pos;
                cur_len = 0;
            }
        }
        if cur_len > 0 || self.lacing.last() == Some(&255) {
            out.push((cur_start, cur_len, false));
        }
        out
    }
}

static CRC_TABLE: [u32; 256] = make_crc_table();

const fn make_crc_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut r = (i as u32) << 24;
        let mut j = 0;
        while j < 8 {
            r = if r & 0x8000_0000 != 0 { (r << 1) ^ 0x04c1_1db7 } else { r << 1 };
            j += 1;
        }
        t[i] = r;
        i += 1;
    }
    t
}

/// Continues the Ogg CRC-32 (polynomial `0x04c11db7`, no reflection, no final
/// XOR) over `data`; start with `crc = 0`.
pub fn crc32(data: &[u8], mut crc: u32) -> u32 {
    for &b in data {
        crc = (crc << 8) ^ CRC_TABLE[(((crc >> 24) as u8) ^ b) as usize];
    }
    crc
}

/// Parse a page from the start of `buf`. Returns `None` if `buf` does not start
/// with a valid, complete page (bad capture, version, CRC, or truncated).
pub fn parse_page(buf: &[u8], offset: u64) -> Option<Page> {
    if buf.len() < 27 || &buf[0..4] != CAPTURE || buf[4] != 0 {
        return None;
    }
    let nsegs = buf[26] as usize;
    if buf.len() < 27 + nsegs {
        return None;
    }
    let lacing = &buf[27..27 + nsegs];
    let body_len: usize = lacing.iter().map(|&l| l as usize).sum();
    let total = 27 + nsegs + body_len;
    if buf.len() < total {
        return None;
    }
    let stored_crc = u32::from_le_bytes(buf[22..26].try_into().unwrap());
    let mut crc = crc32(&buf[0..22], 0);
    crc = crc32(&[0, 0, 0, 0], crc);
    crc = crc32(&buf[26..total], crc);
    if crc != stored_crc {
        return None;
    }
    Some(Page {
        offset,
        flags: buf[5],
        granule: i64::from_le_bytes(buf[6..14].try_into().unwrap()),
        serial: u32::from_le_bytes(buf[14..18].try_into().unwrap()),
        sequence: u32::from_le_bytes(buf[18..22].try_into().unwrap()),
        lacing: lacing.to_vec(),
        body: buf[27 + nsegs..total].to_vec(),
    })
}

/// Sequential page reader with resynchronisation.
pub struct PageReader<R> {
    inner: R,
    buf: Vec<u8>,
    /// File offset of `buf[0]`.
    buf_offset: u64,
    eof: bool,
}

impl<R: Read + Seek> PageReader<R> {
    /// A reader over `inner`, which must be at position 0: page offsets are
    /// counted from there. To start elsewhere, call [`seek`](Self::seek).
    pub fn new(inner: R) -> Self {
        PageReader { inner, buf: Vec::with_capacity(MAX_PAGE * 2), buf_offset: 0, eof: false }
    }

    /// Gives back the underlying reader; its position is wherever buffering left it.
    pub fn into_inner(self) -> R {
        self.inner
    }

    /// The underlying reader. Moving it invalidates the buffer: call
    /// [`seek`](Self::seek) before the next [`next_page`](Self::next_page).
    pub fn get_mut(&mut self) -> &mut R {
        &mut self.inner
    }

    /// Position the reader at `offset`; the next `next_page` call returns the
    /// first valid page starting at or after `offset`.
    pub fn seek(&mut self, offset: u64) -> io::Result<()> {
        self.inner.seek(SeekFrom::Start(offset))?;
        self.buf.clear();
        self.buf_offset = offset;
        self.eof = false;
        Ok(())
    }

    fn fill(&mut self, want: usize) -> io::Result<()> {
        while self.buf.len() < want && !self.eof {
            let old = self.buf.len();
            let chunk = (want - old).max(16 * 1024);
            self.buf.resize(old + chunk, 0);
            let n = self.inner.read(&mut self.buf[old..])?;
            self.buf.truncate(old + n);
            if n == 0 {
                self.eof = true;
            }
        }
        Ok(())
    }

    fn consume(&mut self, n: usize) {
        self.buf.drain(..n);
        self.buf_offset += n as u64;
    }

    /// Read the next valid page, skipping garbage. `Ok(None)` at end of file.
    pub fn next_page(&mut self) -> io::Result<Option<Page>> {
        loop {
            self.fill(27)?;
            if self.buf.len() < 27 {
                return Ok(None);
            }
            // Find the capture pattern.
            match self.buf.windows(4).position(|w| w == CAPTURE) {
                Some(0) => {}
                Some(p) => {
                    self.consume(p);
                    continue;
                }
                None => {
                    let keep = 3.min(self.buf.len());
                    let n = self.buf.len() - keep;
                    self.consume(n);
                    if self.eof {
                        return Ok(None);
                    }
                    self.fill(self.buf.len() + 27)?;
                    continue;
                }
            }
            let nsegs = self.buf[26] as usize;
            self.fill(27 + nsegs)?;
            if self.buf.len() < 27 + nsegs {
                return Ok(None);
            }
            let body: usize = self.buf[27..27 + nsegs].iter().map(|&l| l as usize).sum();
            let total = 27 + nsegs + body;
            self.fill(total)?;
            if let Some(page) = parse_page(&self.buf, self.buf_offset) {
                self.consume(total);
                return Ok(Some(page));
            }
            if self.buf.len() < total && self.eof {
                return Ok(None); // truncated final page
            }
            // False capture or corrupt page: skip one byte and resync.
            self.consume(1);
        }
    }
}

/// Find the last valid page of stream `serial` with a granule position, by
/// scanning backwards from the end of the file. Reads at most `max_scan` bytes.
pub fn last_granule<R: Read + Seek>(r: &mut R, serial: u32, max_scan: u64) -> io::Result<Option<Page>> {
    let len = r.seek(SeekFrom::End(0))?;
    let mut window: u64 = 16 * 1024;
    loop {
        let window_clamped = window.min(len).min(max_scan);
        let start = len - window_clamped;
        r.seek(SeekFrom::Start(start))?;
        let mut buf = vec![0u8; window_clamped as usize];
        r.read_exact(&mut buf)?;
        let mut best: Option<Page> = None;
        let mut i = 0;
        while i + 27 <= buf.len() {
            if &buf[i..i + 4] == CAPTURE
                && let Some(p) = parse_page(&buf[i..], start + i as u64)
            {
                let adv = p.len();
                if p.serial == serial && p.granule != -1 {
                    best = Some(p);
                }
                i += adv;
                continue;
            }
            i += 1;
        }
        if best.is_some() || window_clamped >= len || window_clamped >= max_scan {
            return Ok(best);
        }
        window *= 4;
    }
}

#[cfg(test)]
pub(crate) use tests::build_page;

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a page with correct CRC (used by tests in this crate).
    pub fn build_page(
        flags: u8,
        granule: i64,
        serial: u32,
        seq: u32,
        packets: &[&[u8]],
        last_continues: bool,
    ) -> Vec<u8> {
        let mut lacing = Vec::new();
        let mut body = Vec::new();
        for (i, p) in packets.iter().enumerate() {
            let mut n = p.len();
            while n >= 255 {
                lacing.push(255);
                n -= 255;
            }
            let is_last = i == packets.len() - 1;
            if !(is_last && last_continues) {
                lacing.push(n as u8);
            } else {
                assert_eq!(n, 0, "continued packet must be a multiple of 255 in this helper");
            }
            body.extend_from_slice(p);
        }
        let mut v = Vec::new();
        v.extend_from_slice(CAPTURE);
        v.push(0);
        v.push(flags);
        v.extend_from_slice(&granule.to_le_bytes());
        v.extend_from_slice(&serial.to_le_bytes());
        v.extend_from_slice(&seq.to_le_bytes());
        v.extend_from_slice(&[0; 4]);
        v.push(lacing.len() as u8);
        v.extend_from_slice(&lacing);
        v.extend_from_slice(&body);
        let crc = crc32(&v, 0);
        v[22..26].copy_from_slice(&crc.to_le_bytes());
        v
    }

    #[test]
    fn crc_known_value() {
        // Check value of CRC-32 with polynomial 0x04c11db7, init 0, no xor-out.
        assert_eq!(crc32(b"123456789", 0), 0x89a1_897f);
    }

    #[test]
    fn roundtrip_and_resync() {
        let p1 = build_page(FLAG_BOS, 0, 7, 0, &[b"hello"], false);
        let p2 = build_page(0, 960, 7, 1, &[&[1u8; 300], b"x"], false);
        let mut file = b"garbageOgg".to_vec();
        file.extend_from_slice(&p1);
        file.extend_from_slice(b"junk");
        file.extend_from_slice(&p2);
        let mut r = PageReader::new(std::io::Cursor::new(file));
        let a = r.next_page().unwrap().unwrap();
        assert!(a.bos());
        assert_eq!(a.body, b"hello");
        assert_eq!(a.offset, 10);
        let b = r.next_page().unwrap().unwrap();
        assert_eq!(b.granule, 960);
        let segs = b.segments();
        assert_eq!(segs, vec![(0, 300, true), (300, 1, true)]);
        assert!(r.next_page().unwrap().is_none());
    }

    #[test]
    fn corrupt_crc_is_skipped() {
        let mut p = build_page(0, 5, 1, 0, &[b"abc"], false);
        let good = build_page(0, 6, 1, 1, &[b"def"], false);
        let n = p.len();
        p[n - 1] ^= 0xff;
        p.extend_from_slice(&good);
        let mut r = PageReader::new(std::io::Cursor::new(p));
        let pg = r.next_page().unwrap().unwrap();
        assert_eq!(pg.granule, 6);
    }

    #[test]
    fn last_granule_finds_final_page() {
        let mut file = build_page(FLAG_BOS, 0, 3, 0, &[b"h"], false);
        file.extend(build_page(0, 100, 3, 1, &[b"a"], false));
        file.extend(build_page(FLAG_EOS, 250, 3, 2, &[b"b"], false));
        let p = last_granule(&mut std::io::Cursor::new(file), 3, 1 << 20).unwrap().unwrap();
        assert_eq!(p.granule, 250);
    }
}
