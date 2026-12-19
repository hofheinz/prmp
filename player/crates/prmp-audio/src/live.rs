//! Live sources (internet radio): audio that arrives in real time from
//! elsewhere (mpv decoding a stream into a pipe), with no length and no
//! seeking. A feeder pushes blocks of interleaved stereo samples into a
//! [`LiveSender`]; [`Engine::play_live`](crate::Engine::play_live) plays
//! what arrives through the usual chain (gain, upmix, volume, tap).
//!
//! The channel between them is small and blocks the feeder while the
//! engine is behind: the output device paces the feeder (and through the
//! pipe, the decoder), so nothing piles up. When nothing arrives for a
//! while (the stream stalls, the decoder reconnects), the engine plays
//! silence rather than letting the output device run dry.

use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::time::Duration;

/// Blocks buffered between feeder and engine.
const DEPTH: usize = 4;

/// The feeder's end: clone it for each feeder (one after the other, e.g. a
/// decoder that is restarted after the stream dropped).
#[derive(Clone)]
pub struct LiveSender {
    tx: SyncSender<Vec<f32>>,
}

impl LiveSender {
    /// Push a block of interleaved stereo samples; waits while the engine
    /// is behind. `false`: the engine side is gone (stopped).
    pub fn send(&self, block: Vec<f32>) -> bool {
        self.tx.send(block).is_ok()
    }

    /// Like [`LiveSender::send`], but gives up after `timeout` and hands
    /// the block back, so the feeder can look at a stop flag meanwhile.
    pub fn send_timeout(&self, mut block: Vec<f32>, timeout: Duration) -> Result<(), LiveSendError> {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            match self.tx.try_send(block) {
                Ok(()) => return Ok(()),
                Err(TrySendError::Disconnected(_)) => return Err(LiveSendError::Gone),
                Err(TrySendError::Full(b)) => {
                    if std::time::Instant::now() >= deadline {
                        return Err(LiveSendError::Timeout(b));
                    }
                    block = b;
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        }
    }
}

/// Why [`LiveSender::send_timeout`] did not deliver.
#[derive(Debug, PartialEq)]
pub enum LiveSendError {
    /// Not taken in time: the block, to send again.
    Timeout(Vec<f32>),
    /// The engine side is gone (stopped).
    Gone,
}

/// The engine's end, handed to [`Engine::play_live`](crate::Engine::play_live).
pub struct LiveSource {
    pub(crate) rx: Receiver<Vec<f32>>,
    pub(crate) rate: u32,
}

impl LiveSource {
    /// Sample rate of the source in Hz, as given to [`live_channel`].
    pub fn sample_rate(&self) -> u32 {
        self.rate
    }
}

/// A live channel for stereo audio at `rate` Hz.
pub fn live_channel(rate: u32) -> (LiveSender, LiveSource) {
    let (tx, rx) = sync_channel(DEPTH);
    (LiveSender { tx }, LiveSource { rx, rate })
}

/// Turns raw native-endian `f32` stereo bytes, read in pieces of any size,
/// into whole frames.
#[derive(Default)]
pub struct F32Frames {
    rest: Vec<u8>,
}

impl F32Frames {
    /// The whole frames in `rest + bytes` as samples; a partial frame is
    /// kept for the next call.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<f32> {
        self.rest.extend_from_slice(bytes);
        let whole = self.rest.len() / 8 * 8;
        let out = self.rest[..whole].chunks_exact(4).map(|b| f32::from_ne_bytes([b[0], b[1], b[2], b[3]])).collect();
        self.rest.drain(..whole);
        out
    }

    /// Forget a partial frame (the writer went away mid-frame).
    pub fn reset(&mut self) {
        self.rest.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_from_pieces() {
        let samples: Vec<f32> = (0..10).map(|i| i as f32 * 0.25).collect();
        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_ne_bytes()).collect();
        let mut f = F32Frames::default();
        let mut got = Vec::new();
        for piece in bytes.chunks(3) {
            got.extend(f.push(piece));
        }
        assert_eq!(got, samples);
        // Half a frame stays until the rest comes; reset drops it.
        assert!(f.push(&bytes[..4]).is_empty());
        f.reset();
        assert_eq!(f.push(&bytes[..8]), samples[..2]);
    }

    #[test]
    fn sender_waits_and_notices_the_end() {
        let (tx, rx) = live_channel(48_000);
        for _ in 0..DEPTH {
            assert!(tx.send(vec![0.0; 2]));
        }
        let full = tx.send_timeout(vec![1.0; 2], Duration::from_millis(20));
        assert_eq!(full, Err(LiveSendError::Timeout(vec![1.0; 2])), "full: handed back");
        drop(rx);
        assert!(!tx.send(vec![0.0; 2]));
        assert_eq!(tx.send_timeout(vec![0.0; 2], Duration::from_millis(20)), Err(LiveSendError::Gone));
    }
}
