//! Playback engine: a decoder thread feeds an output thread through a small
//! bounded channel. When a track ends, the decoder asks the [`Provider`] for
//! the next one and continues without a gap. Pause, seek and stop end the
//! session; resuming starts a new one at the remembered position.

use crate::dsp::{Chain, Layout, SharedUpmix};
use crate::live::LiveSource;
use crate::resample::{OUT_RATE, Resampler};
use crate::sink::SinkFactory;
use crate::upmix::UpmixParams;
use prmp_media::OpenOptions;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Frames per message from decoder to output (~85 ms).
const CHUNK_FRAMES: usize = 4096;
/// Messages buffered between the threads (~0.7 s with CHUNK_FRAMES).
const CHANNEL_DEPTH: usize = 8;
/// Give up after this many consecutive unplayable tracks.
const MAX_CONSECUTIVE_ERRORS: usize = 20;

/// A track to play, identified by the caller's queue item ID.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackSpec {
    /// The caller's ID for this queue entry: reported back in [`Event`]s and
    /// passed to [`Provider::next_after`].
    pub item: u64,
    /// The audio file.
    pub path: PathBuf,
    /// Total gain to apply (normalisation, preamp), in dB.
    pub gain_db: f32,
    /// The part of the file that is the track, in samples at the file's
    /// rate (CUE sheet tracks, chapters); `0, None` for the whole file.
    pub seg_start: u64,
    /// End of the segment (exclusive); `None` = to the end of the file.
    pub seg_end: Option<u64>,
}

impl TrackSpec {
    /// A whole file.
    pub fn file(item: u64, path: impl Into<PathBuf>, gain_db: f32) -> Self {
        TrackSpec { item, path: path.into(), gain_db, seg_start: 0, seg_end: None }
    }

    /// True if `next` directly follows this track in the same file.
    fn followed_by(&self, next: &TrackSpec) -> bool {
        self.path == next.path && self.seg_end == Some(next.seg_start)
    }
}

/// Supplies the next track for gapless playback. Called from the decoder
/// thread, shortly (< 1 s) before the current track's audio ends.
pub trait Provider: Send + Sync {
    /// The track to play after `item`, or `None` to end the session once
    /// `item` has been played out. Should answer within a few hundred
    /// milliseconds, or the output runs dry and a gap is heard.
    fn next_after(&self, item: u64) -> Option<TrackSpec>;
}

/// What the engine reports through the [`EventFn`].
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The first sample of `item` (at `start_ms`) is now audible.
    TrackStarted {
        /// The track's [`TrackSpec::item`].
        item: u64,
        /// Where in the track playback started, in ms (0 unless resumed or
        /// sought).
        start_ms: u64,
        /// Length of the track in ms, if known.
        duration_ms: Option<u64>,
    },
    /// The end of the queue was reached and has been played out.
    Finished,
    /// A track could not be played and was skipped.
    TrackError {
        /// The track's [`TrackSpec::item`].
        item: u64,
        /// What went wrong, for the log and the user.
        message: String,
    },
    /// The output device failed; playback has stopped.
    OutputError(String),
}

/// Event callback. Runs on an engine thread: it must not block or call back
/// into the engine (forward the event to a channel instead).
pub type EventFn = Arc<dyn Fn(Event) + Send + Sync>;

/// Sees every block sent to the output (interleaved, before the volume),
/// with its channel count and the time it will be heard. Runs on the output
/// thread: it must return at once.
pub type TapFn = Arc<dyn Fn(&[f32], usize, std::time::Instant) + Send + Sync>;

/// Makes a generated signal: fills the buffer with the frames from the given
/// one on (mono, 48 kHz).
pub type RenderFn = Box<dyn FnMut(u64, &mut [f32]) + Send>;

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

