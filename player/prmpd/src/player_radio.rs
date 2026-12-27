//! Internet radio in the player: mpv receives the stream (HTTP, HLS,
//! playlists, ICY titles) and decodes it into a pipe; the music engine
//! plays what comes out of the pipe as a live source, so upmix, volume and
//! the lights work as for music. Radio replaces whatever plays (music
//! pauses, a video ends); next and previous step through the favourites.
//!
//! A stream that drops is opened again a few times, with growing pauses;
//! after that the status shows the error.

use super::*;
use crate::net::short_url;
use crate::radio::{Radio, Station};
use crate::video::mpv::{Mpv, Spec, Target};
use prmp_audio::{F32Frames, LiveSendError, LiveSender};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// The engine's item id for the radio (queue items count from 1).
pub const RADIO_ITEM: u64 = u64::MAX;
/// Openings of a stream in a row that may fail before giving up.
const MAX_ATTEMPTS: usize = 5;
/// Pauses before opening the stream again (by attempt).
const BACKOFF_S: [u64; MAX_ATTEMPTS] = [1, 2, 4, 8, 15];
/// A run that played this long counts as working: the attempts start over.
const GOOD_RUN: Duration = Duration::from_secs(60);
/// No sound this long after starting mpv: this attempt failed.
const START_TIMEOUT: Duration = Duration::from_secs(30);
/// The pipe's size (bytes): 16 KiB is 43 ms of 48 kHz stereo float.
const PIPE_SIZE: i32 = 16 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RState {
    /// mpv runs (loading until the first sound is heard).
    Running,
    /// The stream dropped; it is opened again, and sends nothing yet.
    Reconnecting,
    Paused,
    /// Given up; see `error`.
    Error,
}

struct Inner {
    station: Station,
    state: RState,
    error: Option<String>,
    mpv: Option<Arc<Mpv>>,
    /// The engine has played the first sound.
    heard: bool,
}

/// One station playing (or paused, or failed): from starting it until
/// something else plays or it is stopped.
pub struct RadioSession {
    inner: Mutex<Inner>,
    /// Ends the session's task and its pipe readers.
    stop: Arc<AtomicBool>,
    id: u64,
}

impl RadioSession {
    fn new(station: Station, state: RState) -> Arc<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Arc::new(RadioSession {
            inner: Mutex::new(Inner { station, state, error: None, mpv: None, heard: false }),
            stop: Arc::default(),
            id: NEXT.fetch_add(1, Ordering::Relaxed),
        })
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    pub fn station(&self) -> Station {
        self.inner.lock().unwrap().station.clone()
    }
}

/// What to play.
#[derive(Debug, Clone)]
pub enum RadioPick {
    Station(Box<Station>),
    /// A favourite by id.
    Favorite(i64),
    /// The favourite `n` places on from the one playing (or the first/last).
    Step(i32),
    /// The favourite numbered so in the list (from 1).
    Number(u32),
    /// The station played last.
    Last,
}

impl Player {
    pub fn radio(&self) -> Option<&Arc<Radio>> {
        self.radio.as_ref()
    }

    pub fn radio_session(&self) -> Option<Arc<RadioSession>> {
        self.radio_now.lock().unwrap().clone()
    }

    /// A station is playing or about to (not paused or failed).
    pub fn radio_active(&self) -> bool {
        self.radio_session()
            .is_some_and(|s| matches!(s.inner.lock().unwrap().state, RState::Running | RState::Reconnecting))
    }

    fn radio_store(&self) -> Result<&Arc<Radio>, PlayerError> {
        self.radio.as_ref().ok_or_else(|| PlayerError::BadRequest("internet radio is not enabled".into()))
    }

