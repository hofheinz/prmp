//! What a HEIC or AVIF file says about its picture: size, rotation, colours
//! and Exif data. Only its table of contents is read (the `meta` box of ISO
//! 23008-12), not the picture: that is ffmpeg's.

use crate::{Result, bad};
use std::io::{Read, Seek, SeekFrom};

/// More than this no table of contents has.
const MAX_META: u64 = 8 * 1024 * 1024;
/// More Exif data than this is not read.
const MAX_EXIF: usize = 1024 * 1024;

/// The colours of the picture.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Colours {
    /// As every screen shows them, or not said.
    #[default]
    Srgb,
    /// The wider range many phones use (Display P3).
    P3,
    /// By an ICC profile.
    Icc(Vec<u8>),
}

/// What is known about the picture.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Heif {
    /// As it is shown, so after its rotation.
    pub width: u32,
    pub height: u32,
    pub colours: Colours,
    /// From its byte order mark on.
    pub exif: Option<Vec<u8>>,
}

/// Whether a file that begins like this is of this kind.
pub fn is(start: &[u8]) -> bool {
    let brand = start.get(8..12).unwrap_or_default();
    start.get(4..8) == Some(b"ftyp")
        && [&b"heic"[..], b"heix", b"heim", b"heis", b"hevc", b"mif1", b"mif2", b"msf1", b"avif", b"avis"]
            .contains(&brand)
}

/// Reads numbers and boxes; past the end it gives nothing.
#[derive(Clone, Copy)]
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }

    /// A number of `n` bytes (at most 8).
    fn number(&mut self, n: usize) -> Option<u64> {
        Some(self.take(n)?.iter().fold(0, |v, b| v << 8 | *b as u64))
    }

    fn n(&mut self, bytes: usize) -> Option<usize> {
        self.number(bytes)?.try_into().ok()
    }

    /// Version and flags, at the start of many boxes.
    fn version(&mut self) -> Option<(u8, u32)> {
        let v = self.number(4)?;
        Some(((v >> 24) as u8, v as u32 & 0xff_ffff))
    }

    /// The next box: its name and contents.
    fn next_box(&mut self) -> Option<([u8; 4], Bytes<'a>)> {
        let len = self.n(4)?;
        let name = *self.take(4)?.first_chunk::<4>()?;
        let body = match len {
            0 => self.0.len(),
            1 => self.n(8)?.checked_sub(16)?,
            n => n.checked_sub(8)?,
        };
        Some((name, Bytes(self.take(body)?)))
    }

    /// The first box `name` in here.
    fn find(mut self, name: &[u8; 4]) -> Option<Bytes<'a>> {
        while let Some((n, b)) = self.next_box() {
            if n == *name {
                return Some(b);
            }
        }
        None
    }
}

/// The picture shown: the file's primary item.
fn primary(meta: Bytes) -> Option<usize> {
    let mut b = meta.find(b"pitm")?;
    let wide = b.version()?.0 > 0;
    b.n(if wide { 4 } else { 2 })
}

/// The properties of item `id`, in order: the kind of each and its contents.
fn properties<'a>(meta: Bytes<'a>, id: usize) -> Option<Vec<([u8; 4], Bytes<'a>)>> {
    let iprp = meta.find(b"iprp")?;
    let mut all = Vec::new();
    let mut list = iprp.find(b"ipco")?;
    while let Some(p) = list.next_box() {
        all.push(p);
    }
    let mut b = iprp.find(b"ipma")?;
    let (version, flags) = b.version()?;
    for _ in 0..b.n(4)? {
        let item = b.n(if version < 1 { 2 } else { 4 })?;
        let n = b.n(1)?;
        let mut of = Vec::new();
        for _ in 0..n {
            // The highest bit: a program must know the property.
            of.push(if flags & 1 == 1 { b.n(2)? & 0x7fff } else { b.n(1)? & 0x7f });
        }
        if item == id {
            return Some(of.into_iter().filter_map(|i| all.get(i.checked_sub(1)?).copied()).collect());
        }
    }
    None
}