/// The playback engine; see the [module documentation](crate::engine).
///
/// One *session* plays at a time: [`play`](Self::play),
/// [`play_live`](Self::play_live), [`speaker_test`](Self::speaker_test) and
/// [`signal`](Self::signal) each replace the running one, and
/// [`stop`](Self::stop) ends it. A session has a decoder (or generator)
/// thread and an output thread that holds the [`Sink`](crate::Sink) for the
/// session's length. The methods take `&self` and may be called from any
/// thread; those that replace or end a session block until its threads have
/// stopped (normally within 50 ms).
pub struct Engine {
    factory: Arc<dyn SinkFactory>,
    provider: Arc<dyn Provider>,
    events: EventFn,
    layout: Mutex<Layout>,
    upmix: SharedUpmix,
    open: Mutex<Arc<OpenOptions>>,
    /// Software volume (linear gain as `f32` bits), applied at the output.
    volume: Arc<AtomicU32>,
    tap: Mutex<Option<TapFn>>,
    session: Mutex<Option<Session>>,
}

impl Engine {
    /// An idle engine: stereo, default upmix settings, volume 1, no tap.
    /// `factory` opens the output for each session, `provider` supplies the
    /// following tracks, `events` receives the [`Event`]s.
    pub fn new(factory: Arc<dyn SinkFactory>, provider: Arc<dyn Provider>, events: EventFn) -> Self {
        Engine {
            factory,
            provider,
            events,
            layout: Mutex::new(Layout::Stereo),
            upmix: Arc::new(Mutex::new(UpmixParams::default())),
            open: Mutex::new(Arc::new(OpenOptions::default())),
            volume: Arc::new(AtomicU32::new(1f32.to_bits())),
            tap: Mutex::new(None),
            session: Mutex::new(None),
        }
    }

    /// Upmix settings; also applied to a running session, without a gap.
    pub fn set_upmix(&self, p: UpmixParams) {
        *self.upmix.lock().unwrap() = p;
    }

    /// Software volume as a linear gain (1 = unchanged), clamped to 0…1;
    /// takes effect within one output chunk, with a ramp over that chunk.
    pub fn set_volume(&self, gain: f32) {
        self.volume.store(gain.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    /// How files are opened (Audible activation bytes), from the next session.
    pub fn set_open_options(&self, o: OpenOptions) {
        *self.open.lock().unwrap() = Arc::new(o);
    }

    /// Watch the output of sessions started from now on (not speaker tests).
    pub fn set_tap(&self, tap: Option<TapFn>) {
        *self.tap.lock().unwrap() = tap;
    }

    /// Output layout for sessions started from now on.
    pub fn set_layout(&self, layout: Layout) {
        *self.layout.lock().unwrap() = layout;
    }

    /// The layout a session starts with: the one set, or stereo if the
    /// device on the output takes fewer channels (a TV without a 5.1
    /// soundbar announces 2 in its ELD), which it would refuse to open.
    pub fn layout_in_use(&self) -> Layout {
        let layout = *self.layout.lock().unwrap();
        match self.factory.max_channels() {
            Some(n) if n < layout.channels() => {
                tracing::info!("the output device takes {n} channels: stereo instead of {layout:?}");
                Layout::Stereo
            }
            _ => layout,
        }
    }

    /// Start playing `spec` at `start_ms`, replacing any current session.
    pub fn play(&self, spec: TrackSpec, start_ms: u64) {
        let provider = self.provider.clone();
        let open = self.open.lock().unwrap().clone();
        self.session_with("prmp-decode", start_ms, move |chain, tx, stop| {
            decode_thread(spec, start_ms, chain, provider, open, tx, stop)
        });
    }

    /// Play a live source (internet radio) as `item` with `gain_db`,
    /// replacing any current session. It plays until stopped or until the
    /// source's senders are all gone (then [`Event::Finished`]). The item
    /// is reported with [`Event::TrackStarted`] when its first sound is
    /// heard; gaps in the source are filled with silence.
    pub fn play_live(&self, item: u64, source: LiveSource, gain_db: f32) {
        self.session_with("prmp-live", 0, move |chain, tx, stop| live_thread(item, source, gain_db, chain, tx, stop));
    }

    /// A session whose audio `source` makes through the output chain.
    fn session_with(
        &self,
        name: &str,
        start_ms: u64,
        source: impl FnOnce(Chain, SyncSender<Msg>, Arc<AtomicBool>) + Send + 'static,
    ) {
        let mut guard = self.session.lock().unwrap();
        if let Some(s) = guard.take() {
            s.shutdown();
        }
        let stop = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));
        let pos = Arc::new(Mutex::new(Pos { item: None, ms: start_ms }));
        let (tx, rx) = sync_channel::<Msg>(CHANNEL_DEPTH);
        let layout = self.layout_in_use();
        let dec = {
            let stop = stop.clone();
            let chain = Chain::with_upmix(layout, self.upmix.clone());
            std::thread::Builder::new()
                .name(name.into())
                .spawn(move || source(chain, tx, stop))
                .expect("spawn decoder thread")
        };
        let out = {
            let stop = stop.clone();
            let pos = pos.clone();
            let events = self.events.clone();
            let factory = self.factory.clone();
            let finished = finished.clone();
            let volume = self.volume.clone();
            let tap = self.tap.lock().unwrap().clone();
            std::thread::Builder::new()
                .name("prmp-output".into())
                .spawn(move || output_thread(rx, layout.channels(), factory, events, pos, stop, finished, volume, tap))
                .expect("spawn output thread")
        };
        *guard = Some(Session { stop, pos, threads: vec![dec, out], finished });
    }

