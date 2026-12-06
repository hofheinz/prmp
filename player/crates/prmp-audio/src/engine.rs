//! Playback engine: a decoder thread feeds an output thread through a small
//! bounded channel. When a track ends, the decoder asks the [`Provider`] for
//! the next one and continues without a gap. Pause, seek and stop end the
//! session; resuming starts a new one at the remembered position.

use crate::decode::TrackDecoder;
use crate::dsp::{Chain, Layout, SharedUpmix};
use crate::sink::SinkFactory;
use crate::upmix::UpmixParams;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// Frames per message from decoder to output (~85 ms).
const CHUNK_FRAMES: usize = 4096;
/// Messages buffered between the threads (~0.7 s with CHUNK_FRAMES).
const CHANNEL_DEPTH: usize = 8;
/// Give up after this many consecutive unplayable tracks.
const MAX_CONSECUTIVE_ERRORS: usize = 20;

/// A track to play, identified by the caller's queue item ID.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackSpec {
    pub item: u64,
    pub path: PathBuf,
    /// Total gain to apply (normalisation, preamp), in dB.
    pub gain_db: f32,
}

/// Supplies the next track for gapless playback. Called from the decoder
/// thread, shortly (< 1 s) before the current track's audio ends.
pub trait Provider: Send + Sync {
    fn next_after(&self, item: u64) -> Option<TrackSpec>;
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The first sample of `item` (at `start_ms`) is now audible.
    TrackStarted { item: u64, start_ms: u64, duration_ms: Option<u64> },
    /// The end of the queue was reached and has been played out.
    Finished,
    /// A track could not be played and was skipped.
    TrackError { item: u64, message: String },
    /// The output device failed; playback has stopped.
    OutputError(String),
}

/// Event callback. Runs on an engine thread: it must not block or call back
/// into the engine (forward the event to a channel instead).
pub type EventFn = Arc<dyn Fn(Event) + Send + Sync>;

enum Msg {
    Track { item: u64, start_ms: u64, duration_ms: Option<u64> },
    Audio(Vec<f32>),
    Error { item: u64, message: String },
    End,
}

#[derive(Debug, Clone, Copy, Default)]
struct Pos {
    item: Option<u64>,
    ms: u64,
}

struct Session {
    stop: Arc<AtomicBool>,
    pos: Arc<Mutex<Pos>>,
    threads: Vec<JoinHandle<()>>,
    finished: Arc<AtomicBool>,
}

impl Session {
    fn shutdown(self) -> Pos {
        self.stop.store(true, Ordering::SeqCst);
        for t in self.threads {
            let _ = t.join();
        }
        *self.pos.lock().unwrap()
    }
}

pub struct Engine {
    factory: Arc<dyn SinkFactory>,
    provider: Arc<dyn Provider>,
    events: EventFn,
    layout: Mutex<Layout>,
    upmix: SharedUpmix,
    session: Mutex<Option<Session>>,
}

impl Engine {
    pub fn new(factory: Arc<dyn SinkFactory>, provider: Arc<dyn Provider>, events: EventFn) -> Self {
        Engine {
            factory,
            provider,
            events,
            layout: Mutex::new(Layout::Stereo),
            upmix: Arc::new(Mutex::new(UpmixParams::default())),
            session: Mutex::new(None),
        }
    }

    /// Upmix settings; also applied to a running session, without a gap.
    pub fn set_upmix(&self, p: UpmixParams) {
        *self.upmix.lock().unwrap() = p;
    }

    /// Output layout for sessions started from now on.
    pub fn set_layout(&self, layout: Layout) {
        *self.layout.lock().unwrap() = layout;
    }