/// The item that holds the Exif data.
fn exif_item(meta: Bytes) -> Option<usize> {
    let mut b = meta.find(b"iinf")?;
    let count = if b.version()?.0 == 0 { b.n(2)? } else { b.n(4)? };
    for _ in 0..count {
        let (_, mut e) = b.next_box()?;
        let wide = match e.version()?.0 {
            2 => false,
            3 => true,
            _ => continue,
        };
        let id = e.n(if wide { 4 } else { 2 })?;
        e.take(2)?;
        if e.take(4)? == b"Exif" {
            return Some(id);
        }
    }
    None
}

/// Where item `id` is: whether in the `idat` box, its place and its length.
fn location(meta: Bytes, id: usize) -> Option<(bool, u64, usize)> {
    let mut b = meta.find(b"iloc")?;
    let version = b.version()?.0;
    let (sizes, more) = (b.n(1)?, b.n(1)?);
    let (offset, length, base, index) = (sizes >> 4, sizes & 15, more >> 4, if version > 0 { more & 15 } else { 0 });
    let count = b.n(if version < 2 { 2 } else { 4 })?;
    for _ in 0..count {
        let item = b.n(if version < 2 { 2 } else { 4 })?;
        let method = if version > 0 { b.n(2)? & 15 } else { 0 };
        b.take(2)?;
        let from = b.number(base)?;
        let mut first = None;
        for _ in 0..b.n(2)? {
            b.take(index)?;
            let (at, len) = (b.number(offset)?, b.n(length)?);
            first.get_or_insert((from.checked_add(at)?, len));
        }
        if item == id {
            let (at, len) = first?;
            return (method < 2).then_some((method == 1, at, len));
        }
    }
    None
}

/// Read the file's table of contents.
pub fn read(r: &mut (impl Read + Seek)) -> Result<Heif> {
    let mut at = 0u64;
    let meta = loop {
        r.seek(SeekFrom::Start(at))?;
        let mut head = [0u8; 16];
        r.read_exact(&mut head[..8]).map_err(|_| bad("not a complete HEIC file"))?;
        let mut len = u32::from_be_bytes(*head.first_chunk().expect("4 bytes")) as u64;
        let mut start = 8;
        if len == 1 {
            r.read_exact(&mut head[8..])?;
            (len, start) = (u64::from_be_bytes(*head.last_chunk().expect("8 bytes")), 16);
        }
        if &head[4..8] == b"meta" {
            if len > MAX_META {
                return Err(bad("a HEIC file with too long a table of contents"));
            }
            let mut data = Vec::new();
            r.take(len.saturating_sub(start)).read_to_end(&mut data)?;
            break data;
        }
        if len < start {
            return Err(bad("a HEIC file without a table of contents"));
        }
        at = at.checked_add(len).ok_or_else(|| bad("a damaged HEIC file"))?;
    };
    let mut meta = Bytes(&meta);
    meta.version();
    let of = primary(meta).and_then(|id| properties(meta, id)).ok_or_else(|| bad("a HEIC file without a picture"))?;
    let mut out = Heif::default();
    let mut turned = false;
    for (kind, mut p) in of {
        match &kind {
            b"ispe" => {
                p.version();
                (out.width, out.height) = (p.n(4).unwrap_or(0) as u32, p.n(4).unwrap_or(0) as u32);
            }
            b"irot" => turned = p.n(1).unwrap_or(0) & 1 == 1,
            b"colr" => match p.take(4) {
                Some(b"prof" | b"rICC") => out.colours = Colours::Icc(p.0.to_vec()),
                // Primaries 12 of ITU-T H.273.
                Some(b"nclx") if out.colours == Colours::Srgb && p.n(2) == Some(12) => out.colours = Colours::P3,
                _ => {}
            },
            _ => {}
        }
    }
    if out.width == 0 || out.height == 0 {
        return Err(bad("a HEIC file that does not say how large its picture is"));
    }
    if turned {
        (out.width, out.height) = (out.height, out.width);
    }
    out.exif = exif_item(meta).and_then(|id| location(meta, id)).and_then(|(inside, at, len)| {
        let len = len.min(MAX_EXIF);
        let data = if inside {
            let from = usize::try_from(at).ok()?;
            meta.find(b"idat")?.0.get(from..from.checked_add(len)?)?.to_vec()
        } else {
            let mut data = Vec::new();
            r.seek(SeekFrom::Start(at)).ok()?;
            r.take(len as u64).read_to_end(&mut data).ok()?;
            data
        };
        // It begins with how far the byte order mark is away.
        let mark = 4usize.checked_add(Bytes(&data).n(4)?)?;
        Some(data.get(mark..)?.to_vec())
    });
    Ok(out)
}

