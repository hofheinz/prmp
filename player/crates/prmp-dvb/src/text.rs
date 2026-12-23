//! DVB strings (EN 300 468 Annex A): the first byte may choose the
//! character table; without one it is the default table (ISO 6937 with
//! the euro sign), whose accents come before their letter.

/// The text of a DVB string; line breaks (0x8A) as `\n`, other control
/// codes (emphasis on and off) left out.
pub fn decode(b: &[u8]) -> String {
    let Some(&first) = b.first() else { return String::new() };
    let s = match first {
        0x20.. => iso6937(b),
        0x01..=0x0b => iso8859(usize::from(first) + 4, &b[1..]),
        0x10 if b.len() >= 3 => iso8859(usize::from(b[2]), &b[3..]),
        0x11 => ucs2(&b[1..]),
        0x15 => String::from_utf8_lossy(&b[1..]).into_owned(),
        _ => iso6937(b.get(1..).unwrap_or_default()),
    };
    clean(&s)
}

/// How many bytes the table choice at the start of `b` takes (0: none).
pub fn selector_len(b: &[u8]) -> usize {
    match b.first() {
        Some(0x10) => 3.min(b.len()),
        Some(0x1f) => 2.min(b.len()),
        Some(0x00..=0x1f) => 1,
        _ => 0,
    }
}

/// Control codes to line breaks or nothing; private-use control codes of
/// UTF-8 and UCS-2 strings (U+E080…U+E09F) too.
fn clean(s: &str) -> String {
    s.chars()
        .filter_map(|c| match c as u32 {
            0x8a | 0xe08a | 0x0a => Some('\n'),
            0x00..=0x1f | 0x7f..=0x9f | 0xe080..=0xe09f => None,
            _ => Some(c),
        })
        .collect()
}

fn ucs2(b: &[u8]) -> String {
    let units: Vec<u16> = b.as_chunks::<2>().0.iter().map(|&c| u16::from_be_bytes(c)).collect();
    String::from_utf16_lossy(&units)
}

/// ISO 8859 part `n`; the parts with Latin letters, Cyrillic and Greek
/// (others read as part 1).
fn iso8859(n: usize, b: &[u8]) -> String {
    b.iter()
        .map(|&c| {
            if c < 0xa0 {
                return char::from(c);
            }
            let u = match n {
                2 => LATIN2[usize::from(c - 0xa0)],
                5 => match c {
                    0xa0 => 0xa0,
                    0xad => 0xad,
                    0xf0 => 0x2116,
                    0xfd => 0xa7,
                    _ => 0x0360 + u32::from(c),
                },
                7 => match c {
                    0xa0..=0xb3 | 0xb7 | 0xbb | 0xbd => GREEK_LOW[usize::from(c - 0xa0)],
                    _ => 0x02d0 + u32::from(c),
                },
                9 => match c {
                    0xd0 => 0x011e,
                    0xdd => 0x0130,
                    0xde => 0x015e,
                    0xf0 => 0x011f,
                    0xfd => 0x0131,
                    0xfe => 0x015f,
                    _ => u32::from(c),
                },
                15 => match c {
                    0xa4 => 0x20ac,
                    0xa6 => 0x0160,
                    0xa8 => 0x0161,
                    0xb4 => 0x017d,
                    0xb8 => 0x017e,
                    0xbc => 0x0152,
                    0xbd => 0x0153,
                    0xbe => 0x0178,
                    _ => u32::from(c),
                },
                _ => u32::from(c),
            };
            char::from_u32(u).unwrap_or('\u{fffd}')
        })
        .collect()
}

#[rustfmt::skip]
const LATIN2: [u32; 96] = [
    0xa0, 0x104, 0x2d8, 0x141, 0xa4, 0x13d, 0x15a, 0xa7, 0xa8, 0x160, 0x15e, 0x164, 0x179, 0xad, 0x17d, 0x17b,
    0xb0, 0x105, 0x2db, 0x142, 0xb4, 0x13e, 0x15b, 0x2c7, 0xb8, 0x161, 0x15f, 0x165, 0x17a, 0x2dd, 0x17e, 0x17c,
    0x154, 0xc1, 0xc2, 0x102, 0xc4, 0x139, 0x106, 0xc7, 0x10c, 0xc9, 0x118, 0xcb, 0x11a, 0xcd, 0xce, 0x10e,
    0x110, 0x143, 0x147, 0xd3, 0xd4, 0x150, 0xd6, 0xd7, 0x158, 0x16e, 0xda, 0x170, 0xdc, 0xdd, 0x162, 0xdf,
    0x155, 0xe1, 0xe2, 0x103, 0xe4, 0x13a, 0x107, 0xe7, 0x10d, 0xe9, 0x119, 0xeb, 0x11b, 0xed, 0xee, 0x10f,
    0x111, 0x144, 0x148, 0xf3, 0xf4, 0x151, 0xf6, 0xf7, 0x159, 0x16f, 0xfa, 0x171, 0xfc, 0xfd, 0x163, 0x2d9,
];

#[rustfmt::skip]
const GREEK_LOW: [u32; 30] = [
    0xa0, 0x2018, 0x2019, 0xa3, 0x20ac, 0x20af, 0xa6, 0xa7, 0xa8, 0xa9, 0x37a, 0xab, 0xac, 0xad, 0xfffd, 0x2015,
    0xb0, 0xb1, 0xb2, 0xb3, 0x384, 0x385, 0x386, 0xb7, 0x388, 0x389, 0x38a, 0xbb, 0x38c, 0xbd,
];

