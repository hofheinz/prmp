//! Teletext for prmp: pages from a DVB transport stream (EN 300 472 for
//! the stream, EN 300 706 level 1.5 for the pages), collected in the
//! background like a TV's decoder does, and broadcasters' teletext web
//! pages ([`web`]) in the same form.

pub mod ard;
pub mod ndr;
pub mod orf;
pub mod packet;
pub mod page;
pub mod sr;
pub mod swr;
pub mod ts;
pub mod wdr;
pub mod web;

use packet::{Header, Packet};
pub use page::{COLUMNS, Cell, Page, ROWS, Row, RowJson};
use std::collections::BTreeMap;

/// Subpages kept of one page.
const MAX_SUBPAGES: usize = 99;

/// A page as received: its rows as sent.
#[derive(Debug, Clone)]
struct Raw {
    header: [u8; 32],
    rows: [Option<[u8; 40]>; 25],
    links: [Option<u16>; 6],
    national: u8,
    subtitle: bool,
}

impl Raw {
    fn new(h: &Header, header: [u8; 32]) -> Self {
        Raw { header, rows: [None; 25], links: [None; 6], national: h.national, subtitle: h.subtitle }
    }
}

struct Building {
    number: Option<u16>,
    sub: u16,
    raw: Raw,
}

struct Stored {
    raw: Raw,
    version: u64,
}

/// Collects the pages of one teletext service.
#[derive(Default)]
pub struct Decoder {
    demux: ts::Demux,
    building: [Option<Building>; 8],
    last_magazine: usize,
    serial: bool,
    pages: BTreeMap<u16, BTreeMap<u16, Stored>>,
    /// The latest header (its clock) and its national option.
    clock: Option<([u8; 32], u8)>,
    version: u64,
    /// Teletext packets read.
    pub packets: u64,
}

/// The subpage number of a subcode: 1 to 79 for a page of rotating
/// subpages, else 0.
pub fn subpage(subcode: u16) -> u16 {
    let s = subcode & 0x3f7f;
    let (d0, d1) = (s & 15, (s >> 4) & 7);
    if s > 0 && s >> 8 == 0 && d0 <= 9 { d1 * 10 + d0 } else { 0 }
}

