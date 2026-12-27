//! Cover art: `cover.jpg` (or similar) in the album folder, else the embedded
//! picture of the album's first track. Thumbnails are cached on disk, also
//! of other pictures (artists, see [`Covers::file`]).

use crate::{Error, Library};
use image::{ImageReader, Limits};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Largest source image file we are willing to read.
const MAX_SOURCE_BYTES: u64 = 32 * 1024 * 1024;
/// Allowed thumbnail sizes (longest edge in pixels).
pub const SIZES: &[u32] = &[128, 256, 512, 1024];

/// Why a cover or picture cannot be served.
#[derive(Debug, thiserror::Error)]
pub enum CoverError {
    /// No picture: none in the folder or the file, an unsafe album ID, a
    /// source file over 32 MiB, or an embedded picture that cannot be read.
    #[error("no cover")]
    NotFound,
    /// A thumbnail size that is not one of [`SIZES`].
    #[error("unsupported size")]
    BadSize,
    /// The library index failed; an unknown album ID comes as
    /// `Library(Error::NotFound)`.
    #[error("library: {0}")]
    Library(#[from] Error),
    /// Reading the picture or writing the thumbnail cache failed.
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
    /// The picture could not be decoded (or exceeds the limits of
    /// [`thumbnail`]) or encoded.
    #[error("image: {0}")]
    Image(#[from] image::ImageError),
}

/// Album covers and other pictures, with thumbnails cached as JPEG files in
/// one folder. A cached thumbnail is made again when its source is newer.
/// Blocking (reads and decodes files).
pub struct Covers {
    cache_dir: PathBuf,
}

/// Image bytes with their MIME type.
pub struct CoverImage {
    /// `image/jpeg` or `image/png`; thumbnails are always JPEG, embedded pictures
    /// keep the type stored with them.
    pub mime: String,
    /// The image file.
    pub data: Vec<u8>,
    /// When the image last changed (the source file, or the thumbnail when it
    /// was made), for HTTP caching.
    pub modified: SystemTime,
}

fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn mime_for(name: &str) -> &'static str {
    if name.to_ascii_lowercase().ends_with(".png") { "image/png" } else { "image/jpeg" }
}

impl Covers {
    /// Covers with thumbnails cached in `cache_dir`, which is created if needed.
    pub fn new(cache_dir: impl Into<PathBuf>) -> std::io::Result<Self> {
        let cache_dir = cache_dir.into();
        fs::create_dir_all(&cache_dir)?;
        Ok(Covers { cache_dir })
    }

    fn source(&self, lib: &Library, album_id: &str) -> Result<CoverImage, CoverError> {
        let (dir, cover, first_track, has_picture) = lib.cover_source(album_id)?;
        if let Some(name) = cover {
            let path = lib.root().join(&dir).join(&name);
            let md = fs::metadata(&path)?;
            if md.len() > MAX_SOURCE_BYTES {
                return Err(CoverError::NotFound);
            }
            return Ok(CoverImage { mime: mime_for(&name).into(), data: fs::read(&path)?, modified: md.modified()? });
        }
        if has_picture {
            let path = lib.root().join(&first_track);
            let md = fs::metadata(&path)?;
            if let Some(p) = prmp_media::picture(&path).map_err(|_| CoverError::NotFound)? {
                let mime = if p.mime.is_empty() { "image/jpeg".to_string() } else { p.mime };
                return Ok(CoverImage { mime, data: p.data, modified: md.modified()? });
            }
        }
        Err(CoverError::NotFound)
    }

    fn cache_path(&self, album_id: &str, size: u32) -> PathBuf {
        self.cache_dir.join(format!("{album_id}-{size}.jpg"))
    }