    /// Speaker test: pink-noise bursts (1.5 s, −20 dBFS; low-passed for the
    /// LFE) on each channel of `channels` in turn, in the current layout.
    /// Replaces any session; ends by itself. No track events are sent.
    pub fn speaker_test(&self, channels: Vec<usize>) {
        let layout = self.layout_in_use();
        let n = layout.channels();
        self.generated("prmp-testtone", n, None, move |tx, stop| test_signal_thread(channels, n, layout, tx, stop));
    }

    /// Play a generated mono signal of `total_frames` (48 kHz) on the front
    /// left and right, e.g. clicks to test the lights against.
    /// `render(first, out)` fills `out` with the frames from `first` on.
    /// `tap` sees what is played, like the playback tap.
    pub fn signal(&self, total_frames: u64, mut render: RenderFn, tap: Option<TapFn>) {
        let n = self.layout_in_use().channels();
        self.generated("prmp-signal", n, tap, move |tx, stop| {
            let mut done = 0u64;
            let mut mono = vec![0f32; CHUNK_FRAMES];
            while done < total_frames {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                let frames = (CHUNK_FRAMES as u64).min(total_frames - done) as usize;
                let mono = &mut mono[..frames];
                mono.fill(0.0);
                render(done, mono);
                let mut buf = vec![0f32; frames * n];
                for (f, x) in mono.iter().enumerate() {
                    for c in 0..n.min(2) {
                        buf[f * n + c] = *x;
                    }
                }
                done += frames as u64;
                if tx.send(Msg::Audio(buf)).is_err() {
                    return;
                }
            }
            let _ = tx.send(Msg::End);
        });
    }

    /// A session that plays what `source` makes (on its own thread).
    fn generated(
        &self,
        name: &str,
        n: usize,
        tap: Option<TapFn>,
        source: impl FnOnce(SyncSender<Msg>, Arc<AtomicBool>) + Send + 'static,
    ) {
        let mut guard = self.session.lock().unwrap();
        if let Some(s) = guard.take() {
            s.shutdown();
        }
        let stop = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));
        let pos = Arc::new(Mutex::new(Pos::default()));
        let (tx, rx) = sync_channel::<Msg>(CHANNEL_DEPTH);
        let source = {
            let stop = stop.clone();
            std::thread::Builder::new().name(name.into()).spawn(move || source(tx, stop)).expect("spawn test thread")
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
            let volume = self.volume.clone();
            std::thread::Builder::new()
                .name("prmp-output".into())
                .spawn(move || output_thread(rx, n, factory, events, pos, stop, finished, volume, tap))
                .expect("spawn output thread")
        };
        *guard = Some(Session { stop, pos, threads: vec![source, out], finished });
    }

    /// Stop playback at once (buffered audio is dropped); returns the item
    /// that was audible and its position in ms, `None` if none was yet.
    pub fn stop(&self) -> Option<(u64, u64)> {
        let s = self.session.lock().unwrap().take()?;
        let p = s.shutdown();
        p.item.map(|i| (i, p.ms))
    }

    /// Currently audible item and position in ms; `None` without a session
    /// or before its first sound. Updated about every 50 ms.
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

