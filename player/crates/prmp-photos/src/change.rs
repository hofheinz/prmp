//! Photos' files changed for good: turned, or cut to a part of them. For
//! whoever's photos they are, on their own computer; the player never does
//! this.
//!
//! - Turning a JPEG, HEIC or AVIF file changes only what it says about which
//!   way up it is: nothing of the picture is lost, and turning it back gives
//!   the same photo.
//! - A part of a JPEG file is stored anew in the fineness the file has, one of
//!   a HEIC or AVIF file by the program `heif-enc` (of libheif) in a high one.
//!   PNG and WebP files are stored anew without any loss.
//! - When the photo was taken, where, and by what camera, its colours and the
//!   words written about it stay with it. Small pictures of all of it, which
//!   many files have, go.
//!
//! The new file is made beside the old one, looked at, and only then takes its
//! place ([`New::put`]).

use crate::head::{self, Kind};
use crate::heif::{self, Colours};
use crate::picture::{Reader, Turn, View, area, decoder, run};
use crate::{bad, exif, jpeg};
use image::codecs::{png, webp};
use image::{DynamicImage, ImageDecoder, ImageEncoder};
use std::fs::{self, File};
use std::io::{BufWriter, Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

/// So much later than before a changed file was changed last. Otherwise its
/// time stays: for a photo that does not say when it was taken, that is all
/// there is. This is enough for everyone who looks for new versions of files.
const LATER: Duration = Duration::from_secs(5);
/// How well a part of a HEIC or AVIF file is stored (of 100).
const QUALITY: &str = "85";
/// So long `heif-enc` may take.
const PATIENCE: Duration = Duration::from_secs(300);

/// Why a file stays as it is.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    /// It must not be written to.
    #[error("the file is protected against changes")]
    Protected,
    /// An animated PNG or WebP file.
    #[error("a picture that moves cannot be changed")]
    Moves,
    /// Another program wrote it while the new one was made.
    #[error("another program changed the file at the same time")]
    Meanwhile,
    /// Anything else, such as a file that cannot be read.
    #[error(transparent)]
    Other(#[from] crate::Error),
}

impl From<std::io::Error> for Refusal {
    fn from(e: std::io::Error) -> Self {
        Refusal::Other(e.into())
    }
}

type Result<T> = std::result::Result<T, Refusal>;

/// Changes photos' files.
#[derive(Debug, Clone, Default)]
pub struct Changer {
    /// Reads HEIC and AVIF files.
    pub reader: Reader,
    /// The program `heif-enc`, which writes them.
    pub heif_enc: Option<PathBuf>,
    /// A folder for what is needed for a moment.
    pub temp: PathBuf,
}

/// A file that goes with this.
#[derive(Debug)]
struct Passing(PathBuf);

impl Passing {
    /// Another one in `dir`, hidden.
    fn new(dir: &Path, end: &str) -> Passing {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        Passing(dir.join(format!(".prmp-new-{}-{n}{end}", std::process::id())))
    }
}

impl Drop for Passing {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// A changed file, still beside the old one. It goes if it is not put in its
/// place.
#[derive(Debug)]
pub struct New {
    file: Passing,
    of: PathBuf,
    /// The old file's size and time when it was read.
    seen: (u64, SystemTime),
    /// Nothing is lost: turned back, it is the same photo as before.
    pub lossless: bool,
    /// When it says that it was changed.
    pub modified: SystemTime,
}

fn seen(path: &Path) -> std::io::Result<(u64, SystemTime)> {
    let md = fs::metadata(path)?;
    Ok((md.len(), md.modified()?))
}

impl New {
    /// Put it in the place of the old file, unless that is another one by
    /// now.
    pub fn put(self) -> Result<()> {
        let md = fs::metadata(&self.of)?;
        if seen(&self.of)? != self.seen {
            return Err(Refusal::Meanwhile);
        }
        let new = File::options().write(true).open(&self.file.0)?;
        new.set_permissions(md.permissions())?;
        attributes(&self.of, &self.file.0);
        new.set_modified(self.modified)?;
        new.sync_all()?;
        Ok(fs::rename(&self.file.0, &self.of)?)
    }
}

/// Give a file what programs noted beside another, such as the tags and stars
/// of KDE's file manager.
fn attributes(from: &Path, to: &Path) {
    use rustix::fs::{XattrFlags, getxattr, listxattr, setxattr};
    let mut names = vec![0u8; 64 * 1024];
    let Ok(n) = listxattr(from, &mut names) else { return };
    for name in names[..n].split(|b| *b == 0).filter(|n| n.starts_with(b"user.")) {
        let mut value = vec![0u8; 64 * 1024];
        let r = getxattr(from, name, &mut value).and_then(|n| setxattr(to, name, &value[..n], XattrFlags::empty()));
        if let Err(e) = r {
            tracing::debug!("photos: {}: {e}", from.display());
        }
    }
}

/// Copy a file with its time, and with what programs noted beside it. There
/// must not be one yet.
pub fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    let md = fs::metadata(from)?;
    let mut new = File::options().write(true).create_new(true).open(to)?;
    let done = std::io::copy(&mut File::open(from)?, &mut new)
        .and_then(|_| new.set_permissions(md.permissions()))
        .map(|()| attributes(from, to))
        .and_then(|()| new.set_modified(md.modified()?))
        .and_then(|()| new.sync_all());
    if done.is_err() {
        let _ = fs::remove_file(to);
    }
    done
}

impl Changer {
    /// The file `path` with its photo as `view` shows it.
    pub fn change(&self, path: &Path, view: &View) -> Result<New> {
        let view = view.checked().ok_or_else(|| bad("a photo cannot be turned or cropped like this"))?;
        let seen = seen(path)?;
        if fs::metadata(path)?.permissions().readonly() {
            return Err(Refusal::Protected);
        }
        let data = fs::read(path)?;
        let before = head::read(path, &data)?;
        let new = Passing::new(path.parent().unwrap_or(Path::new("/")), "");
        let mut lossless = true;
        match (before.kind, view.crop) {
            (Kind::Jpeg, None) => fs::write(&new.0, jpeg::turned(&data, view.rotate)?)?,
            (Kind::Heif, None) => fs::write(&new.0, heif::turned(&data, view.rotate)?)?,
            (kind, crop) => {
                lossless = false;
                match (kind, crop) {
                    (Kind::Jpeg, Some(c)) => fs::write(&new.0, jpeg::cut(&data, view.rotate, c)?)?,
                    (Kind::Heif, _) => self.heif(path, &data, &view, &new.0)?,
                    _ if moves(&data, kind)? => return Err(Refusal::Moves),
                    _ => redrawn(&data, kind, &view, BufWriter::new(File::create(&new.0)?))?,
                }
            }
        }
        // Whether it is what it should be, before the old one goes.
        let after = head::read(&new.0, &fs::read(&new.0)?)?;
        let (w, h) = view.size(before.width, before.height);
        let near = |a: u32, b: u32| a.abs_diff(b) <= 1;
        if !near(after.width, w) || !near(after.height, h) || after.taken != before.taken {
            tracing::warn!("photos: {}: {before:?} became {after:?}", path.display());
            return Err(bad("the changed file is not what it should be").into());
        }
        Ok(New { file: new, of: path.to_path_buf(), seen, lossless, modified: seen.1 + LATER })
    }

    /// A part of a HEIC or AVIF file.
    fn heif(&self, path: &Path, data: &[u8], view: &View, to: &Path) -> Result<()> {
        let program =
            self.heif_enc.as_ref().ok_or_else(|| bad("cropping HEIC and AVIF photos needs the program heif-enc"))?;
        let head = heif::read(&mut Cursor::new(data))?;
        let img = part(self.reader.heif_picture(path, &head)?, None, view);
        // By way of a file that is without loss itself.
        fs::create_dir_all(&self.temp)?;
        let whole = Passing::new(&self.temp, ".png");
        let mut e = png::PngEncoder::new_with_quality(
            BufWriter::new(File::create(&whole.0)?),
            png::CompressionType::Fast,
            png::FilterType::Adaptive,
        );
        if let Colours::Icc(d) = &head.colours {
            e.set_icc_profile(d.clone()).map_err(bad)?;
        }
        if let Some(d) = about(head.exif.as_deref(), img.width(), img.height()) {
            e.set_exif_metadata(d).map_err(bad)?;
        }
        img.write_with_encoder(e).map_err(bad)?;

        let mut c = Command::new(program);
        c.args(["-q", QUALITY]);
        if heif::is_avif(data) {
            c.arg("-A");
        }
        if head.bits > 8 {
            c.args(["-b", &head.bits.to_string()]);
        }
        if let Some(n) = head.numbers {
            c.arg(format!("--colour_primaries={}", n.primaries));
            c.arg(format!("--transfer_characteristic={}", n.transfer));
            // (0: not by brightness and colour at all, which cannot be coarser
            // for the colours.)
            c.arg(format!("--matrix_coefficients={}", if n.matrix == 0 { 6 } else { n.matrix }));
            c.arg(format!("--full_range_flag={}", u8::from(n.full)));
        }
        c.arg("-o").arg(to).arg(&whole.0);
        run(c, 4096, PATIENCE)?;
        Ok(())
    }
}

/// What the Exif data of a photo say about a part of it, upright and `width` ×
/// `height` pixels large.
pub(crate) fn about(exif: Option<&[u8]>, width: u32, height: u32) -> Option<Vec<u8>> {
    let d = exif?;
    let d = if exif::read(d).orientation.is_some() { exif::with_orientation(d, 1)? } else { d.to_vec() };
    Some(exif::cut(&d, width, height))
}

/// What `view` shows of a picture that lies in its file like this.
fn part(img: DynamicImage, orientation: Option<u8>, view: &View) -> DynamicImage {
    let img = Turn::of(orientation, view.rotate).lay(img);
    match view.crop {
        Some(c) => {
            let (x, y, w, h) = area(c, img.width(), img.height());
            img.crop_imm(x, y, w, h)
        }
        None => img,
    }
}

/// Whether a PNG or WebP file is an animation.
fn moves(data: &[u8], kind: Kind) -> crate::Result<bool> {
    let moves = match kind {
        Kind::Png => png::PngDecoder::new(Cursor::new(data)).and_then(|d| d.is_apng()),
        _ => webp::WebPDecoder::new(Cursor::new(data)).map(|d| d.has_animation()),
    };
    moves.map_err(bad)
}

/// A PNG or WebP file, stored anew in `out` with every pixel as it was.
pub(crate) fn redrawn(data: &[u8], kind: Kind, view: &View, out: impl Write) -> crate::Result<()> {
    let mut d = decoder(Cursor::new(data))?;
    let exif = d.exif_metadata().ok().flatten();
    let icc = d.icc_profile().ok().flatten();
    let img = DynamicImage::from_decoder(d).map_err(bad)?;
    let img = part(img, exif.as_deref().and_then(|e| exif::read(e).orientation), view);
    let exif = about(exif.as_deref(), img.width(), img.height());
    fn write(
        mut e: impl ImageEncoder,
        img: &DynamicImage,
        icc: Option<Vec<u8>>,
        exif: Option<Vec<u8>>,
    ) -> crate::Result<()> {
        if let Some(d) = icc {
            e.set_icc_profile(d).map_err(bad)?;
        }
        if let Some(d) = exif {
            e.set_exif_metadata(d).map_err(bad)?;
        }
        img.write_with_encoder(e).map_err(bad)
    }
    match kind {
        Kind::Png => {
            let e = png::PngEncoder::new_with_quality(out, png::CompressionType::Default, png::FilterType::Adaptive);
            write(e, &img, icc, exif)
        }
        _ => write(webp::WebPEncoder::new_lossless(out), &img, icc, exif),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::picture::Fit;
    use image::codecs::jpeg::JpegEncoder;
    use jpeg_encoder::SamplingFactor;
    use std::io::BufReader;

    /// A picture whose every part is another one, soft as a photo is.
    pub fn scene(w: u32, h: u32) -> image::RgbImage {
        image::RgbImage::from_fn(w, h, |x, y| {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            let wave = (u * 23.0).sin() * (v * 17.0).cos() * 30.0;
            image::Rgb([u * 200.0 + 25.0 + wave, v * 200.0 + 25.0 - wave, 120.0 + wave].map(|c| c as u8))
        })
    }

    pub fn jpeg_file(img: &image::RgbImage, parts: &[Vec<u8>]) -> Vec<u8> {
        let mut f = Vec::new();
        JpegEncoder::new_with_quality(&mut f, 80).encode_image(img).unwrap();
        f.splice(2..2, parts.concat());
        f
    }

    /// As cameras write them: the colours in fewer pixels than the brightness;
    /// `apart`: each colour on its own, one after the other.
    fn as_cameras(img: &image::RgbImage, sampling: SamplingFactor, apart: bool) -> Vec<u8> {
        let mut f = Vec::new();
        let mut e = jpeg_encoder::Encoder::new(&mut f, 85);
        e.set_sampling_factor(sampling);
        e.set_optimized_huffman_tables(apart);
        e.encode(img.as_raw(), img.width() as u16, img.height() as u16, jpeg_encoder::ColorType::Rgb).unwrap();
        f
    }

    pub fn segment(kind: u8, body: &[&[u8]]) -> Vec<u8> {
        let body = body.concat();
        [&[0xff, kind][..], &(body.len() as u16 + 2).to_be_bytes(), &body].concat()
    }

    /// The largest and the average difference of two pictures.
    pub fn apart(a: &image::RgbImage, b: &image::RgbImage) -> (u8, f64) {
        assert_eq!(a.dimensions(), b.dimensions());
        let d: Vec<u8> = a.as_raw().iter().zip(b.as_raw()).map(|(a, b)| a.abs_diff(*b)).collect();
        (*d.iter().max().unwrap(), d.iter().map(|d| *d as f64).sum::<f64>() / d.len() as f64)
    }

    fn shown(path: &Path, view: &View) -> image::RgbImage {
        let p = Reader::default().read(path, view, Fit::Within(9999, 9999)).unwrap();
        image::RgbImage::from_raw(p.width, p.height, p.data).unwrap()
    }

    fn view(rotate: u16, crop: Option<[f32; 4]>) -> View {
        View { rotate, crop }
    }

    fn time(path: &Path) -> i64 {
        let d = fs::metadata(path).unwrap().modified().unwrap().duration_since(SystemTime::UNIX_EPOCH);
        d.unwrap().as_secs() as i64
    }

    #[test]
    fn a_jpeg_file_is_turned_without_loss() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("a.jpg");
        let taken = "2026:07:12 12:39:10";
        let xmp = b"http://ns.adobe.com/xap/1.0/\0<x tiff:Orientation=\"6\"/><tiff:Orientation>6</tiff:Orientation>";
        for (orientation, parts) in [
            (6, vec![segment(0xe1, &[b"Exif\0\0", &exif::sample(true, 6, taken)]), segment(0xe1, &[xmp])]),
            (5, vec![segment(0xe1, &[b"Exif\0\0", &exif::sample(false, 5, taken)])]),
            (1, vec![]),
        ] {
            let data = jpeg_file(&scene(160, 96), &parts);
            fs::write(&path, &data).unwrap();
            File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(SystemTime::UNIX_EPOCH + LATER * 100)
                .unwrap();
            let before = shown(&path, &View::default());
            for rotate in [90, 180, 270] {
                fs::write(&path, &data).unwrap();
                let wanted = shown(&path, &view(rotate, None));
                let new = Changer::default().change(&path, &view(rotate, None)).unwrap();
                assert!(new.lossless);
                let t = time(&path);
                new.put().unwrap();
                assert_eq!((shown(&path, &View::default()), time(&path) - t), (wanted, 5));
                let turned = fs::read(&path).unwrap();
                // The picture itself is untouched.
                assert!(turned.ends_with(&data[data.len() - 500..]));
                if orientation == 6 {
                    let o = head::read(&path, &turned).unwrap();
                    assert_eq!(o.taken.as_deref(), Some("2026-07-12T12:39:10"));
                    let now = b'0' + Turn::of(Some(6), rotate).orientation();
                    let count = |w: Vec<u8>| turned.windows(w.len()).filter(|x| *x == w).count();
                    assert_eq!(count([b"Orientation=\"", &[now][..]].concat()), 1);
                    assert_eq!(count([b"Orientation>", &[now][..]].concat()), 1);
                }
                Changer::default().change(&path, &view(360 - rotate, None)).unwrap().put().unwrap();
                if parts.is_empty() {
                    assert_eq!(shown(&path, &View::default()), before);
                } else {
                    assert_eq!(fs::read(&path).unwrap(), data);
                }
            }
        }
        // Nothing is left beside it.
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_part_of_a_jpeg_file() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("a.jpg");
        let ex = exif::sample(true, 6, "2026:07:12 12:39:10");
        let photoshop =
            [&b"Photoshop 3.0\0"[..], b"8BIM\x04\x0c\0\0\0\0\0\x04tiny8BIM\x04\x04\0\0\0\0\0\x04word"].concat();
        let parts = [
            segment(0xe1, &[b"Exif\0\0", &ex]),
            segment(0xe1, &[b"http://ns.adobe.com/xap/1.0/\0", b"<x tiff:Orientation=\"6\" title=\"Sea\"/>"]),
            segment(
                0xe1,
                &[
                    b"http://ns.adobe.com/xmp/extension/\0",
                    b"0123456789abcdef0123456789abcdef\0\0\0\x20\0\0\0\0all of the photo again as it was",
                ],
            ),
            segment(0xe2, &[b"MPF\0", b"where more pictures are"]),
            segment(0xed, &[&photoshop]),
            segment(0xfe, &[b"a comment"]),
        ];
        let mut data = jpeg_file(&scene(640, 480), &parts);
        data.extend(b"another picture at the end");
        for (rotate, crop) in [(0, [0.25, 0.1, 0.75, 0.6]), (90, [0.0, 0.0, 0.5, 1.0]), (180, [0.33, 0.21, 1.0, 0.97])]
        {
            fs::write(&path, &data).unwrap();
            let v = view(rotate, Some(crop));
            let wanted = shown(&path, &v);
            // The part begins at a block, at most eight pixels away.
            let whole = shown(&path, &view(rotate, None));
            let new = Changer::default().change(&path, &v).unwrap();
            assert!(!new.lossless);
            new.put().unwrap();
            let cut = shown(&path, &View::default());
            assert_eq!(cut.dimensions(), wanted.dimensions());
            let (w, h) = (whole.width() as f32, whole.height() as f32);
            let near = |at: f32| (at as i64 - 8).max(0) as u32..=at as u32 + 8;
            let best = near(crop[0] * w)
                .flat_map(|x| near(crop[1] * h).map(move |y| (x, y)))
                .filter(|(x, y)| x + cut.width() <= whole.width() && y + cut.height() <= whole.height())
                .map(|(x, y)| {
                    apart(&image::imageops::crop_imm(&whole, x, y, cut.width(), cut.height()).to_image(), &cut)
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap();
            assert!(best.1 < 0.5 && best.0 < 12, "{best:?}");

            let now = fs::read(&path).unwrap();
            let head = head::read(&path, &now).unwrap();
            assert_eq!(head.taken.as_deref(), Some("2026-07-12T12:39:10"));
            let has = |w: &str| now.windows(w.len()).any(|x| x == w.as_bytes());
            for there in ["title=\"Sea\"", "word", "a comment"] {
                assert!(has(there), "{there}");
            }
            for gone in ["photo again", "MPF", "tiny", "another picture"] {
                assert!(!has(gone), "{gone}");
            }
            // No coarser and not much finer than it was.
            assert!(now.len() < data.len());
        }
    }

    #[test]
    fn jpeg_files_of_every_kind() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("a.jpg");
        // No whole number of blocks, across or down.
        let scene = scene(1031, 695);
        use SamplingFactor::*;
        for (sampling, apart_) in [
            (F_1_1, false),
            (F_2_2, false),
            (F_2_2, true),
            (F_2_1, false),
            (F_2_1, true),
            (F_1_2, false),
            (F_4_1, true),
            (F_4_2, true),
        ] {
            let what = format!("{sampling:?} {apart_}");
            fs::write(&path, as_cameras(&scene, sampling, apart_)).unwrap();
            let whole = shown(&path, &View::default());
            let far = apart(&whole, &scene);
            assert!(far.1 < 3.0, "reading {what}: {far:?}");
            // From a block's edge on: 256 and 192 pixels in.
            let v = view(0, Some([256.0 / 1031.0, 192.0 / 695.0, 0.93, 0.89]));
            Changer::default().change(&path, &v).unwrap().put().unwrap();
            let cut = shown(&path, &View::default());
            let old = image::imageops::crop_imm(&whole, 256, 192, cut.width(), cut.height()).to_image();
            let far = apart(&cut, &old);
            assert!(far.1 < 1.0, "cutting {what}: {far:?}");
        }
    }

    #[test]
    fn png_and_webp_files_lose_nothing() {
        let d = tempfile::tempdir().unwrap();
        let rgb = scene(120, 80);
        let deep = image::ImageBuffer::from_fn(120, 80, |x, y| image::Rgb([x as u16 * 500, y as u16 * 700, 65_535]));
        let clear = image::RgbaImage::from_fn(120, 80, |x, y| image::Rgba([x as u8, y as u8, 7, x as u8 * 2]));
        for (name, img) in [
            ("a.png", DynamicImage::ImageRgb8(rgb.clone())),
            ("b.png", DynamicImage::ImageRgb16(deep)),
            ("c.png", DynamicImage::ImageRgba8(clear.clone())),
            ("d.webp", DynamicImage::ImageRgb8(rgb)),
            ("e.webp", DynamicImage::ImageRgba8(clear)),
        ] {
            let path = d.path().join(name);
            img.save(&path).unwrap();
            for (v, wanted) in [
                (view(90, None), img.rotate90()),
                (view(270, Some([0.0, 0.25, 0.5, 1.0])), img.rotate270().crop_imm(0, 30, 40, 90)),
            ] {
                img.save(&path).unwrap();
                let new = Changer::default().change(&path, &v).unwrap();
                assert!(!new.lossless);
                new.put().unwrap();
                assert_eq!(image::open(&path).unwrap(), wanted, "{name}");
            }
        }
    }

    #[test]
    fn what_cannot_be_changed_stays() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("a.jpg");
        let data = jpeg_file(&scene(64, 64), &[]);
        fs::write(&path, &data).unwrap();
        let change = |v: View| Changer::default().change(&path, &v);
        assert!(change(view(45, None)).is_err() && change(view(0, Some([0.5, 0.5, 0.5, 0.5]))).is_err());
        // Changed by another program meanwhile.
        let new = change(view(90, None)).unwrap();
        fs::write(&path, [&data[..], b"more"].concat()).unwrap();
        assert!(new.put().is_err());
        assert_eq!(fs::read(&path).unwrap().len(), data.len() + 4);
        let mut p = fs::metadata(&path).unwrap().permissions();
        p.set_readonly(true);
        fs::set_permissions(&path, p).unwrap();
        assert!(change(view(90, None)).is_err());
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
    }

    /// The programs `ffmpeg` and `heif-enc`, if they are here.
    pub fn heic_programs() -> Option<(PathBuf, PathBuf)> {
        let program = |name: &str| {
            let path = std::env::var_os("PATH")?;
            std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.is_file())
        };
        Some((program("ffmpeg")?, program("heif-enc")?))
    }

    /// With the programs `ffmpeg` (7 or later) and `heif-enc`, if they are here.
    #[test]
    fn heic_files() {
        let Some((ffmpeg, heif_enc)) = heic_programs() else { return eprintln!("skipped: no ffmpeg or heif-enc") };
        let d = tempfile::tempdir().unwrap();
        let reader = Reader { ffmpeg: Some(ffmpeg) };
        let c = Changer { reader: reader.clone(), heif_enc: Some(heif_enc.clone()), temp: d.path().join("temp") };
        let small = scene(320, 200);
        let deep = DynamicImage::ImageRgb8(small.clone()).into_rgb16();
        for (name, img, more) in [
            ("a.heic", DynamicImage::ImageRgb8(small), &["--colour_primaries=12"][..]),
            ("b.heic", DynamicImage::ImageRgb16(deep), &["-b", "10"][..]),
        ] {
            let png = d.path().join("a.png");
            let mut e = png::PngEncoder::new(File::create(&png).unwrap());
            e.set_exif_metadata(exif::sample(false, 1, "2026:07:12 12:39:10")).unwrap();
            img.write_with_encoder(e).unwrap();
            let path = d.path().join(name);
            let made = Command::new(&heif_enc).args(["-q", "95"]).args(more).arg("-o").arg(&path).arg(&png).output();
            assert!(made.unwrap().status.success());
            let look = |v: &View| {
                let p = reader.read(&path, v, Fit::Within(9999, 9999));
                p.map(|p| image::RgbImage::from_raw(p.width, p.height, p.data).unwrap())
            };
            let Ok(before) = look(&View::default()) else { return eprintln!("skipped: ffmpeg cannot read HEIC") };
            let of = |v: &View| look(v).unwrap();
            assert_eq!(before.dimensions(), (320, 200));
            let head = |p: &Path| heif::read(&mut BufReader::new(File::open(p).unwrap())).unwrap();
            let was = head(&path);
            for rotate in [90, 180, 270] {
                let wanted = of(&view(rotate, None));
                let new = c.change(&path, &view(rotate, None)).unwrap();
                assert!(new.lossless);
                new.put().unwrap();
                let far = apart(&of(&View::default()), &wanted);
                assert!(far.1 < 2.0, "{name} {rotate}: {far:?}");
                c.change(&path, &view(360 - rotate, None)).unwrap().put().unwrap();
                assert_eq!(of(&View::default()), before);
            }
            let v = view(90, Some([0.1, 0.25, 0.9, 0.75]));
            let wanted = of(&v);
            c.change(&path, &v).unwrap().put().unwrap();
            let (now, is) = (of(&View::default()), head(&path));
            assert!(apart(&now, &wanted).1 < 2.5, "{name}: {:?}", apart(&now, &wanted));
            assert_eq!((is.width, is.height, is.bits), (160, 160, was.bits));
            assert_eq!(
                (is.numbers.map(|n| n.primaries), &is.colours),
                (was.numbers.map(|n| n.primaries), &was.colours)
            );
            assert_eq!(exif::read(is.exif.as_deref().unwrap()).taken.as_deref(), Some("2026-07-12T12:39:10"));
            assert_eq!(fs::read_dir(d.path().join("temp")).unwrap().count(), 0);
        }
    }
}