    fn radio_pick(&self, pick: RadioPick) -> Result<Station, PlayerError> {
        let r = self.radio_store()?;
        let db = |e: rusqlite::Error| PlayerError::Radio(e.to_string());
        let current = self.radio_session().and_then(|s| s.station().fav_id);
        let found = match pick {
            RadioPick::Station(s) => {
                let s = (*s)
                    .clean()
                    .ok_or_else(|| PlayerError::BadRequest("an http(s) stream address is needed".into()))?;
                // A favourite plays as such (its name, its logo).
                Some(r.store.find(&s.url, s.uuid.as_deref()).map_err(db)?.unwrap_or(s))
            }
            RadioPick::Favorite(id) => r.store.favorite(id).map_err(db)?,
            RadioPick::Step(d) => r.store.step(current, d).map_err(db)?,
            RadioPick::Number(n) => r
                .store
                .favorites()
                .map_err(db)?
                .into_iter()
                .nth((n as usize).checked_sub(1).ok_or(PlayerError::NoSuchItem)?),
            RadioPick::Last => match self.radio_session() {
                Some(s) => Some(s.station()),
                None => r.store.recent().map_err(db)?.into_iter().next().map(|s| Station { played: None, ..s }),
            },
        };
        found.ok_or(PlayerError::NoSuchItem)
    }

    /// Play a station.
    pub async fn radio_play(self: &Arc<Self>, pick: RadioPick, force: bool) -> Result<(), PlayerError> {
        let _op = self.op.lock().await;
        self.radio_play_locked(pick, force).await
    }

    pub(super) async fn radio_play_locked(self: &Arc<Self>, pick: RadioPick, force: bool) -> Result<(), PlayerError> {
        let station = self.radio_pick(pick)?;
        let radio = self.radio_store()?.clone();
        // The same station again: nothing to do (or resume it).
        if let Some(s) = self.radio_session() {
            let same = s.station().url == station.url;
            if same && self.radio_active() {
                return Ok(());
            }
        }
        if !self.on_screen() {
            self.prepare_tv(force).await?;
        }
        // A video ends; the display shows black again (radio is sound only).
        if let Some(v) = self.videos.clone()
            && self.video_end(&v).await
        {
            self.display.acquire();
            self.after_video();
        }
        // A web page ends.
        if self.web_end().await {
            self.display.acquire();
            self.after_video();
        }
        // Another station: end it (without stopping the engine, which the
        // new one takes over).
        self.radio_end(false).await;
        if self.state.lock().unwrap().status == Status::Playing {
            self.halt(Status::Paused);
            self.save();
        }
        // The lights follow the radio like music.
        if let Some(l) = &self.lights {
            l.suspend(false);
        }
        let session = RadioSession::new(station.clone(), RState::Running);
        let (tx, source) = prmp_audio::live_channel(48_000);
        // Streams carry no loudness tags: treated like untagged files.
        blocking(|| self.engine.play_live(RADIO_ITEM, source, self.cfg.audio.untagged_gain_db));
        *self.radio_now.lock().unwrap() = Some(session.clone());
        self.power.playback_started();
        tracing::info!("radio: \"{}\" ({})", station.name, short_url(&station.url));
        // Recently played; the directory counts the click (as it asks).
        {
            let (r, s) = (radio.clone(), station.clone());
            let p = self.clone();
            tokio::task::spawn_blocking(move || {
                if let Err(e) = r.store.played(&s) {
                    tracing::warn!("radio: recent list: {e}");
                }
                p.emit(json!({"type": "radio", "what": "recent"}));
                if let Some(uuid) = &s.uuid {
                    r.directory.count_click(uuid);
                }
            });
        }
        tokio::spawn(self.clone().radio_run(session, tx));
        self.emit_status();
        Ok(())
    }

    /// End the radio session, if there is one: its mpv quits. `stop_engine`:
    /// also stop the engine (not when something else takes it over at
    /// once). Returns whether a station was playing.
    pub(super) async fn radio_end(&self, stop_engine: bool) -> bool {
        let Some(s) = self.radio_now.lock().unwrap().take() else { return false };
        s.stop.store(true, Ordering::SeqCst);
        let (mpv, was) = {
            let mut i = s.inner.lock().unwrap();
            (i.mpv.take(), matches!(i.state, RState::Running | RState::Reconnecting))
        };
        if was && stop_engine {
            blocking(|| self.engine.stop());
        }
        if let Some(m) = mpv {
            m.quit().await;
        }
        was
    }