impl Decoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed transport stream bytes.
    pub fn push_ts(&mut self, data: &[u8]) {
        let mut demux = std::mem::take(&mut self.demux);
        demux.push(data, &mut |b| self.push_packet(b));
        self.demux = demux;
    }

    /// What the stream says about its teletext.
    pub fn info(&self) -> &ts::Info {
        &self.demux.info
    }

    /// Feed one packet (42 bytes, transmission bit order).
    pub fn push_packet(&mut self, b: &[u8; 42]) {
        let Some(p) = packet::parse(b) else { return };
        self.packets += 1;
        match p {
            Packet::Header(h, text) => {
                let m = usize::from(h.magazine - 1);
                if h.serial {
                    for i in 0..8 {
                        self.finish(i);
                    }
                } else {
                    self.finish(m);
                }
                self.serial = h.serial;
                self.last_magazine = m;
                self.clock = Some((text, h.national));
                let number = h.number();
                let sub = subpage(h.subcode);
                let raw = match number.and_then(|n| self.pages.get(&n)?.get(&sub)) {
                    Some(old) if !h.erase => {
                        let mut r = old.raw.clone();
                        r.header = text;
                        r.national = h.national;
                        r.subtitle = h.subtitle;
                        r
                    }
                    _ => Raw::new(&h, text),
                };
                self.building[m] = Some(Building { number, sub, raw });
            }
            Packet::Row(m, y, bytes) => {
                if let Some(b) = self.target(m) {
                    b.raw.rows[usize::from(y)] = Some(bytes);
                }
            }
            Packet::Links(m, links) => {
                if let Some(b) = self.target(m) {
                    b.raw.links = links;
                }
            }
            Packet::Other => {}
        }
    }

    fn target(&mut self, magazine: u8) -> Option<&mut Building> {
        let m = if self.serial { self.last_magazine } else { usize::from(magazine - 1) };
        self.building[m].as_mut()
    }

    fn finish(&mut self, m: usize) {
        let Some(b) = self.building[m].take() else { return };
        let Some(n) = b.number else { return };
        self.version += 1;
        let subs = self.pages.entry(n).or_default();
        if b.sub == 0 {
            subs.clear();
        } else {
            subs.remove(&0);
            if subs.len() >= MAX_SUBPAGES && !subs.contains_key(&b.sub) {
                return;
            }
        }
        subs.insert(b.sub, Stored { raw: b.raw, version: self.version });
    }

    /// The pages received.
    pub fn pages(&self) -> Vec<u16> {
        self.pages.keys().copied().collect()
    }

    /// The page after (`up`) or before `from` that was received, round
    /// the end.
    pub fn step(&self, from: u16, up: bool) -> Option<u16> {
        let mut after = self.pages.range(from + 1..).map(|(k, _)| *k);
        let mut before = self.pages.range(..from).rev().map(|(k, _)| *k);
        if up {
            after.next().or_else(|| self.pages.keys().next().copied())
        } else {
            before.next().or_else(|| self.pages.keys().next_back().copied())
        }
    }

    /// Page `number`: subpage `sub`, or (`None`, or one not received) the
    /// one received last.
    pub fn page(&self, number: u16, sub: Option<u16>) -> Option<Page> {
        let subs = self.pages.get(&number)?;
        let (s, stored) = match sub.and_then(|s| subs.get(&s).map(|p| (s, p))) {
            Some(x) => x,
            None => subs.iter().max_by_key(|(_, p)| p.version).map(|(s, p)| (*s, p))?,
        };
        let raw = &stored.raw;
        let mut rows = vec![[Cell::default(); COLUMNS]; ROWS];
        rows[0] = self.header_row(number, raw);
        for (y, row) in raw.rows.iter().enumerate().skip(1) {
            if let Some(bytes) = row {
                let chars: Vec<Option<u8>> = bytes.iter().map(|b| packet::parity(*b)).collect();
                rows[y] = page::render_row(&chars, 0, raw.national);
            }
        }
        page::apply_double_height(&mut rows);
        let mut links = [None; 5];
        links.copy_from_slice(&raw.links[..5]);
        Some(Page {
            number,
            sub: s,
            subpages: subs.keys().copied().filter(|k| *k != 0).collect(),
            rows,
            links,
            subtitle: raw.subtitle,
            version: stored.version,
        })
    }

    /// The header row: the page number, the page's header text, and the
    /// clock of the latest header.
    fn header_row(&self, number: u16, raw: &Raw) -> Row {
        let chars = |h: &[u8; 32]| h.iter().map(|b| packet::parity(*b)).collect::<Vec<_>>();
        let mut row = page::render_row(&chars(&raw.header), 8, raw.national);
        for (c, ch) in row.iter_mut().zip(format!(" {number:03}    ").chars()) {
            *c = Cell { ch, ..Cell::default() };
        }
        if let Some((clock, national)) = &self.clock {
            let now = page::render_row(&chars(clock), 8, *national);
            row[32..].copy_from_slice(&now[32..]);
        }
        row
    }

    /// The latest header as a row (shown while a page is looked for).
    pub fn rolling_header(&self, wanted: &str) -> Option<Row> {
        let (clock, national) = self.clock.as_ref()?;
        let chars: Vec<Option<u8>> = clock.iter().map(|b| packet::parity(*b)).collect();
        let mut row = page::render_row(&chars, 8, *national);
        for (c, ch) in row.iter_mut().zip(format!(" {wanted:<3}    ").chars()) {
            *c = Cell { ch, fg: 2, ..Cell::default() };
        }
        Some(row)
    }

    /// Grows with each page received.
    pub fn version(&self) -> u64 {
        self.version
    }
}