/// Converts decoded audio to 48 kHz and runs the output chain; keeps the
/// resampler across tracks of the same rate so they join without a click.
struct Feed {
    chain: Chain,
    rs: Option<Resampler>,
    rate: u32,
    tmp: Vec<f32>,
}

impl Feed {
    /// Switch to `rate`, flushing the previous resampler if it changes.
    fn set_rate(&mut self, rate: u32, tx: &SyncSender<Msg>) -> bool {
        if rate == self.rate {
            return true;
        }
        let mut tail = Vec::new();
        if let Some(rs) = &mut self.rs {
            rs.flush(&mut tail);
        }
        self.rate = rate;
        self.rs = Resampler::new(rate);
        tail.is_empty() || self.send(&tail, tx)
    }

    /// Resample (if needed) and process `stereo`, then send it.
    fn push(&mut self, stereo: &[f32], tx: &SyncSender<Msg>) -> bool {
        match &mut self.rs {
            Some(rs) => {
                let mut tmp = std::mem::take(&mut self.tmp);
                tmp.clear();
                rs.process(stereo, &mut tmp);
                let ok = self.send(&tmp, tx);
                self.tmp = tmp;
                ok
            }
            None => self.send(stereo, tx),
        }
    }

    fn send(&mut self, stereo48: &[f32], tx: &SyncSender<Msg>) -> bool {
        if stereo48.is_empty() {
            return true;
        }
        let mut out = Vec::with_capacity(stereo48.len() / 2 * self.chain.layout.channels());
        self.chain.process(stereo48, &mut out);
        tx.send(Msg::Audio(out)).is_ok()
    }

    /// End of the stream: drain the resampler and the chain.
    fn finish(&mut self, tx: &SyncSender<Msg>) -> bool {
        let mut tail = Vec::new();
        if let Some(rs) = &mut self.rs {
            rs.flush(&mut tail);
        }
        if !self.send(&tail, tx) {
            return false;
        }
        let mut tail = Vec::new();
        self.chain.flush(&mut tail);
        tail.is_empty() || tx.send(Msg::Audio(tail)).is_ok()
    }
}

fn decode_thread(
    first: TrackSpec,
    start_ms: u64,
    chain: Chain,
    provider: Arc<dyn Provider>,
    open: Arc<OpenOptions>,
    tx: SyncSender<Msg>,
    stop: Arc<AtomicBool>,
) {
    let mut feed = Feed { chain, rs: None, rate: 48_000, tmp: Vec::new() };
    let mut spec = first;
    let mut start = start_ms;
    let mut errors = 0usize;
    let mut stereo = Vec::with_capacity(CHUNK_FRAMES * 2 + 8192 * 2);
    // A decoder that may continue into the next track of the same file.
    let mut carry: Option<Box<dyn prmp_media::Decoder>> = None;
    loop {
        let opened = match carry.take() {
            Some(d) => Ok(d),
            None => prmp_media::open(&spec.path, &open, spec.seg_start, spec.seg_end, start),
        };
        match opened {
            Ok(mut dec) => {
                feed.chain.set_gain_db(spec.gain_db);
                if !feed.set_rate(dec.sample_rate(), &tx) {
                    return;
                }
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
                    if !feed.push(&stereo, &tx) {
                        return;
                    }
                    if !more {
                        break;
                    }
                }
                errors = if ok { 0 } else { errors + 1 };
                if ok {
                    carry = Some(dec);
                }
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
            Some(next) => {
                // The next track continues the same file: keep decoding.
                let cont = spec.followed_by(&next);
                if !(cont && carry.as_mut().is_some_and(|d| d.continue_to(next.seg_end))) {
                    carry = None;
                }
                spec = next;
            }
            None => {
                if feed.finish(&tx) {
                    let _ = tx.send(Msg::End);
                }
                return;
            }
        }
    }
}

