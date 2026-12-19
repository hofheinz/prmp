//! ID3v2.2/2.3/2.4 tags (MP3), read into Vorbis comment names. Written for
//! what MusicBrainz Picard and common taggers produce: text frames, `TXXX`,
//! `UFID` (the recording ID), `APIC` and `USLT`.

use crate::Result;
use crate::tags::{Found, freeform_key, image_mime};
use prmp_ogg::picture::Picture;
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Largest tag we read (covers included).
const MAX_TAG: usize = 64 * 1024 * 1024;

pub(crate) fn read_file(path: &Path) -> Result<Found> {
    let mut f = File::open(path)?;
    let mut head = [0u8; 10];
    if f.read_exact(&mut head).is_err() || &head[..3] != b"ID3" {
        return Ok(Found::default());
    }
    let size = syncsafe(&head[6..10]) as usize;
    if size > MAX_TAG {
        return Ok(Found::default());
    }
    let mut body = vec![0u8; size];
    f.read_exact(&mut body)?;
    Ok(parse(head[3], head[5], body))
}

fn syncsafe(b: &[u8]) -> u32 {
    b.iter().fold(0u32, |a, &x| (a << 7) | (x & 0x7f) as u32)
}

/// Undo "unsynchronisation": every `FF 00` becomes `FF`.
fn unsync(b: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        out.push(b[i]);
        if b[i] == 0xff && b.get(i + 1) == Some(&0) {
            i += 1;
        }
        i += 1;
    }
    out
}

/// Parse a tag body (after the 10-byte header).
pub(crate) fn parse(version: u8, flags: u8, mut body: Vec<u8>) -> Found {
    let mut found = Found::default();
    if !(2..=4).contains(&version) {
        return found;
    }
    if version < 4 && flags & 0x80 != 0 {
        body = unsync(&body);
    }
    let mut pos = 0usize;
    if flags & 0x40 != 0 && version >= 3 {
        // Extended header.
        let Some(b) = body.get(0..4) else { return found };
        pos = if version == 4 { syncsafe(b) as usize } else { u32::from_be_bytes(b.try_into().unwrap()) as usize + 4 };
    }
    let (id_len, hdr_len) = if version == 2 { (3, 6) } else { (4, 10) };
    while pos + hdr_len <= body.len() {
        let h = &body[pos..pos + hdr_len];
        if h[0] == 0 {
            break; // padding
        }
        let id = String::from_utf8_lossy(&h[..id_len]).into_owned();
        let size = match version {
            2 => u32::from_be_bytes([0, h[3], h[4], h[5]]) as usize,
            3 => u32::from_be_bytes(h[4..8].try_into().unwrap()) as usize,
            _ => syncsafe(&h[4..8]) as usize,
        };
        let fflags = if version >= 3 { h[9] } else { 0 };
        pos += hdr_len;
        let Some(data) = body.get(pos..pos + size) else { break };
        pos += size;
        let mut data = data.to_vec();
        if version == 4 {
            if fflags & 0x0c != 0 {
                continue; // compressed or encrypted
            }
            if fflags & 0x01 != 0 && data.len() >= 4 {
                data.drain(..4); // data length indicator
            }
            if fflags & 0x02 != 0 {
                data = unsync(&data);
            }
        } else if version == 3 && fflags & 0xc0 != 0 {
            continue; // compressed or encrypted (v2.3 flag bits)
        }
        frame(&mut found, version, &id, &data);
    }
    found
}

/// Text in one of the ID3 encodings; several values are separated by NULs.
fn text(enc: u8, b: &[u8]) -> String {
    match enc {
        0 => b.iter().map(|&c| c as char).collect(),
        1 | 2 => {
            let (mut be, mut b) = (enc == 2, b);
            if b.len() >= 2 && enc == 1 {
                match (b[0], b[1]) {
                    (0xfe, 0xff) => (be, b) = (true, &b[2..]),
                    (0xff, 0xfe) => (be, b) = (false, &b[2..]),
                    _ => {}
                }
            }
            let units: Vec<u16> = b
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&c| if be { u16::from_be_bytes(c) } else { u16::from_le_bytes(c) })
                .collect();
            // UTF-16 values after a NUL may carry their own BOM.
            String::from_utf16_lossy(&units).replace(['\u{feff}', '\u{fffe}'], "")
        }
        _ => String::from_utf8_lossy(b).into_owned(),
    }
}

