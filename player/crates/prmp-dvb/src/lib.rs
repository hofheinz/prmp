//! DVB service information for prmp: the programme guide that the
//! broadcasters send along with their channels (the event information
//! table, EIT; ETSI EN 300 468), read from an MPEG transport stream.
//!
//! - [`section`]: PSI/SI sections from 188-byte TS packets (CRC checked).
//! - [`tables`]: the program association table (PAT), the service
//!   description table (SDT) and the EIT with its events and descriptors.
//! - [`text`]: DVB strings (Annex A: ISO 6937, ISO 8859, UTF-8, UCS-2).
//! - [`collect`]: a transport stream's guide, gathered until complete.
//! - [`rtsp`]: a SAT>IP client (RTSP, RTP over UDP) that asks a server
//!   such as a FRITZ!Box Cable for a few PIDs of one transponder.

pub mod collect;
pub mod rtsp;
pub mod section;
pub mod tables;
pub mod text;

pub use collect::Collector;
pub use tables::Event;
