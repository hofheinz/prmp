//! What a HEIC or AVIF file says about its picture: size, rotation, colours
//! and Exif data. Only its table of contents is read (the `meta` box of ISO
//! 23008-12), not the picture: that is ffmpeg's. It is also all that changes
//! when a photo is turned for good ([`turned`]).

use crate::picture::Turn;
use crate::{Result, bad, exif};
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

/// How the numbers of the picture become colours, as ITU-T H.273 counts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Numbers {
    pub primaries: u16,
    pub transfer: u16,
    pub matrix: u16,
    pub full: bool,
}

/// What is known about the picture.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Heif {
    /// As it is shown, so after its rotation.
    pub width: u32,
    pub height: u32,
    pub colours: Colours,
    /// Where the file says it.
    pub numbers: Option<Numbers>,
    /// Bits of each of a pixel's numbers.
    pub bits: u8,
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

/// Whether it is an AVIF file, not a HEIC one.
pub fn is_avif(start: &[u8]) -> bool {
    matches!(start.get(8..12), Some(b"avif" | b"avis"))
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

/// A property: its kind and its contents.
type Property<'a> = ([u8; 4], Bytes<'a>);

/// The properties items have.
struct Properties<'a> {
    all: Vec<Property<'a>>,
    /// The box `ipco` they are in, and `ipma`, which says whose they are.
    list: Bytes<'a>,
    owners: Bytes<'a>,
    /// Which property is meant takes two bytes.
    wide: bool,
    items: Vec<Owner<'a>>,
}

/// Which properties an item has, in order (counted from 1), and where that is
/// said, from their number on.
struct Owner<'a> {
    item: usize,
    has: Vec<usize>,
    at: Bytes<'a>,
}

impl<'a> Properties<'a> {
    fn of(meta: Bytes<'a>) -> Option<Properties<'a>> {
        let iprp = meta.find(b"iprp")?;
        let mut all = Vec::new();
        let list = iprp.find(b"ipco")?;
        let mut rest = list;
        while let Some(p) = rest.next_box() {
            all.push(p);
        }
        let owners = iprp.find(b"ipma")?;
        let mut b = owners;
        let (version, flags) = b.version()?;
        let wide = flags & 1 == 1;
        let mut items = Vec::new();
        for _ in 0..b.n(4)? {
            let item = b.n(if version < 1 { 2 } else { 4 })?;
            let before = b;
            let mut has = Vec::new();
            for _ in 0..b.n(1)? {
                // The highest bit: a program must know the property.
                has.push(if wide { b.n(2)? & 0x7fff } else { b.n(1)? & 0x7f });
            }
            let at = Bytes(&before.0[..before.0.len() - b.0.len()]);
            items.push(Owner { item, has, at });
        }
        Some(Properties { all, list, owners, wide, items })
    }

    /// Those of item `id`, in order.
    fn item(&self, id: usize) -> Option<Vec<Property<'a>>> {
        let o = self.items.iter().find(|o| o.item == id)?;
        Some(o.has.iter().filter_map(|i| self.all.get(i.checked_sub(1)?).copied()).collect())
    }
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
    let of = primary(meta).and_then(|id| Properties::of(meta)?.item(id));
    let of = of.ok_or_else(|| bad("a HEIC file without a picture"))?;
    let mut out = Heif { bits: 8, ..Heif::default() };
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
                Some(b"nclx") => {
                    let mut n = || p.number(2).unwrap_or(2) as u16;
                    let (primaries, transfer, matrix) = (n(), n(), n());
                    let full = p.n(1).unwrap_or(0) & 0x80 != 0;
                    out.numbers = Some(Numbers { primaries, transfer, matrix, full });
                    if out.colours == Colours::Srgb && primaries == 12 {
                        out.colours = Colours::P3;
                    }
                }
                _ => {}
            },
            // How many numbers a pixel has, and the bits of each.
            b"pixi" => {
                p.version();
                let n = p.n(1).unwrap_or(0);
                out.bits = p.take(n).and_then(|b| b.iter().max()).copied().unwrap_or(8);
            }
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

/// Another file made of `data`: with numbers written over others, and with
/// more in between.
struct Edit<'a> {
    data: &'a [u8],
    over: Vec<(usize, Vec<u8>)>,
    more: Vec<(usize, Vec<u8>)>,
}

impl Edit<'_> {
    /// Where a part of the file is in it.
    fn at(&self, part: &[u8]) -> usize {
        part.as_ptr() as usize - self.data.as_ptr() as usize
    }

    /// Say that the box with these contents is longer by `by`.
    fn longer(&mut self, body: Bytes, by: usize) -> Option<()> {
        let at = self.at(body.0);
        let is = |head: usize| {
            let len = Bytes(self.data.get(at.checked_sub(head)?..)?).n(4)?;
            Some((len, body.0.len() + head))
        };
        match is(8) {
            Some((len, all)) if len == all => {
                self.over.push((at - 8, u32::try_from(len + by).ok()?.to_be_bytes().to_vec()));
            }
            // As long as the file goes on.
            Some((0, _)) => {}
            // Its length takes eight bytes.
            _ => {
                let (len, all) = is(16)?;
                if len != 1 {
                    return None;
                }
                self.over.push((at - 8, ((all + by) as u64).to_be_bytes().to_vec()));
            }
        }
        Some(())
    }

    fn done(mut self) -> Option<Vec<u8>> {
        let mut out = self.data.to_vec();
        for (at, v) in self.over {
            out.get_mut(at..at + v.len())?.copy_from_slice(&v);
        }
        self.more.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        for (at, v) in self.more {
            out.splice(at..at, v);
        }
        Some(out)
    }
}

