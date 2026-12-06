//! Minimal, dependency-free Ogg and Ogg Opus parsing for prmp.
//!
//! - [`page`]: Ogg pages with CRC check and resynchronisation.
//! - [`opus`]: Opus headers, comments, packet positions, seeking, end trimming.
//! - [`picture`]: embedded cover art (`METADATA_BLOCK_PICTURE`).

pub mod opus;
pub mod page;
pub mod picture;

pub use opus::{Info, OpusHead, OpusReader, Packet, Tags, probe};
