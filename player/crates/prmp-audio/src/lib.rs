//! Gapless playback for prmp (Opus, FLAC, Vorbis, MP3, AAC, AAX; see
//! `prmp-media`), resampled to 48 kHz.
//!
//! [`Engine`] plays a sequence of tracks supplied by a [`Provider`] through a
//! [`Sink`] (ALSA in production), applying per-track gain, a peak limiter and
//! the output channel layout (stereo, or 5.1 upmixed). It also plays live
//! streams ([`live`]), speaker tests and generated test signals.
//!
//! Units: sample rates in Hz, positions and lengths in ms at the API (in
//! frames inside), gains in dB except the volume (a linear factor). The
//! output always runs at 48 kHz, as interleaved `f32` in the channel order
//! of [`Layout`].
//!
//! Threads: the engine runs its own decoder and output threads (plain OS
//! threads, no async runtime). Its methods may be called from any thread
//! and return quickly, except that replacing or stopping a session waits
//! for the old threads. Callbacks ([`EventFn`], [`TapFn`], [`Provider`])
//! run on the engine's threads: they must return quickly and must not call
//! back into the engine.
//!
//! [`hdmi`] reads what the device on the HDMI output decodes (from its ELD).

#![warn(missing_docs)]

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

/// Errors from opening and playing tracks.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A file could not be opened: its path and the reason. Not returned at
    /// present: track errors arrive as [`Event::TrackError`].
    #[error("cannot open {0}: {1}")]
    Open(String, String),
    /// Something the engine cannot do. Not returned at present.
    #[error("unsupported: {0}")]
    Unsupported(&'static str),
    /// Decoding failed. Not returned at present: track errors arrive as
    /// [`Event::TrackError`].
    #[error("decode error: {0}")]
    Decode(String),
    /// The audio device could not be opened or written to.
    #[error("audio output: {0}")]
    Output(String),
}

/// Result with this crate's [`Error`].
pub type Result<T> = std::result::Result<T, Error>;
