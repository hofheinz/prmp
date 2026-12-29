//! Photos for other programs and people: a file in full size with what an
//! album or a folder shows. The library's own file stays as it is.
//!
//! What the camera noted (when, where, with what) goes with the photo.

use crate::change::{about, redrawn};
use crate::head::{self, Kind};
use crate::picture::{Fit, Reader, View};
use crate::{Result, bad, heif, jpeg};
use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::Path;

/// How well a HEIC or AVIF photo is stored as a JPEG file (of 100): nobody
/// sees a difference.
const QUALITY: u8 = 92;

/// A file to hand out.
#[derive(Debug, PartialEq, Eq)]
pub enum Export {
    /// The photo's own.
    Itself,
    /// One made for this.
    Made(Vec<u8>),
}

/// The photo in the file `path` as `view` shows it, and what kind of file
/// that is (`image/jpeg`). `common`: a HEIC or AVIF photo as JPEG, which every
/// program can read. (Turned or cropped, it becomes one in any case.)
pub fn export(reader: &Reader, path: &Path, view: &View, common: bool) -> Result<(Export, &'static str)> {
    let view = view.checked().ok_or_else(|| bad("a photo cannot be turned or cropped like this"))?;
    let mut start = Vec::new();
    File::open(path)?.take(64).read_to_end(&mut start)?;
    let kind = head::kind(&start)?;
    let mime = match kind {
        Kind::Jpeg => "image/jpeg",
        Kind::Png => "image/png",
        Kind::WebP => "image/webp",
        Kind::Heif if heif::is_avif(&start) => "image/avif",
        Kind::Heif => "image/heic",
    };
    if view == View::default() && !(common && kind == Kind::Heif) {
        return Ok((Export::Itself, mime));
    }
    let made = match (kind, view.crop) {
        (Kind::Jpeg, None) => jpeg::turned(&fs::read(path)?, view.rotate)?,
        (Kind::Jpeg, Some(c)) => jpeg::cut(&fs::read(path)?, view.rotate, c)?,
        (Kind::Heif, _) => {
            let exif = heif::read(&mut BufReader::new(File::open(path)?))?.exif;
            let p = reader.read(path, &view, Fit::Within(u32::MAX, u32::MAX))?;
            let exif = about(exif.as_deref(), p.width, p.height);
            return Ok((Export::Made(jpeg::new(&p, exif.as_deref(), QUALITY)?), "image/jpeg"));
        }
        _ => {
            let mut out = Vec::new();
            redrawn(&fs::read(path)?, kind, &view, &mut out)?;
            out
        }
    };
    Ok((Export::Made(made), mime))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::change::tests::{apart, heic_programs, jpeg_file, scene, segment};
    use crate::exif;
    use image::{DynamicImage, ImageEncoder, RgbImage};
    use std::process::Command;

    fn made(r: Result<(Export, &'static str)>) -> (Vec<u8>, &'static str) {
        match r.unwrap() {
            (Export::Made(d), mime) => (d, mime),
            (Export::Itself, _) => panic!("the file itself"),
        }
    }

    #[test]
    fn as_an_album_shows_it() {
        let d = tempfile::tempdir().unwrap();
        let r = Reader::default();
        let scene = scene(320, 200);
        let (a, b) = (d.path().join("a.jpg"), d.path().join("b.png"));
        let ex = segment(0xe1, &[b"Exif\0\0", &exif::sample(true, 1, "2026:07:12 12:39:10")]);
        let data = jpeg_file(&scene, &[ex]);
        fs::write(&a, &data).unwrap();
        scene.save(&b).unwrap();
        let v = View { rotate: 90, crop: Some([0.0, 0.0, 1.0, 0.5]) };
        for (path, mime) in [(&a, "image/jpeg"), (&b, "image/png")] {
            for common in [false, true] {
                assert_eq!(export(&r, path, &View::default(), common).unwrap(), (Export::Itself, mime));
            }
            let (new, is) = made(export(&r, path, &v, true));
            assert_eq!(is, mime);
            let to = d.path().join("new");
            fs::write(&to, &new).unwrap();
            let p = r.read(&to, &View::default(), Fit::Within(999, 999)).unwrap();
            let wanted = DynamicImage::ImageRgb8(scene.clone()).rotate90().crop_imm(0, 0, 200, 160).into_rgb8();
            let p = RgbImage::from_raw(p.width, p.height, p.data).unwrap();
            assert_eq!(p.dimensions(), wanted.dimensions());
            assert!(apart(&p, &wanted).1 < 4.0, "{mime}: {:?}", apart(&p, &wanted));
        }
        let taken = |d: &[u8]| head::read(&a, d).unwrap().taken;
        assert_eq!(taken(&made(export(&r, &a, &v, false)).0), taken(&data));
        // The library's file is as it was.
        assert_eq!(fs::read(&a).unwrap(), data);
        assert!(export(&r, &d.path().join("gone.jpg"), &v, false).is_err());
    }

    /// With the programs `ffmpeg` (7 or later) and `heif-enc`, if they are here.
    #[test]
    fn heic_as_jpeg() {
        let Some((ffmpeg, heif_enc)) = heic_programs() else { return eprintln!("skipped: no ffmpeg or heif-enc") };
        let d = tempfile::tempdir().unwrap();
        let (png, path, to) = (d.path().join("a.png"), d.path().join("a.heic"), d.path().join("a.jpg"));
        let mut e = image::codecs::png::PngEncoder::new(File::create(&png).unwrap());
        e.set_exif_metadata(exif::sample(false, 1, "2026:07:12 12:39:10")).unwrap();
        DynamicImage::ImageRgb8(scene(320, 200)).write_with_encoder(e).unwrap();
        let done = Command::new(heif_enc).args(["-q", "95", "-o"]).arg(&path).arg(&png).output().unwrap();
        assert!(done.status.success());
        let r = Reader { ffmpeg: Some(ffmpeg) };
        if r.read(&path, &View::default(), Fit::Within(99, 99)).is_err() {
            return eprintln!("skipped: ffmpeg cannot read HEIC");
        }
        assert_eq!(export(&r, &path, &View::default(), false).unwrap(), (Export::Itself, "image/heic"));
        for (v, common, size) in [
            (View::default(), true, (320, 200)),
            (View { rotate: 90, crop: Some([0.0, 0.0, 0.5, 1.0]) }, false, (100, 320)),
        ] {
            let (new, mime) = made(export(&r, &path, &v, common));
            fs::write(&to, &new).unwrap();
            let show = |path: &Path, v: &View| {
                let p = r.read(path, v, Fit::Within(999, 999)).unwrap();
                RgbImage::from_raw(p.width, p.height, p.data).unwrap()
            };
            let (is, wanted) = (show(&to, &View::default()), show(&path, &v));
            assert_eq!((mime, is.dimensions(), wanted.dimensions()), ("image/jpeg", size, size));
            assert!(apart(&is, &wanted).1 < 3.0, "{:?}", apart(&is, &wanted));
            assert_eq!(head::read(&to, &new).unwrap().taken.as_deref(), Some("2026-07-12T12:39:10"));
        }
    }
}