    /// Start playing `spec` at `start_ms`, replacing any current session.
    pub fn play(&self, spec: TrackSpec, start_ms: u64) {
        let mut guard = self.session.lock().unwrap();
        if let Some(s) = guard.take() {
            s.shutdown();
        }
        let stop = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));
        let pos = Arc::new(Mutex::new(Pos { item: None, ms: start_ms }));
        let (tx, rx) = sync_channel::<Msg>(CHANNEL_DEPTH);
        let layout = *self.layout.lock().unwrap();
        let dec = {
            let stop = stop.clone();
            let provider = self.provider.clone();
            let chain = Chain::with_upmix(layout, self.upmix.clone());
            std::thread::Builder::new()
                .name("prmp-decode".into())
                .spawn(move || decode_thread(spec, start_ms, chain, provider, tx, stop))
                .expect("spawn decoder thread")
        };
        let out = {
            let stop = stop.clone();
            let pos = pos.clone();
            let events = self.events.clone();
            let factory = self.factory.clone();
            let finished = finished.clone();
            std::thread::Builder::new()
                .name("prmp-output".into())
                .spawn(move || output_thread(rx, layout.channels(), factory, events, pos, stop, finished))
                .expect("spawn output thread")
        };
        *guard = Some(Session { stop, pos, threads: vec![dec, out], finished });
    }

    /// Speaker test: pink-noise bursts (1.5 s, −20 dBFS; low-passed for the
    /// LFE) on each channel of `channels` in turn, in the current layout.
    /// Replaces any session; ends by itself. No track events are sent.
    pub fn speaker_test(&self, channels: Vec<usize>) {
        let mut guard = self.session.lock().unwrap();
        if let Some(s) = guard.take() {
            s.shutdown();
        }
        let layout = *self.layout.lock().unwrap();
        let n = layout.channels();
        let stop = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));
        let pos = Arc::new(Mutex::new(Pos::default()));
        let (tx, rx) = sync_channel::<Msg>(CHANNEL_DEPTH);
        let source = {
            let stop = stop.clone();
            std::thread::Builder::new()
                .name("prmp-testtone".into())
                .spawn(move || test_signal_thread(channels, n, layout, tx, stop))
                .expect("spawn test thread")
        };
        // Only output errors matter here; a finished test is no queue event.
        let events = self.events.clone();
        let events: EventFn = Arc::new(move |e| {
            if let Event::OutputError(_) = e {
                events(e)
            }
        });
        let out = {
            let stop = stop.clone();
            let pos = pos.clone();
            let factory = self.factory.clone();
            let finished = finished.clone();
            std::thread::Builder::new()
                .name("prmp-output".into())
                .spawn(move || output_thread(rx, n, factory, events, pos, stop, finished))
                .expect("spawn output thread")
        };
        *guard = Some(Session { stop, pos, threads: vec![source, out], finished });
    }

    /// Stop playback; returns the item and position that was playing.
    pub fn stop(&self) -> Option<(u64, u64)> {
        let s = self.session.lock().unwrap().take()?;
        let p = s.shutdown();
        p.item.map(|i| (i, p.ms))
    }

    /// Currently audible item and position in ms.
    pub fn position(&self) -> Option<(u64, u64)> {
        let g = self.session.lock().unwrap();
        let s = g.as_ref()?;
        let p = *s.pos.lock().unwrap();
        p.item.map(|i| (i, p.ms))
    }

    /// True while a session is running (not finished, stopped or failed).
    pub fn is_active(&self) -> bool {
        let g = self.session.lock().unwrap();
        g.as_ref().is_some_and(|s| !s.finished.load(Ordering::SeqCst))
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        if let Some(s) = self.session.get_mut().unwrap().take() {
            s.shutdown();
        }
    }
}

fn decode_thread(
    first: TrackSpec,
    start_ms: u64,
    mut chain: Chain,
    provider: Arc<dyn Provider>,
    tx: SyncSender<Msg>,
    stop: Arc<AtomicBool>,
) {
    let layout = chain.layout;
    let mut spec = first;
    let mut start = start_ms;
    let mut errors = 0usize;
    let mut stereo = Vec::with_capacity(CHUNK_FRAMES * 2 + 5760 * 2);
    loop {
        match TrackDecoder::open(&spec.path, start) {
            Ok(mut dec) => {
                chain.set_gain_db(spec.gain_db);
                if tx.send(Msg::Track { item: spec.item, start_ms: start, duration_ms: dec.duration_ms() }).is_err() {
                    return;
                }
                let mut ok = true;
                loop {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    stereo.clear();
                    let mut more = true;
                    while more && stereo.len() < CHUNK_FRAMES * 2 {
                        match dec.next_chunk(&mut stereo) {
                            Ok(m) => more = m,
                            Err(e) => {
                                let _ = tx.send(Msg::Error { item: spec.item, message: e.to_string() });
                                more = false;
                                ok = false;
                            }
                        }
                    }
                    if !stereo.is_empty() {
                        let mut out = Vec::with_capacity(stereo.len() / 2 * layout.channels());
                        chain.process(&stereo, &mut out);
                        if tx.send(Msg::Audio(out)).is_err() {
                            return;
                        }
                    }
                    if !more {
                        break;
                    }
                }
                errors = if ok { 0 } else { errors + 1 };
            }
            Err(e) => {
                errors += 1;
                if tx.send(Msg::Error { item: spec.item, message: e.to_string() }).is_err() {
                    return;
                }
            }
        }
        let next = if errors >= MAX_CONSECUTIVE_ERRORS { None } else { provider.next_after(spec.item) };
        start = 0;
        match next {
            Some(next) => spec = next,
            None => {
                let mut tail = Vec::new();
                chain.flush(&mut tail);
                if !tail.is_empty() && tx.send(Msg::Audio(tail)).is_err() {
                    return;
                }
                let _ = tx.send(Msg::End);
                return;
            }
        }
    }
}

/// Pink noise (Paul Kellet's economy filter over white noise).
struct Pink {
    seed: u64,
    b: [f32; 3],
}

