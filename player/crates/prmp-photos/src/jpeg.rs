//! JPEG files changed for good: turned without touching the picture, by what
//! the file says about which way up it is; and cut to a part of it.
//!
//! A part has to be stored anew. That is done in the fineness of the file
//! itself, and beginning where one of its blocks does: what was coarse is
//! made no coarser, and nobody sees a difference.

use crate::exif;
use crate::picture::Turn;
use crate::{Result, bad};
use jpeg_encoder::{ChromaSubsamplingMethod, ColorType, Encoder, QuantizationTableType, SamplingFactor};
use std::ops::Range;

/// What begins the parts of a file that are looked at.
const EXIF: &[u8] = b"Exif\0\0";
const XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const ICC: &[u8] = b"ICC_PROFILE\0";
const PHOTOSHOP: &[u8] = b"Photoshop 3.0\0";

/// The numbers of a block, in the order they are stored in.
const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21,
    28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54,
    47, 55, 62, 63,
];

/// A part of a file: its kind, where all of it is, and where its contents
/// are.
struct Part {
    kind: u8,
    all: Range<usize>,
    body: Range<usize>,
}

/// The parts before the picture's data, and where those begin.
fn parts(data: &[u8]) -> Result<(Vec<Part>, usize)> {
    let broken = || bad("a damaged JPEG file");
    if !data.starts_with(&[0xff, 0xd8]) {
        return Err(broken());
    }
    let mut out = Vec::new();
    let mut at = 2;
    loop {
        let start = at;
        if data.get(at) != Some(&0xff) {
            return Err(broken());
        }
        // Filling before a part.
        while data.get(at) == Some(&0xff) {
            at += 1;
        }
        let kind = *data.get(at).ok_or_else(broken)?;
        at += 1;
        match kind {
            0x01 | 0xd0..=0xd7 => continue,
            0xda => return Ok((out, start)),
            0xd9 => return Err(broken()),
            _ => {}
        }
        let len = data.get(at..at + 2).ok_or_else(broken)?;
        let end = at + u16::from_be_bytes([len[0], len[1]]) as usize;
        if end < at + 2 || end > data.len() {
            return Err(broken());
        }
        out.push(Part { kind, all: start..end, body: at + 2..end });
        at = end;
    }
}

/// A part of kind `kind` with this in it.
fn part(kind: u8, body: &[&[u8]]) -> Result<Vec<u8>> {
    let len: usize = body.iter().map(|b| b.len()).sum::<usize>() + 2;
    let len = u16::try_from(len).map_err(|_| bad("what the file says about the photo is too long to note more"))?;
    Ok([&[0xff, kind][..], &len.to_be_bytes(), &body.concat()].concat())
}

/// The part with the Exif data that count: the first that say something.
fn exif_part(data: &[u8], all: &[Part]) -> Option<usize> {
    let is = |p: &Part| p.kind == 0xe1 && data[p.body.clone()].starts_with(EXIF);
    let says = |p: &Part| exif::read(&data[p.body.clone()][EXIF.len()..]) != exif::Exif::default();
    all.iter().position(|p| is(p) && says(p)).or_else(|| all.iter().position(is))
}

/// The orientation, where XMP data (written by programs that work on photos)
/// say it as well.
fn turn_xmp(xmp: &mut [u8], orientation: u8) {
    const NAME: &[u8] = b"tiff:Orientation";
    let mut at = 0;
    while let Some(n) = xmp[at..].windows(NAME.len()).position(|w| w == NAME) {
        at += n + NAME.len();
        // Either `="6"` or `>6<`.
        let digit = match xmp.get(at..at + 3) {
            Some([b'=', b'"' | b'\'', d]) if d.is_ascii_digit() => at + 2,
            Some([b'>', d, b'<']) if d.is_ascii_digit() => at + 1,
            _ => continue,
        };
        xmp[digit] = b'0' + orientation;
    }
}

/// How the picture lies in the file.
fn lies(data: &[u8], all: &[Part]) -> Option<u8> {
    exif_part(data, all).and_then(|i| exif::read(&data[all[i].body.clone()][EXIF.len()..]).orientation)
}

