//! One mpv process, controlled over its JSON IPC socket.
//!
//! prmpd starts mpv for one video, observes the properties it reports
//! (position, pause, tracks, chapters, disc titles) and sends commands.
//! mpv exits when the video ends or on `quit`; [`Mpv::wait`] reports how
//! it ended.

use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::{oneshot, watch};

/// What to play.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    File(PathBuf),
    /// A Blu-ray image; `None` plays the longest title.
    Bluray(PathBuf, Option<i64>),
    /// One playlist of a Blu-ray image, by number (`00800.mpls`: 800).
    BlurayPlaylist(PathBuf, i64),
    Dvd(PathBuf, Option<i64>),
    /// A network stream (a TV channel).
    Stream(String),
    /// A web page with a video (YouTube, …), opened through mpv's yt-dlp hook.
    Online(String),
}

impl Target {
    /// mpv arguments: the device option and the URL.
    fn args(&self) -> Vec<String> {
        let t = |n: &Option<i64>| n.map(|n| n.to_string()).unwrap_or_default();
        match self {
            Target::File(p) => vec!["--".into(), p.display().to_string()],
            Target::Stream(url) | Target::Online(url) => vec!["--".into(), url.clone()],
            Target::Bluray(iso, n) => vec![format!("--bluray-device={}", iso.display()), format!("bd://{}", t(n))],
            Target::BlurayPlaylist(iso, n) => {
                vec![format!("--bluray-device={}", iso.display()), format!("bd://mpls/{n}")]
            }
            Target::Dvd(iso, n) => vec![format!("--dvd-device={}", iso.display()), format!("dvd://{}", t(n))],
        }
    }

    /// The disc title, if one was chosen.
    pub fn title(&self) -> Option<i64> {
        match self {
            Target::Bluray(_, n) | Target::Dvd(_, n) => *n,
            Target::BlurayPlaylist(_, n) => Some(*n),
            Target::File(_) | Target::Stream(_) | Target::Online(_) => None,
        }
    }

    /// The same disc with another title.
    pub fn with_title(&self, title: i64) -> Target {
        match self {
            Target::Bluray(p, _) => Target::Bluray(p.clone(), Some(title)),
            Target::BlurayPlaylist(p, _) => Target::BlurayPlaylist(p.clone(), title),
            Target::Dvd(p, _) => Target::Dvd(p.clone(), Some(title)),
            other => other.clone(),
        }
    }

    /// The same image as the other kind of disc.
    pub fn other_disc(&self) -> Option<Target> {
        match self {
            Target::Bluray(p, n) => Some(Target::Dvd(p.clone(), *n)),
            Target::BlurayPlaylist(p, _) => Some(Target::Dvd(p.clone(), None)),
            Target::Dvd(p, n) => Some(Target::Bluray(p.clone(), *n)),
            Target::File(_) | Target::Stream(_) | Target::Online(_) => None,
        }
    }
}

