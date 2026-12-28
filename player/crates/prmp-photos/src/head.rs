//! What a photo's file says about it, without reading the picture: kind,
//! size and which way up, when it was taken. For the index of the library,
//! which looks at thousands of them: of a JPEG file only the start is read.

use crate::exif::{self, Exif};
use crate::heif::{self, Heif};
use crate::{Result, bad};
use image::ImageDecoder;
use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek, SeekFrom};
use std::path::Path;

/// The kinds of files read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Jpeg,
    Png,
    WebP,
    /// HEIC and AVIF, by ffmpeg.
    Heif,
}

/// The names photos have at the end.
const EXTENSIONS: [&str; 9] = ["jpg", "jpeg", "jpe", "png", "webp", "heic", "heif", "hif", "avif"];

/// Whether a file is a photo by its name.
pub fn is_photo(name: &str) -> bool {
    let end = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    end.is_some_and(|e| EXTENSIONS.contains(&e.as_str()))
}

/// The names at the end of what a camera writes beside photos: raw files,
/// films, and notes about either.
const COMPANIONS: [&str; 38] = [
    "3fr", "arw", "cr2", "cr3", "crw", "dng", "erf", "gpr", "iiq", "kdc", "mef", "mos", "mrw", "nef", "nrw", "orf",
    "pef", "raf", "raw", "rw2", "rwl", "sr2", "srf", "srw", "x3f", "3gp", "avi", "insv", "m2ts", "m4v", "mkv", "mov",
    "mp4", "mpg", "mts", "webm", "wmv", "xmp",
];

/// Whether a file belongs beside a camera's photos, by its name: a raw file
/// or a film. The library keeps such files, but does not show them.
pub fn is_companion(name: &str) -> bool {
    let end = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    end.is_some_and(|e| COMPANIONS.contains(&e.as_str()))
}

/// What is known about a photo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Head {
    pub kind: Kind,
    /// Upright, as it is shown.
    pub width: u32,
    pub height: u32,
    pub taken: Option<String>,
}

/// The kind of a file, by what it begins with: its name may be wrong.
pub fn kind(start: &[u8]) -> Result<Kind> {
    match start {
        [0xff, 0xd8, 0xff, ..] => Ok(Kind::Jpeg),
        [0x89, b'P', b'N', b'G', ..] => Ok(Kind::Png),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Ok(Kind::WebP),
        s if heif::is(s) => Ok(Kind::Heif),
        _ => Err(bad("not a photo of a kind prmp reads (JPEG, HEIC, AVIF, PNG, WebP)")),
    }
}

/// Size and Exif data of a JPEG file, from the parts before the picture.
fn jpeg(r: &mut (impl Read + Seek)) -> Result<(u32, u32, Exif)> {
    let short = |_| bad("not a complete JPEG file");
    let mut ex = Exif::default();
    r.seek(SeekFrom::Start(2))?;
    loop {
        let mut b = [0u8; 2];
        r.read_exact(&mut b).map_err(short)?;
        // Filling before a part.
        while b[1] == 0xff {
            r.read_exact(&mut b[1..]).map_err(short)?;
        }
        if b[0] != 0xff {
            return Err(bad("a damaged JPEG file"));
        }
        if matches!(b[1], 0x01 | 0xd0..=0xd7) {
            continue;
        }
        let part = b[1];
        r.read_exact(&mut b).map_err(short)?;
        let len = (u16::from_be_bytes(b) as usize).checked_sub(2).ok_or_else(|| bad("a damaged JPEG file"))?;
        match part {
            // The picture's size, in any of the ways to store it.
            0xc0..=0xcf if !matches!(part, 0xc4 | 0xc8 | 0xcc) => {
                let mut b = [0u8; 5];
                r.read_exact(&mut b).map_err(short)?;
                let (h, w) = (u16::from_be_bytes([b[1], b[2]]), u16::from_be_bytes([b[3], b[4]]));
                return Ok((w as u32, h as u32, ex));
            }
            0xe1 if ex == Exif::default() => {
                let mut data = vec![0u8; len];
                r.read_exact(&mut data).map_err(short)?;
                if let Some(d) = data.strip_prefix(b"Exif\0\0") {
                    ex = exif::read(d);
                }
            }
            // The picture itself, or the end: no size came.
            0xd9 | 0xda => return Err(bad("a JPEG file that does not say how large its picture is")),
            _ => {
                r.seek_relative(len as i64)?;
            }
        }
    }
}

/// How large the picture is once it is upright.
pub fn upright(w: u32, h: u32, orientation: Option<u8>) -> (u32, u32) {
    if orientation.is_some_and(|o| o >= 5) { (h, w) } else { (w, h) }
}

/// Look at a photo that begins with `start`.
pub fn read(path: &Path, start: &[u8]) -> Result<Head> {
    let kind = kind(start)?;
    let mut r = BufReader::new(File::open(path)?);
    let (w, h, ex) = match kind {
        Kind::Jpeg => match jpeg(&mut Cursor::new(start)) {
            Ok(j) => j,
            // The size comes later than usual.
            Err(_) => jpeg(&mut r)?,
        },
        Kind::Heif => {
            let Heif { width, height, exif, .. } = heif::read(&mut r)?;
            // Its rotation is in the size already.
            (width, height, Exif { orientation: None, ..exif.map(|e| exif::read(&e)).unwrap_or_default() })
        }
        Kind::Png | Kind::WebP => {
            let format = if kind == Kind::Png { image::ImageFormat::Png } else { image::ImageFormat::WebP };
            let mut d = image::ImageReader::with_format(r, format).into_decoder().map_err(bad)?;
            let ex = d.exif_metadata().ok().flatten().map(|e| exif::read(&e)).unwrap_or_default();
            let (w, h) = d.dimensions();
            (w, h, ex)
        }
    };
    if w == 0 || h == 0 {
        return Err(bad("an empty picture"));
    }
    let (width, height) = upright(w, h, ex.orientation);
    Ok(Head { kind, width, height, taken: ex.taken })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jpeg_parts() {
        let ex = [&b"Exif\0\0"[..], &exif::sample(false, 6, "2026:07:12 12:39:10")].concat();
        let part = |m: u8, d: &[u8]| [&[0xff, m][..], &(d.len() as u16 + 2).to_be_bytes(), d].concat();
        let size = part(0xc2, &[8, 0x0b, 0xb8, 0x0f, 0xa0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let f = [&[0xff, 0xd8][..], &part(0xe0, b"JFIF"), &part(0xe1, &ex), &[0xff], &part(0xe2, &[7; 900]), &size];
        let f = f.concat();
        let (w, h, e) = jpeg(&mut Cursor::new(&f)).unwrap();
        assert_eq!((w, h, e.orientation, e.taken.as_deref()), (4000, 3000, Some(6), Some("2026-07-12T12:39:10")));
        for n in 2..f.len() - 14 {
            assert!(jpeg(&mut Cursor::new(&f[..n])).is_err());
        }
    }

    #[test]
    fn names_and_kinds() {
        assert!(is_photo("IMG_1.JPG") && is_photo("a.b.heic") && !is_photo("jpg") && !is_photo("a.mp4"));
        assert!(!is_photo("IMG_1.jpg_original"));
        assert!(
            is_companion("IMG_1.CR3") && is_companion("a.mp4") && !is_companion("IMG_1.JPG") && !is_companion("a.db")
        );
        assert_eq!(kind(b"RIFF\0\0\0\0WEBPVP8 ").unwrap(), Kind::WebP);
        assert!(kind(b"GIF89a").is_err() && kind(b"").is_err());
    }
}
