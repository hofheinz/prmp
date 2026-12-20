//! Teletext packets (EN 300 706): Hamming 8/4 and odd-parity bytes, and
//! the packets of a page.

/// Hamming 8/4 code words of 0 to 15 (bits in transmission order: bit 0
/// is sent first).
const HAMMING_8_4: [u8; 16] = {
    let mut t = [0u8; 16];
    let mut d: u8 = 0;
    while d < 16 {
        let (d1, d2, d3, d4) = (d & 1, (d >> 1) & 1, (d >> 2) & 1, (d >> 3) & 1);
        let p1 = 1 ^ d1 ^ d3 ^ d4;
        let p2 = 1 ^ d1 ^ d2 ^ d4;
        let p3 = 1 ^ d1 ^ d2 ^ d3;
        let seven = p1 | (d1 << 1) | (p2 << 2) | (d2 << 3) | (p3 << 4) | (d3 << 5) | (d4 << 7);
        // P4 makes the whole byte odd.
        let p4 = if (seven.count_ones() & 1) == 1 { 0 } else { 1 };
        t[d as usize] = seven | (p4 << 6);
        d += 1;
    }
    t
};

/// The 4 bits of a Hamming 8/4 byte, a single bit error corrected;
/// `None` for two errors or more.
pub fn hamming(b: u8) -> Option<u8> {
    let mut found = None;
    for (d, w) in HAMMING_8_4.iter().enumerate() {
        match (b ^ w).count_ones() {
            0 => return Some(d as u8),
            1 => found = Some(d as u8),
            _ => {}
        }
    }
    found
}

/// Encode 4 bits (for tests and test data).
pub fn hamming_encode(d: u8) -> u8 {
    HAMMING_8_4[(d & 15) as usize]
}

/// A 7-bit character of an odd-parity byte; `None` on a parity error.
pub fn parity(b: u8) -> Option<u8> {
    (b.count_ones() & 1 == 1).then_some(b & 0x7f)
}

/// Add odd parity to a 7-bit character (for tests and test data).
pub fn parity_encode(c: u8) -> u8 {
    let c = c & 0x7f;
    if c.count_ones() & 1 == 1 { c } else { c | 0x80 }
}

/// A page header's facts (packet X/0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub magazine: u8,
    /// Tens and units as sent (0 to 15 each; above 9: not a page to show).
    pub tens: u8,
    pub units: u8,
    pub subcode: u16,
    /// C4: erase the page's rows.
    pub erase: bool,
    /// C5: newsflash; C6: subtitle.
    pub newsflash: bool,
    pub subtitle: bool,
    /// C11: serial mode (all magazines in one sequence).
    pub serial: bool,
    /// C12–C14, as the number of EN 300 706 table 32 (0 English, 1 German,
    /// 2 Swedish, 3 Italian, 4 French, 5 Portuguese/Spanish, 6 Czech).
    pub national: u8,
}

impl Header {
    /// The page number (100 to 899), unless it is one not to show (hex
    /// digits, used for time filling and hidden pages).
    pub fn number(&self) -> Option<u16> {
        (self.tens <= 9 && self.units <= 9)
            .then(|| u16::from(self.magazine) * 100 + u16::from(self.tens) * 10 + u16::from(self.units))
    }
}

/// One packet, its 42 bytes in transmission bit order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Packet {
    Header(Header, [u8; 32]),
    /// Rows 1 to 24 (24: the Fastext row), 40 bytes with parity.
    Row(u8, u8, [u8; 40]),
    /// The Fastext links (X/27/0): red, green, yellow, cyan, index, and a
    /// sixth (page numbers; `None` for "none" (FF)).
    Links(u8, [Option<u16>; 6]),
    /// Another packet (26, 28 to 31, other designations): not used.
    Other,
}

/// The magazine (1–8) and packet number of the first two bytes.
fn mrag(b: &[u8]) -> Option<(u8, u8)> {
    let (a, c) = (hamming(b[0])?, hamming(b[1])?);
    let m = a & 7;
    Some((if m == 0 { 8 } else { m }, (a >> 3) | (c << 1)))
}

/// Read a packet; `None` if its address cannot be read.
pub fn parse(p: &[u8; 42]) -> Option<Packet> {
    let (magazine, y) = mrag(p)?;
    match y {
        0 => {
            let h = |i: usize| hamming(p[i]);
            let (units, tens) = (h(2)?, h(3)?);
            let (s1, s2, s3, s4) = (h(4)?, h(5)?, h(6)?, h(7)?);
            let (c7_10, c11_14) = (h(8)?, h(9)?);
            let subcode = u16::from(s1) | u16::from(s2 & 7) << 4 | u16::from(s3) << 8 | u16::from(s4 & 3) << 12;
            // C12 is the first bit sent of the three, and the highest of
            // the table's number.
            let national = ((c11_14 >> 1) & 1) << 2 | ((c11_14 >> 2) & 1) << 1 | ((c11_14 >> 3) & 1);
            let _ = c7_10;
            let mut text = [0u8; 32];
            text.copy_from_slice(&p[10..42]);
            Some(Packet::Header(
                Header {
                    magazine,
                    tens,
                    units,
                    subcode,
                    erase: s2 & 8 != 0,
                    newsflash: s4 & 4 != 0,
                    subtitle: s4 & 8 != 0,
                    serial: c11_14 & 1 != 0,
                    national,
                },
                text,
            ))
        }
        1..=24 => {
            let mut row = [0u8; 40];
            row.copy_from_slice(&p[2..42]);
            Some(Packet::Row(magazine, y, row))
        }
        27 => {
            if hamming(p[2])? != 0 {
                return Some(Packet::Other);
            }
            let mut links = [None; 6];
            for (i, l) in links.iter_mut().enumerate() {
                let b = &p[3 + 6 * i..9 + 6 * i];
                let (Some(units), Some(tens), Some(m1), Some(m23)) =
                    (hamming(b[0]), hamming(b[1]), hamming(b[3]), hamming(b[5]))
                else {
                    continue;
                };
                if units > 9 || tens > 9 {
                    continue;
                }
                let rel = (m1 >> 3) | ((m23 >> 2) & 3) << 1;
                let m = (magazine & 7) ^ rel;
                let m = if m == 0 { 8 } else { m };
                *l = Some(u16::from(m) * 100 + u16::from(tens) * 10 + u16::from(units));
            }
            Some(Packet::Links(magazine, links))
        }
        _ => Some(Packet::Other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hamming_words_and_correction() {
        assert_eq!(
            HAMMING_8_4,
            [0x15, 0x02, 0x49, 0x5e, 0x64, 0x73, 0x38, 0x2f, 0xd0, 0xc7, 0x8c, 0x9b, 0xa1, 0xb6, 0xfd, 0xea]
        );
        for d in 0..16u8 {
            let w = hamming_encode(d);
            assert_eq!(hamming(w), Some(d));
            for bit in 0..8 {
                assert_eq!(hamming(w ^ (1 << bit)), Some(d), "one error in {d}");
            }
            assert_eq!(hamming(w ^ 0b11), None, "two errors in {d}");
        }
    }

    #[test]
    fn odd_parity() {
        for c in 0x20..0x80u8 {
            assert_eq!(parity(parity_encode(c)), Some(c));
            assert_eq!(parity(parity_encode(c) ^ 1), None);
        }
    }
}