    /// Stop the radio (with `op` held): back to music mode, nothing playing.
    pub(super) async fn radio_stop_locked(&self) {
        if self.radio_session().is_none() {
            return;
        }
        if self.radio_end(true).await {
            self.power.playback_idle();
        }
        tracing::info!("radio: stopped");
        self.emit_status();
    }

    /// Stop the radio (only), for `by`.
    pub async fn radio_stop(&self, by: &str) {
        let _op = self.op.lock().await;
        if let Some(r) = self.radio_session() {
            tracing::info!("stopped by {by}: the radio \"{}\"", r.station().name);
        }
        self.radio_stop_locked().await;
    }

    /// Pause: the stream stops (a live stream cannot wait); play resumes it.
    pub(super) async fn radio_pause_locked(&self) {
        let Some(s) = self.radio_session() else { return };
        if !self.radio_active() {
            return;
        }
        s.stop.store(true, Ordering::SeqCst);
        let mpv = {
            let mut i = s.inner.lock().unwrap();
            i.state = RState::Paused;
            i.heard = false;
            i.mpv.take()
        };
        blocking(|| self.engine.stop());
        if let Some(m) = mpv {
            m.quit().await;
        }
        self.power.playback_idle();
        // A new session for the same station, paused, so the old task ends.
        let paused = RadioSession::new(s.station(), RState::Paused);
        *self.radio_now.lock().unwrap() = Some(paused);
        self.emit_status();
    }

    /// Play again after a pause or an error.
    pub(super) async fn radio_resume_locked(self: &Arc<Self>, force: bool) -> Result<(), PlayerError> {
        let Some(s) = self.radio_session() else { return Ok(()) };
        let station = s.station();
        self.radio_now.lock().unwrap().take();
        self.radio_play_locked(RadioPick::Station(Box::new(station)), force).await
    }

    /// The radio's transport commands (`op` held): `Some` if the radio
    /// handled it.
    pub(super) async fn radio_next_locked(self: &Arc<Self>, step: i32) -> Option<Result<(), PlayerError>> {
        self.radio_session()?;
        Some(self.radio_play_locked(RadioPick::Step(step), true).await)
    }

    /// Something else is about to play (music, a video): the radio ends
    /// (the caller takes the engine or stops it). Called with `op` held.
    pub(super) async fn radio_yield(&self) {
        if self.radio_session().is_some() {
            self.radio_end(true).await;
        }
    }

    /// At shutdown: end mpv.
    pub async fn radio_shutdown(&self) {
        self.radio_end(true).await;
    }

    /// The favourites changed: the playing station shows its new name,
    /// logo and favourite state.
    pub fn radio_refresh(&self) {
        let (Some(s), Some(r)) = (self.radio_session(), self.radio.as_ref()) else { return };
        let cur = s.station();
        let found = r.store.find(&cur.url, cur.uuid.as_deref()).ok().flatten();
        let updated = match found {
            Some(f) => Station { played: None, ..f },
            None => Station { fav_id: None, has_logo: false, ..cur.clone() },
        };
        if updated != cur {
            s.inner.lock().unwrap().station = updated;
            self.emit_status();
        }
    }

    /// The engine played the radio's first sound.
    pub(super) fn radio_heard(&self) {
        if let Some(s) = self.radio_session() {
            let mut i = s.inner.lock().unwrap();
            if i.state == RState::Running {
                i.heard = true;
            }
        }
    }

    /// The engine cannot play (the output device failed): the radio stops
    /// with the error.
    pub(super) async fn radio_output_failed(&self, message: &str) {
        let Some(s) = self.radio_session() else { return };
        s.stop.store(true, Ordering::SeqCst);
        let mpv = {
            let mut i = s.inner.lock().unwrap();
            i.state = RState::Error;
            i.error = Some(message.to_string());
            i.mpv.take()
        };
        if let Some(m) = mpv {
            m.quit().await;
        }
        self.power.playback_idle();
    }

