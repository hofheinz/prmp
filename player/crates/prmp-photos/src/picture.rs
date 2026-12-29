//! The pixels of a photo: read, cropped, scaled and turned upright, with the
//! colours of a screen (sRGB).
//!
//! The picture is scaled before it is turned, so a photo of 50 megapixels
//! needs its memory only once. HEIC and AVIF files are read by the program
//! `ffmpeg`, which hands the pixels over a pipe.

use crate::head::{self, Kind};
use crate::heif::{self, Colours, Heif};
use crate::{Result, bad};
use fast_image_resize as fir;
use image::ImageDecoder;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Larger pictures than this many pixels are not read (three bytes of memory
/// each).
const MAX_PIXELS: u64 = 220_000_000;
/// ffmpeg may take this long for one picture.
const PATIENCE: Duration = Duration::from_secs(40);

/// Pixels: red, green and blue of each, row by row.
#[derive(Clone, PartialEq, Eq)]
pub struct Rgb {
    /// Pixels in a row.
    pub width: u32,
    /// Rows.
    pub height: u32,
    /// `width` × `height` × 3 bytes.
    pub data: Vec<u8>,
}

/// How an album shows a photo.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct View {
    /// Turned clockwise by so many degrees, from how the file has it
    /// (upright, by its Exif data): 0, 90, 180 or 270.
    pub rotate: u16,
    /// What is shown of it once it is turned: left, top, right and bottom
    /// edge, from 0 to 1.
    pub crop: Option<[f32; 4]>,
}

impl View {
    /// The size of what is shown of a photo of `width` × `height` pixels.
    pub fn size(&self, width: u32, height: u32) -> (u32, u32) {
        let (w, h) = if self.rotate % 180 == 90 { (height, width) } else { (width, height) };
        let [l, t, r, b] = self.crop.unwrap_or([0.0, 0.0, 1.0, 1.0]);
        let part = |all: u32, from: f32, to: f32| ((all as f32 * (to - from)).round() as u32).clamp(1, all.max(1));
        (part(w, l, r), part(h, t, b))
    }

    /// The same with values that make sense: a rotation by quarter turns, a
    /// crop within the picture and not too small. The whole picture is no
    /// crop.
    pub fn checked(self) -> Option<View> {
        if !matches!(self.rotate, 0 | 90 | 180 | 270) {
            return None;
        }
        let Some(c) = self.crop else { return Some(self) };
        if !c.iter().all(|v| (0.0..=1.0).contains(v)) || c[2] - c[0] < 0.02 || c[3] - c[1] < 0.02 {
            return None;
        }
        // Four digits: less than a pixel of most photos.
        let c = c.map(|v| (v * 10_000.0).round() / 10_000.0);
        Some(View { crop: (c != [0.0, 0.0, 1.0, 1.0]).then_some(c), ..self })
    }
}

/// How large a photo is wanted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// All of it within so many pixels; a smaller one stays as it is.
    Within(u32, u32),
    /// All of it, as large as it goes in there; a small one is enlarged.
    Enlarged(u32, u32),
}

impl Fit {
    /// The size of a picture of `w` × `h` pixels.
    fn of(self, w: u32, h: u32) -> (u32, u32) {
        let (Fit::Within(mw, mh) | Fit::Enlarged(mw, mh)) = self;
        let k = (mw as f64 / w as f64).min(mh as f64 / h as f64);
        let k = if matches!(self, Fit::Within(..)) { k.min(1.0) } else { k };
        let side = |v: u32, m: u32| ((v as f64 * k).round() as u32).clamp(1, m.max(1));
        (side(w, mw), side(h, mh))
    }
}

/// One of the eight ways to lay a picture: turned clockwise by so many
/// quarters, after it was mirrored (left to right) if `mirrored`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Turn {
    mirrored: bool,
    quarters: u8,
}

impl Turn {
    /// What makes a picture upright, by its Exif orientation, and then
    /// turns it clockwise by `rotate` degrees.
    pub fn of(orientation: Option<u8>, rotate: u16) -> Turn {
        let (mirrored, quarters) = match orientation {
            Some(2) => (true, 0),
            Some(3) => (false, 2),
            Some(4) => (true, 2),
            Some(5) => (true, 3),
            Some(6) => (false, 1),
            Some(7) => (true, 1),
            Some(8) => (false, 3),
            _ => (false, 0),
        };
        Turn { mirrored, quarters: (quarters + (rotate / 90) as u8) % 4 }
    }