/// Split a NUL-terminated string in encoding `enc` off the front of `b`.
fn split_terminated(enc: u8, b: &[u8]) -> (String, &[u8]) {
    let wide = enc == 1 || enc == 2;
    let end = if wide {
        b.as_chunks::<2>().0.iter().position(|c| c == &[0, 0]).map(|i| i * 2)
    } else {
        b.iter().position(|&c| c == 0)
    };
    match end {
        Some(e) => (text(enc, &b[..e]), &b[e + if wide { 2 } else { 1 }..]),
        None => (text(enc, b), &[]),
    }
}

/// Values of a text frame.
fn values(data: &[u8]) -> Vec<String> {
    let Some((&enc, rest)) = data.split_first() else { return vec![] };
    text(enc, rest).split('\0').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

/// `TCON` values may be ID3v1 genre numbers like `(17)` or `17`.
fn genre(v: &str) -> String {
    const NAMES: &[&str] = &[
        "Blues",
        "Classic Rock",
        "Country",
        "Dance",
        "Disco",
        "Funk",
        "Grunge",
        "Hip-Hop",
        "Jazz",
        "Metal",
        "New Age",
        "Oldies",
        "Other",
        "Pop",
        "R&B",
        "Rap",
        "Reggae",
        "Rock",
        "Techno",
        "Industrial",
        "Alternative",
        "Ska",
        "Death Metal",
        "Pranks",
        "Soundtrack",
        "Euro-Techno",
        "Ambient",
        "Trip-Hop",
        "Vocal",
        "Jazz+Funk",
        "Fusion",
        "Trance",
        "Classical",
        "Instrumental",
        "Acid",
        "House",
        "Game",
        "Sound Clip",
        "Gospel",
        "Noise",
        "Alternative Rock",
        "Bass",
        "Soul",
        "Punk",
        "Space",
        "Meditative",
        "Instrumental Pop",
        "Instrumental Rock",
        "Ethnic",
        "Gothic",
        "Darkwave",
        "Techno-Industrial",
        "Electronic",
        "Pop-Folk",
        "Eurodance",
        "Dream",
        "Southern Rock",
        "Comedy",
        "Cult",
        "Gangsta",
        "Top 40",
        "Christian Rap",
        "Pop/Funk",
        "Jungle",
        "Native American",
        "Cabaret",
        "New Wave",
        "Psychedelic",
        "Rave",
        "Showtunes",
        "Trailer",
        "Lo-Fi",
        "Tribal",
        "Acid Punk",
        "Acid Jazz",
        "Polka",
        "Retro",
        "Musical",
        "Rock & Roll",
        "Hard Rock",
    ];
    let inner = v.strip_prefix('(').and_then(|s| s.split_once(')'));
    let (num, rest) = match inner {
        Some((n, rest)) => (n, rest.trim()),
        None => (v, ""),
    };
    if !rest.is_empty() {
        return rest.to_string();
    }
    match num.parse::<usize>() {
        Ok(i) => NAMES.get(i).map(|s| s.to_string()).unwrap_or_else(|| v.to_string()),
        Err(_) => v.to_string(),
    }
}

fn frame(found: &mut Found, version: u8, id: &str, data: &[u8]) {
    let key = match id {
        "TIT2" | "TT2" => "TITLE",
        "TPE1" | "TP1" => "ARTIST",
        "TALB" | "TAL" => "ALBUM",
        "TPE2" | "TP2" => "ALBUMARTIST",
        "TRCK" | "TRK" => "TRACKNUMBER",
        "TPOS" | "TPA" => "DISCNUMBER",
        "TDRC" | "TYER" | "TYE" => "DATE",
        "TDOR" | "TORY" | "TOR" => "ORIGINALDATE",
        "TSOP" | "XSOP" => "ARTISTSORT",
        "TSO2" => "ALBUMARTISTSORT",
        "TCOM" | "TCM" => "COMPOSER",
        "TSRC" | "TRC" => "ISRC",
        "TPUB" | "TPB" => "LABEL",
        "TMED" => "MEDIA",
        "TCON" | "TCO" => {
            for v in values(data) {
                found.add("GENRE", &genre(&v));
            }
            return;
        }
        "TXXX" | "TXX" => {
            let Some((&enc, rest)) = data.split_first() else { return };
            let (desc, value) = split_terminated(enc, rest);
            let key = freeform_key(&desc);
            for v in text(enc, value).split('\0') {
                found.add(&key, v);
            }
            return;
        }
        "UFID" | "UFI" => {
            let (owner, id) = split_terminated(0, data);
            if owner == "http://musicbrainz.org" {
                found.add("MUSICBRAINZ_TRACKID", &String::from_utf8_lossy(id));
            }
            return;
        }
        "USLT" | "ULT" => {
            let Some((&enc, rest)) = data.split_first() else { return };
            let Some(rest) = rest.get(3..) else { return }; // language
            let (_, lyrics) = split_terminated(enc, rest);
            found.add("LYRICS", &text(enc, lyrics));
            return;
        }
        "APIC" | "PIC" => {
            let Some((&enc, rest)) = data.split_first() else { return };
            let (mime, rest) = if version == 2 {
                let Some(fmt) = rest.get(..3) else { return };
                (if fmt.eq_ignore_ascii_case(b"PNG") { "image/png" } else { "image/jpeg" }.to_string(), &rest[3..])
            } else {
                split_terminated(0, rest)
            };
            let Some((&kind, rest)) = rest.split_first() else { return };
            let (_, img) = split_terminated(enc, rest);
            if !img.is_empty() {
                let mime = if mime.contains('/') { mime } else { image_mime(img).to_string() };
                found.pictures.push(Picture { kind: kind as u32, mime, data: img.to_vec() });
            }
            return;
        }
        _ => return,
    };
    for v in values(data) {
        found.add(key, &v);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// An ID3v2.4 tag with the given frames (id, payload).
    pub(crate) fn tag(frames: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut body = Vec::new();
        for (id, data) in frames {
            body.extend_from_slice(id.as_bytes());
            let n = data.len() as u32;
            body.extend_from_slice(&[
                (n >> 21) as u8 & 0x7f,
                (n >> 14) as u8 & 0x7f,
                (n >> 7) as u8 & 0x7f,
                n as u8 & 0x7f,
            ]);
            body.extend_from_slice(&[0, 0]);
            body.extend_from_slice(data);
        }
        let n = body.len() as u32;
        let mut t = b"ID3\x04\x00\x00".to_vec();
        t.extend_from_slice(&[(n >> 21) as u8 & 0x7f, (n >> 14) as u8 & 0x7f, (n >> 7) as u8 & 0x7f, n as u8 & 0x7f]);
        t.extend(body);
        t
    }

    pub(crate) fn utf8(s: &str) -> Vec<u8> {
        let mut v = vec![3];
        v.extend_from_slice(s.as_bytes());
        v
    }

    #[test]
    fn frames() {
        let mut utf16 = vec![1, 0xff, 0xfe];
        for u in "Über".encode_utf16() {
            utf16.extend_from_slice(&u.to_le_bytes());
        }
        let t = tag(&[
            ("TIT2", utf16),
            ("TPE1", utf8("A\0B")),
            ("TRCK", utf8("3/12")),
            ("TCON", utf8("(17)")),
            ("TXXX", utf8("MusicBrainz Album Id\0abcd")),
            ("UFID", b"http://musicbrainz.org\0rec-id".to_vec()),
            ("APIC", b"\x00image/png\0\x03cover\0\x89PNGdata".to_vec()),
        ]);
        let f = parse(4, 0, t[10..].to_vec());
        let get = |k: &str| f.entries.iter().filter(|(a, _)| a == k).map(|(_, v)| v.as_str()).collect::<Vec<_>>();
        assert_eq!(get("TITLE"), ["Über"]);
        assert_eq!(get("ARTIST"), ["A", "B"]);
        assert_eq!(get("TRACKNUMBER"), ["3/12"]);
        assert_eq!(get("GENRE"), ["Rock"]);
        assert_eq!(get("MUSICBRAINZ_ALBUMID"), ["abcd"]);
        assert_eq!(get("MUSICBRAINZ_TRACKID"), ["rec-id"]);
        assert_eq!(f.pictures.len(), 1);
        assert_eq!(
            (f.pictures[0].kind, f.pictures[0].mime.as_str(), &f.pictures[0].data[..4]),
            (3, "image/png", &b"\x89PNG"[..])
        );
    }

    #[test]
    fn genres_and_unsync() {
        assert_eq!(genre("(8)Free Jazz"), "Free Jazz");
        assert_eq!(genre("8"), "Jazz");
        assert_eq!(genre("Synthpop"), "Synthpop");
        assert_eq!(unsync(&[0xff, 0x00, 0xe0, 0x01]), [0xff, 0xe0, 0x01]);
    }
}