/// A HEIC file without its picture, for tests: its size as stored, how often
/// it is turned by 90° anticlockwise, colours and Exif data.
#[cfg(test)]
pub fn sample(width: u32, height: u32, turns: u8, colours: &Colours, exif: &[u8]) -> Vec<u8> {
    let b = |name: &[u8; 4], body: &[&[u8]]| {
        let body = body.concat();
        [&(body.len() as u32 + 8).to_be_bytes()[..], name, &body].concat()
    };
    let colr = match colours {
        Colours::Srgb => b(b"colr", &[b"nclx", &[0, 1, 0, 13, 0, 6, 0x80]]),
        Colours::P3 => b(b"colr", &[b"nclx", &[0, 12, 0, 13, 0, 6, 0x80]]),
        Colours::Icc(d) => b(b"colr", &[b"prof", d]),
    };
    let infe = |id: u8, kind: &[u8; 4]| b(b"infe", &[&[2, 0, 0, 0, 0, id, 0, 0], kind, &[0]]);
    let ispe = |w: u32, h: u32| b(b"ispe", &[&[0; 4], &w.to_be_bytes(), &h.to_be_bytes()]);
    // Item 2 (a tile) is 512 × 512, item 1 (the picture) made of them.
    let ipco = b(b"ipco", &[&ispe(512, 512), &ispe(width, height), &b(b"irot", &[&[turns]]), &colr]);
    let ipma = b(b"ipma", &[&[0; 4], &2u32.to_be_bytes(), &[0, 2, 1, 1], &[0, 1, 3, 2, 0x80 | 3, 4]]);
    let ftyp = b(b"ftyp", &[b"heic", &[0; 4], b"mif1heic"]);
    let exif = [&0u32.to_be_bytes()[..], exif].concat();
    let meta = |at: u32| {
        let iloc = [
            &[1, 0, 0, 0, 0x44, 0, 0, 1][..],
            &[0, 3, 0, 0, 0, 0, 0, 1],
            &at.to_be_bytes(),
            &(exif.len() as u32).to_be_bytes(),
        ];
        b(
            b"meta",
            &[
                &[0; 4],
                &b(b"pitm", &[&[0, 0, 0, 0, 0, 1]]),
                &b(b"iinf", &[&[0, 0, 0, 0, 0, 3], &infe(1, b"grid"), &infe(2, b"hvc1"), &infe(3, b"Exif")]),
                &b(b"iloc", &iloc),
                &b(b"iprp", &[&ipco, &ipma]),
            ],
        )
    };
    let at = ftyp.len() + meta(0).len() + 8;
    [ftyp, meta(at as u32), b(b"mdat", &[&exif])].concat()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn reads_size_rotation_colours_and_exif() {
        let ex = crate::exif::sample(true, 6, "2026:07:12 12:39:10");
        for (turns, colours, size) in [
            (0, Colours::Srgb, (4000, 3000)),
            (3, Colours::P3, (3000, 4000)),
            (2, Colours::Icc(vec![1, 2, 3]), (4000, 3000)),
        ] {
            let f = sample(4000, 3000, turns, &colours, &ex);
            assert!(is(&f));
            let h = read(&mut Cursor::new(&f)).unwrap();
            assert_eq!((h.width, h.height), size);
            assert_eq!(h.colours, colours);
            assert_eq!(h.exif.as_deref(), Some(&ex[..]));
        }
    }

    #[test]
    fn damaged_files_are_refused() {
        let f = sample(4000, 3000, 1, &Colours::Srgb, &crate::exif::sample(false, 1, "2026:07:12 12:39:10"));
        for n in 0..f.len() {
            let _ = read(&mut Cursor::new(&f[..n]));
            // A wrong byte anywhere.
            let mut g = f.clone();
            g[n] = 0xff;
            let _ = read(&mut Cursor::new(&g));
        }
        assert!(read(&mut Cursor::new(&f[..40])).is_err());
        assert!(!is(b"\xff\xd8\xff\xe1 JPEG file"));
    }
}