    /// Cover of an album; `size` = `None` returns the original image, else
    /// a thumbnail of that size (one of [`SIZES`]). Album IDs other than
    /// ASCII letters, digits and `-` are refused, so an ID never names a
    /// path.
    pub fn get(&self, lib: &Library, album_id: &str, size: Option<u32>) -> Result<CoverImage, CoverError> {
        if !safe_id(album_id) {
            return Err(CoverError::NotFound);
        }
        let Some(size) = size else { return self.source(lib, album_id) };
        if !SIZES.contains(&size) {
            return Err(CoverError::BadSize);
        }
        let cached = self.cache_path(album_id, size);
        let src = self.source(lib, album_id)?;
        if let Ok(md) = fs::metadata(&cached)
            && md.modified().map(|m| m >= src.modified).unwrap_or(false)
        {
            return Ok(CoverImage { mime: "image/jpeg".into(), data: fs::read(&cached)?, modified: md.modified()? });
        }
        let data = thumbnail(&src.data, size)?;
        write_atomic(&cached, &data)?;
        Ok(CoverImage { mime: "image/jpeg".into(), data, modified: SystemTime::now() })
    }
}

impl Covers {
    /// An image file (a picture of an artist): `size` = `None` returns it as
    /// it is, else a thumbnail, cached like those of covers. Reads whatever
    /// file it is given: the caller decides which paths are allowed.
    pub fn file(&self, path: &Path, size: Option<u32>) -> Result<CoverImage, CoverError> {
        let md = fs::metadata(path).map_err(|_| CoverError::NotFound)?;
        if !md.is_file() || md.len() > MAX_SOURCE_BYTES {
            return Err(CoverError::NotFound);
        }
        let modified = md.modified()?;
        let name = path.to_string_lossy();
        let Some(size) = size else {
            return Ok(CoverImage { mime: mime_for(&name).into(), data: fs::read(path)?, modified });
        };
        if !SIZES.contains(&size) {
            return Err(CoverError::BadSize);
        }
        let cached = self.cache_dir.join(format!("f{:016x}-{size}.jpg", crate::scan::fnv1a(&[&name])));
        if let Ok(c) = fs::metadata(&cached)
            && c.modified().map(|m| m >= modified).unwrap_or(false)
        {
            return Ok(CoverImage { mime: "image/jpeg".into(), data: fs::read(&cached)?, modified: c.modified()? });
        }
        let data = thumbnail(&fs::read(path)?, size)?;
        write_atomic(&cached, &data)?;
        Ok(CoverImage { mime: "image/jpeg".into(), data, modified: SystemTime::now() })
    }
}

fn decode(src: &[u8]) -> Result<image::DynamicImage, CoverError> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(10_000);
    limits.max_image_height = Some(10_000);
    limits.max_alloc = Some(256 * 1024 * 1024);
    let mut reader = ImageReader::new(Cursor::new(src)).with_guessed_format()?;
    reader.limits(limits);
    Ok(reader.decode()?)
}

/// Decode with strict limits and scale to fit `size`×`size`, as JPEG.
/// Images larger than 10 000 pixels a side, or needing more than 256 MiB to
/// decode, are refused; smaller images are not enlarged.
pub fn thumbnail(src: &[u8], size: u32) -> Result<Vec<u8>, CoverError> {
    let img = decode(src)?;
    let thumb = if img.width() > size || img.height() > size { img.thumbnail(size, size) } else { img };
    let mut out = Vec::new();
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85);
    thumb.to_rgb8().write_with_encoder(enc)?;
    Ok(out)
}

/// A picture (decoded with the limits of [`thumbnail`]) that fills `width` ×
/// `height` pixels, what stands out cut off on both sides: red, green and
/// blue of each pixel.
pub fn filling(src: &[u8], width: u32, height: u32) -> Result<Vec<u8>, CoverError> {
    let img = decode(src)?;
    Ok(img.resize_to_fill(width, height, image::imageops::FilterType::Triangle).into_rgb8().into_raw())
}

fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, data)?;
    fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_checked() {
        assert!(safe_id("0a1b2c3d-1111-2222-3333-444455556666"));
        assert!(safe_id("h0123456789abcdef"));
        assert!(!safe_id("../etc/passwd"));
        assert!(!safe_id(""));
    }

    #[test]
    fn file_thumbnails_are_cached() {
        let d = tempfile::tempdir().unwrap();
        let covers = Covers::new(d.path().join("cache")).unwrap();
        let src = d.path().join("artist.png");
        image::RgbImage::from_pixel(400, 200, image::Rgb([1, 2, 3])).save(&src).unwrap();
        let full = covers.file(&src, None).unwrap();
        assert_eq!(full.mime, "image/png");
        let t = covers.file(&src, Some(128)).unwrap();
        assert_eq!(image::load_from_memory(&t.data).unwrap().width(), 128);
        assert_eq!(fs::read_dir(d.path().join("cache")).unwrap().count(), 1);
        assert_eq!(covers.file(&src, Some(128)).unwrap().data, t.data);
        assert!(matches!(covers.file(&src, Some(100)), Err(CoverError::BadSize)));
        assert!(matches!(covers.file(&d.path().join("none.jpg"), Some(128)), Err(CoverError::NotFound)));
    }

    #[test]
    fn thumbnails_scale_down() {
        let img = image::RgbImage::from_pixel(600, 300, image::Rgb([200, 10, 10]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(img).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let t = thumbnail(&png, 128).unwrap();
        let back = image::load_from_memory(&t).unwrap();
        assert_eq!((back.width(), back.height()), (128, 64));
        assert!(thumbnail(b"not an image", 128).is_err());
    }

    /// What stands out is cut off on both sides alike.
    #[test]
    fn pictures_fill_a_place() {
        let img = image::RgbImage::from_fn(600, 300, |x, _| {
            image::Rgb(if (120..480).contains(&x) { [0, 200, 0] } else { [200, 0, 0] })
        });
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(img).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let wide = filling(&png, 60, 30).unwrap();
        assert_eq!((wide.len(), &wide[..3]), (60 * 30 * 3, &[200, 0, 0][..]));
        let square = filling(&png, 28, 28).unwrap();
        assert_eq!(square.len(), 28 * 28 * 3);
        assert!(square.chunks(3).all(|p| p == [0, 200, 0]));
        assert!(filling(b"not an image", 10, 10).is_err());
    }
}
