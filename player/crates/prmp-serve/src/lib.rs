//! What `prmpd`, the player, and `prmp-photosd`, the service on someone's
//! computer, have in common (DESIGN §8.21, §8.23):
//!
//! - [`photos`]: a photo library as a service: scans, small pictures, albums,
//!   taking files in, and the routes for all of it. The player serves its own
//!   library with it, the computer the one of its user.
//! - [`api`]: how a request is read and how it is refused.
//! - [`files`], [`watch`], [`db`], [`system`]: writing a file as a whole,
//!   noticing changes in a folder, opening a database, and asking the system.
//! - [`tls`]: HTTPS with a certificate that whoever pairs is told of.

#![warn(missing_docs)]

pub mod api;
pub mod db;
pub mod files;
pub mod photos;
pub mod system;
pub mod tls;
pub mod watch;