pub struct Spec {
    pub program: PathBuf,
    /// Output and decoding options (`--vo=…`, `--hwdec=…`, …).
    pub args: Vec<String>,
    pub socket: PathBuf,
    pub target: Target,
    pub start_ms: u64,
    /// mpv volume 0–100 (cubic), and mute.
    pub volume: Option<(f64, bool)>,
    /// Environment for mpv (e.g. cache directories inside the sandbox).
    pub env: Vec<(String, String)>,
    /// Take the display (full screen, black at once); not for sound only
    /// (internet radio, where mpv writes the sound into a pipe).
    pub window: bool,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct TrackInfo {
    pub id: i64,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channels: Option<i64>,
    pub selected: bool,
    pub default: bool,
    pub forced: bool,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Chapter {
    pub title: Option<String>,
    pub start_ms: u64,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct DiscTitle {
    pub id: i64,
    pub length_ms: Option<u64>,
}

/// What mpv reported last.
#[derive(Debug, Clone, Default, Serialize)]
pub struct State {
    pub position_ms: Option<u64>,
    pub duration_ms: Option<u64>,
    pub paused: bool,
    /// Playback stands still although not paused: seeking, waiting for
    /// data, or not started yet (mpv's `core-idle`).
    pub idle: bool,
    pub tracks: Vec<TrackInfo>,
    pub chapters: Vec<Chapter>,
    pub chapter: Option<i64>,
    pub disc_title: Option<i64>,
    pub disc_titles: Vec<DiscTitle>,
    /// Playback has started (a position was reported).
    pub started: bool,
    #[serde(skip)]
    pub position_at: Option<Instant>,
    /// `end-file` reason: eof, stop, quit, error, …
    pub end: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Ended by us because playback never started (see `give_up`).
    #[serde(skip)]
    pub gave_up: bool,
    /// What a stream says is playing now (internet radio: the ICY title,
    /// usually "Artist - Title").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream_title: Option<String>,
    /// The stream's own name for itself (`icy-name`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream_name: Option<String>,
    /// The bit rate the stream announces (`icy-br`, kbit/s).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream_bitrate: Option<u32>,
    /// The audio codec (mpv's `audio-codec-name`, e.g. "mp3", "aac").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_codec: Option<String>,
}

impl State {
    /// The position now, extrapolated from the last report while playing.
    pub fn position_now(&self) -> Option<u64> {
        let p = self.position_ms?;
        Some(match (self.paused || self.idle, self.position_at) {
            (false, Some(at)) => p + at.elapsed().as_millis() as u64,
            _ => p,
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum MpvError {
    #[error("cannot start mpv: {0}")]
    Spawn(std::io::Error),
    #[error("mpv did not open its control socket")]
    NoSocket,
    #[error("mpv could not play it ({0})")]
    Exited(String),
    #[error("mpv: {0}")]
    Command(String),
    #[error("mpv has exited")]
    Gone,
}

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>;

pub struct Mpv {
    writer: tokio::sync::Mutex<tokio::net::unix::OwnedWriteHalf>,
    pending: Pending,
    next_id: AtomicU64,
    state: Arc<Mutex<State>>,
    changed: watch::Receiver<u64>,
    exited: watch::Receiver<bool>,
    child: Mutex<Option<tokio::process::Child>>,
    /// Bumped by [`Mpv::reopen_audio_soon`]: only the last of a burst acts.
    audio_reopen: AtomicU64,
}

/// How long after a jump or track change the audio device is reopened
/// (long enough for mpv to have restarted playback, and to collect bursts).
const AUDIO_REOPEN_AFTER: Duration = Duration::from_millis(700);

/// Properties we follow, with their observer ids.
const OBSERVED: &[&str] = &[
    "time-pos",
    "duration",
    "pause",
    "track-list",
    "chapter-list",
    "chapter",
    "disc-title",
    "disc-title-list",
    "core-idle",
    "metadata",
    "audio-codec-name",
];

fn ms(v: &Value) -> Option<u64> {
    v.as_f64().filter(|s| *s >= 0.0).map(|s| (s * 1000.0) as u64)
}

fn apply(st: &mut State, name: &str, data: &Value) -> bool {
    match name {
        "time-pos" => {
            // mpv reports null when the file ends: keep the last position,
            // which is where playback stopped.
            let Some(p) = ms(data) else { return false };
            st.position_ms = Some(p);
            st.position_at = Some(Instant::now());
            if st.position_ms.is_some() && !st.started {
                st.started = true;
                return true;
            }
            return false;
        }
        "duration" => st.duration_ms = ms(data),
        "pause" => st.paused = data.as_bool().unwrap_or(false),
        "core-idle" => {
            let idle = data.as_bool().unwrap_or(false);
            if idle == st.idle {
                return false;
            }
            // Keep the position where playback stood still or resumed.
            if let (Some(p), Some(at)) = (st.position_ms, st.position_at) {
                if !idle {
                    st.position_at = Some(Instant::now());
                } else if !st.paused {
                    st.position_ms = Some(p + at.elapsed().as_millis() as u64);
                    st.position_at = Some(Instant::now());
                }
            }
            st.idle = idle;
        }
        "track-list" => {
            st.tracks = data
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|t| {
                            let kind = t["type"].as_str()?;
                            (kind == "audio" || kind == "sub").then(|| TrackInfo {
                                id: t["id"].as_i64().unwrap_or(0),
                                kind: kind.to_string(),
                                lang: t["lang"].as_str().map(str::to_string),
                                title: t["title"].as_str().map(str::to_string),
                                codec: t["codec"].as_str().map(str::to_string),
                                channels: t["demux-channel-count"].as_i64(),
                                selected: t["selected"].as_bool().unwrap_or(false),
                                default: t["default"].as_bool().unwrap_or(false),
                                forced: t["forced"].as_bool().unwrap_or(false),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default()
        }
        "chapter-list" => {
            st.chapters = data
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|c| Chapter {
                            title: c["title"].as_str().map(str::to_string),
                            start_ms: ms(&c["time"]).unwrap_or(0),
                        })
                        .collect()
                })
                .unwrap_or_default()
        }
        "chapter" => st.chapter = data.as_i64(),
        "metadata" => {
            let text = |k: &str| {
                data.as_object()?
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(k))
                    .and_then(|(_, v)| v.as_str())
                    .map(|s| s.chars().filter(|c| !c.is_control()).take(300).collect::<String>().trim().to_string())
                    .filter(|s| !s.is_empty())
            };
            let title = text("icy-title").or_else(|| match (text("artist"), text("title")) {
                (Some(a), Some(t)) => Some(format!("{a} - {t}")),
                (_, t) => t,
            });
            let name = text("icy-name");
            let br = text("icy-br").and_then(|b| b.split(',').next()?.trim().parse().ok()).filter(|&b: &u32| b > 0);
            if title == st.stream_title && name == st.stream_name && br == st.stream_bitrate {
                return false;
            }
            (st.stream_title, st.stream_name, st.stream_bitrate) = (title, name, br);
        }
        "audio-codec-name" => st.audio_codec = data.as_str().filter(|s| !s.is_empty()).map(str::to_string),
        "disc-title" => st.disc_title = data.as_i64().or_else(|| data.as_str().and_then(|s| s.parse().ok())),
        "disc-title-list" => {
            st.disc_titles = data
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|t| DiscTitle { id: t["id"].as_i64().unwrap_or(0), length_ms: ms(&t["length"]) })
                        .collect()
                })
                .unwrap_or_default()
        }
        _ => return false,
    }
    true
}

impl Mpv {
    /// Start mpv and connect to it.
    pub async fn start(spec: &Spec) -> Result<Arc<Mpv>, MpvError> {
        let _ = std::fs::remove_file(&spec.socket);
        let mut cmd = tokio::process::Command::new(&spec.program);
        cmd.arg("--no-config")
            .arg("--no-terminal")
            .arg("--msg-level=all=error,ao=warn,spdif=warn")
            .arg(format!("--input-ipc-server={}", spec.socket.display()))
            .arg("--idle=no")
            .arg("--keep-open=no")
            .arg("--input-default-bindings=no")
            .arg("--input-vo-keyboard=no")
            .arg("--save-position-on-quit=no");
        if spec.window {
            cmd.arg("--fullscreen")
                // Take the display at once (black), not only once the disc or
                // stream is open: otherwise the kernel console shows meanwhile.
                .arg("--force-window=immediate")
                .arg("--osd-level=1");
        }
        if spec.start_ms > 0 {
            cmd.arg(format!("--start={:.3}", spec.start_ms as f64 / 1000.0));
        }
        if let Some((v, mute)) = spec.volume {
            cmd.arg(format!("--volume={v:.1}")).arg(format!("--mute={}", if mute { "yes" } else { "no" }));
        }
        cmd.args(&spec.args).args(spec.target.args());
        cmd.envs(spec.env.iter().map(|(k, v)| (k.as_str(), v.as_str())));
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).kill_on_drop(true);
        let mut child = cmd.spawn().map_err(MpvError::Spawn)?;
        if let Some(err) = child.stderr.take() {
            tokio::spawn(async move {
                let mut lines = BufReader::new(err).lines();
                while let Ok(Some(l)) = lines.next_line().await {
                    tracing::info!("mpv: {l}");
                }
            });
        }
        let stream = match connect(&spec.socket, &mut child).await {
            Ok(s) => s,
            Err(e) => {
                let _ = child.kill().await;
                return Err(e);
            }
        };
        let (read, write) = stream.into_split();
        let (ctx, crx) = watch::channel(0u64);
        let (etx, erx) = watch::channel(false);
        let mpv = Arc::new(Mpv {
            writer: tokio::sync::Mutex::new(write),
            pending: Arc::default(),
            next_id: AtomicU64::new(1),
            state: Arc::default(),
            changed: crx,
            exited: erx,
            child: Mutex::new(Some(child)),
            audio_reopen: AtomicU64::new(0),
        });
        // Reader: replies and events.
        {
            let pending = mpv.pending.clone();
            let state = mpv.state.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(read).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
                    if let Some(id) = v.get("request_id").and_then(Value::as_u64) {
                        if let Some(tx) = pending.lock().unwrap().remove(&id) {
                            let r = match v["error"].as_str() {
                                Some("success") | None => Ok(v["data"].clone()),
                                Some(e) => Err(e.to_string()),
                            };
                            let _ = tx.send(r);
                        }
                        continue;
                    }
                    let notify = {
                        let mut st = state.lock().unwrap();
                        match v["event"].as_str() {
                            Some("property-change") => apply(&mut st, v["name"].as_str().unwrap_or(""), &v["data"]),
                            Some("end-file") => {
                                st.end = v["reason"].as_str().map(str::to_string);
                                if !st.gave_up {
                                    st.error = v["file_error"].as_str().map(str::to_string);
                                }
                                true
                            }
                            Some("seek") | Some("playback-restart") => true,
                            _ => false,
                        }
                    };
                    if notify {
                        ctx.send_modify(|n| *n += 1);
                    }
                }
                // Socket closed: mpv is gone. Fail what is still waiting.
                pending.lock().unwrap().clear();
                let _ = etx.send(true);
            });
        }
        for (i, p) in OBSERVED.iter().enumerate() {
            // Older mpv versions lack some properties; that is fine.
            let _ = mpv.command(json!(["observe_property", i + 1, p])).await;
        }
        Ok(mpv)
    }

    pub async fn command(&self, args: Value) -> Result<Value, MpvError> {
        if *self.exited.borrow() {
            return Err(MpvError::Gone);
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().unwrap().insert(id, tx);
        let mut line = serde_json::to_vec(&json!({"command": args, "request_id": id})).unwrap();
        line.push(b'\n');
        let sent = self.writer.lock().await.write_all(&line).await;
        if sent.is_err() {
            self.pending.lock().unwrap().remove(&id);
            return Err(MpvError::Gone);
        }
        match tokio::time::timeout(Duration::from_secs(5), rx).await {
            Ok(Ok(Ok(v))) => Ok(v),
            Ok(Ok(Err(e))) => Err(MpvError::Command(e)),
            Ok(Err(_)) => Err(MpvError::Gone),
            Err(_) => {
                self.pending.lock().unwrap().remove(&id);
                Err(MpvError::Command("no answer".into()))
            }
        }
    }

    pub async fn set(&self, prop: &str, value: Value) -> Result<(), MpvError> {
        self.command(json!(["set_property", prop, value])).await.map(|_| ())
    }

    pub fn state(&self) -> State {
        self.state.lock().unwrap().clone()
    }

    /// Resolves at the next reported change (or when mpv exits).
    pub fn changes(&self) -> watch::Receiver<u64> {
        self.changed.clone()
    }

    /// Wait until mpv has exited; returns the final state.
    pub async fn wait(&self) -> State {
        let mut rx = self.exited.clone();
        let _ = rx.wait_for(|e| *e).await;
        let child = self.child.lock().unwrap().take();
        if let Some(mut c) = child {
            if tokio::time::timeout(Duration::from_secs(5), c.wait()).await.is_err() {
                let _ = c.kill().await;
            }
        }
        self.state()
    }

    /// Close and reopen the audio device shortly (once for a burst of
    /// calls). After a seek or a track change mpv restarts the ALSA stream in
    /// place; on the Pi's HDMI (vc4-hdmi, IEC958 frames) that can leave the
    /// receiver out of step, heard as noise and silence alternating several
    /// times a second, until the device is closed. `ao-reload` closes it.
    pub fn reopen_audio_soon(self: &Arc<Self>) {
        let generation = self.audio_reopen.fetch_add(1, Ordering::SeqCst) + 1;
        let mpv = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(AUDIO_REOPEN_AFTER).await;
            if mpv.audio_reopen.load(Ordering::SeqCst) != generation || mpv.has_exited() {
                return;
            }
            match mpv.command(json!(["ao-reload"])).await {
                Ok(_) => tracing::debug!("mpv: audio output reopened"),
                Err(e) => tracing::debug!("mpv: ao-reload: {e}"),
            }
        });
    }

    pub fn has_exited(&self) -> bool {
        *self.exited.borrow()
    }

    /// Playback did not start: end this run, reporting `why`.
    pub async fn give_up(&self, why: &str) {
        {
            let mut st = self.state.lock().unwrap();
            st.gave_up = true;
            st.error = Some(why.to_string());
        }
        self.quit().await;
    }

    /// Ask mpv to quit; kill it if it does not within 3 s.
    pub async fn quit(&self) {
        let _ = tokio::time::timeout(Duration::from_secs(1), self.command(json!(["quit"]))).await;
        let mut rx = self.exited.clone();
        if tokio::time::timeout(Duration::from_secs(3), rx.wait_for(|e| *e)).await.is_err() {
            let child = self.child.lock().unwrap().take();
            if let Some(mut c) = child {
                tracing::warn!("mpv did not quit; killing it");
                let _ = c.kill().await;
            }
        }
    }
}

