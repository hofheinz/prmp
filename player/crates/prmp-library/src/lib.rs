//! Music library index for prmp.
//!
//! Scans a directory tree of audio files (see `prmp-media`; CUE sheets and
//! chapters become separate tracks) into an SQLite database (only headers
//! and tags are read), and answers browse/search queries.
//! The index is a cache: it can always be rebuilt from the files. A schema
//! change (other than the one from version 2) simply empties it.
//!
//! [`Library`] is the entry point: [`Library::scan`] updates the index,
//! the other methods query it (tracks, albums, artists, search, lyrics, the
//! compact [`Catalog`]). [`Covers`] serves cover art and thumbnails. Paths
//! in the index are relative to the library folder, with `/` separators;
//! a track that is a segment of a file has `#n` appended to its path.
//! Album IDs are the release MBID, or `h` and a hash of album artist, title
//! and folder for untagged albums.
//!
//! Everything blocks (SQLite and file I/O); prmpd calls it through
//! `spawn_blocking`. The library folder is only read, never written.

#![warn(missing_docs)]

mod artists;
mod catalog;
mod covers;
mod db;
mod lyrics;
mod scan;

pub use artists::{ArtMap, ArtistArt};
pub use catalog::{Catalog, CatalogAlbum, CatalogTrack};
pub use covers::{CoverError, CoverImage, Covers, SIZES as COVER_SIZES, filling, thumbnail};
pub use db::{Album, AlbumSort, Artist, Found, Library, MbidMatches, Page, Track, TrackGains, TrackSource};
pub use lyrics::{Lyrics, is_lrc};
pub use scan::{ScanProgress, ScanStats};

/// Errors from the library index.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The SQLite database failed.
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
    /// A file or folder could not be read; for [`Library::scan`], also a missing
    /// library folder.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// No track, album or artist with the given ID or name.
    #[error("not found")]
    NotFound,
}

/// Result with this crate's [`Error`].
pub type Result<T> = std::result::Result<T, Error>;
