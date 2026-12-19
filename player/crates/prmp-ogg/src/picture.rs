//! Embedded pictures: `METADATA_BLOCK_PICTURE` comments hold a base64-encoded
//! FLAC picture block.

/// A decoded embedded picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// FLAC/ID3 picture type (3 = front cover).
    pub kind: u32,
    /// MIME type as stored, e.g. `image/jpeg`; may be empty.
    pub mime: String,
    /// The image file data.
    pub data: Vec<u8>,
}

fn b64_val(c: u8) -> Option<u8> {
    Some(match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => return None,
    })
}

/// Standard base64 decoding; ignores whitespace and padding.
pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut acc = 0u32;
    let mut bits = 0;
    for &c in s.as_bytes() {
        if c == b'=' || c.is_ascii_whitespace() {
            continue;
        }
        acc = (acc << 6) | b64_val(c)? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// Parse a FLAC picture block.
pub fn parse_block(b: &[u8]) -> Option<Picture> {
    let rd = |pos: &mut usize| -> Option<u32> {
        let v = u32::from_be_bytes(b.get(*pos..*pos + 4)?.try_into().ok()?);
        *pos += 4;
        Some(v)
    };
    let mut pos = 0usize;
    let kind = rd(&mut pos)?;
    let mime_len = rd(&mut pos)? as usize;
    let mime_end = pos_after(b, pos, mime_len)?;
    let mime = String::from_utf8_lossy(&b[pos..mime_end]).into_owned();
    pos = mime_end;
    let desc_len = rd(&mut pos)? as usize;
    pos = pos_after(b, pos, desc_len)?;
    for _ in 0..4 {
        rd(&mut pos)?; // width, height, depth, colours
    }
    let data_len = rd(&mut pos)? as usize;
    let end = pos_after(b, pos, data_len)?;
    Some(Picture { kind, mime, data: b[pos..end].to_vec() })
}

fn pos_after(b: &[u8], start: usize, len: usize) -> Option<usize> {
    let end = start.checked_add(len)?;
    (end <= b.len()).then_some(end)
}

/// Pick the best embedded picture from comment values: front cover first,
/// otherwise the first decodable one.
pub fn best_picture<'a>(values: impl Iterator<Item = &'a str>) -> Option<Picture> {
    let mut first = None;
    for v in values {
        if let Some(p) = base64_decode(v).and_then(|b| parse_block(&b)) {
            if p.kind == 3 {
                return Some(p);
            }
            first.get_or_insert(p);
        }
    }
    first
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b64(data: &[u8]) -> String {
        const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut s = String::new();
        for ch in data.chunks(3) {
            let n = (ch[0] as u32) << 16 | (*ch.get(1).unwrap_or(&0) as u32) << 8 | *ch.get(2).unwrap_or(&0) as u32;
            for i in 0..4 {
                if i <= ch.len() {
                    s.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char);
                } else {
                    s.push('=');
                }
            }
        }
        s
    }

    fn block(kind: u32, mime: &str, data: &[u8]) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend(kind.to_be_bytes());
        b.extend((mime.len() as u32).to_be_bytes());
        b.extend(mime.as_bytes());
        b.extend(3u32.to_be_bytes());
        b.extend(b"abc");
        for v in [500u32, 500, 24, 0] {
            b.extend(v.to_be_bytes());
        }
        b.extend((data.len() as u32).to_be_bytes());
        b.extend(data);
        b
    }

    #[test]
    fn base64_roundtrip() {
        for s in [&b""[..], b"f", b"fo", b"foo", b"foob", b"fooba", b"foobar"] {
            assert_eq!(base64_decode(&b64(s)).unwrap(), s);
        }
        assert!(base64_decode("a$b").is_none());
    }

    #[test]
    fn picks_front_cover() {
        let other = b64(&block(0, "image/png", b"PNG"));
        let front = b64(&block(3, "image/jpeg", b"JPEGDATA"));
        let p = best_picture([other.as_str(), front.as_str()].into_iter()).unwrap();
        assert_eq!(p.kind, 3);
        assert_eq!(p.mime, "image/jpeg");
        assert_eq!(p.data, b"JPEGDATA");
        assert!(parse_block(&block(3, "x", b"data")[..20]).is_none());
    }
}