/// The items that are a picture of the same as item `id`: itself, small ones
/// of it, and what belongs to it, such as how far away everything is.
fn family(meta: Bytes, id: usize) -> Vec<usize> {
    let mut all = vec![id];
    let mut more = || {
        let mut b = meta.find(b"iref")?;
        let wide = if b.version()?.0 == 0 { 2 } else { 4 };
        while let Some((kind, mut r)) = b.next_box() {
            let from = r.n(wide)?;
            let to: Option<Vec<usize>> = (0..r.n(2)?).map(|_| r.n(wide)).collect();
            if matches!(&kind, b"thmb" | b"auxl") && to?.contains(&id) {
                all.push(from);
            }
        }
        Some(())
    };
    more();
    all
}

/// Everything after the table of contents is `by` bytes further on: say so
/// where it says at which place of the file something is.
fn shift(e: &mut Edit, meta: Bytes, by: usize) -> Option<()> {
    let end = e.at(meta.0) + meta.0.len();
    let mut b = meta.find(b"iloc")?;
    let version = b.version()?.0;
    let (sizes, more) = (b.n(1)?, b.n(1)?);
    let (offset, length, base, index) = (sizes >> 4, sizes & 15, more >> 4, if version > 0 { more & 15 } else { 0 });
    let further = |e: &mut Edit, field: &[u8], v: usize| {
        let new = ((v + by) as u64).to_be_bytes();
        let (none, new) = new.split_at(8 - field.len());
        e.over.push((e.at(field), new.to_vec()));
        none.iter().all(|b| *b == 0).then_some(())
    };
    for _ in 0..b.n(if version < 2 { 2 } else { 4 })? {
        b.n(if version < 2 { 2 } else { 4 })?;
        let in_file = version == 0 || b.n(2)? & 15 == 0;
        b.take(2)?;
        let field = b;
        let from = b.n(base)?;
        // All its parts are counted from there.
        let whole = in_file && from >= end;
        if whole {
            further(e, &field.0[..base], from)?;
        }
        for _ in 0..b.n(2)? {
            b.take(index)?;
            let field = b;
            let at = b.n(offset)?;
            b.take(length)?;
            if in_file && !whole && from.checked_add(at)? >= end {
                further(e, &field.0[..offset], at)?;
            }
        }
    }
    Some(())
}

/// Say in the Exif data as well which way up the picture is, if they said the
/// same before (and are where they can be changed).
fn turn_exif(e: &mut Edit, meta: Bytes, before: Turn, rotate: u16) -> Option<()> {
    let (inside, at, len) = location(meta, exif_item(meta)?)?;
    let from = usize::try_from(at).ok()? + if inside { e.at(meta.find(b"idat")?.0) } else { 0 };
    let all = e.data.get(from..from.checked_add(len)?)?;
    let mark = 4usize.checked_add(Bytes(all).n(4)?)?;
    let data = all.get(mark..)?;
    let said = exif::read(data).orientation?;
    if said == 1 || Turn::of(Some(said), 0) != before {
        return None;
    }
    e.over.push((from + mark, exif::with_orientation(data, before.further(rotate).orientation())?));
    Some(())
}

/// The boxes of a file: the table of contents, and whether there is a film.
fn contents(data: &[u8]) -> Option<(Bytes<'_>, bool)> {
    let mut b = Bytes(data);
    let (mut meta, mut film) = (None, false);
    while let Some((kind, body)) = b.next_box() {
        match &kind {
            b"meta" => meta = meta.or(Some(body)),
            b"moov" => film = true,
            _ => {}
        }
    }
    Some((meta?, film))
}