    /// The Exif orientation that means this.
    pub fn orientation(self) -> u8 {
        (1..=8).find(|o| Turn::of(Some(*o), 0) == self).expect("each of the eight ways has its number")
    }

    /// The same, turned on clockwise by `rotate` degrees.
    pub fn further(self, rotate: u16) -> Turn {
        Turn { quarters: (self.quarters + (rotate / 90) as u8) % 4, ..self }
    }

    /// Width and height change places.
    fn swaps(self) -> bool {
        self.quarters % 2 == 1
    }

    /// Where the part `c` of the turned picture is in the stored one.
    pub fn back(self, c: [f32; 4]) -> [f32; 4] {
        let [mut l, mut t, mut r, mut b] = c;
        for _ in 0..self.quarters {
            // One quarter anticlockwise.
            (l, t, r, b) = (t, 1.0 - r, b, 1.0 - l);
        }
        if self.mirrored { [1.0 - r, t, 1.0 - l, b] } else { [l, t, r, b] }
    }

    /// A picture of any kind, laid so.
    pub fn lay(self, img: image::DynamicImage) -> image::DynamicImage {
        let img = if self.mirrored { img.fliph() } else { img };
        match self.quarters {
            0 => img,
            1 => img.rotate90(),
            2 => img.rotate180(),
            _ => img.rotate270(),
        }
    }

    fn apply(self, p: Rgb) -> Rgb {
        if self == (Turn { mirrored: false, quarters: 0 }) {
            return p;
        }
        let (w, h) = (p.width as usize, p.height as usize);
        let src = p.data.as_chunks::<3>().0;
        // Where the pixel of the turned picture at column x, row y was.
        let from = |x: usize, y: usize| {
            let (sx, sy) = match self.quarters {
                0 => (x, y),
                1 => (y, h - 1 - x),
                2 => (w - 1 - x, h - 1 - y),
                _ => (w - 1 - y, x),
            };
            sy * w + if self.mirrored { w - 1 - sx } else { sx }
        };
        let (nw, nh) = if self.swaps() { (h, w) } else { (w, h) };
        let mut data = Vec::with_capacity(p.data.len());
        for y in 0..nh {
            for x in 0..nw {
                data.extend_from_slice(&src[from(x, y)]);
            }
        }
        Rgb { width: nw as u32, height: nh as u32, data }
    }
}

/// Reads photos.
#[derive(Debug, Clone, Default)]
pub struct Reader {
    /// The program `ffmpeg`, for HEIC and AVIF files.
    pub ffmpeg: Option<PathBuf>,
}

/// A picture as the file has it.
struct Stored {
    pixels: Rgb,
    orientation: Option<u8>,
    colours: Colours,
}

impl Reader {
    /// The photo in the file `path`, as `view` shows it and as large as
    /// `fit` says.
    pub fn read(&self, path: &Path, view: &View, fit: Fit) -> Result<Rgb> {
        let mut start = Vec::new();
        File::open(path)?.take(64).read_to_end(&mut start)?;
        let stored = match head::kind(&start)? {
            Kind::Heif => self.heif(path)?,
            _ => common(path)?,
        };
        let turn = Turn::of(stored.orientation, view.rotate);
        let (w, h) = (stored.pixels.width, stored.pixels.height);
        let (uw, uh) = head::upright(w, h, stored.orientation);
        let (cw, ch) = view.size(uw, uh);
        let (tw, th) = fit.of(cw, ch);
        let (tw, th) = if turn.swaps() { (th, tw) } else { (tw, th) };
        let part = turn.back(view.crop.unwrap_or([0.0, 0.0, 1.0, 1.0]));
        let mut small = scale(stored.pixels, part, tw, th)?;
        to_srgb(&mut small, &stored.colours);
        Ok(turn.apply(small))
    }

    /// A HEIC or AVIF file, by ffmpeg: turned as the file says.
    fn heif(&self, path: &Path) -> Result<Stored> {
        let head = heif::read(&mut BufReader::new(File::open(path)?))?;
        let (width, height, data) = self.by_ffmpeg(path, &head, false)?;
        Ok(Stored { pixels: Rgb { width, height, data }, orientation: None, colours: head.colours })
    }