/// A live source with nothing coming for this long: silence is played
/// (the output device should not run dry; the HDMI audio of a Pi handles
/// that badly).
const LIVE_GAP: Duration = Duration::from_millis(400);
/// Silence is played in steps this long while nothing comes.
const LIVE_STEP: Duration = Duration::from_millis(20);
/// Blocks of a live source are joined to at least this many frames.
const LIVE_MIN_FRAMES: usize = 2048;

fn live_thread(item: u64, source: LiveSource, gain_db: f32, chain: Chain, tx: SyncSender<Msg>, stop: Arc<AtomicBool>) {
    let mut feed = Feed { chain, rs: None, rate: 48_000, tmp: Vec::new() };
    feed.chain.set_gain_db(gain_db);
    if !feed.set_rate(source.rate, &tx) {
        return;
    }
    let rx = &source.rx;
    // The first sound: only then is the item playing.
    let mut block = loop {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(b) => break b,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => {
                let _ = tx.send(Msg::End);
                return;
            }
        }
    };
    if tx.send(Msg::Track { item, start_ms: 0, duration_ms: None }).is_err() {
        return;
    }
    let mut last = Instant::now();
    let silence = vec![0f32; 2 * (source.rate.max(1) as u128 * LIVE_STEP.as_millis() / 1000) as usize];
    loop {
        // Join what has arrived meanwhile.
        while block.len() < LIVE_MIN_FRAMES * 2 {
            match rx.try_recv() {
                Ok(b) => block.extend_from_slice(&b),
                Err(_) => break,
            }
        }
        if !block.is_empty() {
            last = Instant::now();
            if !feed.push(&block, &tx) {
                return;
            }
        }
        if stop.load(Ordering::Relaxed) {
            return;
        }
        block = match rx.recv_timeout(LIVE_STEP) {
            Ok(b) => b,
            Err(RecvTimeoutError::Timeout) => {
                if last.elapsed() >= LIVE_GAP && !feed.push(&silence, &tx) {
                    return;
                }
                Vec::new()
            }
            Err(RecvTimeoutError::Disconnected) => {
                if feed.finish(&tx) {
                    let _ = tx.send(Msg::End);
                }
                return;
            }
        };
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

/// Length of each burst of the speaker test, in frames (1.5 s).
pub const TEST_BURST: usize = 48_000 * 3 / 2;
/// Silence after each burst of the speaker test, in frames (0.3 s).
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

/// Scale `buf` by the volume, ramping from `*cur` to `target` over the chunk.
fn apply_volume(buf: &mut [f32], channels: usize, cur: &mut f32, target: f32) {
    if *cur == 1.0 && target == 1.0 {
        return;
    }
    let frames = (buf.len() / channels.max(1)).max(1);
    let step = (target - *cur) / frames as f32;
    for f in buf.chunks_mut(channels.max(1)) {
        *cur += step;
        for s in f {
            *s *= *cur;
        }
    }
    *cur = target;
}

#[allow(clippy::too_many_arguments)]
fn output_thread(
    rx: Receiver<Msg>,
    channels: usize,
    factory: Arc<dyn SinkFactory>,
    events: EventFn,
    pos: Arc<Mutex<Pos>>,
    stop: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
    volume: Arc<AtomicU32>,
    tap: Option<TapFn>,
) {
    let mut gain = f32::from_bits(volume.load(Ordering::Relaxed));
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
            Msg::Audio(mut buf) => {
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
                if let Some(tap) = &tap {
                    let ahead = Duration::from_secs_f64(s.delay() as f64 / OUT_RATE as f64);
                    tap(&buf, channels, std::time::Instant::now() + ahead);
                }
                apply_volume(&mut buf, channels, &mut gain, f32::from_bits(volume.load(Ordering::Relaxed)));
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
