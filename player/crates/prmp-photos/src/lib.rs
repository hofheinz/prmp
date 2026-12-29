//! Photos: the library, its albums, and the pictures themselves.
//!
//! - The **library** ([`library`]) is a folder with photos in subfolders.
//!   What is in it is up to whoever copies photos there and works on them.
//! - An **album** ([`album`]) is a list of photos of the library, with a
//!   place, a rotation, a crop and a caption for each: a small text file
//!   (TOML, `docs/PHOTO-ALBUMS.md`) outside the library, which other
//!   programs can read and write as well. One photo can be in many albums,
//!   each time as that album wants it.
//! - [`picture`] turns a file into the pixels to show: upright, cropped and
//!   as large as asked for. HEIC and AVIF files are read by the program
//!   `ffmpeg`.
//! - [`change`] turns or crops the file itself, for whoever wants a photo to be
//!   so everywhere.
//!
//! All calls block.

#![warn(missing_docs)]

pub mod album;
pub mod change;
mod exif;
pub mod export;
mod head;
mod heif;
mod jpeg;
pub mod library;
pub mod picture;

/// Errors of this crate.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Reading or writing a file failed.
    #[error("{0}")]
    Io(#[from] std::io::Error),
    /// The index of the library failed.
    #[error("the index of the photos: {0}")]
    Db(#[from] rusqlite::Error),
    /// A file is no picture that can be read, with the reason.
    #[error("{0}")]
    Picture(String),
    /// An album file cannot be read, with the reason.
    #[error("{0}")]
    Album(String),
    /// There is no such album, or no such photo in it.
    #[error("no such album or photo")]
    NotFound,
    /// The album is no longer as the change expects it.
    #[error("the album was changed in the meantime")]
    Conflict,
}

pub use head::{is_companion, is_photo};

/// Result with this crate's [`Error`].
pub type Result<T> = std::result::Result<T, Error>;

/// An unreadable picture.
fn bad(why: impl std::fmt::Display) -> Error {
    Error::Picture(why.to_string())
}

/// Compare names as people sort them: whatever the case, and "IMG 2"
/// before "IMG 10".
pub fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering::Equal;
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    /// The digits that follow, without zeros in front.
    fn number(i: &mut std::iter::Peekable<std::str::Chars>) -> String {
        let mut n = String::new();
        while let Some(c) = i.next_if(char::is_ascii_digit) {
            if !(n.is_empty() && c == '0') {
                n.push(c);
            }
        }
        n
    }
    loop {
        let order = match (x.peek().copied(), y.peek().copied()) {
            // The same but for the case, or for zeros in front.
            (None, None) => return a.cmp(b),
            (c, d) if c.is_none() || d.is_none() => return c.cmp(&d),
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let (m, n) = (number(&mut x), number(&mut y));
                m.len().cmp(&n.len()).then(m.cmp(&n))
            }
            (c, d) => {
                x.next();
                y.next();
                let low = |c: Option<char>| c.into_iter().flat_map(char::to_lowercase).collect::<String>();
                low(c).cmp(&low(d))
            }
        };
        if order != Equal {
            return order;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order() {
        let mut v = vec!["IMG_10", "b", "IMG_2", "img_2b", "A", "IMG_002", "2026-10", "2026-9", "", "2026"];
        v.sort_by(|a, b| natural(a, b));
        assert_eq!(v, ["", "2026", "2026-9", "2026-10", "A", "b", "IMG_002", "IMG_2", "img_2b", "IMG_10"]);
    }
}