/// Test data: packets and a transport stream carrying them.
pub mod testdata {
    use super::packet::{hamming_encode as h, parity_encode};

    /// The two address bytes.
    fn mrag(magazine: u8, row: u8) -> [u8; 2] {
        [h((magazine & 7) | ((row & 1) << 3)), h(row >> 1)]
    }

    /// A header packet (magazine 1–8, page tens/units, subcode, erase,
    /// German national option) with 32 characters of text.
    pub fn header(magazine: u8, tens: u8, units: u8, subcode: u16, text: &str) -> [u8; 42] {
        let mut p = [0u8; 42];
        p[..2].copy_from_slice(&mrag(magazine, 0));
        p[2] = h(units);
        p[3] = h(tens);
        p[4] = h((subcode & 15) as u8);
        p[5] = h(((subcode >> 4) & 7) as u8 | 8);
        p[6] = h(((subcode >> 8) & 15) as u8);
        p[7] = h(((subcode >> 12) & 3) as u8);
        p[8] = h(0);
        // C11 parallel, C12–C14 = 0 0 1: German.
        p[9] = h(0b1000);
        fill(&mut p[10..], text.as_bytes());
        p
    }

    pub fn row(magazine: u8, row: u8, text: &[u8]) -> [u8; 42] {
        let mut p = [0u8; 42];
        p[..2].copy_from_slice(&mrag(magazine, row));
        fill(&mut p[2..], text);
        p
    }

    /// Fastext links (X/27/0) to pages in the same magazine.
    pub fn links(magazine: u8, pages: [u16; 4]) -> [u8; 42] {
        let mut p = [0u8; 42];
        p[..2].copy_from_slice(&mrag(magazine, 27));
        p[2] = h(0);
        for i in 0..6 {
            let b = &mut p[3 + 6 * i..9 + 6 * i];
            let n = pages.get(i).copied();
            let (t, u) = n.map(|n| ((n / 10 % 10) as u8, (n % 10) as u8)).unwrap_or((15, 15));
            let rel = n.map(|n| ((n / 100) as u8 & 7) ^ (magazine & 7)).unwrap_or(0);
            b[0] = h(u);
            b[1] = h(t);
            b[2] = h(15);
            b[3] = h(7 | ((rel & 1) << 3));
            b[4] = h(15);
            b[5] = h(3 | ((rel >> 1) << 2));
        }
        p
    }

    fn fill(out: &mut [u8], text: &[u8]) {
        for (i, o) in out.iter_mut().enumerate() {
            *o = parity_encode(text.get(i).copied().unwrap_or(b' '));
        }
    }