/// The same file, turned clockwise by `rotate` degrees. Not a number of the
/// picture changes, nor how long the file is if it said before which way up
/// it is.
pub fn turned(data: &[u8], rotate: u16) -> Result<Vec<u8>> {
    let (all, _) = parts(data)?;
    let to = Turn::of(lies(data, &all), rotate).orientation();
    let mut out = data.to_vec();
    for p in all.iter().filter(|p| p.kind == 0xe1 && data[p.body.clone()].starts_with(XMP)) {
        turn_xmp(&mut out[p.body.clone()], to);
    }
    let now = exif_part(data, &all);
    let old = now.map(|i| &all[i]);
    let new = match old {
        Some(p) => exif::with_orientation(&data[p.body.clone()][EXIF.len()..], to),
        None => None,
    };
    let (at, new) = match (old, new) {
        (Some(p), Some(e)) => (p.all.clone(), e),
        // None, or damaged ones: before all others but JFIF's own part, which
        // is the first.
        _ => {
            let at = all.first().filter(|p| p.kind == 0xe0).map_or(2, |p| p.all.end);
            (at..at, exif::new(to))
        }
    };
    out.splice(at, part(0xe1, &[EXIF, &new])?);
    Ok(out)
}

/// What the file says about how its picture is stored.
#[derive(Default)]
struct Stored {
    /// How many colours: 1 (grey) or 3.
    colours: usize,
    /// Of the brightness, for one of the others: across and down.
    sampling: (u8, u8),
    /// How coarse the brightness and the colours are, if it is said.
    tables: [Option<[u16; 64]>; 2],
}

fn stored(data: &[u8], all: &[Part]) -> Result<Stored> {
    let mut tables: [Option<[u16; 64]>; 4] = [None; 4];
    let mut out = Stored::default();
    let mut uses = [0; 2];
    for p in all {
        let mut b = &data[p.body.clone()];
        match p.kind {
            0xdb => {
                while let [head, rest @ ..] = b {
                    let wide = head >> 4 != 0;
                    let len = if wide { 128 } else { 64 };
                    let Some((t, rest)) = rest.split_at_checked(len) else { break };
                    let mut table = [0u16; 64];
                    for (i, to) in ZIGZAG.iter().enumerate() {
                        table[*to as usize] =
                            if wide { u16::from_be_bytes([t[i * 2], t[i * 2 + 1]]) } else { t[i] as u16 };
                    }
                    if let Some(slot) = tables.get_mut((head & 15) as usize) {
                        *slot = Some(table);
                    }
                    b = rest;
                }
            }
            0xc0..=0xcf if !matches!(p.kind, 0xc4 | 0xc8 | 0xcc) && b.len() >= 6 => {
                out.colours = b[5] as usize;
                let of = b[6..].as_chunks::<3>().0;
                let Some(first) = of.first() else { continue };
                out.sampling = (first[1] >> 4, first[1] & 15);
                // Not as cameras do it: as fine as the brightness.
                if of[1..].iter().any(|c| c[1] != 0x11) {
                    out.sampling = (1, 1);
                }
                uses = [first[2], of.get(1).map_or(0, |c| c[2])];
            }
            _ => {}
        }
    }
    match out.colours {
        1 => out.sampling = (1, 1),
        3 => {}
        // Print has four.
        _ => return Err(bad("a JPEG file with colours for print, which prmp cannot cut")),
    }
    out.tables = uses.map(|t| tables.get(t as usize).copied().flatten());
    Ok(out)
}

/// The IPTC data (words others wrote about a photo) without Photoshop's small
/// picture of all of it.
fn without_small(body: &[u8]) -> Option<Vec<u8>> {
    let mut b = body.strip_prefix(PHOTOSHOP)?;
    let mut out = PHOTOSHOP.to_vec();
    while let Some(rest) = b.strip_prefix(b"8BIM") {
        // An ID, a name with its length before it, and the data with theirs,
        // each filled up to an even length.
        let id = rest.get(..2)?;
        let even = |n: usize| n + n % 2;
        let name = even(*rest.get(2)? as usize + 1);
        let len = rest.get(2 + name..)?.first_chunk::<4>()?;
        let end = (2 + name + 4).checked_add(even(u32::from_be_bytes(*len) as usize))?;
        // (The last one may lack the filling.)
        let all = rest.get(..end.min(rest.len()))?;
        if !matches!(id, [0x04, 0x09 | 0x0c]) {
            out.extend(b"8BIM");
            out.extend(all);
        }
        b = &rest[all.len()..];
    }
    Some(out)
}