async fn connect(socket: &Path, child: &mut tokio::process::Child) -> Result<UnixStream, MpvError> {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if let Ok(s) = UnixStream::connect(socket).await {
            return Ok(s);
        }
        // A file mpv cannot open can end it before the socket is up.
        if let Ok(Some(status)) = child.try_wait() {
            return Err(MpvError::Exited(status.to_string()));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Err(MpvError::NoSocket)
}

/// mpv's volume (0–100, cubic) for a linear gain.
pub fn mpv_volume(gain: f32) -> f64 {
    100.0 * (gain.max(0.0) as f64).cbrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets() {
        let iso = PathBuf::from("/v/A.iso");
        assert_eq!(Target::Bluray(iso.clone(), None).args(), ["--bluray-device=/v/A.iso", "bd://"]);
        let pl = Target::BlurayPlaylist(iso.clone(), 800);
        assert_eq!(pl.args(), ["--bluray-device=/v/A.iso", "bd://mpls/800"]);
        assert_eq!((pl.title(), pl.with_title(3)), (Some(800), Target::BlurayPlaylist(iso.clone(), 3)));
        assert_eq!(Target::Dvd(iso.clone(), Some(3)).args(), ["--dvd-device=/v/A.iso", "dvd://3"]);
        assert_eq!(Target::Bluray(iso.clone(), Some(2)).other_disc(), Some(Target::Dvd(iso, Some(2))));
        assert_eq!(Target::File("/v/-x.mkv".into()).args(), ["--", "/v/-x.mkv"]);
        assert_eq!(Target::Stream("udp://@239.0.0.1:5000".into()).args(), ["--", "udp://@239.0.0.1:5000"]);
        let yt = Target::Online("https://youtu.be/x".into());
        assert_eq!(
            (yt.args(), yt.title(), yt.other_disc()),
            (vec!["--".to_string(), "https://youtu.be/x".into()], None, None)
        );
    }

    #[test]
    fn properties() {
        let mut st = State::default();
        assert!(apply(&mut st, "time-pos", &json!(12.5)), "first position: started");
        assert!(!apply(&mut st, "time-pos", &json!(13.0)));
        assert_eq!(st.position_ms, Some(13_000));
        apply(
            &mut st,
            "track-list",
            &json!([
                {"id": 1, "type": "video", "codec": "h264"},
                {"id": 1, "type": "audio", "lang": "deu", "codec": "ac3", "demux-channel-count": 6, "selected": true},
                {"id": 2, "type": "audio", "lang": "eng", "codec": "truehd"},
                {"id": 1, "type": "sub", "lang": "deu", "forced": true}
            ]),
        );
        assert_eq!(st.tracks.len(), 3);
        assert_eq!(st.tracks[0].channels, Some(6));
        assert!(st.tracks[2].forced);
        apply(&mut st, "chapter-list", &json!([{"title": "Start", "time": 0.0}, {"time": 300.25}]));
        assert_eq!(st.chapters[1].start_ms, 300_250);
        apply(&mut st, "disc-title-list", &json!([{"id": 0, "length": 5.0}, {"id": 1, "length": 7000.0}]));
        assert_eq!(st.disc_titles[1], DiscTitle { id: 1, length_ms: Some(7_000_000) });
        apply(&mut st, "pause", &json!(true));
        assert_eq!(st.position_now(), Some(13_000));
        // Not paused but standing still (seeking, waiting for data): the
        // position does not run on.
        apply(&mut st, "pause", &json!(false));
        assert!(apply(&mut st, "core-idle", &json!(true)));
        let held = st.position_now().unwrap();
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(st.position_now(), Some(held));
        assert!(!apply(&mut st, "core-idle", &json!(true)));
        assert!(apply(&mut st, "core-idle", &json!(false)));
        std::thread::sleep(Duration::from_millis(30));
        assert!(st.position_now().unwrap() >= held + 25);
        assert!((mpv_volume(1.0) - 100.0).abs() < 1e-9 && (mpv_volume(0.125) - 50.0).abs() < 1e-9);
        // Stream metadata: the ICY title, else artist and title.
        let icy = json!({"icy-name": "Test FM", "icy-br": "128", "icy-title": "Band - Song\u{1}"});
        assert!(apply(&mut st, "metadata", &icy));
        assert_eq!((st.stream_title.as_deref(), st.stream_name.as_deref()), (Some("Band - Song"), Some("Test FM")));
        assert_eq!(st.stream_bitrate, Some(128));
        assert!(!apply(&mut st, "metadata", &icy), "unchanged");
        apply(&mut st, "metadata", &json!({"ARTIST": "A", "TITLE": "T"}));
        assert_eq!((st.stream_title.as_deref(), st.stream_name.as_deref()), (Some("A - T"), None));
        apply(&mut st, "metadata", &json!({"icy-title": ""}));
        assert_eq!(st.stream_title, None);
        assert!(apply(&mut st, "audio-codec-name", &json!("aac")));
        assert_eq!(st.audio_codec.as_deref(), Some("aac"));
    }

    fn have(cmd: &str) -> bool {
        std::process::Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success())
    }

    /// A 20 s clip with two audio tracks, a subtitle track and two chapters.
    pub(crate) fn make_clip(dir: &Path) -> PathBuf {
        let chapters = dir.join("chapters.txt");
        std::fs::write(
            &chapters,
            ";FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=10000\ntitle=One\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=10000\nEND=20000\ntitle=Two\n",
        )
        .unwrap();
        let srt = dir.join("subs.srt");
        std::fs::write(&srt, "1\n00:00:01,000 --> 00:00:05,000\nHallo\n").unwrap();
        let out = dir.join("clip.mkv");
        let st = std::process::Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=320x180:rate=25:duration=20",
            ])
            .args([
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=20",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=660:duration=20",
            ])
            .arg("-i")
            .arg(&srt)
            .arg("-i")
            .arg(&chapters)
            .args([
                "-map",
                "0:v",
                "-map",
                "1:a",
                "-map",
                "2:a",
                "-map",
                "3:s",
                "-map_metadata",
                "4",
                "-map_chapters",
                "4",
            ])
            .args(["-c:v", "libx264", "-preset", "ultrafast", "-c:a", "aac", "-c:s", "srt"])
            .args([
                "-metadata:s:a:0",
                "language=deu",
                "-metadata:s:a:1",
                "language=eng",
                "-metadata:s:s:0",
                "language=deu",
            ])
            .arg(&out)
            .status()
            .unwrap();
        assert!(st.success());
        out
    }

    pub(crate) fn have_tools() -> bool {
        have("mpv") && std::process::Command::new("ffmpeg").arg("-version").output().is_ok_and(|o| o.status.success())
    }

    async fn until(mpv: &Mpv, what: &str, f: impl Fn(&State) -> bool) -> State {
        for _ in 0..200 {
            let st = mpv.state();
            if f(&st) {
                return st;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("timed out waiting for {what}: {:?}", mpv.state());
    }

    #[tokio::test]
    async fn real_mpv() {
        if !have_tools() {
            eprintln!("mpv or ffmpeg not installed; skipped");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let clip = make_clip(dir.path());
        let spec = Spec {
            program: "mpv".into(),
            args: vec!["--vo=null".into(), "--ao=null".into(), "--alang=eng".into()],
            socket: dir.path().join("mpv.sock"),
            target: Target::File(clip.clone()),
            start_ms: 2000,
            volume: Some((50.0, false)),
            env: vec![],
            window: true,
        };
        let mpv = Mpv::start(&spec).await.unwrap();
        let st = until(&mpv, "start", |s| s.started && s.duration_ms.is_some() && !s.tracks.is_empty()).await;
        assert!(st.position_ms.unwrap() >= 1900, "started at --start: {:?}", st.position_ms);
        assert_eq!(st.duration_ms.map(|d| d / 1000), Some(20));
        let audio: Vec<_> = st.tracks.iter().filter(|t| t.kind == "audio").collect();
        assert_eq!(audio.len(), 2);
        assert!(audio[1].selected && audio[1].lang.as_deref() == Some("eng"), "--alang chose English: {audio:?}");
        assert_eq!(st.chapters.len(), 2);
        assert_eq!(st.chapters[1].title.as_deref(), Some("Two"));

        mpv.set("pause", json!(true)).await.unwrap();
        until(&mpv, "pause", |s| s.paused).await;
        mpv.command(json!(["seek", 12.0, "absolute"])).await.unwrap();
        until(&mpv, "seek", |s| s.position_ms.is_some_and(|p| (11_500..13_000).contains(&p)) && s.chapter == Some(1))
            .await;
        mpv.set("aid", json!(1)).await.unwrap();
        until(&mpv, "audio track", |s| s.tracks.iter().any(|t| t.kind == "audio" && t.id == 1 && t.selected)).await;
        assert!(mpv.set("no-such-property", json!(1)).await.is_err());
        mpv.set("pause", json!(false)).await.unwrap();
        mpv.command(json!(["add", "chapter", -1])).await.unwrap();
        until(&mpv, "chapter start", |s| s.position_ms.is_some_and(|p| (10_000..11_500).contains(&p)) && !s.paused)
            .await;
        until(&mpv, "playing on", |s| s.position_ms.is_some_and(|p| p > 11_000)).await;
        mpv.set("pause", json!(true)).await.unwrap();
        mpv.command(json!(["seek", 12.0, "absolute"])).await.unwrap();
        until(&mpv, "seek again", |s| s.position_ms.is_some_and(|p| (11_500..13_000).contains(&p))).await;

        mpv.quit().await;
        let fin = mpv.wait().await;
        assert!(fin.started && mpv.has_exited());
        assert!(fin.position_ms.unwrap() >= 11_500);
        assert!(matches!(mpv.command(json!(["get_property", "pause"])).await, Err(MpvError::Gone)));

        // A file mpv cannot play ends with an error before starting.
        let bad = dir.path().join("bad.mkv");
        std::fs::write(&bad, b"not a video").unwrap();
        // Depending on timing, mpv exits before or after its socket is up.
        match Mpv::start(&Spec { target: Target::File(bad), start_ms: 0, ..spec }).await {
            Err(MpvError::Exited(_)) => {}
            Err(e) => panic!("{e}"),
            Ok(mpv) => {
                let fin = mpv.wait().await;
                assert!(!fin.started);
                assert_eq!(fin.end.as_deref(), Some("error"));
            }
        }
    }

    /// Picture off: mpv plays the sound on and keeps its (black) window
    /// (`--force-window`), at start (`--vid=no`, for the next run) and while
    /// playing; `auto` brings the picture back.
    #[tokio::test]
    async fn real_mpv_picture_off() {
        if !have_tools() {
            eprintln!("mpv or ffmpeg not installed; skipped");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let clip = make_clip(dir.path());
        let spec = Spec {
            program: "mpv".into(),
            args: vec!["--vo=null".into(), "--ao=null".into(), "--vid=no".into()],
            socket: dir.path().join("mpv.sock"),
            target: Target::File(clip),
            start_ms: 0,
            volume: None,
            env: vec![],
            window: true,
        };
        let get =
            |mpv: Arc<Mpv>, p: &'static str| async move { mpv.command(json!(["get_property", p])).await.unwrap() };
        let mpv = Mpv::start(&spec).await.unwrap();
        let st = until(&mpv, "start without picture", |s| s.started && !s.tracks.is_empty()).await;
        assert!(st.tracks.iter().any(|t| t.kind == "audio" && t.selected));
        assert_eq!(get(mpv.clone(), "vid").await, json!(false));
        assert_eq!(get(mpv.clone(), "vo-configured").await, json!(true), "the window stays");
        let at = st.position_ms.unwrap();
        until(&mpv, "playing on", |s| s.position_ms.is_some_and(|p| p > at + 300)).await;

        mpv.set("vid", json!("auto")).await.unwrap();
        assert_eq!(get(mpv.clone(), "vid").await, json!(1));
        mpv.set("vid", json!("no")).await.unwrap();
        assert_eq!(get(mpv.clone(), "vid").await, json!(false));
        assert_eq!(get(mpv.clone(), "vo-configured").await, json!(true));
        let at = mpv.state().position_ms.unwrap();
        until(&mpv, "sound plays on", |s| s.position_ms.is_some_and(|p| p > at + 300) && !s.paused).await;
        mpv.quit().await;
        assert!(mpv.wait().await.started);
    }
}