/// The same file, turned clockwise by `rotate` degrees: it says so.
pub fn turned(data: &[u8], rotate: u16) -> Result<Vec<u8>> {
    let none = || bad("prmp cannot turn this HEIC file: its table of contents is unusual");
    let (body, film) = contents(data).ok_or_else(none)?;
    let quarters = (rotate / 90 % 4) as u8;
    let mut e = Edit { data, over: Vec::new(), more: Vec::new() };
    let mut turn = || {
        let mut meta = body;
        meta.version()?;
        let id = primary(meta)?;
        let p = Properties::of(meta)?;
        let kind = |i: &usize| Some(&p.all.get(i.checked_sub(1)?)?.0);
        let mut seen = Vec::new();
        let mut without = Vec::new();
        for o in p.items.iter().filter(|o| family(meta, id).contains(&o.item)) {
            match o.has.iter().rposition(|i| kind(i) == Some(b"irot")) {
                // Several can have the same one.
                Some(n) if seen.contains(&o.has[n]) => {}
                Some(n) => {
                    seen.push(o.has[n]);
                    let field = p.all[o.has[n] - 1].1;
                    let angle = *field.0.first()? & 3;
                    // It counts anticlockwise. Mirrored afterwards, it goes
                    // the other way.
                    let mirrored = o.has[n..].iter().filter(|i| kind(i) == Some(b"imir")).count() % 2 == 1;
                    let new = if mirrored { angle + quarters } else { angle + 4 - quarters } & 3;
                    e.over.push((e.at(field.0), vec![field.0[0] & !3 | new]));
                    if o.item == id && !o.has.iter().any(|i| kind(i) == Some(b"imir")) {
                        turn_exif(&mut e, meta, Turn::of(None, (4 - angle as u16) % 4 * 90), rotate);
                    }
                }
                None => without.push(o),
            }
        }
        if without.is_empty() {
            return (!seen.is_empty()).then_some(());
        }
        // A property more, for those that have none like it.
        let number = p.all.len() + 1;
        let which = if p.wide { vec![0x80 | (number >> 8) as u8, number as u8] } else { vec![0x80 | number as u8] };
        if film || number > if p.wide { 0x7fff } else { 0x7f } {
            return None;
        }
        let new = [&9u32.to_be_bytes()[..], b"irot", &[(4 - quarters) & 3]].concat();
        let end = |b: Bytes| b.0.len();
        let owners = which.len() * without.len();
        let by = new.len() + owners;
        e.more.push((e.at(p.list.0) + end(p.list), new));
        for o in without {
            let count = o.at.0.first()?.checked_add(1)?;
            e.over.push((e.at(o.at.0), vec![count]));
            e.more.push((e.at(o.at.0) + end(o.at), which.clone()));
        }
        e.longer(p.list, by - owners)?;
        e.longer(p.owners, owners)?;
        e.longer(meta.find(b"iprp")?, by)?;
        e.longer(body, by)?;
        shift(&mut e, meta, by)
    };
    turn().ok_or_else(none)?;
    e.done().ok_or_else(none)
}

/// A HEIC file without its picture, for tests: its size as stored, how often
/// it is turned by 90° anticlockwise (4: it does not say), colours and Exif
/// data.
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
    let pixi = b(b"pixi", &[&[0, 0, 0, 0, 3, 8, 8, 8]]);
    let irot = if turns < 4 { b(b"irot", &[&[turns]]) } else { b(b"free", &[&[0]]) };
    let ipco = b(b"ipco", &[&ispe(512, 512), &ispe(width, height), &irot, &colr, &pixi]);
    let ipma = b(b"ipma", &[&[0; 4], &2u32.to_be_bytes(), &[0, 2, 1, 1], &[0, 1, 4, 2, 0x80 | 3, 4, 5]]);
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
    fn turning_changes_what_the_file_says() {
        for (turns, orientation) in [(0, 6), (3, 6), (1, 1), (4, 6)] {
            // The Exif data agree with the file only in the second.
            let ex = crate::exif::sample(false, orientation, "2026:07:12 12:39:10");
            let f = sample(4000, 3000, turns, &Colours::P3, &ex);
            let before = read(&mut Cursor::new(&f)).unwrap();
            for rotate in [90, 180, 270] {
                let g = turned(&f, rotate).unwrap();
                let after = read(&mut Cursor::new(&g)).unwrap();
                let (w, h) = (before.width, before.height);
                assert_eq!((after.width, after.height), if rotate == 180 { (w, h) } else { (h, w) });
                assert_eq!((&after.colours, after.bits), (&before.colours, 8));
                let said = crate::exif::read(after.exif.as_deref().unwrap());
                assert_eq!(said.taken.as_deref(), Some("2026-07-12T12:39:10"));
                let agrees = Turn::of(Some(6), rotate).orientation();
                assert_eq!(said.orientation, Some(if turns == 3 { agrees } else { orientation as u8 }));
                assert_eq!(g.len(), f.len() + if turns == 4 { 10 } else { 0 });
                // And back.
                let back = turned(&g, 360 - rotate).unwrap();
                if turns == 1 || (turns == 3 && agrees != 1) {
                    assert_eq!(back, f);
                } else {
                    let back = read(&mut Cursor::new(&back)).unwrap();
                    assert_eq!((back.width, back.height), (before.width, before.height));
                }
            }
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
            let _ = (read(&mut Cursor::new(&g)), turned(&g, 90), turned(&f[..n], 90));
        }
        let f = sample(4000, 3000, 4, &Colours::Srgb, &[]);
        for n in 0..f.len() {
            let mut g = f.clone();
            g[n] = 0xff;
            let _ = turned(&g, 90);
        }
        assert!(read(&mut Cursor::new(&f[..40])).is_err());
        assert!(!is(b"\xff\xd8\xff\xe1 JPEG file"));
    }
}