    /// A transport stream: a program map naming PID 0x40 as teletext with
    /// initial page `initial` (if any), then the packets in PES packets of
    /// `per_pes` data units.
    pub fn stream(packets: &[[u8; 42]], initial: Option<u16>, per_pes: usize) -> Vec<u8> {
        let mut out = Vec::new();
        let mut pat = vec![0x00, 0xb0, 0x0d, 0, 1, 0xc1, 0, 0, 0, 1, 0xe0 | 0x01, 0x00, 0, 0, 0, 0];
        with_crc(&mut pat);
        ts_packet(&mut out, 0, true, &with_pointer(&pat));
        let mut desc = vec![0x56, 0];
        if let Some(p) = initial {
            let m = (p / 100) as u8 & 7;
            desc.extend_from_slice(b"deu");
            desc.push((1 << 3) | m);
            desc.push((((p / 10 % 10) as u8) << 4) | (p % 10) as u8);
        }
        desc[1] = (desc.len() - 2) as u8;
        let mut pmt =
            vec![0x02, 0xb0, 0, 0, 1, 0xc1, 0, 0, 0xe0, 0x40, 0xf0, 0x00, 0x06, 0xe0, 0x40, 0xf0, desc.len() as u8];
        pmt.extend_from_slice(&desc);
        pmt.extend_from_slice(&[0, 0, 0, 0]);
        pmt[2] = (pmt.len() - 3) as u8;
        with_crc(&mut pmt);
        ts_packet(&mut out, 0x100, true, &with_pointer(&pmt));
        for (i, chunk) in packets.chunks(per_pes.max(1)).enumerate() {
            // 40 ms apart.
            let pts = 90_000 + i as u64 * 3600;
            let mut pes = vec![0, 0, 1, 0xbd, 0, 0, 0x84, 0x80, 0x05];
            pes.extend_from_slice(&[
                0x21 | ((pts >> 29) as u8 & 0x0e),
                (pts >> 22) as u8,
                ((pts >> 14) as u8 & 0xfe) | 1,
                (pts >> 7) as u8,
                ((pts << 1) as u8 & 0xfe) | 1,
                0x10,
            ]);
            for p in chunk {
                pes.extend_from_slice(&[0x02, 44, 0xe0, 0xe4]);
                pes.extend(p.iter().map(|b| b.reverse_bits()));
            }
            let len = pes.len() - 6;
            pes[4] = (len >> 8) as u8;
            pes[5] = len as u8;
            for (i, part) in pes.chunks(184).enumerate() {
                ts_packet(&mut out, 0x40, i == 0, part);
            }
        }
        // A last PES start, so the one before is complete.
        ts_packet(&mut out, 0x40, true, &[0, 0, 1, 0xbd, 0, 3, 0x84, 0x80, 0]);
        out
    }

    /// Put a section's CRC (MPEG-2 CRC-32) in its last 4 bytes.
    fn with_crc(section: &mut [u8]) {
        let n = section.len() - 4;
        let mut crc: u32 = 0xffff_ffff;
        for b in &section[..n] {
            crc ^= u32::from(*b) << 24;
            for _ in 0..8 {
                crc = if crc & 0x8000_0000 != 0 { (crc << 1) ^ 0x04c1_1db7 } else { crc << 1 };
            }
        }
        section[n..].copy_from_slice(&crc.to_be_bytes());
    }

    fn with_pointer(s: &[u8]) -> Vec<u8> {
        let mut v = vec![0];
        v.extend_from_slice(s);
        v
    }

    fn ts_packet(out: &mut Vec<u8>, pid: u16, start: bool, payload: &[u8]) {
        let mut p = vec![0x47, ((pid >> 8) as u8) | if start { 0x40 } else { 0 }, pid as u8];
        if payload.len() >= 184 {
            p.push(0x10);
            p.extend_from_slice(&payload[..184]);
        } else {
            // Adaptation field as stuffing.
            let stuff = 184 - payload.len() - 1;
            p.push(0x30);
            p.push(stuff as u8);
            if stuff > 0 {
                p.push(0);
                p.extend(std::iter::repeat_n(0xff, stuff - 1));
            }
            p.extend_from_slice(payload);
        }
        out.extend_from_slice(&p);
    }
}

#[cfg(test)]
mod tests {
    use super::testdata::*;
    use super::*;

    fn text(p: &Page, r: usize) -> String {
        p.row_text(r)
    }