    /// The same with its own colours, as finely as the file has them.
    pub(crate) fn heif_picture(&self, path: &Path, head: &Heif) -> Result<image::DynamicImage> {
        let deep = head.bits > 8;
        let (w, h, data) = self.by_ffmpeg(path, head, deep)?;
        let img = if deep {
            let data = data.as_chunks::<2>().0.iter().map(|b| u16::from_be_bytes(*b)).collect();
            image::ImageBuffer::from_raw(w, h, data).map(image::DynamicImage::ImageRgb16)
        } else {
            image::RgbImage::from_raw(w, h, data).map(image::DynamicImage::ImageRgb8)
        };
        Ok(img.expect("as many pixels as it says"))
    }

    /// Width, height and pixels of a HEIC or AVIF file; `deep`: two bytes for
    /// each number, the higher first.
    fn by_ffmpeg(&self, path: &Path, head: &Heif, deep: bool) -> Result<(u32, u32, Vec<u8>)> {
        let ffmpeg = self.ffmpeg.as_ref().ok_or_else(|| bad("HEIC and AVIF photos need the program ffmpeg"))?;
        let pixels = head.width as u64 * head.height as u64;
        if pixels > MAX_PIXELS {
            return Err(bad("the picture is too large"));
        }
        let mut file = std::ffi::OsString::from("file:");
        file.push(path);
        let mut c = Command::new(ffmpeg);
        c.args(["-v", "error", "-nostdin", "-i"]).arg(file);
        c.args(["-frames:v", "1", "-pix_fmt", if deep { "rgb48be" } else { "rgb24" }]);
        c.args(["-f", "image2pipe", "-c:v", "ppm", "pipe:1"]);
        let out = run(c, pixels * if deep { 6 } else { 3 } + 4096, PATIENCE)?;
        ppm(out, deep).ok_or_else(|| bad("ffmpeg gave no picture"))
    }
}

/// Run a program and give back what it writes: `most` bytes at most, and only
/// if it is done in time and says that all went well.
pub(crate) fn run(mut c: Command, most: u64, patience: Duration) -> Result<Vec<u8>> {
    let program = Path::new(c.get_program()).file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut child = c
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| bad(format!("{program}: {e}")))?;
    // Its output and its complaints, read beside each other: it waits when
    // either is full.
    let read = |r: Option<Box<dyn Read + Send>>, most: u64| {
        std::thread::spawn(move || {
            let mut out = Vec::new();
            let _ = r.map(|r| r.take(most).read_to_end(&mut out));
            out
        })
    };
    let out = read(child.stdout.take().map(|o| Box::new(o) as _), most);
    let said = read(child.stderr.take().map(|o| Box::new(o) as _), 4096);
    let began = Instant::now();
    let ended = loop {
        match child.try_wait()? {
            Some(s) => break Some(s),
            None if began.elapsed() > patience => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            None => std::thread::sleep(Duration::from_millis(10)),
        }
    };
    let (out, said) = (out.join().unwrap_or_default(), said.join().unwrap_or_default());
    match ended {
        None => Err(bad(format!("{program} took too long"))),
        Some(s) if !s.success() => {
            let said = String::from_utf8_lossy(&said);
            Err(bad(format!("{program}: {}", said.lines().last().unwrap_or("it failed").trim())))
        }
        Some(_) => Ok(out),
    }
}

/// Width, height and pixels of a PPM file: `P6`, width, height and the largest
/// number, each followed by white space, then the pixels. `deep`: with two
/// bytes for each number.
fn ppm(mut data: Vec<u8>, deep: bool) -> Option<(u32, u32, Vec<u8>)> {
    let mut at = 0;
    let mut word = || {
        let rest = data.get(at..)?;
        let n = rest.iter().position(u8::is_ascii_whitespace)?;
        at += n + 1;
        std::str::from_utf8(&rest[..n]).ok()
    };
    if word()? != "P6" {
        return None;
    }
    let (width, height): (u32, u32) = (word()?.parse().ok()?, word()?.parse().ok()?);
    if word()? != if deep { "65535" } else { "255" } {
        return None;
    }
    let len = (width as usize).checked_mul(height as usize)?.checked_mul(if deep { 6 } else { 3 })?;
    data.drain(..at);
    data.truncate(len);
    (len > 0 && data.len() == len).then_some((width, height, data))
}

/// Opens a JPEG, PNG or WebP picture, unless it is too large.
pub(crate) fn decoder<'a, R: BufRead + Seek + 'a>(r: R) -> Result<impl ImageDecoder + 'a> {
    let mut r = image::ImageReader::new(r).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_PIXELS * 4);
    r.limits(limits);
    let d = r.into_decoder().map_err(bad)?;
    let (w, h) = d.dimensions();
    if w as u64 * h as u64 > MAX_PIXELS {
        return Err(bad("the picture is too large"));
    }
    Ok(d)
}