impl Pink {
    fn next(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let white = ((self.seed >> 40) as f32 / (1u64 << 23) as f32) - 1.0;
        self.b[0] = 0.99765 * self.b[0] + white * 0.0990460;
        self.b[1] = 0.96300 * self.b[1] + white * 0.2965164;
        self.b[2] = 0.57000 * self.b[2] + white * 1.0526913;
        (self.b[0] + self.b[1] + self.b[2] + white * 0.1848) * 0.25
    }
}

/// Burst and gap lengths of the speaker test, in frames.
pub const TEST_BURST: usize = 48_000 * 3 / 2;
pub const TEST_GAP: usize = 48_000 * 3 / 10;

fn test_signal_thread(channels: Vec<usize>, n: usize, layout: Layout, tx: SyncSender<Msg>, stop: Arc<AtomicBool>) {
    let mut pink = Pink { seed: 0x5eed, b: [0.0; 3] };
    let level = 0.1 * 2.0; // ≈ −20 dBFS RMS for this pink noise
    let lfe = if layout == Layout::Surround51 { Some(2) } else { None };
    // Two one-pole low-passes at ~120 Hz for the LFE.
    let k = 1.0 - (-2.0 * std::f32::consts::PI * 120.0 / 48_000.0).exp();
    let (mut lp1, mut lp2) = (0f32, 0f32);
    for &ch in channels.iter().filter(|&&c| c < n) {
        let total = TEST_BURST + TEST_GAP;
        let mut done = 0;
        while done < total {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            let frames = CHUNK_FRAMES.min(total - done);
            let mut buf = vec![0f32; frames * n];
            for f in 0..frames {
                let i = done + f;
                if i >= TEST_BURST {
                    continue;
                }
                // 10 ms fades against clicks.
                let fade = (i.min(TEST_BURST - i) as f32 / 480.0).min(1.0);
                let mut x = pink.next() * level * fade;
                if Some(ch) == lfe {
                    lp1 += k * (x * 2.0 - lp1);
                    lp2 += k * (lp1 - lp2);
                    x = lp2;
                }
                buf[f * n + ch] = x;
            }
            done += frames;
            if tx.send(Msg::Audio(buf)).is_err() {
                return;
            }
        }
    }
    let _ = tx.send(Msg::End);
}

struct Marker {
    frame_at: u64,
    item: u64,
    start_ms: u64,
    duration_ms: Option<u64>,
}

fn output_thread(
    rx: Receiver<Msg>,
    channels: usize,
    factory: Arc<dyn SinkFactory>,
    events: EventFn,
    pos: Arc<Mutex<Pos>>,
    stop: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
) {
    let mut sink = None;
    let mut written: u64 = 0;
    let mut markers: VecDeque<Marker> = VecDeque::new();
    let mut current: Option<Marker> = None;
    let update = |sink: &Option<Box<dyn crate::Sink>>,
                  written: u64,
                  markers: &mut VecDeque<Marker>,
                  current: &mut Option<Marker>,
                  all: bool| {
        let delay = if all { 0 } else { sink.as_ref().map(|s| s.delay()).unwrap_or(0) };
        let played = written.saturating_sub(delay);
        while markers.front().is_some_and(|m| m.frame_at <= played) {
            let m = markers.pop_front().unwrap();
            events(Event::TrackStarted { item: m.item, start_ms: m.start_ms, duration_ms: m.duration_ms });
            *current = Some(m);
        }
        if let Some(c) = current {
            let ms = c.start_ms + (played - c.frame_at) / 48;
            *pos.lock().unwrap() = Pos { item: Some(c.item), ms };
        }
    };
    loop {
        if stop.load(Ordering::SeqCst) {
            if let Some(s) = sink.as_mut() {
                let s: &mut Box<dyn crate::Sink> = s;
                s.abort();
            }
            return;
        }
        let msg = match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(m) => m,
            Err(RecvTimeoutError::Timeout) => {
                update(&sink, written, &mut markers, &mut current, false);
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        match msg {
            Msg::Track { item, start_ms, duration_ms } => {
                markers.push_back(Marker { frame_at: written, item, start_ms, duration_ms });
            }
            Msg::Audio(buf) => {
                if sink.is_none() {
                    match factory.open(channels) {
                        Ok(s) => sink = Some(s),
                        Err(e) => {
                            events(Event::OutputError(e.to_string()));
                            finished.store(true, Ordering::SeqCst);
                            return;
                        }
                    }
                }
                let s = sink.as_mut().unwrap();
                if let Err(e) = s.write(&buf) {
                    s.abort();
                    events(Event::OutputError(e.to_string()));
                    finished.store(true, Ordering::SeqCst);
                    return;
                }
                written += (buf.len() / channels) as u64;
            }
            Msg::Error { item, message } => events(Event::TrackError { item, message }),
            Msg::End => {
                if let Some(s) = sink.as_mut() {
                    s.drain();
                }
                update(&sink, written, &mut markers, &mut current, true);
                finished.store(true, Ordering::SeqCst);
                events(Event::Finished);
                return;
            }
        }
        update(&sink, written, &mut markers, &mut current, false);
    }
}