    #[test]
    fn pages_from_a_stream() {
        let packets = vec![
            header(1, 0, 0, 0, "ARD Text   Sa 20.12.25  15:30:01"),
            row(1, 1, b"\x03Gr\x7d\x7e Gott"),
            row(1, 2, b"\x0dBig"),
            row(1, 3, b"hidden by the double height"),
            links(1, [101, 200, 300, 400]),
            header(2, 0, 0, 0, "ARD Text   Sa 20.12.25  15:30:02"),
            row(2, 1, b"Sport"),
            // Time filling: ends page 200, is not one itself.
            header(2, 15, 15, 0x3f7f, "ARD Text   Sa 20.12.25  15:30:03"),
            header(1, 0, 1, 0, "ARD Text   Sa 20.12.25  15:30:04"),
        ];
        for per in [1, 3, 9] {
            let mut d = Decoder::new();
            let ts = stream(&packets, Some(100), per);
            // In odd pieces, as from a pipe.
            for part in ts.chunks(77) {
                d.push_ts(part);
            }
            assert_eq!(d.info().pid, Some(0x40));
            assert_eq!(d.info().initial_page, Some(100));
            assert_eq!(d.info().language.as_deref(), Some("deu"));
            assert_eq!(d.pages(), [100, 200], "{per} a PES");
            let p = d.page(100, None).unwrap();
            assert_eq!(text(&p, 0), " 100    ARD Text   Sa 20.12.25  15:30:04");
            assert_eq!(text(&p, 1).trim_end(), " Grüß Gott");
            assert_eq!(p.rows[1][1].fg, 3);
            assert_eq!(p.rows[2][1].flags, page::DOUBLE);
            assert_eq!(p.rows[3][5].flags, page::BELOW);
            assert_eq!(p.links, [Some(101), Some(200), Some(300), Some(400), None]);
            assert_eq!(text(&d.page(200, None).unwrap(), 1).trim_end(), "Sport");
            assert_eq!(d.step(100, true), Some(200));
            assert_eq!(d.step(200, true), Some(100));
            assert_eq!(d.step(100, false), Some(200));
        }
    }

    #[test]
    fn subpages_rotate_and_update() {
        let mut d = Decoder::new();
        for (sub, t) in [(1, "one"), (2, "two"), (3, "three"), (1, "uno")] {
            d.push_packet(&header(1, 5, 0, sub, "x"));
            d.push_packet(&row(1, 1, t.as_bytes()));
        }
        d.push_packet(&header(1, 5, 1, 0, "x"));
        let p = d.page(150, None).unwrap();
        assert_eq!((p.sub, p.subpages.clone()), (1, vec![1, 2, 3]));
        assert_eq!(text(&p, 1).trim_end(), "uno");
        assert_eq!(text(&d.page(150, Some(2)).unwrap(), 1).trim_end(), "two");
        // A version without subpages replaces them.
        d.push_packet(&header(1, 5, 0, 0, "x"));
        d.push_packet(&row(1, 1, b"single"));
        d.push_packet(&header(1, 5, 1, 0, "x"));
        let p = d.page(150, None).unwrap();
        assert_eq!((p.sub, p.subpages.len()), (0, 0));
        assert_eq!(subpage(0x0012), 12);
        assert_eq!(subpage(0x1530), 0);
    }

    #[test]
    fn serial_mode_and_errors() {
        let mut d = Decoder::new();
        let mut h = header(3, 0, 0, 0, "x");
        // C11: serial.
        h[9] = packet::hamming_encode(0b1001);
        d.push_packet(&h);
        d.push_packet(&row(5, 1, b"from magazine 5, for page 300"));
        let mut broken = row(3, 2, b"Parity");
        broken[2] ^= 1;
        d.push_packet(&broken);
        d.push_packet(&h);
        let p = d.page(300, None).unwrap();
        assert!(text(&p, 1).starts_with("from magazine 5"));
        assert!(text(&p, 2).starts_with(" arity"));
        // Two bit errors in the address: not read.
        let before = d.packets;
        d.push_packet(&[0x15 ^ 0x03; 42]);
        assert_eq!(d.packets, before);
    }

    #[test]
    fn found_without_program_map() {
        let packets = vec![header(1, 0, 0, 0, "x"), row(1, 1, b"Hallo"), header(1, 0, 1, 0, "x")];
        let ts = stream(&packets, None, 1);
        // Without PAT and PMT (the first two packets).
        let mut d = Decoder::new();
        d.push_ts(&ts[2 * 188..]);
        assert_eq!(d.info().pid, Some(0x40));
        assert_eq!(d.pages(), [100]);
        // With them but no descriptor body: still found.
        let mut d = Decoder::new();
        d.push_ts(&ts);
        assert_eq!((d.info().pid, d.info().initial_page), (Some(0x40), None));
        assert_eq!(d.pages(), [100]);
    }
}