/// The default table's upper half (0xA0…0xFF); 0xC1…0xCF are accents.
#[rustfmt::skip]
const DEFAULT_HIGH: [u32; 96] = [
    0xa0, 0xa1, 0xa2, 0xa3, 0x20ac, 0xa5, 0xfffd, 0xa7, 0xa4, 0x2018, 0x201c, 0xab, 0x2190, 0x2191, 0x2192, 0x2193,
    0xb0, 0xb1, 0xb2, 0xb3, 0xd7, 0xb5, 0xb6, 0xb7, 0xf7, 0x2019, 0x201d, 0xbb, 0xbc, 0xbd, 0xbe, 0xbf,
    0xfffd, 0x300, 0x301, 0x302, 0x303, 0x304, 0x306, 0x307, 0x308, 0x308, 0x30a, 0x327, 0xfffd, 0x30b, 0x328, 0x30c,
    0x2015, 0xb9, 0xae, 0xa9, 0x2122, 0x266a, 0xac, 0xa6, 0xfffd, 0xfffd, 0xfffd, 0xfffd, 0x215b, 0x215c, 0x215d, 0x215e,
    0x2126, 0xc6, 0x110, 0xaa, 0x126, 0xfffd, 0x132, 0x13f, 0x141, 0xd8, 0x152, 0xba, 0xde, 0x166, 0x14a, 0x149,
    0x138, 0xe6, 0x111, 0xf0, 0x127, 0x131, 0x133, 0x140, 0x142, 0xf8, 0x153, 0xdf, 0xfe, 0x167, 0x14b, 0xad,
];

/// Accent (combining mark) and letter to one letter, where Unicode has it.
fn compose(mark: u32, base: char) -> Option<char> {
    let (from, to): (&str, &str) = match mark {
        0x300 => ("AEIOUaeiou", "ÀÈÌÒÙàèìòù"),
        0x301 => ("AEIOUYaeiouyCNSZcnszRrLl", "ÁÉÍÓÚÝáéíóúýĆŃŚŹćńśźŔŕĹĺ"),
        0x302 => ("AEIOUaeiouCGHJSWYcghjswy", "ÂÊÎÔÛâêîôûĈĜĤĴŜŴŶĉĝĥĵŝŵŷ"),
        0x303 => ("ANOanoIiUu", "ÃÑÕãñõĨĩŨũ"),
        0x304 => ("AEIOUaeiou", "ĀĒĪŌŪāēīōū"),
        0x306 => ("AGUagu", "ĂĞŬăğŭ"),
        0x307 => ("CEGIZcegz", "ĊĖĠİŻċėġż"),
        0x308 => ("AEIOUYaeiouy", "ÄËÏÖÜŸäëïöüÿ"),
        0x30a => ("AUau", "ÅŮåů"),
        0x327 => ("CGKLNRSTcgklnrst", "ÇĢĶĻŅŖŞŢçģķļņŗşţ"),
        0x30b => ("OUou", "ŐŰőű"),
        0x328 => ("AEIUaeiu", "ĄĘĮŲąęįų"),
        0x30c => ("CDENRSTZcdenrstz", "ČĎĚŇŘŠŤŽčďěňřšťž"),
        _ => return None,
    };
    let i = from.chars().position(|c| c == base)?;
    to.chars().nth(i)
}

fn iso6937(b: &[u8]) -> String {
    let mut out = String::with_capacity(b.len());
    let mut mark: Option<u32> = None;
    for &c in b {
        let u = if c < 0xa0 { u32::from(c) } else { DEFAULT_HIGH[usize::from(c - 0xa0)] };
        if (0xc1..=0xcf).contains(&c) {
            mark = (u != 0xfffd).then_some(u);
            continue;
        }
        let ch = char::from_u32(u).unwrap_or('\u{fffd}');
        match mark.take() {
            Some(m) => match compose(m, ch) {
                Some(x) => out.push(x),
                None => {
                    out.push(ch);
                    out.extend(char::from_u32(m));
                }
            },
            None => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables() {
        assert_eq!(decode(b""), "");
        // The default table: accent before the letter.
        assert_eq!(decode(b"M\xc8unchen \xa4 5 Stra\xfbe"), "München € 5 Straße");
        assert_eq!(decode(b"\xc2Ecole \xcfcesky"), "École česky");
        assert_eq!(decode(b"Zeile\x8aZwei \x86fett\x87"), "Zeile\nZwei fett");
        // ISO 8859-9, -15 and -1 (0x10 0x00 0x01).
        assert_eq!(decode(b"\x05G\xfcnther \xd0"), "Günther Ğ");
        assert_eq!(decode(b"\x0b\xa4 \xbd"), "€ œ");
        assert_eq!(decode(b"\x10\x00\x01K\xf6ln"), "Köln");
        assert_eq!(decode(b"\x10\x00\x02\xa3\xf3d\xbc"), "Łódź");
        assert_eq!(decode(b"\x01\xbf\xe0\xd8\xd2\xd5\xe2"), "Привет");
        // UTF-8 with its line break, UCS-2.
        assert_eq!(decode("\u{15}Grüße\u{e08a}aus Mainz".as_bytes()), "Grüße\naus Mainz");
        assert_eq!(decode(b"\x11\x00\x5a\x00\xfc"), "Zü");
        assert_eq!(selector_len(b"\x10\x00\x05abc"), 3);
        assert_eq!(selector_len(b"\x05abc"), 1);
        assert_eq!(selector_len(b"abc"), 0);
    }
}
