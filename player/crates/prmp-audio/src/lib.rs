//! Gapless playback for prmp (Opus, FLAC, Vorbis, MP3, AAC, AAX; see
//! `prmp-media`), resampled to 48 kHz.
//!
//! [`Engine`] plays a sequence of tracks supplied by a [`Provider`] through a
//! [`Sink`] (ALSA in production), applying per-track gain, a peak limiter and
//! the output channel layout (stereo, or 5.1 upmixed).

pub mod dsp;
pub mod engine;
pub mod hdmi;
pub mod live;
pub mod resample;
pub mod sink;
pub mod upmix;

pub use dsp::{Layout, SharedUpmix};
pub use engine::{Engine, Event, EventFn, Provider, RenderFn, TapFn, TrackSpec};
pub use live::{F32Frames, LiveSendError, LiveSender, LiveSource, live_channel};
pub use prmp_media::OpenOptions;
#[cfg(feature = "alsa")]
pub use sink::{AlsaFactory, AlsaSink};
pub use sink::{MemoryFactory, MemorySink, NullFactory, Sink, SinkFactory};
pub use upmix::UpmixParams;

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