/// The part `c` (edges from 0 to 1) of `w` × `h` pixels: left, top, width and
/// height.
pub(crate) fn area(c: [f32; 4], w: u32, h: u32) -> (u32, u32, u32, u32) {
    let (cw, ch) = View { rotate: 0, crop: Some(c) }.size(w, h);
    let from = |all: u32, at: f32, size: u32| ((all as f32 * at).round() as u32).min(all - size);
    (from(w, c[0], cw), from(h, c[1], ch), cw, ch)
}

/// A JPEG, PNG or WebP file.
fn common(path: &Path) -> Result<Stored> {
    let mut d = decoder(BufReader::new(File::open(path)?))?;
    let orientation = d.exif_metadata().ok().flatten().and_then(|e| crate::exif::read(&e).orientation);
    let colours = d.icc_profile().ok().flatten().map(Colours::Icc).unwrap_or_default();
    let img = image::DynamicImage::from_decoder(d).map_err(bad)?;
    let rgb = if img.color().has_alpha() { on_black(img.into_rgba8()) } else { img.into_rgb8() };
    let (width, height) = rgb.dimensions();
    Ok(Stored { pixels: Rgb { width, height, data: rgb.into_raw() }, orientation, colours })
}

/// What is see-through shows the black behind it.
fn on_black(img: image::RgbaImage) -> image::RgbImage {
    let (w, h) = img.dimensions();
    let of = |p: &[u8; 4]| [0, 1, 2].map(|i| ((p[i] as u16 * p[3] as u16 + 127) / 255) as u8);
    let data = img.as_raw().as_chunks::<4>().0.iter().flat_map(of).collect();
    image::RgbImage::from_raw(w, h, data).expect("as many pixels as before")
}

/// The part `c` of a picture (edges from 0 to 1), `w` × `h` pixels large.
fn scale(p: Rgb, c: [f32; 4], w: u32, h: u32) -> Result<Rgb> {
    let whole = c == [0.0, 0.0, 1.0, 1.0];
    if whole && (p.width, p.height) == (w, h) {
        return Ok(p);
    }
    let (pw, ph) = (p.width as f64, p.height as f64);
    let src = fir::images::ImageRef::new(p.width, p.height, &p.data, fir::PixelType::U8x3).map_err(bad)?;
    let mut dst = fir::images::Image::new(w, h, fir::PixelType::U8x3);
    let mut o = fir::ResizeOptions::new();
    if !whole {
        let (l, t) = (c[0] as f64 * pw, c[1] as f64 * ph);
        let (cw, ch) = ((c[2] - c[0]) as f64 * pw, (c[3] - c[1]) as f64 * ph);
        // Within the picture, whatever the rounding did.
        let (cw, ch) = (cw.clamp(1.0, pw), ch.clamp(1.0, ph));
        o = o.crop(l.clamp(0.0, pw - cw), t.clamp(0.0, ph - ch), cw, ch);
    }
    fir::Resizer::new().resize(&src, &mut dst, &o).map_err(bad)?;
    Ok(Rgb { width: w, height: h, data: dst.into_vec() })
}

/// Colours of a wider range (many phones') as an ordinary screen shows them.
/// A profile that makes no sense changes nothing.
fn to_srgb(p: &mut Rgb, colours: &Colours) {
    use moxcms::{ColorProfile, Layout, TransformOptions};
    let from = match colours {
        Colours::Srgb => return,
        Colours::P3 => ColorProfile::new_display_p3(),
        Colours::Icc(d) => match ColorProfile::new_from_slice(d) {
            Ok(p) if p.color_space == moxcms::DataColorSpace::Rgb => p,
            Ok(_) => return,
            Err(e) => {
                tracing::debug!("a photo's colour profile: {e}");
                return;
            }
        },
    };
    let t =
        from.create_transform_8bit(Layout::Rgb, &ColorProfile::new_srgb(), Layout::Rgb, TransformOptions::default());
    match t {
        Ok(t) => {
            let mut line = vec![0u8; p.width as usize * 3];
            for row in p.data.chunks_exact_mut(line.len()) {
                if t.transform(row, &mut line).is_ok() {
                    row.copy_from_slice(&line);
                }
            }
        }
        Err(e) => tracing::debug!("a photo's colour profile: {e}"),
    }
}

