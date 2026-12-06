//! Gapless Ogg Opus playback for prmp.
//!
//! [`Engine`] plays a sequence of tracks supplied by a [`Provider`] through a
//! [`Sink`] (ALSA in production), applying per-track gain, a peak limiter and
//! the output channel layout.

pub mod decode;
pub mod dsp;
pub mod engine;
pub mod sink;

pub use dsp::Layout;
pub use engine::{Engine, Event, EventFn, Provider, TrackSpec};
#[cfg(feature = "alsa")]
pub use sink::{AlsaFactory, AlsaSink};
pub use sink::{MemoryFactory, MemorySink, NullFactory, Sink, SinkFactory};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot open {0}: {1}")]
    Open(String, String),
    #[error("unsupported: {0}")]
    Unsupported(&'static str),
    #[error("decode error: {0}")]
    Decode(String),
    #[error("audio output: {0}")]
    Output(String),
}

pub type Result<T> = std::result::Result<T, Error>;
