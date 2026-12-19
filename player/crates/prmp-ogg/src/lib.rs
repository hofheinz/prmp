//! Ogg and Ogg Opus parsing for prmp, in plain Rust without codec libraries.
//!
//! - [`page`]: Ogg pages with CRC check and resynchronisation.
//! - [`opus`]: Opus headers, comments, packet positions, seeking, end trimming.
//! - [`picture`]: embedded cover art (`METADATA_BLOCK_PICTURE`).
//!
//! Nothing here decodes audio: [`OpusReader`] hands out raw Opus packets with
//! their exact positions, and the caller (`prmp-media`, with libopus) decodes
//! them. Positions and durations are in samples per channel at 48 kHz
//! ([`opus::RATE`]); granule positions include the pre-skip, other positions
//! (durations, seek targets) do not.
//!
//! Reading is synchronous and blocking, from any `Read + Seek`. Damaged pages
//! (bad CRC) are skipped, not reported. Only the first Opus stream of a file
//! is read; a chained file ends after its first link.
//!
//! [`Tags`] doubles as the tag container `prmp-media` fills for every format
//! (Vorbis comment names, keys in upper case).

#![warn(missing_docs)]

pub mod opus;
pub mod page;
pub mod picture;

pub use opus::{Info, OpusHead, OpusReader, Packet, Tags, probe};