impl Rgb {
    /// As a JPEG file of this quality (1 to 100).
    pub fn jpeg(&self, quality: u8) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
            .encode(&self.data, self.width, self.height, image::ExtendedColorType::Rgb8)
            .map_err(bad)?;
        Ok(out)
    }

    /// In the middle of a black screen of `width` × `height` pixels: blue,
    /// green, red and a full byte for each.
    pub fn on_screen(&self, width: u32, height: u32) -> Vec<u8> {
        let (sw, sh, w, h) = (width as usize, height as usize, self.width as usize, self.height as usize);
        let mut out = [0u8, 0, 0, 255].repeat(sw * sh);
        let (across, down) = (w.min(sw), h.min(sh));
        let (left, top) = ((sw - across) / 2, (sh - down) / 2);
        // The middle of a picture that is too large.
        let (cut_x, cut_y) = ((w - across) / 2, (h - down) / 2);
        for y in 0..down {
            let row = &self.data[((y + cut_y) * w + cut_x) * 3..][..across * 3];
            let to = &mut out[((top + y) * sw + left) * 4..][..across * 4];
            for (o, p) in to.as_chunks_mut::<4>().0.iter_mut().zip(row.as_chunks::<3>().0) {
                *o = [p[2], p[1], p[0], 255];
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 3 × 2 pixels, each its own: 0 1 2 / 3 4 5.
    fn six() -> Rgb {
        Rgb { width: 3, height: 2, data: (0..6u8).flat_map(|i| [i, i, i]).collect() }
    }

    fn rows(p: &Rgb) -> Vec<Vec<u8>> {
        p.data.chunks(p.width as usize * 3).map(|r| r.chunks(3).map(|p| p[0]).collect()).collect()
    }

    #[test]
    fn turning() {
        let t = |o, r| rows(&Turn::of(o, r).apply(six()));
        assert_eq!(t(None, 0), [[0, 1, 2], [3, 4, 5]]);
        assert_eq!(t(None, 90), [[3, 0], [4, 1], [5, 2]]);
        assert_eq!(t(Some(6), 0), [[3, 0], [4, 1], [5, 2]]);
        assert_eq!(t(Some(3), 0), [[5, 4, 3], [2, 1, 0]]);
        assert_eq!(t(Some(8), 0), [[2, 5], [1, 4], [0, 3]]);
        assert_eq!(t(Some(2), 0), [[2, 1, 0], [5, 4, 3]]);
        assert_eq!(t(Some(4), 0), [[3, 4, 5], [0, 1, 2]]);
        // Exif: 5 is mirrored along the falling diagonal, 7 the rising one.
        assert_eq!(t(Some(5), 0), [[0, 3], [1, 4], [2, 5]]);
        assert_eq!(t(Some(7), 0), [[5, 2], [4, 1], [3, 0]]);
        // The camera's rotation, then the album's.
        assert_eq!(t(Some(6), 270), t(None, 0));
    }

    /// A crop of the turned picture is the same as the part of the stored
    /// one it is taken from, turned.
    #[test]
    fn a_crop_follows_the_rotation() {
        let p = Rgb { width: 8, height: 4, data: (0..32u8).flat_map(|i| [i, i, i]).collect() };
        for o in 1..=8 {
            for rotate in [0, 90, 180, 270] {
                let turn = Turn::of(Some(o), rotate);
                let all = turn.apply(p.clone());
                // The upper left quarter as it is shown.
                let part = turn.back([0.0, 0.0, 0.5, 0.5]);
                let (x, y) = ((part[0] * 8.0) as usize, (part[1] * 4.0) as usize);
                assert_eq!(((part[2] - part[0]) * 8.0, (part[3] - part[1]) * 4.0), (4.0, 2.0));
                let cut: Vec<u8> = (y..y + 2).flat_map(|r| p.data[(r * 8 + x) * 3..][..12].to_vec()).collect();
                let cut = turn.apply(Rgb { width: 4, height: 2, data: cut });
                let expected: Vec<Vec<u8>> = rows(&all)[..all.height as usize / 2]
                    .iter()
                    .map(|r| r[..all.width as usize / 2].to_vec())
                    .collect();
                assert_eq!(rows(&cut), expected, "orientation {o}, turned by {rotate}");
            }
        }
    }

    #[test]
    fn sizes() {
        assert_eq!(Fit::Within(1920, 1080).of(4000, 3000), (1440, 1080));
        assert_eq!(Fit::Within(1920, 1080).of(800, 600), (800, 600));
        assert_eq!(Fit::Enlarged(1920, 1080).of(800, 600), (1440, 1080));
        assert_eq!(Fit::Within(320, 320).of(10_000, 3), (320, 1));
        let v = View { rotate: 90, crop: Some([0.0, 0.25, 1.0, 0.75]) };
        assert_eq!(v.size(4000, 3000), (3000, 2000));
    }

    #[test]
    fn views_are_checked() {
        let v = |rotate, crop| View { rotate, crop }.checked();
        assert_eq!(v(90, Some([0.0, 0.0, 1.0, 1.0])), Some(View { rotate: 90, crop: None }));
        assert_eq!(v(0, Some([0.12345, 0.0, 1.0, 1.0])).unwrap().crop, Some([0.1235, 0.0, 1.0, 1.0]));
        assert!(v(45, None).is_none() && v(0, Some([0.5, 0.0, 0.5, 1.0])).is_none());
        assert!(v(0, Some([-0.1, 0.0, 0.5, 1.0])).is_none() && v(0, Some([f32::NAN, 0.0, 0.5, 1.0])).is_none());
    }

    #[test]
    fn a_file_upright_cropped_and_small() {
        let d = tempfile::tempdir().unwrap();
        // Left half red, right half blue.
        let img =
            image::RgbImage::from_fn(400, 200, |x, _| image::Rgb(if x < 200 { [250, 0, 0] } else { [0, 0, 250] }));
        let f = d.path().join("a.png");
        img.save(&f).unwrap();
        let r = Reader::default();
        let whole = r.read(&f, &View::default(), Fit::Within(100, 100)).unwrap();
        assert_eq!((whole.width, whole.height), (100, 50));
        // Turned clockwise, the left half is at the top.
        let v = View { rotate: 90, crop: Some([0.0, 0.0, 1.0, 0.5]) };
        let p = r.read(&f, &v, Fit::Within(50, 50)).unwrap();
        assert_eq!((p.width, p.height), (50, 50));
        assert!(p.data.as_chunks::<3>().0.iter().all(|c| c[0] > 200 && c[2] < 50), "{:?}", &p.data[..3]);
        let screen = p.on_screen(80, 60);
        assert_eq!((screen.len(), &screen[..4]), (80 * 60 * 4, &[0, 0, 0, 255][..]));
        assert!(screen[(30 * 80 + 40) * 4 + 2] > 200);
        // A JPEG of it can be read again.
        std::fs::write(d.path().join("b.jpg"), p.jpeg(85).unwrap()).unwrap();
        assert_eq!(r.read(&d.path().join("b.jpg"), &View::default(), Fit::Enlarged(200, 100)).unwrap().width, 100);
    }

    #[test]
    fn colours_of_a_wider_range() {
        // Display P3's red is beyond sRGB's; its grey is the same.
        let mut p = Rgb { width: 2, height: 1, data: vec![200, 100, 100, 128, 128, 128] };
        to_srgb(&mut p, &Colours::P3);
        assert!(p.data[0] > 205 && p.data[1] < 100, "{:?}", p.data);
        assert!(p.data[3..].iter().all(|v| v.abs_diff(128) <= 1), "{:?}", p.data);
        let before = p.clone();
        to_srgb(&mut p, &Colours::Icc(vec![1; 200]));
        assert!(p == before);
    }

    #[test]
    fn what_is_no_photo() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.jpg");
        std::fs::write(&f, b"hello").unwrap();
        let e = Reader::default().read(&f, &View::default(), Fit::Within(9, 9)).err().unwrap();
        assert!(e.to_string().contains("not a photo"), "{e}");
        std::fs::write(&f, heif::sample(400, 300, 0, &Colours::Srgb, b"")).unwrap();
        let e = Reader::default().read(&f, &View::default(), Fit::Within(9, 9)).err().unwrap();
        assert!(e.to_string().contains("need the program ffmpeg"), "{e}");
        assert!(ppm(b"P6\n2 1\n255\n123456".to_vec(), false).is_some_and(|p| p == (2, 1, b"123456".to_vec())));
        assert!(
            ppm(b"P6\n1 1\n65535\n123456".to_vec(), true).is_some()
                && ppm(b"P6\n1 1\n65535\n123456".to_vec(), false).is_none()
        );
        assert!(ppm(b"P6\n2 1\n255\n12345".to_vec(), false).is_none() && ppm(b"P6 9".to_vec(), false).is_none());
    }
}
