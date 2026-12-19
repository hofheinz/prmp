//! Audio outputs.

use crate::{Error, Result};

/// An audio output that consumes interleaved `f32` frames at 48 kHz.
pub trait Sink: Send {
    /// Write all frames (blocking while the device buffer is full).
    fn write(&mut self, frames: &[f32]) -> Result<()>;
    /// Frames written but not yet audible.
    fn delay(&self) -> u64;
    /// Block until everything written has been played.
    fn drain(&mut self);
    /// Stop immediately, discarding buffered audio.
    fn abort(&mut self);
}

/// Opens sinks; one sink per playback session.
pub trait SinkFactory: Send + Sync {
    /// Opens the output for a session with `channels` interleaved channels
    /// at 48 kHz. Called on the output thread when the first audio arrives.
    fn open(&self, channels: usize) -> Result<Box<dyn Sink>>;

    /// The most channels the device behind the output takes, if it says
    /// (an HDMI TV or soundbar in its ELD); `None`: unknown.
    fn max_channels(&self) -> Option<usize> {
        None
    }
}

#[cfg(feature = "alsa")]
pub use alsa_sink::{AlsaFactory, AlsaSink};

#[cfg(feature = "alsa")]
mod alsa_sink {
    use super::*;
    use alsa::pcm::{Access, Format, HwParams, PCM};
    use alsa::{Direction, ValueOr};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum SampleFormat {
        S32,
        S16,
    }

    /// An ALSA playback device at 48 kHz, written as signed 32-bit samples (or
    /// 16-bit if the device does not take 32), asking for a buffer of 8192
    /// frames (about 170 ms). Writes block, which paces the engine's output
    /// thread; an underrun is recovered from.
    pub struct AlsaSink {
        pcm: PCM,
        format: SampleFormat,
        channels: usize,
        buf32: Vec<i32>,
        buf16: Vec<i16>,
    }

    /// Opens an ALSA device by name, e.g. `hdmi:CARD=vc4hdmi0,DEV=0`.
    pub struct AlsaFactory {
        /// ALSA device name.
        pub device: String,
    }

    impl SinkFactory for AlsaFactory {
        fn open(&self, channels: usize) -> Result<Box<dyn Sink>> {
            Ok(Box::new(AlsaSink::open(&self.device, channels)?))
        }

        fn max_channels(&self) -> Option<usize> {
            crate::hdmi::hdmi_sink(&self.device).map(|s| s.pcm_channels() as usize)
        }
    }

    fn err(device: &str, e: alsa::Error) -> Error {
        Error::Output(format!("{device}: {e}"))
    }

    impl AlsaSink {
        /// Opens `device` for `channels` channels at 48 kHz. Fails with
        /// [`Error::Output`](crate::Error::Output) if the device is busy or missing,
        /// or does not take that channel count or 48 kHz.
        pub fn open(device: &str, channels: usize) -> Result<Self> {
            let pcm = PCM::new(device, Direction::Playback, false).map_err(|e| err(device, e))?;
            let format = {
                let hwp = HwParams::any(&pcm).map_err(|e| err(device, e))?;
                hwp.set_access(Access::RWInterleaved).map_err(|e| err(device, e))?;
                hwp.set_channels(channels as u32).map_err(|e| err(device, e))?;
                hwp.set_rate(48_000, ValueOr::Nearest).map_err(|e| err(device, e))?;
                let format = if hwp.set_format(Format::s32()).is_ok() {
                    SampleFormat::S32
                } else {
                    hwp.set_format(Format::s16()).map_err(|e| err(device, e))?;
                    SampleFormat::S16
                };
                hwp.set_period_size_near(1024, ValueOr::Nearest).map_err(|e| err(device, e))?;
                hwp.set_buffer_size_near(8192).map_err(|e| err(device, e))?;
                pcm.hw_params(&hwp).map_err(|e| err(device, e))?;
                let rate = hwp.get_rate().map_err(|e| err(device, e))?;
                if rate != 48_000 {
                    return Err(Error::Output(format!("{device}: 48 kHz not supported (got {rate} Hz)")));
                }
                format
            };
            {
                // Start playback once half the buffer is filled.
                let hwp = pcm.hw_params_current().map_err(|e| err(device, e))?;
                let buffer = hwp.get_buffer_size().map_err(|e| err(device, e))?;
                let swp = pcm.sw_params_current().map_err(|e| err(device, e))?;
                swp.set_start_threshold(buffer / 2).map_err(|e| err(device, e))?;
                pcm.sw_params(&swp).map_err(|e| err(device, e))?;
                tracing::info!("opened {device}: {channels} ch, 48 kHz, {:?}, buffer {buffer} frames", format);
            }
            Ok(AlsaSink { pcm, format, channels, buf32: Vec::new(), buf16: Vec::new() })
        }