    /// The mpv command line for one opening of the stream.
    fn radio_spec(&self, url: &str, pipe: &Path) -> Spec {
        let cache = self.cfg.state.cache_dir.join("mpv");
        let _ = std::fs::create_dir_all(&cache);
        let cache = cache.display().to_string();
        Spec {
            program: self.cfg.mpv.program.clone(),
            args: radio_args(pipe),
            socket: self.cfg.state.dir.join("radio-mpv.sock"),
            target: Target::Stream(url.to_string()),
            start_ms: 0,
            volume: None,
            env: ["HOME", "XDG_CACHE_HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME"]
                .iter()
                .map(|k| (k.to_string(), cache.clone()))
                .collect(),
            window: false,
            forced_subs: None,
            accessible_audio: None,
            picture: None,
            black_bars: false,
        }
    }

    /// One session: open the stream, follow it, open it again when it
    /// drops, until stopped or given up.
    async fn radio_run(self: Arc<Self>, s: Arc<RadioSession>, tx: LiveSender) {
        let dir = self.cfg.state.cache_dir.join("radio");
        let _ = std::fs::create_dir_all(&dir);
        let url = s.station().url;
        let mut attempt = 0usize;
        let mut run = 0u64;
        while !s.stopped() {
            run += 1;
            let pipe = dir.join(format!("{}-{run}.pcm", s.id));
            let (result, played) = self.radio_attempt(&s, &tx, &url, &pipe).await;
            let _ = std::fs::remove_file(&pipe);
            if s.stopped() {
                break;
            }
            if played >= GOOD_RUN {
                attempt = 0;
            }
            let why = match result {
                Ok(end) => format!("the stream ended ({end})"),
                Err(e) => e,
            };
            if attempt >= MAX_ATTEMPTS {
                tracing::warn!("radio: {}: {why}; giving up", short_url(&url));
                {
                    let mut i = s.inner.lock().unwrap();
                    i.state = RState::Error;
                    i.error = Some(why.clone());
                }
                let current = self.radio_session().is_some_and(|c| Arc::ptr_eq(&c, &s));
                if current {
                    blocking(|| self.engine.stop());
                    self.power.playback_idle();
                    let name = s.station().name;
                    self.emit(json!({"type": "error", "code": "radio_error", "message": format!("{name}: {why}")}));
                    self.emit_status();
                }
                break;
            }
            let wait = BACKOFF_S[attempt];
            attempt += 1;
            tracing::info!("radio: {}: {why}; opening it again in {wait} s (attempt {attempt})", short_url(&url));
            {
                let mut i = s.inner.lock().unwrap();
                i.state = RState::Reconnecting;
                i.error = Some(why);
            }
            self.emit_status();
            let until = Instant::now() + Duration::from_secs(wait);
            while Instant::now() < until && !s.stopped() {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
        // A pipe reader may still hold the sender: it ends with the stop flag.
        drop(tx);
    }

    /// Open the stream once and follow it until mpv ends. Returns how it
    /// ended (or why it could not start) and how long it played.
    async fn radio_attempt(
        self: &Arc<Self>,
        s: &Arc<RadioSession>,
        tx: &LiveSender,
        url: &str,
        pipe: &Path,
    ) -> (Result<String, String>, Duration) {
        let reader = match open_pipe(pipe) {
            Ok(fd) => fd,
            Err(e) => return (Err(format!("cannot make the pipe {}: {e}", pipe.display())), Duration::ZERO),
        };
        let done = Arc::new(AtomicBool::new(false));
        // Sound comes from this run of mpv (0.8.57; before, the engine's
        // first sound counted, which it reports once: a stream opened again
        // was ended after START_TIMEOUT although it played).
        let sends = Arc::new(AtomicBool::new(false));
        let pump = {
            let (tx, stop, done) = (tx.clone(), s.stop.clone(), done.clone());
            let (p, s, sends) = (self.clone(), s.clone(), sends.clone());
            let first = move || {
                sends.store(true, Ordering::SeqCst);
                let again = {
                    let mut i = s.inner.lock().unwrap();
                    let again = i.state == RState::Reconnecting;
                    if again {
                        i.state = RState::Running;
                        i.error = None;
                    }
                    again
                };
                if again {
                    p.emit_status();
                }
            };
            std::thread::Builder::new()
                .name("prmp-radio-pipe".into())
                .spawn(move || pump(reader, tx, stop, done, first))
                .expect("spawn pipe reader")
        };
        let finish = |pump: std::thread::JoinHandle<()>| {
            done.store(true, Ordering::SeqCst);
            tokio::task::spawn_blocking(move || {
                let _ = pump.join();
            })
        };
        let mpv = match Mpv::start(&self.radio_spec(url, pipe)).await {
            Ok(m) => m,
            Err(e) => {
                let _ = finish(pump).await;
                return (Err(e.to_string()), Duration::ZERO);
            }
        };
        {
            let mut i = s.inner.lock().unwrap();
            if s.stopped() {
                drop(i);
                mpv.quit().await;
                let _ = finish(pump).await;
                return (Ok("stopped".into()), Duration::ZERO);
            }
            i.mpv = Some(mpv.clone());
        }
        // Status events for what mpv reports (titles, buffering), at most
        // ten a second.
        let fwd = {
            let (p, mut ch) = (self.clone(), mpv.changes());
            tokio::spawn(async move {
                while ch.changed().await.is_ok() {
                    p.emit_status();
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            })
        };
        // Nothing heard for a while: this attempt failed.
        let stall = {
            let m = mpv.clone();
            tokio::spawn(async move {
                tokio::time::sleep(START_TIMEOUT).await;
                if !sends.load(Ordering::SeqCst) && !m.has_exited() {
                    m.give_up("no sound from the stream").await;
                }
            })
        };
        let started = Instant::now();
        let fin = mpv.wait().await;
        stall.abort();
        fwd.abort();
        let played = if fin.started { started.elapsed() } else { Duration::ZERO };
        let _ = finish(pump).await;
        s.inner.lock().unwrap().mpv = None;
        let result = match (&fin.error, fin.started) {
            (Some(e), _) => Err(e.clone()),
            (None, true) => Ok(fin.end.clone().unwrap_or_else(|| "mpv exited".into())),
            (None, false) => Err(fin.not_played()),
        };
        (result, played)
    }

    /// The `radio` part of the status.
    pub(super) fn radio_status(&self) -> Option<Value> {
        let s = self.radio_session()?;
        let i = s.inner.lock().unwrap();
        let st = i.mpv.as_ref().map(|m| m.state()).unwrap_or_default();
        let state = match i.state {
            RState::Paused => "paused",
            RState::Error => "error",
            RState::Reconnecting => "reconnecting",
            RState::Running if !i.heard => "loading",
            RState::Running if st.idle && st.started => "buffering",
            RState::Running => "playing",
        };
        let codec = st.audio_codec.clone().or_else(|| i.station.codec.clone());
        Some(json!({
            "station": i.station,
            "title": st.stream_title,
            "stream_name": st.stream_name,
            "codec": codec,
            "bitrate": st.stream_bitrate.or(i.station.bitrate),
            "state": state,
            "error": i.error,
        }))
    }
}

/// mpv's options for radio: sound only, decoded to 48 kHz stereo float
/// into the pipe, as fast as the pipe takes it (the engine sets the pace).
fn radio_args(pipe: &Path) -> Vec<String> {
    vec![
        "--no-video".into(),
        "--ytdl=no".into(),
        "--ao=pcm".into(),
        format!("--ao-pcm-file={}", pipe.display()),
        "--ao-pcm-waveheader=no".into(),
        "--audio-format=float".into(),
        "--audio-samplerate=48000".into(),
        "--audio-channels=stereo".into(),
        // A stream that stalls ends after this, and is opened again.
        "--network-timeout=20".into(),
        // A dropped HTTP connection is reopened by mpv first.
        "--stream-lavf-o=reconnect=1,reconnect_streamed=1,reconnect_delay_max=4".into(),
    ]
}

/// Make the pipe and open it for reading. Opened for writing too, so it
/// neither blocks nor ends while mpv (re)opens its end.
fn open_pipe(path: &Path) -> std::io::Result<OwnedFd> {
    use std::os::unix::ffi::OsStrExt;
    let _ = std::fs::remove_file(path);
    let c = std::ffi::CString::new(path.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "bad path"))?;
    // SAFETY: a valid NUL-terminated path.
    if unsafe { libc::mkfifo(c.as_ptr(), 0o600) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: as above; the descriptor is owned below.
    let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDWR | libc::O_NONBLOCK | libc::O_CLOEXEC) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: a fresh descriptor we own.
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    // A small pipe keeps the delay short (best effort).
    // SAFETY: fcntl on a valid descriptor.
    unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_SETPIPE_SZ, PIPE_SIZE) };
    Ok(fd)
}