/// What a cut file keeps of a part of the old one. Much of what phones put
/// there belongs to other pictures at the end of the file, or shows all of
/// the photo: only what is known goes along.
fn kept(p: &Part, data: &[u8], size: (u32, u32)) -> Result<Vec<u8>> {
    let body = &data[p.body.clone()];
    let has = |word: &str| body.windows(word.len()).any(|w| w == word.as_bytes());
    match p.kind {
        // JFIF: how many pixels an inch has, without its small picture.
        0xe0 if body.starts_with(b"JFIF\0") && body.len() >= 14 => part(0xe0, &[&body[..12], &[0, 0]]),
        0xe1 if body.starts_with(EXIF) => part(0xe1, &[EXIF, &exif::cut(&body[EXIF.len()..], size.0, size.1)]),
        0xe1 if body.starts_with(XMP)
            && !["GContainer", "hdrgm:", "MotionPhoto", "MicroVideo"].iter().any(|w| has(w)) =>
        {
            part(0xe1, &[body])
        }
        0xe2 if body.starts_with(ICC) => part(0xe2, &[body]),
        0xed => without_small(body).map_or(Ok(Vec::new()), |b| part(0xed, &[&b])),
        0xfe => part(0xfe, &[body]),
        _ => Ok(Vec::new()),
    }
}

/// A picture as a file of its own of this quality (1 to 100), with these Exif
/// data (without them if they are too long for a JPEG file).
pub fn new(p: &crate::picture::Rgb, exif: Option<&[u8]>, quality: u8) -> Result<Vec<u8>> {
    let size = |v: u32| u16::try_from(v).map_err(|_| bad("the picture is too large for a JPEG file"));
    let mut out = Vec::new();
    let mut e = Encoder::new(&mut out, quality);
    e.set_sampling_factor(SamplingFactor::F_2_2);
    e.set_chroma_subsampling_method(ChromaSubsamplingMethod::Average);
    if let Some(d) = exif
        && let Err(e) = e.add_exif_metadata(d)
    {
        tracing::debug!("photos: Exif data: {e}");
    }
    e.encode(&p.data, size(p.width)?, size(p.height)?, ColorType::Rgb).map_err(bad)?;
    Ok(out)
}

/// The part `crop` of the picture once it is turned clockwise by `rotate`
/// degrees (edges from 0 to 1), as a file of its own.
pub fn cut(data: &[u8], rotate: u16, crop: [f32; 4]) -> Result<Vec<u8>> {
    let (all, _) = parts(data)?;
    let how = stored(data, &all)?;
    let turn = Turn::of(lies(data, &all), rotate);
    let img = image::DynamicImage::from_decoder(crate::picture::decoder(std::io::Cursor::new(data))?).map_err(bad)?;
    let (w, h) = (img.width(), img.height());
    let (mut x, mut y, cw, ch) = crate::picture::area(turn.back(crop), w, h);
    // From the nearest edge of a block on; no edge if there is none that
    // leaves room.
    let snap = |at: u32, block: u32, room: u32| {
        let near = (at + block / 2) / block * block;
        if near <= room { near } else { room / block * block }
    };
    x = snap(x, 8 * how.sampling.0.max(1) as u32, w - cw);
    y = snap(y, 8 * how.sampling.1.max(1) as u32, h - ch);
    let img = img.crop_imm(x, y, cw, ch);
    let (pixels, colours) = match how.colours {
        1 => (img.into_luma8().into_raw(), ColorType::Luma),
        _ => (img.into_rgb8().into_raw(), ColorType::Rgb),
    };

    let mut new = Vec::new();
    let mut e = Encoder::new(&mut new, 95);
    if let [Some(light), colour] = how.tables {
        let of = |t: [u16; 64]| QuantizationTableType::Custom(Box::new(t));
        e.set_quantization_tables(of(light), of(colour.unwrap_or(light)));
    }
    e.set_sampling_factor(
        SamplingFactor::from_factors(how.sampling.0, how.sampling.1).unwrap_or(SamplingFactor::F_1_1),
    );
    e.set_chroma_subsampling_method(ChromaSubsamplingMethod::Average);
    // (Tables made for this picture would save a few per cent, but then the
    // colours are stored one after the other. Cameras do not do that, and some
    // programs read such files wrongly.)
    e.encode(&pixels, cw as u16, ch as u16, colours).map_err(bad)?;

    let mut out = vec![0xff, 0xd8];
    for p in &all {
        out.extend(kept(p, data, (cw, ch))?);
    }
    // The new picture without what its file says about itself.
    let (parts_of_new, picture) = parts(&new)?;
    for p in parts_of_new.iter().filter(|p| !matches!(p.kind, 0xe0..=0xef | 0xfe)) {
        out.extend(&new[p.all.clone()]);
    }
    out.extend(&new[picture..]);
    if rotate == 0 { Ok(out) } else { turned(&out, rotate) }
}