        fn write_all<S: alsa::pcm::IoFormat + Copy>(pcm: &PCM, data: &[S], channels: usize) -> Result<()> {
            let io = pcm.io_checked::<S>().map_err(|e| Error::Output(e.to_string()))?;
            let mut off = 0;
            while off < data.len() {
                match io.writei(&data[off..]) {
                    Ok(frames) => off += frames * channels,
                    Err(e) => {
                        tracing::warn!("ALSA write error ({e}), recovering");
                        pcm.try_recover(e, true).map_err(|e| Error::Output(e.to_string()))?;
                    }
                }
            }
            Ok(())
        }
    }

    impl Sink for AlsaSink {
        fn write(&mut self, frames: &[f32]) -> Result<()> {
            match self.format {
                SampleFormat::S32 => {
                    self.buf32.clear();
                    self.buf32.extend(frames.iter().map(|&s| (s.clamp(-1.0, 1.0) * 2_147_483_647.0) as i32));
                    Self::write_all(&self.pcm, &self.buf32, self.channels)
                }
                SampleFormat::S16 => {
                    self.buf16.clear();
                    self.buf16.extend(frames.iter().map(|&s| (s.clamp(-1.0, 1.0) * 32767.0) as i16));
                    Self::write_all(&self.pcm, &self.buf16, self.channels)
                }
            }
        }

        fn delay(&self) -> u64 {
            self.pcm.delay().map(|d| d.max(0) as u64).unwrap_or(0)
        }

        fn drain(&mut self) {
            if self.pcm.state() == alsa::pcm::State::Prepared {
                // Less than the start threshold was written: start explicitly.
                let _ = self.pcm.start();
            }
            let _ = self.pcm.drain();
        }

        fn abort(&mut self) {
            let _ = self.pcm.drop();
        }
    }
}

/// A sink that records everything (for tests) without real-time pacing.
#[derive(Default, Clone)]
pub struct MemorySink {
    /// Everything written, interleaved, shared by all sinks of a factory.
    pub data: std::sync::Arc<std::sync::Mutex<Vec<f32>>>,
}

impl Sink for MemorySink {
    fn write(&mut self, frames: &[f32]) -> Result<()> {
        self.data.lock().unwrap().extend_from_slice(frames);
        Ok(())
    }
    fn delay(&self) -> u64 {
        0
    }
    fn drain(&mut self) {}
    fn abort(&mut self) {}
}

/// Factory handing out [`MemorySink`]s sharing one buffer.
#[derive(Default, Clone)]
pub struct MemoryFactory {
    /// The sink whose buffer every opened sink writes to.
    pub sink: MemorySink,
    /// Simulated playback speed: sleep this long per 1000 frames written.
    pub pace: Option<std::time::Duration>,
    /// What the simulated device announces (see [`SinkFactory::max_channels`]).
    pub max_channels: Option<usize>,
}

struct PacedSink(MemorySink, Option<std::time::Duration>, usize);

impl Sink for PacedSink {
    fn write(&mut self, frames: &[f32]) -> Result<()> {
        if let Some(p) = self.1 {
            std::thread::sleep(p.mul_f64(frames.len() as f64 / self.2 as f64 / 1000.0));
        }
        self.0.write(frames)
    }
    fn delay(&self) -> u64 {
        0
    }
    fn drain(&mut self) {}
    fn abort(&mut self) {}
}

impl SinkFactory for MemoryFactory {
    fn open(&self, channels: usize) -> Result<Box<dyn Sink>> {
        Ok(Box::new(PacedSink(self.sink.clone(), self.pace, channels)))
    }

    fn max_channels(&self) -> Option<usize> {
        self.max_channels
    }
}

/// Discards audio in real time (for running without audio hardware).
#[derive(Default, Clone, Copy)]
pub struct NullFactory;

struct NullSink {
    channels: usize,
    start: std::time::Instant,
    frames: u64,
}

impl Sink for NullSink {
    fn write(&mut self, frames: &[f32]) -> Result<()> {
        self.frames += (frames.len() / self.channels) as u64;
        let due = std::time::Duration::from_micros(self.frames * 1_000_000 / 48_000);
        // Keep at most ~170 ms "buffered", like a real device.
        let ahead = due.saturating_sub(self.start.elapsed());
        if ahead > std::time::Duration::from_millis(170) {
            std::thread::sleep(ahead - std::time::Duration::from_millis(170));
        }
        Ok(())
    }
    fn delay(&self) -> u64 {
        let played = self.start.elapsed().as_micros() as u64 * 48_000 / 1_000_000;
        self.frames.saturating_sub(played)
    }
    fn drain(&mut self) {
        let due = std::time::Duration::from_micros(self.frames * 1_000_000 / 48_000);
        if let Some(rest) = due.checked_sub(self.start.elapsed()) {
            std::thread::sleep(rest);
        }
    }
    fn abort(&mut self) {}
}

impl SinkFactory for NullFactory {
    fn open(&self, channels: usize) -> Result<Box<dyn Sink>> {
        Ok(Box::new(NullSink { channels, start: std::time::Instant::now(), frames: 0 }))
    }
}