/// Read the pipe into the engine until the session stops, or this run of
/// mpv is over (`done`) and the pipe is empty. `first` is called when the
/// first sound comes.
fn pump(fd: OwnedFd, tx: LiveSender, stop: Arc<AtomicBool>, done: Arc<AtomicBool>, first: impl FnOnce()) {
    let mut first = Some(first);
    let mut frames = F32Frames::default();
    let mut buf = vec![0u8; 64 * 1024];
    while !stop.load(Ordering::SeqCst) {
        let finishing = done.load(Ordering::SeqCst);
        let mut p = libc::pollfd { fd: fd.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: one valid pollfd.
        let r = unsafe { libc::poll(&mut p, 1, if finishing { 0 } else { 100 }) };
        let n = if r > 0 && p.revents & libc::POLLIN != 0 {
            // SAFETY: reading into our buffer of this length.
            unsafe { libc::read(fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) }
        } else {
            0
        };
        if n <= 0 {
            if finishing {
                return;
            }
            continue;
        }
        if let Some(f) = first.take() {
            f();
        }
        let mut block = frames.push(&buf[..n as usize]);
        // Waits while the engine is behind (that paces mpv), looking at
        // the stop flag meanwhile.
        while !block.is_empty() {
            match tx.send_timeout(block, Duration::from_millis(100)) {
                Ok(()) => break,
                Err(LiveSendError::Timeout(b)) if !stop.load(Ordering::SeqCst) => block = b,
                Err(_) => return,
            }
        }
    }
}

/// Clean up pipes left by an earlier run of the player.
pub fn clean_pipes(cache_dir: &Path) {
    let dir: PathBuf = cache_dir.join("radio");
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            if e.path().extension().is_some_and(|x| x == "pcm") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prmp_audio::{Engine, Event, MemoryFactory, Provider, TrackSpec, live_channel};
    use std::io::{Read, Write};
    use std::sync::mpsc;

    struct NoQueue;
    impl Provider for NoQueue {
        fn next_after(&self, _: u64) -> Option<TrackSpec> {
            None
        }
    }

    /// A stand-in radio station: serves `mp3` once per connection with ICY
    /// titles every 8 KiB (a new song every 16 KiB, about a second), the way
    /// Icecast and Shoutcast send them; after `conns` connections it is
    /// gone. Counts the connections in `served`.
    fn icy_server(mp3: Vec<u8>, conns: usize, served: Arc<AtomicU64>) -> u16 {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for (n, c) in l.incoming().take(conns).enumerate() {
                let Ok(mut c) = c else { continue };
                served.fetch_add(1, Ordering::SeqCst);
                let mut req = Vec::new();
                let mut b = [0u8; 1];
                while !req.ends_with(b"\r\n\r\n") && c.read(&mut b).unwrap_or(0) == 1 {
                    req.push(b[0]);
                }
                let icy = String::from_utf8_lossy(&req).to_ascii_lowercase().contains("icy-metadata: 1");
                let mut head = "HTTP/1.0 200 OK\r\nContent-Type: audio/mpeg\r\nicy-name: Test Radio\r\nicy-br: 128\r\n"
                    .to_string();
                if icy {
                    head.push_str("icy-metaint: 8192\r\n");
                }
                head.push_str("\r\n");
                if c.write_all(head.as_bytes()).is_err() {
                    continue;
                }
                // A second ahead, then in real time (128 kbit/s).
                let start = Instant::now();
                for (i, chunk) in mp3.chunks(8192).enumerate() {
                    let mut out = chunk.to_vec();
                    if icy && chunk.len() == 8192 {
                        let mut m = format!("StreamTitle='Artist {} - Song {}';", n + 1, i / 2 + 1).into_bytes();
                        m.resize(m.len().div_ceil(16) * 16, 0);
                        out.push((m.len() / 16) as u8);
                        out.extend(m);
                    }
                    if c.write_all(&out).is_err() {
                        break;
                    }
                    let due = Duration::from_secs_f64((i + 1) as f64 * 8192.0 / 16_000.0);
                    if let Some(wait) = due.checked_sub(start.elapsed() + Duration::from_secs(1)) {
                        std::thread::sleep(wait);
                    }
                }
            }
        });
        port
    }

    /// The pid of the mpv that listens on `socket`.
    fn mpv_pid(socket: &Path) -> Option<u32> {
        let want = socket.display().to_string();
        std::fs::read_dir("/proc").ok()?.flatten().find_map(|e| {
            let pid: u32 = e.file_name().to_str()?.parse().ok()?;
            let cmd = std::fs::read(e.path().join("cmdline")).ok()?;
            String::from_utf8_lossy(&cmd).contains(&want).then_some(pid)
        })
    }

    /// CPU time (user + system) of a process, in clock ticks.
    fn cpu_ticks(pid: u32) -> Option<u64> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let f: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
        Some(f.get(11)?.parse::<u64>().ok()? + f.get(12)?.parse::<u64>().ok()?)
    }

    #[test]
    fn mpv_args() {
        let a = radio_args(Path::new("/run/x.pcm"));
        assert!(a.contains(&"--ao-pcm-file=/run/x.pcm".to_string()));
        assert!(a.contains(&"--audio-format=float".to_string()) && a.contains(&"--no-video".to_string()));
    }

    /// The whole route with a real mpv: an ICY stream over HTTP, decoded
    /// into the pipe, played by the engine at the output's pace, with the
    /// stream's titles in mpv's state.
    #[tokio::test(flavor = "multi_thread")]
    async fn stream_through_mpv_into_the_engine() {
        let mpv_program = PathBuf::from("/usr/bin/mpv");
        let have_ffmpeg = std::process::Command::new("ffmpeg").arg("-version").output().is_ok();
        if !mpv_program.exists() || !have_ffmpeg {
            eprintln!("skipped: needs mpv and ffmpeg");
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let mp3 = tmp.path().join("t.mp3");
        let ok = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-f", "lavfi", "-i", "sine=frequency=440:duration=3", "-ac", "2", "-b:a", "128k"])
            .arg(&mp3)
            .status()
            .unwrap()
            .success();
        assert!(ok, "ffmpeg");
        let served = Arc::new(AtomicU64::new(0));
        let port = icy_server(std::fs::read(&mp3).unwrap(), 2, served.clone());

        let factory = MemoryFactory { pace: Some(Duration::from_micros(20_833)), ..Default::default() };
        let data = factory.sink.data.clone();
        let (etx, erx) = mpsc::channel();
        let etx = Mutex::new(etx);
        let engine = Engine::new(
            Arc::new(factory),
            Arc::new(NoQueue),
            Arc::new(move |e| {
                let _ = etx.lock().unwrap().send((Instant::now(), e));
            }),
        );
        let (tx, source) = live_channel(48_000);
        let t0 = Instant::now();
        engine.play_live(RADIO_ITEM, source, 0.0);

        let pipe = tmp.path().join("1-1.pcm");
        let reader = open_pipe(&pipe).unwrap();
        let (stop, done) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let pumping = {
            let (stop, done) = (stop.clone(), done.clone());
            std::thread::spawn(move || pump(reader, tx, stop, done, || {}))
        };
        let socket = tmp.path().join("mpv.sock");
        let spec = Spec {
            program: mpv_program,
            args: radio_args(&pipe),
            socket: socket.clone(),
            target: Target::Stream(format!("http://127.0.0.1:{port}/stream")),
            start_ms: 0,
            volume: None,
            env: vec![("HOME".into(), tmp.path().display().to_string())],
            window: false,
            forced_subs: None,
            accessible_audio: None,
            picture: None,
            black_bars: false,
        };
        let mpv = Mpv::start(&spec).await.expect("mpv starts");

        // The first sound, and mpv's CPU use while it plays.
        let (heard, _) = erx.recv_timeout(Duration::from_secs(10)).expect("an event");
        let first_sound = heard - t0;
        let pid = mpv_pid(&socket).expect("mpv's pid");
        let c0 = cpu_ticks(pid).unwrap();
        // The titles as they are heard (mpv applies them in time).
        // At least 4.5 s; up to 7 s until the second title (a slow runner).
        let mut titles: Vec<String> = Vec::new();
        let watched = Instant::now();
        for i in 0..70 {
            if let Some(t) = mpv.state().stream_title
                && titles.last() != Some(&t)
            {
                titles.push(t);
            }
            if i >= 45 && titles.len() >= 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let watched = watched.elapsed().as_secs_f64();
        let c1 = cpu_ticks(pid).unwrap();
        let st = mpv.state();
        assert!(titles.len() >= 2 && titles[0] == "Artist 1 - Song 1", "{titles:?}");
        assert!(titles[1].starts_with("Artist 1 - Song "), "a new song: {titles:?}");
        assert_eq!(st.stream_name.as_deref(), Some("Test Radio"));
        assert_eq!(st.audio_codec.as_deref(), Some("mp3"));
        assert_eq!(st.stream_bitrate, Some(128));
        // The engine sets the pace: after a few seconds, mpv is not far
        // ahead.
        let played = data.lock().unwrap().len() as f64 / 2.0 / 48_000.0;
        let ahead = st.position_ms.unwrap_or(0) as f64 / 1000.0 - played;
        assert!((-0.5..1.5).contains(&ahead), "mpv ahead of the output by {ahead:.2} s");

        let fin = mpv.wait().await;
        assert_eq!((fin.error.as_deref(), fin.end.as_deref()), (None, Some("eof")), "{fin:?}");
        done.store(true, Ordering::SeqCst);
        tokio::task::spawn_blocking(move || pumping.join().unwrap()).await.unwrap();
        // The pump dropped the sender: the engine plays out and finishes.
        let rx = erx;
        let finished =
            tokio::task::spawn_blocking(move || rx.iter().find(|(_, e)| matches!(e, Event::Finished)).map(|(t, _)| t))
                .await
                .unwrap()
                .expect("finished");
        // Sound (the gaps the engine filled with silence aside).
        let total = data.lock().unwrap().chunks(2).filter(|f| f[0].abs() > 1e-4).count() as f64 / 48_000.0;
        let wall = (finished - t0).as_secs_f64();
        let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as f64;
        let cpu = (c1 - c0) as f64 / ticks / watched * 100.0;
        eprintln!(
            "radio: first sound after {} ms; {total:.2} s of sound in {wall:.2} s; mpv ahead by {ahead:.2} s; mpv CPU {cpu:.1} %; titles {titles:?}",
            first_sound.as_millis()
        );
        // The server closed after 3 s; mpv (ffmpeg's reconnect) opened the
        // stream again by itself.
        assert_eq!(served.load(Ordering::SeqCst), 2);
        assert!((5.6..6.3).contains(&total), "both connections played: {total:.2} s");
        // Then the server is gone: mpv tries a few times more, then ends.
        assert!(wall > 5.5 && wall < 25.0, "real time: {wall:.2} s");
    }
}
