//! Music library index for prmp.
//!
//! Scans a directory tree of audio files (see `prmp-media`; CUE sheets and
//! chapters become separate tracks) into an SQLite database (only headers
//! and tags are read), and answers browse/search queries.
//! The index is a cache: it can always be rebuilt from the files.

mod artists;
mod catalog;
mod covers;
mod db;
mod lyrics;
mod scan;

pub use artists::{ArtMap, ArtistArt};
pub use catalog::{Catalog, CatalogAlbum, CatalogTrack};
pub use covers::{CoverError, CoverImage, Covers, SIZES as COVER_SIZES, thumbnail};
pub use db::{Album, AlbumSort, Artist, Library, MbidMatches, Page, Track, TrackGains, TrackSource};
pub use lyrics::{Lyrics, is_lrc};
pub use scan::{ScanProgress, ScanStats};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("not found")]
    NotFound,
}

pub type Result<T> = std::result::Result<T, Error>;
