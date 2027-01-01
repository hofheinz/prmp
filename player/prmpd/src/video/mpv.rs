//! One mpv process, controlled over its JSON IPC socket.
//!
//! prmpd starts mpv for one video, observes the properties it reports
//! (position, pause, tracks, chapters, disc titles) and sends commands.
//! mpv exits when the video ends or on `quit`; [`Mpv::wait`] reports how
//! it ended.
//!
//! Contract with mpv: started with `--no-config` (no user or system
//! configuration), `--input-ipc-server=SOCKET`, no key bindings and no
//! terminal input; then the picture's and `[mpv] args`, and the target
//! (a file or URL after `--`, a disc image as `--bluray-device`/
//! `--dvd-device` with `bd://`/`dvd://`). Over the
//! socket each command is one JSON line `{"command": [...], "request_id":
//! N}`, answered by a line with the same `request_id` (5 s, else
//! [`MpvError::Command`]); the properties in [`OBSERVED`] are followed with
//! `observe_property` and arrive as `property-change` events, which update
//! [`State`]. Its error messages are logged and kept for
//! [`State::failure`]. mpv is killed if the [`Mpv`] is dropped while it
//! runs.

use crate::online::OnlineError;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWriteExt, BufReader};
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
    /// The file or disc image on this machine, if it is one.
    pub fn local_path(&self) -> Option<&std::path::Path> {
        match self {
            Target::File(p) | Target::Bluray(p, _) | Target::BlurayPlaylist(p, _) | Target::Dvd(p, _) => Some(p),
            Target::Stream(_) | Target::Online(_) => None,
        }
    }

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

/// The information on the TV (mpv's property expansion): the picture as
/// decoded and shown, dropped frames, sound and sync, the stream cache.
/// Smaller than other messages (`osd-ass-cc` lets the size tag through).
const INFO_TEXT: &str = "${osd-ass-cc/0}{\\fs26}${osd-ass-cc/1}\
Video: ${video-format}  ${?video-params/w:${video-params/w}x${video-params/h}}  ${?container-fps:${container-fps} fps}\n\
Hardware decoding: ${hwdec-current}  ${?video-params/pixelformat:${video-params/pixelformat}}\n\
Display: ${?display-width:${display-width}x${display-height}}  ${?display-fps:${display-fps} Hz}  ${?estimated-vf-fps:shown ${estimated-vf-fps} fps}\n\
Dropped: ${frame-drop-count} (decoder ${decoder-frame-drop-count})  delayed ${vo-delayed-frame-count}\n\
Audio: ${?audio-codec-name:${audio-codec-name}}  ${?audio-params/channel-count:${audio-params/channel-count} ch}  ${?audio-params/samplerate:${audio-params/samplerate} Hz}  A/V ${?avsync:${avsync}}\n\
Cache: ${?demuxer-cache-duration:${demuxer-cache-duration} s}  ${?video-bitrate:video ${video-bitrate}}";

/// The command showing [`INFO_TEXT`] for 1.5 s. Commands over IPC are not
/// expanded unless asked (`expand-properties`): without it the TV showed
/// the `${…}` themselves, had it shown text at all (fonts).
fn statistics_command() -> Value {
    json!(["expand-properties", "show-text", INFO_TEXT, 1500])
}

/// Whether a font file is under one of `dirs` (looked into a few levels deep).
fn has_fonts(dirs: &[PathBuf]) -> bool {
    fn walk(d: &std::path::Path, depth: u32) -> bool {
        let Ok(rd) = std::fs::read_dir(d) else { return false };
        rd.flatten().any(|e| {
            let p = e.path();
            if p.is_dir() {
                depth > 0 && walk(&p, depth - 1)
            } else {
                p.extension().and_then(|x| x.to_str()).is_some_and(|x| {
                    matches!(x.to_ascii_lowercase().as_str(), "ttf" | "otf" | "ttc" | "pfb" | "pcf" | "woff" | "woff2")
                })
            }
        })
    }
    dirs.iter().any(|d| walk(d, 4))
}

/// mpv draws no text on the TV without a font (position, messages, the
/// statistics, text subtitles); only the bar and its symbols. Said once in
/// the log.
fn warn_without_fonts() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let mut dirs = vec![PathBuf::from("/usr/share/fonts"), PathBuf::from("/usr/local/share/fonts")];
        if let Some(h) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(h).join(".local/share/fonts"));
        }
        if !has_fonts(&dirs) {
            tracing::warn!("video: no fonts installed, so mpv shows no text on the TV (install font-dejavu)");
        }
    });
}

/// How to start mpv for one target.
pub struct Spec {
    /// The mpv program (`[mpv] program`, resolved).
    pub program: PathBuf,
    /// Output and decoding options (`--vo=…`, `--hwdec=…`, …).
    pub args: Vec<String>,
    /// The control socket (`state_dir/mpv.sock`; removed and created anew).
    pub socket: PathBuf,
    /// What to play.
    pub target: Target,
    /// Where to start (ms; 0: at the start).
    pub start_ms: u64,
    /// mpv volume 0–100 (cubic), and mute.
    pub volume: Option<(f64, bool)>,
    /// Environment for mpv (e.g. cache directories inside the sandbox).
    pub env: Vec<(String, String)>,
    /// Take the display (full screen, black at once); not for sound only
    /// (internet radio, where mpv writes the sound into a pipe).
    pub window: bool,
    /// The sound to start with: `Some(false)` moves away from an audio
    /// description (or another [`accessible_version`]) that mpv chose when
    /// the ordinary sound is there too (mpv takes the first of tracks in
    /// the same language, whatever their flags); `Some(true)` prefers the
    /// audio description; `None` leaves mpv's choice. With the preferred
    /// audio languages, which rank the tracks to switch to.
    pub accessible_audio: Option<(bool, Vec<String>)>,
    /// Subtitles "only forced": mpv starts without subtitles (`--sid=no`)
    /// and prmpd picks a forced track itself once the tracks are known,
    /// in the language of the sound, else in these languages (in order).
    pub forced_subs: Option<Vec<String>>,
    /// The display mode and profiles chosen for the picture, and the rules
    /// for adding profiles once mpv reports the decoder (videos only).
    pub picture: Option<super::picture::Plan>,
    /// Remove black bars by themselves (see [`super::view`]).
    pub black_bars: bool,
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
    /// Audio description (for the blind), or another version for
    /// accessibility, such as clear speech: see [`accessible_version`].
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub accessible: bool,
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

/// How the picture is decoded (from mpv's `hwdec-current`, `video-format`,
/// `video-params`, `container-fps` and the frame drop counters); empty
/// without a picture.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Decoder {
    /// mpv's hardware decoder in use (`drm`, `v4l2m2m`, …), `no` for software.
    pub hwdec: Option<String>,
    /// Codec, e.g. `hevc`, `h264`.
    pub codec: Option<String>,
    pub width: Option<u64>,
    pub height: Option<u64>,
    /// Pixel format of the decoded picture, e.g. `yuv420p10`.
    pub pixfmt: Option<String>,
    pub fps: Option<f64>,
    /// Frames dropped by the output (late) and by the decoder.
    pub dropped: Option<u64>,
    pub decoder_dropped: Option<u64>,
    /// Frames shown late (`vo-delayed-frame-count`).
    pub delayed: Option<u64>,
    /// Transfer function (`pq` and `hlg`: HDR).
    pub gamma: Option<String>,
}

impl Decoder {
    /// More than 8 bits per sample (`yuv420p10`, `p010`, …).
    pub fn ten_bit(&self) -> bool {
        self.pixfmt.as_deref().is_some_and(|p| ["10", "12", "p016"].iter().any(|b| p.contains(b)))
    }

    /// HDR (PQ or HLG), once the picture is known.
    pub fn hdr(&self) -> Option<bool> {
        self.gamma.as_deref().map(|g| g == "pq" || g == "hlg")
    }

    /// The HDR is HLG (broadcast HDR) rather than PQ.
    pub fn hlg(&self) -> bool {
        self.gamma.as_deref() == Some("hlg")
    }

    /// Decoded in software (or not known to be in hardware).
    pub fn software(&self) -> bool {
        self.hwdec.as_deref().is_none_or(|h| h.is_empty() || h == "no")
    }

    /// A one-line report ("hevc 3840x2160 10-bit 23.976 fps, software
    /// decoding"), and whether it is a warning: a picture this large
    /// decoded in software stutters on a small computer like the Pi.
    pub fn report(&self) -> Option<(String, bool)> {
        let codec = self.codec.as_deref()?;
        let (w, h) = (self.width?, self.height?);
        let mut line = format!("{codec} {w}x{h}");
        if let Some(p) = &self.pixfmt {
            line += &format!(" {p}");
        }
        if let Some(f) = self.fps.filter(|f| *f > 0.0) {
            line += &format!(" {f:.3} fps");
        }
        line += &match self.hwdec.as_deref() {
            Some(hw) if !self.software() => format!(", hardware decoding ({hw})"),
            _ => ", software decoding".into(),
        };
        let big = w >= 3840 || h >= 2160 || (codec == "hevc" && h >= 1080 && self.ten_bit());
        Some((line, big && self.software()))
    }
}

/// How mpv receives RTSP streams: ffmpeg's choice (see [`Mpv::start`]).
pub const RTSP_TRANSPORT: &str = "lavf";

/// mpv's own words when a file or stream cannot be opened, which say
/// nothing of why: the lines before them do.
const SAYS_NOTHING: [&str; 6] = [
    "[lavf] avformat_open_input() failed",
    "Failed to recognize file format.",
    "Exiting...",
    "Failed to open",
    "EDL: Could not open source file",
    "No video or audio streams selected.",
];

/// mpv's end-file errors that only say that opening failed. (The last one:
/// a pair of streams that both did not open.)
const OPENING_FAILED: [&str; 3] = ["unrecognized file format", "loading failed", "no audio or video data played"];

/// The parameters of a web address in a message, when they are longer than
/// this, are left out: an online video's fill the log with a thousand
/// characters, the public address of the connection among them.
const LONG_QUERY: usize = 80;

/// A message of mpv with its web addresses shortened ([`LONG_QUERY`]).
fn short_addresses(line: &str) -> String {
    let (mut out, mut rest) = (String::with_capacity(line.len()), line);
    while let Some(at) = ["http://", "https://"].iter().filter_map(|s| rest.find(s)).min() {
        let (before, url) = rest.split_at(at);
        let end = url.find(|c: char| c.is_whitespace() || matches!(c, '\'' | '"')).unwrap_or(url.len());
        let (url, after) = url.split_at(end);
        out += before;
        match url.split_once('?') {
            Some((page, query)) if query.len() > LONG_QUERY => {
                out += page;
                out += "?…";
            }
            _ => out += url,
        }
        rest = after;
    }
    out + rest
}

/// A message of mpv without its ffmpeg module (`[ffmpeg/demuxer] rtsp: …`
/// → `rtsp: …`; ffmpeg names its own part). mpv's own modules stay.
fn without_module(m: &str) -> &str {
    match m.strip_prefix('[').and_then(|r| r.split_once("] ")) {
        Some((module, rest)) if module == "ffmpeg" || module.starts_with("ffmpeg/") => rest,
        _ => m,
    }
}

/// mpv's last messages kept in [`State::messages`].
const MESSAGES_KEPT: usize = 8;

/// mpv's messages while it plays that go to the usual log, a minute.
const MESSAGES_LOGGED: u32 = 10;

/// A broadcast counts as just joined this long after the first message of
/// it ([`joins_late`]).
const JOINING: Duration = Duration::from_secs(5);

/// A live stream whose position has not moved on for this long waits for
/// data ([`State::dry_at`]).
const DRY: Duration = Duration::from_secs(1);

/// How many of mpv's messages went to the usual log this minute.
#[derive(Default)]
struct Said {
    since: Option<Instant>,
    logged: u32,
    left_out: u32,
}

impl Said {
    /// Whether a message at `now` goes to the usual log; when a new minute
    /// begins, how many did not in the one before is logged.
    fn log(&mut self, now: Instant) -> bool {
        if self.since.is_none_or(|t| now.duration_since(t) >= Duration::from_secs(60)) {
            if self.left_out > 0 {
                tracing::info!("mpv: {} more messages in that minute (in the debug log)", self.left_out);
            }
            *self = Said { since: Some(now), ..Default::default() };
        }
        if self.logged < MESSAGES_LOGGED {
            self.logged += 1;
            true
        } else {
            self.left_out += 1;
            false
        }
    }
}

/// What mpv reported last.
#[derive(Debug, Clone, Default, Serialize)]
pub struct State {
    pub position_ms: Option<u64>,
    pub duration_ms: Option<u64>,
    /// Paused, as shown: while prmpd holds playback still for a moment
    /// (see [`Mpv::reopen_audio`]) the state from before.
    pub paused: bool,
    /// mpv's own `pause`, as last reported.
    #[serde(skip)]
    pub mpv_paused: bool,
    /// prmpd holds playback still for a moment: `pause` changes are not shown.
    #[serde(skip)]
    pub hold: bool,
    /// `playback-restart` events so far (a seek has finished).
    #[serde(skip)]
    pub restarts: u64,
    #[serde(skip)]
    pub decoder: Decoder,
    /// The video track as the container describes it (before decoding).
    #[serde(skip)]
    pub video_track: Option<super::picture::Source>,
    /// Playback stands still although not paused: seeking, waiting for
    /// data, or not started yet (mpv's `core-idle`).
    pub idle: bool,
    /// When the position last moved on; `None` while it need not (paused,
    /// a jump, not started).
    #[serde(skip)]
    pub moved_at: Option<Instant>,
    /// A live stream plays without mpv's own waiting for data
    /// ([`super::NO_CACHE_PAUSE`]), so that [`State::idle`] is told from
    /// the position ([`State::dry_at`]).
    #[serde(skip)]
    pub plays_dry: bool,
    /// [`State::idle`] is set because the position does not move on.
    #[serde(skip)]
    pub dry: bool,
    /// The longest time the position stood still since asked last
    /// ([`Mpv::stood_still`]).
    #[serde(skip)]
    pub stood: Duration,
    /// Stops to wait for data so far, their time, and since when it waits
    /// now ([`super::smooth`]).
    #[serde(skip)]
    pub waits_for_data: (u32, Duration, Option<Instant>),
    /// Messages of a decoder that has joined a broadcast between two
    /// complete pictures ([`joins_late`]).
    #[serde(skip)]
    pub joining: u32,
    pub tracks: Vec<TrackInfo>,
    pub chapters: Vec<Chapter>,
    pub chapter: Option<i64>,
    pub disc_title: Option<i64>,
    pub disc_titles: Vec<DiscTitle>,
    /// Playback has started (a position was reported).
    pub started: bool,
    /// The yt-dlp hook waits until then: the site sends the video only
    /// after the time an ad would take ([`State::waits`]).
    #[serde(skip)]
    pub waits_until: Option<Instant>,
    /// How often mpv could not open the sound device: it then drops the
    /// sound track and plays on without ([`Mpv::keep_sound`]).
    #[serde(skip)]
    pub sound_lost: u32,
    /// The sound track last chosen.
    #[serde(skip)]
    pub sound_track: Option<i64>,
    #[serde(skip)]
    pub position_at: Option<Instant>,
    /// `end-file` reason: eof, stop, quit, error, …
    pub end: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// mpv's last error messages: the reason when it
    /// quits without one, say because the video output could not start.
    #[serde(skip)]
    pub messages: Vec<String>,
    /// Ended by us because playback never started (see `give_up`).
    #[serde(skip)]
    pub gave_up: bool,
    /// yt-dlp's error in mpv's yt-dlp hook (an online video it could not
    /// look up): mpv then opens the page itself and fails with
    /// "unrecognized file format", which says nothing.
    #[serde(skip)]
    pub ytdl_error: Option<OnlineError>,
    /// Since when mpv is paused, and how long it was paused before: a live
    /// channel is this far behind live.
    #[serde(skip)]
    pub paused_since: Option<Instant>,
    #[serde(skip)]
    pub paused_before: Duration,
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

/// yt-dlp's error in a line of mpv's yt-dlp hook (`[ytdl_hook] ERROR:
/// [youtube] ID: …`), without the prefixes.
fn ytdl_error(line: &str) -> Option<OnlineError> {
    let rest = line.strip_prefix("[ytdl_hook] ")?.trim().strip_prefix("ERROR:")?.trim();
    // "[youtube] 27is5tVlBHI: Sign in …": the extractor and the ID.
    let rest = match rest.strip_prefix('[').and_then(|r| r.split_once("] ")) {
        Some((_, r)) => r.split_once(": ").map_or(r, |(_, m)| m),
        None => rest,
    };
    (!rest.trim().is_empty()).then(|| OnlineError::said(rest))
}

impl State {
    /// When a live stream that does not move on counts as waiting for data.
    fn dry_at(&self) -> Option<Instant> {
        let watched = self.plays_dry && !self.idle && !self.mpv_paused && self.end.is_none();
        self.moved_at.filter(|_| watched).map(|t| t + DRY)
    }

    /// The position now, extrapolated from the last report while playing.
    pub fn position_now(&self) -> Option<u64> {
        let p = self.position_ms?;
        Some(match (self.paused || self.idle, self.position_at) {
            (false, Some(at)) => p + at.elapsed().as_millis() as u64,
            _ => p,
        })
    }

    /// How long the site still makes it wait before it starts; `None`: it
    /// does not (any more), or it plays.
    pub fn waits(&self) -> Option<Duration> {
        let left = self.waits_until.filter(|_| !self.started)?.saturating_duration_since(Instant::now());
        (!left.is_zero()).then_some(left)
    }

    /// Why mpv ended without playing: its `end-file` error, else its last
    /// error messages (the ALSA library's own chatter left out). When the
    /// error only says that opening failed ("unrecognized file format"),
    /// the messages before it say why (an RTSP server's refusal).
    pub fn failure(&self) -> Option<String> {
        let said: Vec<&str> = self
            .messages
            .iter()
            .map(|m| m.trim())
            .filter(|m| !m.is_empty() && !m.starts_with("ALSA lib") && !SAYS_NOTHING.iter().any(|n| m.starts_with(n)))
            .collect();
        let mut last: Vec<&str> = said[said.len().saturating_sub(2)..].iter().map(|m| without_module(m)).collect();
        last.dedup();
        let why = (!last.is_empty()).then(|| last.join("; "));
        match (&self.error, why) {
            (Some(e), Some(why)) if OPENING_FAILED.contains(&e.as_str()) => Some(format!("{e}: {why}")),
            (Some(e), _) => Some(e.clone()),
            (None, why) => why,
        }
    }

    /// The site refused to send a video at the addresses it had given out
    /// just before, or could not: another try gets new ones.
    pub fn refused(&self) -> bool {
        !self.started && self.messages.iter().any(|m| m.contains("HTTP error 403") || m.contains("HTTP error 5"))
    }

    /// The server did not let it have the video.
    pub fn forbidden(&self) -> bool {
        let no = |m: &String| m.contains("HTTP error 403") || m.contains("HTTP error 451");
        !self.started && self.messages.iter().any(no)
    }

    /// How a run that nobody here stopped came to its end, for the log.
    pub fn how_it_ended(&self) -> String {
        match (self.end.as_deref(), self.failure()) {
            (Some("eof"), _) => "at its end".into(),
            (Some("quit" | "stop"), _) => "mpv was told to quit, not by prmpd".into(),
            (_, Some(why)) => why,
            (Some(end), None) => format!("mpv says: {end}"),
            (None, None) => "mpv ended without giving a reason".into(),
        }
    }

    /// It played to its end, or into its last 5 % (the credits). `known`:
    /// its length if mpv did not say.
    pub fn watched(&self, known_ms: Option<u64>) -> bool {
        let length = self.duration_ms.or(known_ms).filter(|d| *d > 0);
        let at = self.position_ms.unwrap_or(0) as f64;
        self.end.as_deref() == Some("eof") || length.is_some_and(|d| at >= d as f64 * 0.95)
    }

    /// The message for a run that did not play.
    pub fn not_played(&self) -> String {
        if let Some(e) = &self.ytdl_error {
            return e.to_string();
        }
        match (&self.error, self.failure()) {
            (Some(_), Some(m)) => m,
            (Some(e), None) => e.clone(),
            (None, Some(m)) => format!("mpv could not play it: {m}"),
            (None, None) => "mpv could not play it".into(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum MpvError {
    /// The program could not be run (not installed, sandbox).
    #[error("cannot start mpv: {0}")]
    Spawn(std::io::Error),
    /// mpv runs but its socket never appeared.
    #[error("mpv did not open its control socket")]
    NoSocket,
    /// The site wants a sign-in: mpv was not started (`Plan::refused`).
    #[error(transparent)]
    Refused(OnlineError),
    /// mpv ended before it played (with its last error message).
    #[error("mpv could not play it ({0})")]
    Exited(String),
    /// mpv refused a command, or did not answer it in time.
    #[error("mpv: {0}")]
    Command(String),
    /// mpv has ended; nothing more can be sent.
    #[error("mpv has exited")]
    Gone,
}

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>;

/// A running mpv and its control connection. Shared (`Arc`); every method
/// may be called from any task.
pub struct Mpv {
    writer: tokio::sync::Mutex<tokio::net::unix::OwnedWriteHalf>,
    pending: Pending,
    next_id: AtomicU64,
    state: Arc<Mutex<State>>,
    changed: watch::Receiver<u64>,
    exited: watch::Receiver<bool>,
    /// What reads mpv's messages ([`read_messages`]).
    readers: Mutex<Vec<tokio::task::JoinHandle<()>>>,
    child: Mutex<Option<tokio::process::Child>>,
    /// Bumped by [`Mpv::reopen_audio_soon`]: only the last of a burst acts.
    audio_reopen: AtomicU64,
    /// Bumped when someone chooses a sound track, or none.
    audio_chosen: AtomicU64,
    /// Audio outputs reopened (`ao-reload`) so far.
    audio_reloads: AtomicU64,
    /// One change of pause, picture or audio output at a time: each looks
    /// at mpv's state, then acts on it.
    ctl: tokio::sync::Mutex<()>,
    /// The video track before the picture was switched off.
    last_vid: Mutex<Option<i64>>,
    /// See [`Spec::forced_subs`].
    forced_subs: Option<Vec<String>>,
    /// See [`Spec::accessible_audio`].
    accessible_audio: Option<(bool, Vec<String>)>,
    /// See [`Spec::picture`].
    plan: Mutex<Option<super::picture::Plan>>,
    /// mpv shows the picture (and its on-screen display).
    osd: bool,
    /// How the picture is shown (deinterlacing, aspect, zoom, quality).
    view: Mutex<super::view::View>,
    /// The scaling options at the start, for quality "normal" again.
    quality_base: Mutex<Option<Vec<Value>>>,
    /// Bumped by each black bar detection: an older one gives up.
    bars_run: AtomicU64,
    /// Bumped each time the information on the TV is switched on or off.
    statistics_run: AtomicU64,
    /// When it was last said that mpv does not answer.
    silent: Mutex<Option<Instant>>,
    /// Bumped by each card on the TV, and by each number: only the last
    /// one's timer hides it.
    card_run: AtomicU64,
    number_run: AtomicU64,
    /// An information page lies over the picture and takes the cards.
    cover: Mutex<Option<Cover>>,
    /// The TV guide's list is over the picture's lower part: the cards go
    /// above it.
    guide_open: AtomicBool,
    /// What plays, for the cards (set by the player).
    label: Mutex<Label>,
    /// Itself, for timers that outlive a call.
    me: std::sync::Weak<Mpv>,
}

/// What plays, as the cards on the TV name it.
#[derive(Debug, Clone, Default)]
struct Label {
    title: String,
    /// A live channel: no position, but how far behind live.
    live: bool,
    lang: crate::words::Lang,
}

/// Shows a card in mpv's place, for so many milliseconds; false: it does
/// not cover the picture any more.
pub type Cover = Arc<dyn Fn(&super::card::Card, u64) -> bool + Send + Sync>;

/// What prmp draws over mpv's picture, each in an overlay of its own, from
/// the lowest up. (A page covering the picture is a bitmap:
/// [`PICTURE_OVERLAY`].)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    Guide,
    Teletext,
    Card,
    /// A number being typed: beside a card, not in its place.
    Number,
}

impl Overlay {
    fn id(self) -> u64 {
        match self {
            Overlay::Teletext => 45,
            Overlay::Guide => 47,
            Overlay::Card => 48,
            Overlay::Number => 49,
        }
    }

    fn layer(self) -> i64 {
        match self {
            Overlay::Guide => 10,
            Overlay::Teletext => 11,
            Overlay::Card => 20,
            Overlay::Number => 21,
        }
    }
}

/// The id of mpv's bitmap overlay for a page covering the picture.
pub const PICTURE_OVERLAY: u64 = 46;

/// mpv says this when it cannot open the sound device.
const SOUND_LOST: &str = "Could not open/initialize audio device";

/// After this long each, the sound device is tried again.
const SOUND_AGAIN: [Duration; 7] = [
    Duration::from_millis(700),
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
    Duration::from_secs(8),
    Duration::from_secs(15),
    Duration::from_secs(30),
];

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
    "hwdec-current",
    "video-format",
    "video-params",
    "container-fps",
    "frame-drop-count",
    "decoder-frame-drop-count",
    "vo-delayed-frame-count",
    "paused-for-cache",
];

/// What mpv holds of a live channel ahead of the picture.
#[derive(Debug, Clone, Copy)]
pub struct LiveBuffer {
    /// Seconds, by mpv's timestamps (0 when it does not know them).
    pub ahead: f64,
    pub bytes: u64,
    /// `--demuxer-max-bytes`.
    pub max: Option<u64>,
}

/// See [`Mpv::live_buffer`]: from mpv's `demuxer-cache-state` and
/// `demuxer-max-bytes`. Full: within 1/16 of the limit (mpv stops a
/// little past it).
fn live_ahead_of(state: &Value, max: Option<u64>) -> Option<f64> {
    if state.get("eof").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let fw = state.get("fw-bytes").and_then(Value::as_u64).unwrap_or(0);
    if max.is_some_and(|m| m > 0 && fw >= m - m / 16) {
        return None;
    }
    Some(state.get("cache-duration").and_then(Value::as_f64).unwrap_or(0.0).max(0.0))
}

/// See [`Mpv::standstill`]: whether data come, whether the sound goes on,
/// and whether there is any.
fn standstill_text(data: bool, sound: bool, has_sound: bool, cache: &Value) -> String {
    let held = cache["cache-duration"].as_f64().unwrap_or(0.0);
    let what = match (sound, data) {
        (true, _) => "the sound goes on, the picture does not (the display, or no picture data)",
        (_, false) => "nothing comes from the source",
        _ if has_sound => "data come, sound and picture stand (the sound output, or no sound data)",
        _ => "data come, but nothing plays (the display or the sound output)",
    };
    let streams: Vec<String> = cache["ts-per-stream"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| Some(format!("{} {:.1} s", s["type"].as_str()?, s["cache-duration"].as_f64().unwrap_or(0.0))))
        .collect();
    let streams = if streams.is_empty() { String::new() } else { format!(": {}", streams.join(", ")) };
    format!("{what}; mpv holds {held:.1} s{streams}")
}

/// Drop counters change with every late frame: a status event only every
/// this many (and at the first).
const DROPS_PER_EVENT: u64 = 50;

fn ms(v: &Value) -> Option<u64> {
    v.as_f64().filter(|s| *s >= 0.0).map(|s| (s * 1000.0) as u64)
}

fn apply(st: &mut State, name: &str, data: &Value) -> bool {
    match name {
        "time-pos" => {
            // mpv reports null when the file ends: keep the last position,
            // which is where playback stopped.
            let Some(p) = ms(data) else { return false };
            let now = Instant::now();
            // Before the first restart it is only getting ready.
            if st.restarts > 0 && st.position_ms != Some(p) {
                if let Some(t) = st.moved_at.filter(|_| !st.mpv_paused) {
                    st.stood = st.stood.max(now.duration_since(t));
                }
                st.moved_at = Some(now);
            }
            st.position_ms = Some(p);
            st.position_at = Some(now);
            if std::mem::take(&mut st.dry) {
                st.idle = false; // data again
                return true;
            }
            return !std::mem::replace(&mut st.started, true);
        }
        "duration" => st.duration_ms = ms(data),
        "pause" => {
            st.mpv_paused = data.as_bool().unwrap_or(false);
            st.moved_at = None;
            match (st.mpv_paused, st.paused_since) {
                (true, None) => st.paused_since = Some(Instant::now()),
                (false, Some(t)) => {
                    st.paused_before += t.elapsed();
                    st.paused_since = None;
                }
                _ => {}
            }
            if st.hold || st.paused == st.mpv_paused {
                return false;
            }
            st.paused = st.mpv_paused;
        }
        "hwdec-current" => st.decoder.hwdec = data.as_str().map(str::to_string),
        "video-format" => st.decoder.codec = data.as_str().filter(|s| !s.is_empty()).map(str::to_string),
        "video-params" => {
            let d = &mut st.decoder;
            d.width = data["w"].as_u64();
            d.height = data["h"].as_u64();
            // With hardware decoding `pixelformat` names the hardware
            // surface (drm_prime); `hw-pixelformat` the format inside.
            d.pixfmt = data["hw-pixelformat"].as_str().or(data["pixelformat"].as_str()).map(str::to_string);
            d.gamma = data["gamma"].as_str().map(str::to_string);
        }
        "container-fps" => st.decoder.fps = data.as_f64(),
        "frame-drop-count" | "decoder-frame-drop-count" | "vo-delayed-frame-count" => {
            let d = &mut st.decoder;
            let slot = match name {
                "frame-drop-count" => &mut d.dropped,
                "decoder-frame-drop-count" => &mut d.decoder_dropped,
                _ => &mut d.delayed,
            };
            let (old, new) = (slot.unwrap_or(0), data.as_u64());
            *slot = new;
            let new = new.unwrap_or(0);
            return (old == 0) != (new == 0) || old / DROPS_PER_EVENT != new / DROPS_PER_EVENT;
        }
        "paused-for-cache" => {
            let w = &mut st.waits_for_data;
            if data.as_bool().unwrap_or(false) {
                if w.2.is_none() {
                    *w = (w.0 + 1, w.1, Some(Instant::now()));
                }
            } else if let Some(t) = w.2.take() {
                w.1 += t.elapsed();
            }
            return false;
        }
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
            let videos: Vec<&Value> =
                data.as_array().map(|a| a.iter().filter(|t| t["type"] == "video").collect()).unwrap_or_default();
            st.video_track = videos
                .iter()
                .find(|t| t["selected"].as_bool() == Some(true))
                .or(videos.first())
                .filter(|t| t["albumart"].as_bool() != Some(true))
                .and_then(|t| {
                    Some(super::picture::Source {
                        width: t["demux-w"].as_u64()? as u32,
                        height: t["demux-h"].as_u64()? as u32,
                        fps: t["demux-fps"].as_f64(),
                        interlaced: false,
                        codec: t["codec"].as_str().map(str::to_string),
                        hdr: None,
                        hlg: false,
                    })
                });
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
                                accessible: accessible_version(t),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            if let Some(t) = st.tracks.iter().find(|t| t.kind == "audio" && t.selected) {
                st.sound_track = Some(t.id);
            }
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

/// mpv is gone: a moment for what it said last. (A program it started may
/// hold its outputs open for longer.)
async fn last_words(readers: Vec<tokio::task::JoinHandle<()>>) {
    let _ = tokio::time::timeout(Duration::from_millis(300), async {
        for r in readers {
            let _ = r.await;
        }
    })
    .await;
}

/// The oldest mpv prmpd is made for: the first whose yt-dlp hook waits until
/// a site sends a video.
pub const OLDEST: (u32, u32) = (0, 42);

/// The version of the mpv at `program`, if it runs.
pub fn version(program: &Path) -> Option<(u32, u32)> {
    let out = std::process::Command::new(program).arg("--version").output().ok().filter(|o| o.status.success())?;
    version_in(&String::from_utf8_lossy(&out.stdout))
}

/// `mpv v0.42.0 Copyright …`, also without the `v` (as distributions build
/// it) or with more after the number.
fn version_in(said: &str) -> Option<(u32, u32)> {
    let mut v = said.strip_prefix("mpv ")?.trim_start_matches('v').split('.');
    let mut number = || v.next()?.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok();
    Some((number()?, number()?))
}

/// How long mpv's yt-dlp hook waits for the site, from its message
/// (`[ytdl_hook] Waiting 5.98 seconds for the stream to become available...`).
fn hook_waits(line: &str) -> Option<Duration> {
    let rest = line.strip_prefix("[ytdl_hook] Waiting ")?;
    let secs: f64 = rest.split_whitespace().next()?.parse().ok()?;
    (!secs.is_nan()).then(|| Duration::from_secs_f64(secs.clamp(0.0, 3600.0)))
}

/// Whether a message is of the usual ones when the player joins a running
/// broadcast between two complete pictures: until the next one the decoders
/// miss what came before, and FFmpeg names the parts of the stream that are
/// neither picture nor sound (data services for the TV set's own browser).
/// None of it is a fault; later on the same words are.
fn joins_late(line: &str) -> bool {
    const DECODER: [&str; 24] = [
        // H.264
        "non-existing PPS",
        "non-existing SPS",
        "decode_slice_header error",
        "no frame!",
        "mmco: unref short failure",
        "co located POCs unavailable",
        "reference picture missing",
        "Missing reference picture",
        "Reference picture missing",
        "Frame num gap",
        "number of reference frames",
        "illegal short term buffer state",
        // H.265
        "PPS id out of range",
        "PPS 0 does not exist",
        "SPS 0 does not exist",
        "VPS 0 does not exist",
        "Could not find ref with POC",
        "Error parsing NAL unit",
        "First slice in a frame missing",
        // MPEG-2, and the sound
        "Invalid frame dimensions 0x0",
        "first frame is no keyframe",
        "Header missing",
        "incomplete frame",
        "frame sync error",
    ];
    // "[ffmpeg] NULL:" is a parser, before any decoder.
    if ["[ffmpeg/video]", "[ffmpeg/audio]", "[ffmpeg] NULL:"].iter().any(|p| line.starts_with(p)) {
        return DECODER.iter().any(|m| line.contains(m));
    }
    line.starts_with("[ffmpeg/demuxer]")
        && ((line.contains("Could not find codec parameters for stream") && line.contains("(Unknown: none"))
            || line.contains("Consider increasing the value for the 'analyzeduration'"))
}

/// Read what mpv says until it is gone: logged, and the last lines kept for
/// [`State::failure`]. mpv writes to stdout, and nothing but messages
/// (`--quiet`); the libraries it uses (ALSA, Mesa) write to stderr. `news`:
/// one of them changed the state. `live`: of a broadcast.
async fn read_messages(
    from: impl AsyncRead + Unpin,
    live: bool,
    state: Arc<Mutex<State>>,
    news: Arc<tokio::sync::Notify>,
) {
    let mut from = BufReader::new(from);
    let mut said = Said::default();
    // When it began to join a broadcast.
    let mut begun = None;
    let mut buf = Vec::new();
    // Lines as bytes: one that is not UTF-8 (a file name, a library's
    // message) must not end the reading.
    while from.read_until(b'\n', &mut buf).await.is_ok_and(|n| n > 0) {
        let l = short_addresses(String::from_utf8_lossy(&buf).trim_end_matches(['\n', '\r']));
        buf.clear();
        let mut st = state.lock().unwrap();
        if let Some(e) = ytdl_error(&l) {
            st.ytdl_error = Some(e);
        }
        if let Some(wait) = hook_waits(&l) {
            st.waits_until = Some(Instant::now() + wait);
            news.notify_one();
        }
        if l.contains(SOUND_LOST) {
            st.sound_lost += 1;
            news.notify_one();
        }
        if live && joins_late(&l) && begun.get_or_insert_with(Instant::now).elapsed() < JOINING {
            tracing::debug!("mpv: {l}");
            st.joining += 1;
            continue;
        }
        // Once it plays, a damaged stream can make the decoder complain many
        // times a second: only the first few a minute in the usual log, the
        // rest in the debug log.
        if !st.started || said.log(Instant::now()) {
            tracing::info!("mpv: {l}");
        } else {
            tracing::debug!("mpv: {l}");
        }
        if st.messages.len() == MESSAGES_KEPT {
            st.messages.remove(0);
        }
        st.messages.push(l);
    }
}

impl Mpv {
    /// Start mpv and connect to it.
    pub async fn start(spec: &Spec) -> Result<Arc<Mpv>, MpvError> {
        let _ = std::fs::remove_file(&spec.socket);
        let mut cmd = tokio::process::Command::new(&spec.program);
        cmd.arg("--no-config")
            // Errors ([`read_messages`]), no status line, no keys from the
            // terminal. `--no-terminal` would silence the messages too.
            // Warnings of the streams too: a video or sound stream that
            // fails while the other plays on (an HTTP error) is only a
            // warning. The yt-dlp hook says that it waits until the site
            // sends a video.
            .arg("--quiet")
            .arg("--input-terminal=no")
            .arg("--msg-level=all=error,ao=warn,spdif=warn,stream=warn,ffmpeg=warn,ytdl_hook=info")
            .arg(format!("--input-ipc-server={}", spec.socket.display()))
            .arg("--idle=no")
            .arg("--keep-open=no")
            .arg("--input-default-bindings=no")
            .arg("--input-vo-keyboard=no")
            .arg("--save-position-on-quit=no")
            // RTSP as ffmpeg chooses: UDP first, TCP if the server wants
            // it. mpv's own default is TCP only (RTP inside the RTSP
            // connection), which a FRITZ!Box refuses ("461 Unsupported
            // Transport"). `[mpv] args` can still choose.
            .arg(format!("--rtsp-transport={RTSP_TRANSPORT}"));
        if spec.window {
            warn_without_fonts();
            cmd.arg("--fullscreen")
                // Take the display at once (black), not only once the disc or
                // stream is open: prmpd can write on it from the start.
                .arg("--force-window=immediate")
                // prmpd draws its own card on a jump.
                .arg("--osd-on-seek=no");
        }
        if let Some(p) = &spec.picture {
            cmd.args(p.args());
        }
        if spec.start_ms > 0 {
            cmd.arg(format!("--start={:.3}", spec.start_ms as f64 / 1000.0));
        }
        if let Some((v, mute)) = spec.volume {
            cmd.arg(format!("--volume={v:.1}")).arg(format!("--mute={}", if mute { "yes" } else { "no" }));
        }
        cmd.args(&spec.args);
        // After `--ytdl-raw-options` there (which it adds to).
        if let Some(info) = spec.picture.as_ref().and_then(|p| p.ytdl_info.as_ref()) {
            cmd.arg(format!("--ytdl-raw-options-append=load-info-json={}", info.display()));
        }
        if let Some(c) = spec.picture.as_ref().and_then(|p| p.ytdl_cookies.as_ref()) {
            cmd.arg(format!("--ytdl-raw-options-append=cookies={}", c.display()));
        }
        if let Some(f) = spec.picture.as_ref().and_then(|p| p.ytdl_format.as_ref()) {
            cmd.arg(format!("--ytdl-format={f}"));
        }
        // HDR passthrough: after `[mpv] args`, whose decoding and output
        // options it replaces for this film.
        if let Some(p) = &spec.picture {
            cmd.args(&p.hdr_args);
        }
        cmd.args(spec.target.args());
        cmd.envs(spec.env.iter().map(|(k, v)| (k.as_str(), v.as_str())));
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        let mut child = cmd.spawn().map_err(MpvError::Spawn)?;
        let live = matches!(spec.target, Target::Stream(_));
        let plays_dry = spec.args.iter().any(|a| a == super::NO_CACHE_PAUSE);
        let state = Arc::new(Mutex::new(State { plays_dry, ..Default::default() }));
        let news = Arc::new(tokio::sync::Notify::new());
        let mut readers = Vec::new();
        if let Some(out) = child.stdout.take() {
            readers.push(tokio::spawn(read_messages(out, live, state.clone(), news.clone())));
        }
        if let Some(err) = child.stderr.take() {
            readers.push(tokio::spawn(read_messages(err, live, state.clone(), news.clone())));
        }
        let stream = match connect(&spec.socket, &mut child).await {
            Ok(s) => s,
            Err(MpvError::Exited(status)) => {
                last_words(readers).await;
                let st = state.lock().unwrap().clone();
                return Err(MpvError::Exited(st.failure().unwrap_or(status)));
            }
            Err(e) => {
                let _ = child.kill().await;
                return Err(e);
            }
        };
        let (read, write) = stream.into_split();
        let (ctx, crx) = watch::channel(0u64);
        let (etx, erx) = watch::channel(false);
        let mpv = Arc::new_cyclic(|me| Mpv {
            me: me.clone(),
            card_run: AtomicU64::new(0),
            number_run: AtomicU64::new(0),
            cover: Mutex::default(),
            guide_open: AtomicBool::new(false),
            label: Mutex::new(Label::default()),
            writer: tokio::sync::Mutex::new(write),
            pending: Arc::default(),
            next_id: AtomicU64::new(1),
            state,
            changed: crx,
            exited: erx,
            child: Mutex::new(Some(child)),
            readers: Mutex::new(readers),
            audio_reopen: AtomicU64::new(0),
            audio_chosen: AtomicU64::new(0),
            audio_reloads: AtomicU64::new(0),
            ctl: tokio::sync::Mutex::new(()),
            last_vid: Mutex::new(None),
            forced_subs: spec.forced_subs.clone(),
            accessible_audio: spec.accessible_audio.clone(),
            plan: Mutex::new(spec.picture.clone()),
            osd: spec.window,
            view: Mutex::new(super::view::View::from_args(&spec.args)),
            quality_base: Mutex::new(None),
            bars_run: AtomicU64::new(0),
            statistics_run: AtomicU64::new(0),
            silent: Mutex::default(),
        });
        // Reader: replies and events.
        {
            let pending = mpv.pending.clone();
            let state = mpv.state.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(read).lines();
                loop {
                    let dry_at = state.lock().unwrap().dry_at();
                    let line = tokio::select! {
                        l = lines.next_line() => l,
                        () = tokio::time::sleep_until(dry_at.unwrap_or_else(Instant::now).into()), if dry_at.is_some() => {
                            let mut st = state.lock().unwrap();
                            (st.idle, st.dry) = (true, true);
                            drop(st);
                            ctx.send_modify(|n| *n += 1);
                            continue;
                        }
                        () = news.notified() => {
                            ctx.send_modify(|n| *n += 1);
                            continue;
                        }
                    };
                    let Ok(Some(line)) = line else { break };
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
                            Some("playback-restart") => {
                                st.restarts += 1;
                                true
                            }
                            Some("seek") => {
                                st.moved_at = None;
                                true
                            }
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
            let _ = mpv.command(json!(["observe_property", i + 1, p])).await;
        }
        if mpv.forced_subs.is_some() || mpv.accessible_audio.is_some() {
            tokio::spawn(mpv.clone().tracks_at_start());
        }
        tokio::spawn(mpv.clone().keep_sound());
        if spec.window {
            tokio::spawn(mpv.clone().report_decoder());
            tokio::spawn(mpv.clone().report_sound());
            tokio::spawn(mpv.clone().report_choppy());
            if spec.black_bars {
                tokio::spawn(mpv.clone().remove_black_bars(false));
            }
        }
        Ok(mpv)
    }

    /// Wait (at most `limit`) until `f` holds for the reported state.
    pub async fn wait_for(&self, limit: Duration, f: impl Fn(&State) -> bool) -> bool {
        let mut ch = self.changes();
        tokio::time::timeout(limit, async {
            loop {
                if f(&self.state()) {
                    return true;
                }
                if ch.changed().await.is_err() {
                    return f(&self.state());
                }
            }
        })
        .await
        .unwrap_or(false)
    }

    /// Subtitles "only forced": once the tracks are known, a forced track
    /// in the language of the sound (else of the preferred languages).
    /// Only once mpv has chosen its tracks: an audio track is selected,
    /// or its first `playback-restart` came (which may have passed before
    /// prmpd connected). mpv sends its events before what changed, so the
    /// sound it chose can come a moment after that. Not on `started`: mpv 0.41 reports a position
    /// already at `file-loaded`, before it selects any track. Without
    /// sound, the first position must do; the check below repeats the
    /// choice if mpv's own selection came later. Always with the track
    /// list: a `playback-restart` seen before it would find nothing to
    /// choose from.
    ///
    /// The sound first (see [`Spec::accessible_audio`]): the forced
    /// subtitles follow its language.
    async fn tracks_at_start(self: Arc<Self>) {
        let known = |s: &State| {
            s.end.is_some()
                || (!s.tracks.is_empty()
                    && (s.restarts > 0
                        || s.tracks.iter().any(|t| t.kind == "audio" && t.selected)
                        || (s.started && !s.tracks.iter().any(|t| t.kind == "audio"))))
        };
        if !self.wait_for(Duration::from_secs(60), known).await || self.has_exited() {
            return;
        }
        let sound = |s: &State| {
            let mut audio = s.tracks.iter().filter(|t| t.kind == "audio").peekable();
            audio.peek().is_none() || audio.any(|t| t.selected)
        };
        self.wait_for(Duration::from_secs(1), sound).await;
        if let Some((want, langs)) = &self.accessible_audio {
            let st = self.state();
            if let Some(pick) = audio_version(&st.tracks, *want, langs) {
                let from = st.tracks.iter().find(|t| t.kind == "audio" && t.selected);
                tracing::info!(
                    "sound: track {pick} instead of {} ({})",
                    from.map_or(0, |t| t.id),
                    if *want { "audio description preferred" } else { "not the audio description" }
                );
                let _ = self.set("aid", json!(pick)).await;
                let taken = |s: &State| s.tracks.iter().any(|t| t.kind == "audio" && t.id == pick && t.selected);
                self.wait_for(Duration::from_secs(1), taken).await;
            }
        }
        if self.forced_subs.is_none() {
            return;
        }
        for _ in 0..3 {
            let st = self.state();
            let audio = st.tracks.iter().find(|t| t.kind == "audio" && t.selected).map(|t| t.id);
            let Some(pick) = self.choose_forced_subs(audio).await else { return };
            let shown = |s: &State| s.tracks.iter().any(|t| t.kind == "sub" && t.id == pick && t.selected);
            if self.wait_for(Duration::from_secs(1), shown).await || self.has_exited() {
                return;
            }
        }
        tracing::debug!("forced subtitles: mpv did not take the track");
    }

    /// With subtitles "only forced": choose the forced track for the audio
    /// track `audio` (after the sound changed), unless the user chose a
    /// full subtitle track.
    /// Returns the track chosen, if any.
    pub async fn choose_forced_subs(&self, audio: Option<i64>) -> Option<i64> {
        let langs = self.forced_subs.as_ref()?;
        let st = self.state();
        if st.tracks.iter().any(|t| t.kind == "sub" && t.selected && !t.forced) {
            return None;
        }
        let pick = forced_sub(&st.tracks, audio, langs);
        tracing::debug!("forced subtitles: {pick:?}");
        let _ = self.set("sid", pick.map(|id| json!(id)).unwrap_or(json!("no"))).await;
        pick
    }

    /// Log once how the picture is decoded, and warn where a large picture
    /// is decoded in software.
    async fn report_decoder(self: Arc<Self>) {
        let complete = |s: &State| {
            s.end.is_some() || (s.decoder.hwdec.is_some() && s.decoder.pixfmt.is_some() && s.decoder.report().is_some())
        };
        if !self.wait_for(Duration::from_secs(120), complete).await {
            return;
        }
        let d = self.state().decoder;
        let Some((line, warn)) = d.report() else { return };
        if warn {
            tracing::warn!(
                "software decoding of {}x{} {}: playback may stutter; see INSTALL.md (Video performance)",
                d.width.unwrap_or(0),
                d.height.unwrap_or(0),
                d.codec.as_deref().unwrap_or("video")
            );
        }
        // Profiles known only now (HDR; a stream's codec): set while playing.
        let more = self.plan.lock().unwrap().as_ref().map(|p| p.more_profiles(&d));
        if let Some((new, sets)) = more.filter(|m| !m.0.is_empty()) {
            for (name, value) in &sets {
                if let Err(e) = self.command(json!(["set", name, value])).await {
                    tracing::warn!("mpv profile option {name}={value}: {e}");
                }
            }
            if let Some(p) = self.plan.lock().unwrap().as_mut() {
                p.picture.profiles.extend(new.iter().map(|s| s.to_string()));
            }
            tracing::info!("mpv profile {} added while playing", new.join("+"));
        }
        let picture = self.picture();
        let how = match &picture {
            Some(p) => format!(
                "; display {}; profiles {}",
                p.mode.as_deref().unwrap_or("as it is (TV's preferred mode)"),
                if p.profiles.is_empty() { "none".to_string() } else { p.profiles.join("+") }
            ),
            None => String::new(),
        };
        tracing::info!("video: {line}{how}");
    }

    /// Log when it did not play smoothly, and what the player was busy with
    /// then ([`super::smooth`]).
    async fn report_choppy(self: Arc<Self>) {
        use super::smooth::{Counts, EVERY, Machine, Smooth};
        let mut smooth = Smooth::default();
        let tell = |c: super::smooth::Choppy| tracing::info!("video: {c}");
        let mut exited = self.exited.clone();
        loop {
            let ended = tokio::time::timeout(EVERY, exited.wait_for(|e| *e)).await.is_ok();
            if ended {
                smooth.end().into_iter().for_each(tell);
                return;
            }
            let st = self.state();
            let (waits, waited, now) = st.waits_for_data;
            let counts = Counts {
                dropped: st.decoder.dropped.unwrap_or(0),
                decoder: st.decoder.decoder_dropped.unwrap_or(0),
                waits,
                waited: waited + now.map_or(Duration::ZERO, |t| t.elapsed()),
            };
            smooth.look(counts, st.restarts, !st.mpv_paused, st.position_ms.unwrap_or(0)).into_iter().for_each(tell);
            let Some(c) = smooth.now() else { continue };
            let held = self.command(json!(["get_property", "demuxer-cache-duration"])).await.ok();
            c.saw(held.and_then(|v| v.as_f64()));
            if c.machine.is_none() {
                c.machine = tokio::task::spawn_blocking(Machine::look).await.ok();
            }
        }
    }

    /// Log once where the sound goes.
    async fn report_sound(self: Arc<Self>) {
        let playing = |s: &State| s.end.is_some() || s.restarts > 0;
        if !self.wait_for(Duration::from_secs(120), playing).await || self.has_exited() {
            return;
        }
        // The device is opened with the first sound decoded.
        tokio::time::sleep(Duration::from_secs(2)).await;
        let get = async |p: &str| self.command(json!(["get_property", p])).await.unwrap_or_default();
        let (out, params) = (get("current-ao").await, get("audio-out-params").await);
        let text = |v: &Value| v.as_str().unwrap_or("?").to_string();
        match out.as_str() {
            Some(ao) => tracing::info!(
                "sound: {ao}, {} {} {} Hz",
                text(&params["format"]),
                text(&params["channels"]),
                params["samplerate"]
            ),
            None if self.state().tracks.iter().any(|t| t.kind == "audio") => {
                tracing::info!("sound: none (switched off, or no device)")
            }
            None => tracing::debug!("sound: the video has none"),
        }
    }

    /// Someone chooses the sound track, or none.
    pub fn choosing_audio(&self) {
        self.audio_chosen.fetch_add(1, Ordering::SeqCst);
    }

    /// If mpv cannot open the sound device, say because the TV's HDMI link
    /// is just coming back, it lets go of the sound track and plays on:
    /// silent until the end, whatever is done to the volume. The track is
    /// chosen again, which opens the device, after a moment and a few times
    /// more.
    async fn keep_sound(self: Arc<Self>) {
        let mut seen = 0;
        loop {
            if !self.wait_for(Duration::MAX, |s| s.end.is_some() || s.sound_lost > seen).await || self.has_exited() {
                return;
            }
            if self.state().sound_lost <= seen {
                return; // the end
            }
            let chosen = self.audio_chosen.load(Ordering::SeqCst);
            let mut back = false;
            for wait in SOUND_AGAIN {
                tokio::time::sleep(wait).await;
                let st = self.state();
                if self.has_exited() {
                    return;
                }
                if self.audio_chosen.load(Ordering::SeqCst) != chosen {
                    break;
                }
                let audio: Vec<_> = st.tracks.iter().filter(|t| t.kind == "audio").collect();
                let before = audio.iter().find(|t| Some(t.id) == st.sound_track);
                let Some(t) = before.or(audio.first()) else { continue };
                if !audio.iter().any(|t| t.selected) {
                    let _ = self.set("aid", json!(t.id)).await;
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
                let open = self.command(json!(["get_property", "current-ao"])).await.is_ok_and(|v| v.is_string());
                if open && self.state().sound_lost == st.sound_lost {
                    back = true;
                    break;
                }
            }
            if back {
                tracing::info!("the sound device could not be opened; it can be now, and the sound is back");
            } else if self.audio_chosen.load(Ordering::SeqCst) == chosen {
                tracing::warn!("no sound: mpv cannot open the sound device (see the mpv: lines above)");
            }
            seen = self.state().sound_lost;
        }
    }

    /// The display mode and profiles mpv shows this video with.
    pub fn picture(&self) -> Option<super::picture::Picture> {
        self.plan.lock().unwrap().as_ref().map(|p| p.picture.clone())
    }

    /// Send one IPC command (a JSON array, e.g. `["seek", 10]`) and wait
    /// for its answer's `data`.
    pub async fn command(&self, args: Value) -> Result<Value, MpvError> {
        if *self.exited.borrow() {
            return Err(MpvError::Gone);
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().unwrap().insert(id, tx);
        let mut line = serde_json::to_vec(&json!({"command": &args, "request_id": id})).unwrap();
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
                let mut said = self.silent.lock().unwrap();
                if said.is_none_or(|t| t.elapsed() >= Duration::from_secs(60)) {
                    *said = Some(Instant::now());
                    tracing::warn!("mpv does not answer (asked for: {})", asked(&args));
                }
                Err(MpvError::Command("no answer".into()))
            }
        }
    }

    /// Set a property (`set_property`).
    pub async fn set(&self, prop: &str, value: Value) -> Result<(), MpvError> {
        self.command(json!(["set_property", prop, value])).await.map(|_| ())
    }

    /// What mpv reported last.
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
        if let Some(mut c) = child
            && tokio::time::timeout(Duration::from_secs(5), c.wait()).await.is_err()
        {
            let _ = c.kill().await;
        }
        let readers = std::mem::take(&mut *self.readers.lock().unwrap());
        last_words(readers).await;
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
            let _ctl = mpv.ctl.lock().await;
            if mpv.audio_reopen.load(Ordering::SeqCst) == generation {
                mpv.reopen_audio().await;
            }
        });
    }

    /// Whether an online video is live, as yt-dlp said before the start
    /// (`None`: not asked).
    pub fn live(&self) -> Option<bool> {
        self.plan.lock().unwrap().as_ref().and_then(|p| p.live)
    }

    /// Audio outputs reopened so far.
    pub fn audio_reloads(&self) -> u64 {
        self.audio_reloads.load(Ordering::SeqCst)
    }

    /// How long this mpv has been paused in all, the current pause
    /// included: for a live channel, how far behind live it plays (a
    /// source sends in real time; playback never catches up). Measured
    /// by prmpd, as mpv's cache times are not known for every stream.
    pub fn time_paused(&self) -> Duration {
        let st = self.state.lock().unwrap();
        st.paused_before + st.paused_since.map_or(Duration::ZERO, |t| t.elapsed())
    }

    /// A live channel: what mpv holds of it ahead of the picture. `None`
    /// once mpv stopped reading it, its memory for it full
    /// (`--demuxer-max-bytes`) or the stream ended: the source has given it
    /// up by then (an RTSP server ends the session a minute after the last
    /// read, a UDP buffer overflows, HLS segments expire), so only live can
    /// follow. Unknown (nothing open yet): nothing held, as if kept.
    pub async fn live_buffer(&self) -> Option<LiveBuffer> {
        let Ok(state) = self.command(json!(["get_property", "demuxer-cache-state"])).await else {
            return Some(LiveBuffer { ahead: 0.0, bytes: 0, max: None });
        };
        let max = self.command(json!(["get_property", "demuxer-max-bytes"])).await.ok().and_then(|v| v.as_u64());
        let bytes = state.get("fw-bytes").and_then(Value::as_u64).unwrap_or(0);
        live_ahead_of(&state, max).map(|ahead| LiveBuffer { ahead, bytes, max })
    }

    /// The longest time playback stood still by itself since this was asked
    /// last, if long enough to be seen.
    pub fn stood_still(&self) -> Option<Duration> {
        const SEEN: Duration = Duration::from_millis(400);
        let stood = std::mem::take(&mut self.state.lock().unwrap().stood);
        (stood >= SEEN).then_some(stood)
    }

    /// Playback stands still though it should not: what mpv says of it, for
    /// the log. Whether data come, and whether the sound goes on, tells a
    /// source that stopped from an output that is stuck.
    pub async fn standstill(&self) -> String {
        let get = async |p: &str| self.command(json!(["get_property", p])).await;
        let waiting = match get("paused-for-cache").await {
            Err(MpvError::Command(e)) if e == "no answer" => return "mpv does not answer".into(),
            v => v.ok().and_then(|v| v.as_bool()).unwrap_or(false),
        };
        let pos = async |p: &str| get(p).await.ok().and_then(|v| v.as_f64());
        // Where the sound is, and to where data have come.
        let before = (pos("audio-pts").await, pos("demuxer-cache-time").await);
        tokio::time::sleep(Duration::from_millis(500)).await;
        let after = (pos("audio-pts").await, pos("demuxer-cache-time").await);
        let moves = |a: Option<f64>, b: Option<f64>| matches!((a, b), (Some(a), Some(b)) if b > a + 0.1);
        let cache = get("demuxer-cache-state").await.unwrap_or_default();
        standstill_text(!waiting && moves(before.1, after.1), moves(before.0, after.0), after.0.is_some(), &cache)
    }

    /// mpv's `pause`, asked now: the reported one may not yet show a
    /// command that was just sent.
    pub async fn paused_now(&self) -> Result<bool, MpvError> {
        Ok(self.command(json!(["get_property", "pause"])).await?.as_bool().unwrap_or(false))
    }

    /// Pause or continue: the state wanted, not a toggle; nothing happens
    /// if mpv is there already (returns false). Continuing reopens the
    /// audio output first: mpv would restart the paused ALSA stream in
    /// place, the same trouble as after a seek ([`Mpv::reopen_audio_soon`]),
    /// heard as chopped sound until the next seek. Returns once mpv reports
    /// the new state (at most 1 s), so a status read afterwards shows it.
    pub async fn set_paused(&self, pause: bool) -> Result<bool, MpvError> {
        let _ctl = self.ctl.lock().await;
        if self.paused_now().await? == pause {
            return Ok(false);
        }
        if !pause {
            self.reopen_audio().await;
        }
        self.set("pause", json!(pause)).await?;
        self.wait_for(Duration::from_secs(1), |s| s.mpv_paused == pause && s.paused == pause).await;
        self.show_progress().await;
        Ok(true)
    }

    /// What plays, for the cards on the TV: its title, whether it is a
    /// live channel, and the language of their few words.
    pub fn set_label(&self, title: String, live: bool, lang: crate::words::Lang) {
        *self.label.lock().unwrap() = Label { title, live, lang };
    }

    /// The language of the cards' words.
    pub fn lang(&self) -> crate::words::Lang {
        self.label.lock().unwrap().lang
    }

    /// While something covers the picture, it shows the cards itself: mpv
    /// draws them below it. `None`: mpv shows them again.
    pub async fn cover(&self, by: Option<Cover>) {
        let covered = by.is_some();
        *self.cover.lock().unwrap() = by;
        if covered && self.osd {
            for (o, run) in [(Overlay::Card, &self.card_run), (Overlay::Number, &self.number_run)] {
                run.fetch_add(1, Ordering::SeqCst);
                self.wipe(o).await;
            }
        }
    }

    /// Draw ASS events over the picture, on a canvas of this size.
    pub async fn draw(&self, o: Overlay, ass: &str, (width, height): (i32, i32)) -> Result<(), MpvError> {
        // It says more than a card from before, which it would lie under.
        if o == Overlay::Guide && !self.guide_open.swap(true, Ordering::SeqCst) {
            self.card_run.fetch_add(1, Ordering::SeqCst);
            Box::pin(self.wipe(Overlay::Card)).await;
        }
        let cmd = json!({
            "name": "osd-overlay", "id": o.id(), "format": "ass-events", "data": ass,
            "res_x": width, "res_y": height, "z": o.layer(),
        });
        self.command(cmd).await.map(|_| ())
    }

    /// Take it off the picture.
    pub async fn wipe(&self, o: Overlay) {
        if o == Overlay::Guide {
            self.guide_open.store(false, Ordering::SeqCst);
        }
        let _ = self.command(json!({"name": "osd-overlay", "id": o.id(), "format": "none", "data": ""})).await;
    }

    /// A card on the TV for `ms`, replacing the one shown; not without a
    /// picture. False if mpv did not take it (yet).
    pub async fn show_card(&self, card: &super::card::Card, ms: u64) -> bool {
        if !self.osd {
            return true;
        }
        let cover = self.cover.lock().unwrap().clone();
        if cover.is_some_and(|c| c(card, ms)) {
            return true;
        }
        let number = card.number;
        let o = if number { Overlay::Number } else { Overlay::Card };
        let run = self.card_runs(number).fetch_add(1, Ordering::SeqCst) + 1;
        let ass = super::card::render(card, self.guide_open.load(Ordering::SeqCst));
        let shown = self.draw(o, &ass, (crate::ass::WIDTH, crate::ass::HEIGHT)).await;
        if let Err(e) = &shown {
            tracing::debug!("not on the picture: {}: {e}", card.title);
        }
        let Some(me) = self.me.upgrade() else { return shown.is_ok() };
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(ms)).await;
            if me.card_runs(number).load(Ordering::SeqCst) == run {
                me.wipe(o).await;
            }
        });
        shown.is_ok()
    }

    /// The number typed goes.
    pub async fn hide_number(&self) {
        self.number_run.fetch_add(1, Ordering::SeqCst);
        if self.osd {
            self.wipe(Overlay::Number).await;
        }
    }

    fn card_runs(&self, number: bool) -> &AtomicU64 {
        if number { &self.number_run } else { &self.card_run }
    }

    /// Until it plays, a card says what starts: opening an online video
    /// takes seconds, and longer when the site makes it wait, which the
    /// card then counts down.
    pub async fn show_start(&self) {
        const LONG_MS: u64 = 120_000;
        if !self.osd {
            return;
        }
        let (mut last, mut run) = (None, 0);
        loop {
            let st = self.state();
            if st.started || self.has_exited() {
                break;
            }
            let label = self.label.lock().unwrap().clone();
            let card = super::card::Card::starts(&label.title, label.lang, st.waits());
            if last.as_ref() != Some(&card) && self.show_card(&card, LONG_MS).await {
                run = self.card_run.load(Ordering::SeqCst);
                last = Some(card);
            }
            self.wait_for(Duration::from_millis(500), |s| s.started).await;
        }
        // Not another one that came meanwhile (the volume).
        if last.is_some() && self.card_run.compare_exchange(run, run + 1, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
            self.wipe(Overlay::Card).await;
        }
    }

    /// Where playback is, as a card: paused or playing, the title, the
    /// position on a bar (a live channel: how far behind live), the chapter.
    pub async fn show_progress(&self) {
        if !self.osd {
            return;
        }
        let card = self.progress_card();
        let ms = if card.icon == super::card::Icon::Pause { 4000 } else { 2500 };
        self.show_card(&card, ms).await;
    }

    fn progress_card(&self) -> super::card::Card {
        use super::card::{Card, Icon, Progress};
        use crate::clock::length;
        let label = self.label.lock().unwrap().clone();
        let w = label.lang.words();
        let st = self.state();
        let paused = st.paused;
        let mut card = Card {
            icon: if paused { Icon::Pause } else { Icon::Play },
            kicker: paused.then(|| w.paused.to_string()),
            title: label.title.clone(),
            ..Default::default()
        };
        if label.live {
            let behind = self.time_paused().as_secs_f64();
            card.detail = Some(if behind >= crate::player::tv_ctl::BEHIND_LIVE {
                label.lang.behind(behind)
            } else {
                w.live.to_string()
            });
            return card;
        }
        if let (Some(pos), Some(dur)) = (st.position_ms, st.duration_ms.filter(|d| *d > 0)) {
            card.progress = Some(Progress {
                done: pos as f64 / dur as f64,
                left: length(pos),
                right: format!("−{}", length(dur.saturating_sub(pos))),
            });
            card.more = Some(format!("{} / {}", length(pos), length(dur)));
        }
        if let Some(i) = st.chapter.filter(|_| st.chapters.len() > 1) {
            let name =
                st.chapters.get(i as usize).and_then(|c| c.title.as_deref()).map(str::trim).filter(|t| !t.is_empty());
            let n = format!("{} {} / {}", w.chapter, i + 1, st.chapters.len());
            card.detail = Some(match name {
                // Not mpv's made-up "Chapter 3" or a bare time.
                Some(t)
                    if !t.chars().all(|c| c.is_ascii_digit() || c == ' ' || c == ':' || c == '.')
                        && !t.to_lowercase().starts_with("chapter") =>
                {
                    format!("{n} · {t}")
                }
                _ => n,
            });
        }
        card
    }

    /// The selected audio or subtitle track (`what`: "audio" or "sub")
    /// as a card, after it changed.
    pub async fn show_track(&self, what: &str) {
        if !self.osd {
            return;
        }
        let w = self.lang().words();
        let kicker = if what == "sub" { w.subtitles } else { w.audio };
        let t = self.command(json!(["get_property", format!("current-tracks/{what}")])).await.unwrap_or(Value::Null);
        let value = if t.is_object() {
            super::card::track_name(t["title"].as_str(), t["lang"].as_str(), t["id"].as_i64().unwrap_or(0))
        } else {
            w.off.to_string()
        };
        self.show_card(&super::card::Card::notice(kicker, &value), 2500).await;
    }

    /// How the picture is shown now.
    pub fn view(&self) -> super::view::View {
        self.view.lock().unwrap().clone()
    }

    /// A setting on the TV: "Aspect ratio" over "16:9".
    async fn show_text(&self, kicker: &str, value: &str) {
        self.show_card(&super::card::Card::notice(kicker, value), 2500).await;
    }

    /// Change how the picture is shown: `what` is `deinterlace`, `aspect`,
    /// `zoom` or `quality`, `value` one of its values or `cycle` (the
    /// next). Returns the value now in effect.
    pub async fn set_view(self: &Arc<Self>, what: &str, value: &str) -> Result<String, MpvError> {
        use super::view::*;
        let bad = |values: &[&str]| MpvError::Command(format!("{what}: one of {}, or cycle", values.join(", ")));
        let current = self.view();
        let chosen = match what {
            "deinterlace" => {
                let v = pick(DEINTERLACE, &current.deinterlace, value).ok_or_else(|| bad(DEINTERLACE))?;
                self.set("deinterlace", json!(deinterlace_property(v))).await?;
                self.view.lock().unwrap().deinterlace = v.into();
                self.show_text(self.lang().words().deinterlace, value_name("deinterlace", v, self.lang())).await;
                v
            }
            "aspect" => {
                let v = pick(ASPECTS, &current.aspect, value).ok_or_else(|| bad(ASPECTS))?;
                self.set("video-aspect-override", json!(aspect_property(v))).await?;
                self.view.lock().unwrap().aspect = v.into();
                self.show_text(self.lang().words().aspect, value_name("aspect", v, self.lang())).await;
                v
            }
            "zoom" => {
                let v = pick(ZOOMS, &current.zoom, value).ok_or_else(|| bad(ZOOMS))?;
                match v {
                    "bars" => {
                        self.set("panscan", json!(0.0)).await?;
                        self.view.lock().unwrap().zoom = "bars".into();
                        self.show_text(self.lang().words().zoom, self.lang().words().removing_bars).await;
                        let found = self.clone().remove_black_bars(true).await;
                        if !found {
                            self.view.lock().unwrap().zoom = "normal".into();
                            self.show_text(self.lang().words().zoom, self.lang().words().no_bars).await;
                            return Ok("normal".into());
                        }
                    }
                    _ => {
                        self.bars_run.fetch_add(1, Ordering::SeqCst);
                        self.uncrop().await;
                        self.set("panscan", json!(if v == "fill" { 1.0 } else { 0.0 })).await?;
                        self.view.lock().unwrap().zoom = v.into();
                        let w = self.lang().words();
                        self.show_text(w.zoom, if v == "fill" { w.fill } else { w.normal }).await;
                    }
                }
                v
            }
            "quality" => {
                let v = pick(QUALITIES, &current.quality, value).ok_or_else(|| bad(QUALITIES))?;
                if self.quality_base.lock().unwrap().is_none() {
                    let mut base = Vec::new();
                    for o in QUALITY_OPTIONS {
                        base.push(self.command(json!(["get_property", o])).await.unwrap_or(Value::Null));
                    }
                    *self.quality_base.lock().unwrap() = Some(base);
                }
                let values: Vec<Value> = match quality_values(v) {
                    Some(q) => q.iter().map(|x| json!(x)).collect(),
                    None => self.quality_base.lock().unwrap().clone().unwrap_or_default(),
                };
                for (o, x) in QUALITY_OPTIONS.iter().zip(values) {
                    if !x.is_null()
                        && let Err(e) = self.set(o, x).await
                    {
                        tracing::debug!("mpv {o}: {e}");
                    }
                }
                self.view.lock().unwrap().quality = v.into();
                self.show_text(self.lang().words().quality, value_name("quality", v, self.lang())).await;
                v
            }
            _ => return Err(MpvError::Command(format!("no picture setting {what}"))),
        };
        Ok(chosen.to_string())
    }

    /// Sound later (positive) or earlier than the picture.
    pub async fn set_audio_delay(&self, ms: i64) -> Result<(), MpvError> {
        let ms = ms.clamp(-5000, 5000);
        self.set("audio-delay", json!(ms as f64 / 1000.0)).await?;
        self.view.lock().unwrap().audio_delay_ms = ms;
        self.show_text(self.lang().words().audio_delay, &format!("{ms} ms")).await;
        Ok(())
    }

    /// mpv's statistics on the TV, on or off.
    ///
    /// prmpd writes it itself (mpv's `show-text`, renewed every second)
    /// rather than toggling mpv's statistics script, which needs Lua and
    /// its key bindings and stayed invisible on some builds.
    pub async fn toggle_statistics(self: &Arc<Self>) -> Result<bool, MpvError> {
        let on = {
            let mut v = self.view.lock().unwrap();
            v.statistics = !v.statistics;
            v.statistics
        };
        let run = self.statistics_run.fetch_add(1, Ordering::SeqCst) + 1;
        if on {
            self.command(statistics_command()).await?;
            let me = self.clone();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    if me.statistics_run.load(Ordering::SeqCst) != run || me.has_exited() {
                        return;
                    }
                    if me.command(statistics_command()).await.is_err() {
                        return;
                    }
                }
            });
        } else {
            let _ = self.command(json!(["show-text", "", 1])).await;
        }
        Ok(on)
    }

    /// Show the whole picture again (black bars removed before).
    async fn uncrop(&self) {
        let cropped = self.view.lock().unwrap().crop.take().is_some();
        if cropped {
            let _ = self.set("video-crop", json!("")).await;
        }
    }

    /// Find black bars while the video plays and remove them (see
    /// [`super::view`]): `now`, on request, as soon as they are clear;
    /// otherwise by themselves, once the picture has played a while and
    /// the bars stayed the same. Only for pictures decoded in software.
    /// True if bars were removed.
    pub async fn remove_black_bars(self: Arc<Self>, now: bool) -> bool {
        use super::view::{Found, judge};
        let run = self.bars_run.fetch_add(1, Ordering::SeqCst) + 1;
        let known =
            |s: &State| s.end.is_some() || (s.started && s.decoder.hwdec.is_some() && s.decoder.width.is_some());
        if !self.wait_for(Duration::from_secs(60), known).await || self.has_exited() {
            return false;
        }
        let d = self.state().decoder;
        if !d.software() {
            tracing::info!("black bars: not with hardware decoding");
            return false;
        }
        // mpv may report the size before the aspect: ask again shortly.
        let mut params = (0, 0, 0.0);
        for _ in 0..50 {
            let p = self.command(json!(["get_property", "video-params"])).await.unwrap_or(Value::Null);
            params = (p["w"].as_i64().unwrap_or(0), p["h"].as_i64().unwrap_or(0), p["aspect"].as_f64().unwrap_or(0.0));
            if (params.0 > 0 && params.1 > 0 && params.2 > 0.0) || self.has_exited() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let (w, h, dar) = params;
        if w <= 0 || h <= 0 || dar <= 0.0 {
            tracing::info!("black bars: picture size unknown");
            return false;
        }
        // A label of its own: an earlier run may still be removing its filter.
        let label = format!("prmpbars{run}");
        if let Err(e) =
            self.command(json!(["vf", "add", format!("@{label}:lavfi-cropdetect=limit=24:round=2:reset=0")])).await
        {
            tracing::info!("black bars: cropdetect unavailable ({e})");
            return false;
        }
        let from = self.state().position_now().unwrap_or(0);
        // Played this long (ms) before the bars count, and the same this
        // many times in a row (a look every 2 s).
        let (played, same) = if now { (2000, 2) } else { (10_000, 3) };
        let limit = if now { 20 } else { 45 };
        let (mut last, mut streak, mut applied) = (None, 0, false);
        let mut looks = 0;
        while looks < limit {
            tokio::time::sleep(Duration::from_secs(2)).await;
            if self.has_exited() || self.bars_run.load(Ordering::SeqCst) != run {
                break;
            }
            // Paused, it waits.
            let st = self.state();
            if st.paused {
                continue;
            }
            looks += 1;
            if st.position_now().unwrap_or(0) < from + played {
                continue;
            }
            let meta =
                self.command(json!(["get_property", format!("vf-metadata/{label}")])).await.unwrap_or(Value::Null);
            let found = Found::of(&meta).and_then(|f| judge(w, h, dar, f));
            streak = if found.is_some() && found == last { streak + 1 } else { 1 };
            last = found;
            let Some(f) = found.filter(|_| streak >= same) else { continue };
            let crop = f.crop();
            if self.view.lock().unwrap().crop.as_deref() != Some(crop.as_str()) {
                if let Err(e) = self.set("video-crop", json!(crop)).await {
                    tracing::info!("black bars: cannot crop ({e})");
                    break;
                }
                tracing::info!("black bars removed: {w}x{h} shows {crop}");
                let mut v = self.view.lock().unwrap();
                v.crop = Some(crop);
                v.zoom = "bars".into();
                applied = true;
            }
            if now {
                break;
            }
        }
        // Keep the filter no longer than needed (it looks at every picture).
        let _ = self.command(json!(["vf", "remove", format!("@{label}")])).await;
        applied || self.view.lock().unwrap().crop.is_some()
    }

    /// A seek (mpv's `seek` arguments) that mpv shows on screen.
    pub async fn seek_shown(&self, args: &[Value]) -> Result<Value, MpvError> {
        let restarts = self.state().restarts;
        let mut cmd = vec![json!("no-osd"), json!("seek")];
        cmd.extend(args.iter().cloned());
        let r = self.command(Value::Array(cmd)).await?;
        // The card once mpv is there (its position is the new one).
        if let Some(me) = self.me.upgrade().filter(|_| self.osd) {
            tokio::spawn(async move {
                me.wait_for(Duration::from_millis(1500), |s| s.restarts > restarts).await;
                me.show_progress().await;
            });
        }
        Ok(r)
    }

    /// Reopen the audio output now (with `ctl` held), cancelling one that
    /// is due. Without a picture mpv's clock is the sound: `ao-reload`
    /// would drop what is buffered (0.5 s) and the sound would jump ahead.
    /// So playback is held still (the status keeps showing it playing),
    /// the device reopened while nothing plays, playback sought back
    /// exactly to where it was (in this order: seeking first and reopening
    /// after still jumps), and then it continues. With a picture mpv keeps
    /// the sound in step with the picture by itself.
    async fn reopen_audio(&self) {
        self.audio_reopen.fetch_add(1, Ordering::SeqCst);
        let audio_only = matches!(self.command(json!(["get_property", "vid"])).await, Ok(Value::Bool(false)));
        if !audio_only {
            self.ao_reload().await;
            return;
        }
        let Ok(paused) = self.paused_now().await else { return };
        if !paused {
            self.hold(true);
            let _ = self.set("pause", json!(true)).await;
        }
        let pos = self.time_pos().await;
        self.ao_reload().await;
        self.seek_exactly(pos).await;
        if !paused {
            let _ = self.set("pause", json!(false)).await;
            self.wait_for(Duration::from_secs(1), |s| !s.mpv_paused).await;
            self.hold(false);
        }
    }

    async fn time_pos(&self) -> Option<f64> {
        self.command(json!(["get_property", "time-pos"])).await.ok()?.as_f64()
    }

    /// Seek exactly to `pos` (s), and wait (briefly) until mpv has.
    async fn seek_exactly(&self, pos: Option<f64>) {
        let Some(pos) = pos else { return };
        let before = self.state().restarts;
        if self.command(json!(["seek", pos, "absolute+exact"])).await.is_ok() {
            self.wait_for(Duration::from_secs(3), |s| s.restarts > before).await;
        }
    }

    async fn ao_reload(&self) {
        match self.command(json!(["ao-reload"])).await {
            Ok(_) => {
                self.audio_reloads.fetch_add(1, Ordering::SeqCst);
                tracing::debug!("mpv: audio output reopened");
            }
            Err(e) => tracing::debug!("mpv: ao-reload: {e}"),
        }
    }

    /// Hold the shown pause state (`true`), or show mpv's again.
    fn hold(&self, on: bool) {
        let mut st = self.state.lock().unwrap();
        st.hold = on;
        if !on {
            st.paused = st.mpv_paused;
        }
    }

    /// Picture off (`vid=no`, sound only) or on again. Off also hides the
    /// subtitles, which mpv would otherwise draw on its black window. On
    /// again, mpv would show the picture only from the next key frame of
    /// the data it reads ahead (on Blu-rays and streams it may stay black
    /// until a seek), so with `seek` it seeks exactly to where playback is,
    /// held still meanwhile, with the audio output reopened as after any
    /// seek (see [`Mpv::reopen_audio`]).
    pub async fn set_picture(&self, on: bool, seek: bool) -> Result<(), MpvError> {
        let _ctl = self.ctl.lock().await;
        let vid = self.command(json!(["get_property", "vid"])).await?;
        if !on {
            if let Some(id) = vid.as_i64() {
                *self.last_vid.lock().unwrap() = Some(id);
            }
            self.set("vid", json!("no")).await?;
            let _ = self.set("sub-visibility", json!(false)).await;
            return Ok(());
        }
        let _ = self.set("sub-visibility", json!(true)).await;
        if vid != Value::Bool(false) {
            return Ok(());
        }
        let track = self.last_vid.lock().unwrap().map(|id| json!(id)).unwrap_or(json!("auto"));
        if !seek {
            return self.set("vid", track).await;
        }
        let paused = self.paused_now().await?;
        if !paused {
            self.hold(true);
            let _ = self.set("pause", json!(true)).await;
        }
        let pos = self.time_pos().await;
        let r = self.set("vid", track).await;
        if r.is_ok() {
            self.audio_reopen.fetch_add(1, Ordering::SeqCst);
            self.ao_reload().await;
            self.seek_exactly(pos).await;
        }
        if !paused {
            let _ = self.set("pause", json!(false)).await;
            self.wait_for(Duration::from_secs(1), |s| !s.mpv_paused).await;
            self.hold(false);
        }
        r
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
        // While its yt-dlp hook waits for the site, mpv does not quit, and
        // has nothing open yet that it would have to close.
        let waits = {
            let st = self.state.lock().unwrap();
            st.waits_until.is_some() && !st.started
        };
        let patience = Duration::from_millis(if waits { 200 } else { 3000 });
        let mut rx = self.exited.clone();
        if tokio::time::timeout(patience, rx.wait_for(|e| *e)).await.is_err() {
            let child = self.child.lock().unwrap().take();
            if let Some(mut c) = child {
                if !waits {
                    tracing::warn!("mpv did not quit; killing it");
                }
                let _ = c.kill().await;
            }
        }
    }
}

/// A command in few words, for the log: its first two parts, or its name.
fn asked(args: &Value) -> String {
    let part =
        |v: &Value| v.as_str().map_or_else(|| v.to_string(), str::to_string).chars().take(40).collect::<String>();
    match args {
        Value::Array(a) => a.iter().take(2).map(part).collect::<Vec<_>>().join(" "),
        v => part(&v["name"]),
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

/// The forced subtitle track to show: in the language of the sound
/// (`audio`), else in the first of `langs` that has one; a forced track
/// without a language only if it is the only one.
pub fn forced_sub(tracks: &[TrackInfo], audio: Option<i64>, langs: &[String]) -> Option<i64> {
    let forced: Vec<&TrackInfo> = tracks.iter().filter(|t| t.kind == "sub" && t.forced).collect();
    let audio_lang =
        audio.and_then(|id| tracks.iter().find(|t| t.kind == "audio" && t.id == id)).and_then(|t| t.lang.as_deref());
    let of =
        |lang: &str| forced.iter().find(|t| t.lang.as_deref().is_some_and(|l| same_language(l, lang))).map(|t| t.id);
    audio_lang.and_then(of).or_else(|| langs.iter().find_map(|l| of(l))).or_else(|| match forced.as_slice() {
        [only] if only.lang.is_none() => Some(only.id),
        _ => None,
    })
}

/// Whether a track of mpv's `track-list` is a version for accessibility
/// rather than the ordinary one: an audio description (DVB's "visual
/// impaired commentary", which FFmpeg and mpv flag), sound for the hard of
/// hearing (clear speech), the language codes German broadcasters use for
/// these (`qad`, `qks`, and `mis` for ARD's audio description), or a title
/// that says so (HLS and files name them).
pub fn accessible_version(t: &Value) -> bool {
    if t["visual-impaired"].as_bool() == Some(true) || t["hearing-impaired"].as_bool() == Some(true) {
        return true;
    }
    if t["lang"].as_str().is_some_and(|l| matches!(l.to_ascii_lowercase().as_str(), "qad" | "qks" | "mis")) {
        return true;
    }
    let title = t["title"].as_str().unwrap_or_default().to_lowercase().replace(['-', '_'], " ");
    [
        "audiodeskription",
        "audio deskription",
        "audio description",
        "audiodescription",
        "hörfilm",
        "hörfassung",
        "klare sprache",
        "clear speech",
        "visual impaired",
        "visually impaired",
        "hearing impaired",
        "audiodescrizione",
        "audio descriptive",
    ]
    .iter()
    .any(|w| title.contains(w))
}

/// The sound to switch to at the start (see [`Spec::accessible_audio`]):
/// when the selected audio track is (`want` false) or is not (`want` true)
/// an accessible version and another track is the other kind, the best of
/// those: in the first preferred language, else the language of the
/// selected track, else flagged default, else the first.
pub fn audio_version(tracks: &[TrackInfo], want: bool, langs: &[String]) -> Option<i64> {
    let audio = || tracks.iter().filter(|t| t.kind == "audio");
    let now = audio().find(|t| t.selected)?;
    if now.accessible == want {
        return None;
    }
    let lang_rank = |t: &TrackInfo| {
        let l = t.lang.as_deref().unwrap_or("");
        langs.iter().position(|p| same_language(l, p)).unwrap_or(langs.len())
    };
    let same = |t: &TrackInfo| match (&t.lang, &now.lang) {
        (Some(a), Some(b)) => !same_language(a, b),
        _ => true,
    };
    audio().filter(|t| t.accessible == want).min_by_key(|t| (lang_rank(t), same(t), !t.default, t.id)).map(|t| t.id)
}

/// Whether two language codes (ISO 639-1 or -2, `de`, `deu`, `ger`,
/// `de-CH`) name the same language.
pub fn same_language(a: &str, b: &str) -> bool {
    fn norm(code: &str) -> String {
        let c = code.trim().split(['-', '_']).next().unwrap_or("").to_ascii_lowercase();
        const THREE: &[(&str, &[&str])] = &[
            ("de", &["deu", "ger"]),
            ("en", &["eng"]),
            ("fr", &["fra", "fre"]),
            ("it", &["ita"]),
            ("es", &["spa"]),
            ("pt", &["por"]),
            ("nl", &["nld", "dut"]),
            ("rm", &["roh"]),
            ("da", &["dan"]),
            ("sv", &["swe"]),
            ("no", &["nor", "nob", "nno", "nb", "nn"]),
            ("fi", &["fin"]),
            ("is", &["isl", "ice"]),
            ("pl", &["pol"]),
            ("cs", &["ces", "cze"]),
            ("sk", &["slk", "slo"]),
            ("sl", &["slv"]),
            ("hr", &["hrv"]),
            ("sr", &["srp"]),
            ("hu", &["hun"]),
            ("ro", &["ron", "rum"]),
            ("bg", &["bul"]),
            ("el", &["ell", "gre"]),
            ("tr", &["tur"]),
            ("ru", &["rus"]),
            ("uk", &["ukr"]),
            ("ar", &["ara"]),
            ("he", &["heb"]),
            ("fa", &["fas", "per"]),
            ("hi", &["hin"]),
            ("th", &["tha"]),
            ("vi", &["vie"]),
            ("id", &["ind"]),
            ("ja", &["jpn"]),
            ("ko", &["kor"]),
            ("zh", &["zho", "chi"]),
        ];
        THREE.iter().find(|(_, l)| l.contains(&c.as_str())).map(|(two, _)| two.to_string()).unwrap_or(c)
    }
    let (a, b) = (norm(a), norm(b));
    !a.is_empty() && a == b
}

/// mpv's volume (0–100, cubic) for a linear gain.
pub fn mpv_volume(gain: f32) -> f64 {
    100.0 * (gain.max(0.0) as f64).cbrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failure_from_messages() {
        let mut st = State::default();
        assert_eq!(st.failure(), None);
        st.messages = vec![
            "ALSA lib confmisc.c:165:(snd_config_get_card) Cannot get card index for vc4hdmi0".into(),
            "[vo/gpu/drm] Failed to acquire DRM master: Permission denied".into(),
            "[vo/gpu] Failed initializing any suitable GPU context!".into(),
            "Error opening/initializing the VO window.".into(),
        ];
        assert_eq!(
            st.failure().as_deref(),
            Some("[vo/gpu] Failed initializing any suitable GPU context!; Error opening/initializing the VO window.")
        );
        st.error = Some("loading failed".into());
        assert_eq!(
            st.failure().as_deref(),
            Some(
                "loading failed: [vo/gpu] Failed initializing any suitable GPU context!; Error opening/initializing the VO window."
            )
        );
        st.error = Some("audio device underrun".into());
        assert_eq!(st.failure().as_deref(), Some("audio device underrun"));
    }

    #[test]
    fn time_paused_adds_up() {
        let mut st = State::default();
        apply(&mut st, "pause", &json!(true));
        let since = st.paused_since.expect("paused");
        apply(&mut st, "pause", &json!(true));
        assert_eq!(st.paused_since, Some(since), "a repeated report keeps the start");
        std::thread::sleep(Duration::from_millis(20));
        apply(&mut st, "pause", &json!(false));
        assert!(st.paused_since.is_none());
        let once = st.paused_before;
        assert!(once >= Duration::from_millis(20), "{once:?}");
        apply(&mut st, "pause", &json!(false));
        assert_eq!(st.paused_before, once);
        apply(&mut st, "pause", &json!(true));
        std::thread::sleep(Duration::from_millis(20));
        apply(&mut st, "pause", &json!(false));
        assert!(st.paused_before >= once + Duration::from_millis(20));
    }

    #[test]
    fn standstills() {
        let c = |held: f64| json!({"cache-duration": held});
        assert_eq!(standstill_text(false, false, true, &c(0.0)), "nothing comes from the source; mpv holds 0.0 s");
        // Little is held of a live stream also while it comes.
        assert!(standstill_text(true, true, true, &c(0.2)).starts_with("the sound goes on"));
        let streams = json!({"cache-duration": 4.0, "ts-per-stream": [{"type": "video", "cache-duration": 4.0}, {"type": "audio"}]});
        assert_eq!(
            standstill_text(true, false, true, &streams),
            "data come, sound and picture stand (the sound output, or no sound data); mpv holds 4.0 s: video 4.0 s, audio 0.0 s"
        );
        assert!(standstill_text(true, false, false, &c(4.0)).starts_with("data come, but nothing plays"));
        // Nothing known (mpv gone meanwhile).
        assert!(standstill_text(false, false, false, &Value::Null).contains("holds 0.0 s"));
    }

    #[test]
    fn live_ahead() {
        let mib = 1 << 20;
        let st = |fw: u64, eof: bool| json!({"fw-bytes": fw, "eof": eof, "idle": false, "cache-duration": 95.5});
        // Paused 95 s, memory for 4 MiB: still reading, continues 95 s behind.
        assert_eq!(live_ahead_of(&st(2 * mib, false), Some(4 * mib)), Some(95.5));
        // Full (mpv stops a little past the limit, or just short of it).
        assert_eq!(live_ahead_of(&st(4 * mib + 640, false), Some(4 * mib)), None);
        assert_eq!(live_ahead_of(&st(4 * mib - 4096, false), Some(4 * mib)), None);
        // The stream ended (a UDP buffer overflowed).
        assert_eq!(live_ahead_of(&st(mib, true), Some(4 * mib)), None);
        // No limit known, or fields missing: kept.
        assert_eq!(live_ahead_of(&st(4 * mib, false), None), Some(95.5));
        assert_eq!(live_ahead_of(&json!({}), Some(4 * mib)), Some(0.0));
    }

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
        // Waiting for data is counted, with its time.
        for (v, n) in [(true, 1), (true, 1), (false, 1), (false, 1), (true, 2)] {
            assert!(!apply(&mut st, "paused-for-cache", &json!(v)));
            assert_eq!((st.waits_for_data.0, st.waits_for_data.2.is_some()), (n, v));
        }
        assert!(apply(&mut st, "core-idle", &json!(true)));
        let held = st.position_now().unwrap();
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(st.position_now(), Some(held));
        assert!(!apply(&mut st, "core-idle", &json!(true)));
        assert!(apply(&mut st, "core-idle", &json!(false)));
        std::thread::sleep(Duration::from_millis(30));
        assert!(st.position_now().unwrap() >= held + 25);
        // Standing still is noticed where mpv does not say it, and how
        // long it was is kept; a pause is none.
        assert!(st.dry_at().is_none(), "mpv says it itself");
        (st.plays_dry, st.restarts) = (true, 1);
        let at = held as f64 / 1000.0;
        apply(&mut st, "time-pos", &json!(at + 1.0));
        let due = st.dry_at().unwrap();
        assert!(due > Instant::now() && due <= Instant::now() + DRY);
        std::thread::sleep(Duration::from_millis(30));
        (st.idle, st.dry) = (true, true);
        assert!(st.dry_at().is_none());
        assert!(apply(&mut st, "time-pos", &json!(at + 1.02)), "it goes on: told");
        assert!(!st.idle && st.stood >= Duration::from_millis(30));
        st.stood = Duration::ZERO;
        apply(&mut st, "pause", &json!(true));
        assert!(st.dry_at().is_none());
        std::thread::sleep(Duration::from_millis(30));
        apply(&mut st, "pause", &json!(false));
        apply(&mut st, "time-pos", &json!(at + 1.04));
        assert_eq!(st.stood, Duration::ZERO);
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

    #[test]
    fn messages_of_joining_a_broadcast() {
        for l in [
            "[ffmpeg/video] h264: non-existing PPS 0 referenced",
            "[ffmpeg] NULL: non-existing PPS 0 referenced",
            "[ffmpeg/video] h264: no frame!",
            "[ffmpeg/video] h264: mmco: unref short failure",
            "[ffmpeg/video] h264: co located POCs unavailable",
            "[ffmpeg/demuxer] rtsp: Could not find codec parameters for stream 6 (Unknown: none ([5][0][0][0] / 0x0005)): unknown codec",
        ] {
            assert!(joins_late(l), "{l}");
        }
        for l in [
            "[ffmpeg/video] h264: error while decoding MB 45 12, bytestream -7",
            "[ffmpeg/demuxer] rtsp: Could not find codec parameters for stream 0 (Video: h264, none): unspecified size",
            "[ffmpeg/demuxer] rtsp: max delay reached. need to consume packet",
            "[ao/alsa] no frame!",
        ] {
            assert!(!joins_late(l), "{l}");
        }
    }

    /// A 20 s clip with two audio tracks (German, English), two subtitle
    /// tracks (German; English, forced) and two chapters.
    pub(crate) fn make_clip(dir: &Path) -> PathBuf {
        let chapters = dir.join("chapters.txt");
        std::fs::write(
            &chapters,
            ";FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=10000\ntitle=One\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=10000\nEND=20000\ntitle=Two\n",
        )
        .unwrap();
        let srt = dir.join("subs.srt");
        std::fs::write(&srt, "1\n00:00:01,000 --> 00:00:05,000\nHallo\n").unwrap();
        let forced = dir.join("forced.srt");
        std::fs::write(&forced, "1\n00:00:01,000 --> 00:00:05,000\nForeign words\n").unwrap();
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
            .arg(&forced)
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
                "-map",
                "4:s",
                "-map_metadata",
                "5",
                "-map_chapters",
                "5",
            ])
            .args(["-c:v", "libx264", "-preset", "ultrafast", "-c:a", "aac", "-c:s", "srt"])
            .args([
                "-metadata:s:a:0",
                "language=deu",
                "-metadata:s:a:1",
                "language=eng",
                "-metadata:s:s:0",
                "language=deu",
                "-metadata:s:s:1",
                "language=eng",
                "-disposition:s:0",
                "0",
                "-disposition:s:1",
                "forced",
            ])
            .arg(&out)
            .status()
            .unwrap();
        assert!(st.success());
        out
    }

    #[test]
    fn versions() {
        assert_eq!(version_in("mpv v0.42.0 Copyright © 2000-2026 mpv/MPlayer/mplayer2 projects"), Some((0, 42)));
        assert_eq!(version_in("mpv 0.37.0-1ubuntu4 Copyright"), Some((0, 37)));
        assert_eq!(version_in("mpv v0.43.0-dev-12-gabcdef0 Copyright"), Some((0, 43)));
        assert_eq!(version_in("mpv 1.0-rc1"), Some((1, 0)));
        assert_eq!(version_in("mpv git-abcdef"), None);
        assert_eq!(version_in("mplayer 1.5"), None);
    }

    /// Whether the tests with a real mpv can run: with one that prmpd is
    /// made for, and ffmpeg for their clips.
    pub(crate) fn have_tools() -> bool {
        version(Path::new("mpv")).is_some_and(|v| v >= OLDEST)
            && std::process::Command::new("ffmpeg").arg("-version").output().is_ok_and(|o| o.status.success())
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
            forced_subs: None,
            accessible_audio: None,
            picture: None,
            black_bars: false,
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
        // Depending on timing, mpv exits before or after its socket is up
        // (or while prmpd connects to it): any error to start is right.
        match Mpv::start(&Spec { target: Target::File(bad), start_ms: 0, ..spec }).await {
            Err(_) => {}
            Ok(mpv) => {
                // Its `end-file` (an error) may not reach prmpd before
                // mpv exits; not having started is what counts.
                let fin = mpv.wait().await;
                assert!(!fin.started);
                assert!(matches!(fin.end.as_deref(), None | Some("error")), "{:?}", fin.end);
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
            forced_subs: None,
            accessible_audio: None,
            picture: None,
            black_bars: false,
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

    #[test]
    fn forced_subtitles() {
        let t = |id, kind: &str, lang: Option<&str>, forced| TrackInfo {
            id,
            kind: kind.into(),
            lang: lang.map(str::to_string),
            forced,
            ..Default::default()
        };
        let tracks = vec![
            t(1, "audio", Some("deu"), false),
            t(2, "audio", Some("eng"), false),
            t(3, "audio", None, false),
            t(1, "sub", Some("ger"), false),
            t(2, "sub", Some("de"), true),
            t(3, "sub", Some("eng"), true),
        ];
        let langs = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // In the language of the sound.
        assert_eq!(forced_sub(&tracks, Some(1), &langs(&["en"])), Some(2));
        assert_eq!(forced_sub(&tracks, Some(2), &langs(&["de"])), Some(3));
        // Sound without a language: the preferred languages decide.
        assert_eq!(forced_sub(&tracks, Some(3), &langs(&["fr", "en"])), Some(3));
        assert_eq!(forced_sub(&tracks, None, &langs(&[])), None);
        // Never a full track.
        let full = vec![t(1, "audio", Some("deu"), false), t(1, "sub", Some("deu"), false)];
        assert_eq!(forced_sub(&full, Some(1), &langs(&["de"])), None);
        // A forced track without a language, alone: that one.
        let bare = vec![t(1, "audio", Some("deu"), false), t(4, "sub", None, true)];
        assert_eq!(forced_sub(&bare, Some(1), &langs(&[])), Some(4));
        assert!(same_language("de-CH", "ger") && same_language("ENG", "en") && !same_language("de", "en"));
        assert!(!same_language("", "") && same_language("xyz", "xyz"));
    }

    #[test]
    fn audio_description_versions() {
        let v = |t: Value| accessible_version(&t);
        assert!(v(json!({"lang": "deu", "visual-impaired": true})));
        assert!(v(json!({"lang": "deu", "hearing-impaired": true})));
        assert!(v(json!({"lang": "qad"})) && v(json!({"lang": "MIS"})) && v(json!({"lang": "qks"})));
        assert!(v(json!({"lang": "de", "title": "Deutsch (Audiodeskription)"})));
        assert!(v(json!({"title": "Audio-Description"})) && v(json!({"title": "Klare Sprache"})));
        assert!(!v(json!({"lang": "deu", "title": "Deutsch", "visual-impaired": false})));
        assert!(!v(json!({"lang": "eng", "title": "Original"})) && !v(json!({})));

        let t = |id, lang: &str, accessible, selected, default| TrackInfo {
            id,
            kind: "audio".into(),
            lang: Some(lang.into()),
            accessible,
            selected,
            default,
            ..Default::default()
        };
        let langs = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // A broadcast with the audio description first: the ordinary sound.
        let tv =
            vec![t(1, "deu", true, true, false), t(2, "deu", false, false, false), t(3, "eng", false, false, false)];
        assert_eq!(audio_version(&tv, false, &langs(&["de"])), Some(2));
        assert_eq!(audio_version(&tv, false, &langs(&[])), Some(2), "the language of mpv's choice");
        assert_eq!(audio_version(&tv, false, &langs(&["en", "de"])), Some(3), "the preferred language first");
        // Already ordinary, or wanted: nothing to change.
        assert_eq!(audio_version(&tv, true, &langs(&["de"])), None);
        let ordinary = vec![t(1, "deu", false, true, false), t(2, "deu", true, false, false)];
        assert_eq!(audio_version(&ordinary, false, &langs(&["de"])), None);
        assert_eq!(audio_version(&ordinary, true, &langs(&["de"])), Some(2), "audio description preferred");
        // Only the audio description: it stays.
        assert_eq!(audio_version(&[t(1, "deu", true, true, false)], false, &[]), None);
        // The default flag decides between equals; nothing selected: nothing.
        let two =
            vec![t(1, "mis", true, true, false), t(2, "deu", false, false, false), t(3, "deu", false, false, true)];
        assert_eq!(audio_version(&two, false, &langs(&["de"])), Some(3));
        let none = vec![t(1, "deu", true, false, false), t(2, "deu", false, false, false)];
        assert_eq!(audio_version(&none, false, &[]), None);
    }

    /// A broadcast whose first audio track is the audio description (flagged
    /// as DVB does: "visual impaired"): mpv takes it, prmpd moves to the
    /// ordinary sound at the start; with `audio_description` the other way.
    #[tokio::test]
    async fn real_mpv_skips_audio_description() {
        if !have_tools() {
            eprintln!("mpv or ffmpeg not installed; skipped");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let clip = dir.path().join("ad.ts");
        let st = std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=160x90:rate=25"])
            .args(["-f", "lavfi", "-i", "sine=f=440", "-f", "lavfi", "-i", "sine=f=880", "-t", "4"])
            .args(["-map", "0:v", "-map", "1:a", "-map", "2:a", "-c:v", "mpeg2video", "-c:a", "mp2"])
            .args(["-metadata:s:a:0", "language=deu", "-metadata:s:a:1", "language=deu"])
            .args(["-disposition:a:0", "visual_impaired", "-disposition:a:1", "0"])
            .arg(&clip)
            .status()
            .unwrap();
        assert!(st.success());
        let selected = |s: &State| s.tracks.iter().find(|t| t.kind == "audio" && t.selected).map(|t| t.id);
        for (want, expect) in [(None, 1), (Some(false), 2), (Some(true), 1)] {
            let mut spec = test_spec(dir.path(), clip.clone(), &["--vo=null", "--ao=null", "--alang=de"]);
            spec.accessible_audio = want.map(|w| (w, vec!["de".to_string()]));
            let mpv = Mpv::start(&spec).await.unwrap();
            until(&mpv, "tracks", |s| s.tracks.iter().any(|t| t.kind == "audio" && t.selected)).await;
            let first = mpv.state().tracks.iter().find(|t| t.id == 1 && t.kind == "audio").cloned().unwrap();
            assert!(first.accessible, "flagged: {first:?}");
            if want == Some(false) {
                until(&mpv, "switched", |s| selected(s) == Some(2)).await;
            } else {
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            assert_eq!(selected(&mpv.state()), Some(expect), "{want:?}");
            mpv.quit().await;
            mpv.wait().await;
        }
    }

    /// A sound device that cannot be opened at the start, and can be soon
    /// after: mpv has let go of the sound by then.
    #[tokio::test]
    async fn real_mpv_sound_comes_back() {
        if !have_tools() {
            eprintln!("mpv or ffmpeg not installed; skipped");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let clip = dir.path().join("sound.mkv");
        let st = std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=160x90:rate=25"])
            .args(["-f", "lavfi", "-i", "sine=f=440", "-t", "30", "-c:v", "mpeg4", "-c:a", "aac"])
            .arg(&clip)
            .status()
            .unwrap();
        assert!(st.success());
        let spec = test_spec(dir.path(), clip, &["--vo=null", "--audio-device=alsa/hw:CARD=nothere"]);
        let mpv = Mpv::start(&spec).await.unwrap();
        until(&mpv, "no sound", |s| s.sound_lost > 0).await;
        // (`until` has looked at a state that may still name the track.)
        until(&mpv, "let go", |s| s.started && !s.tracks.iter().any(|t| t.kind == "audio" && t.selected)).await;
        mpv.set("audio-device", json!("null")).await.unwrap();
        mpv.set("ao", json!("null")).await.unwrap();
        until(&mpv, "sound", |s| s.tracks.iter().any(|t| t.kind == "audio" && t.selected)).await;
        // Switched off by someone, it stays off.
        mpv.choosing_audio();
        mpv.set("aid", json!("no")).await.unwrap();
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert!(!mpv.state().tracks.iter().any(|t| t.kind == "audio" && t.selected));
        mpv.quit().await;
        mpv.wait().await;
    }

    #[test]
    fn decoder_report() {
        let mut d = Decoder::default();
        assert_eq!(d.report(), None);
        d = Decoder {
            hwdec: Some("no".into()),
            codec: Some("hevc".into()),
            width: Some(3840),
            height: Some(2160),
            pixfmt: Some("yuv420p10".into()),
            fps: Some(23.976),
            ..Default::default()
        };
        assert!(d.ten_bit() && d.software());
        assert_eq!(d.report(), Some(("hevc 3840x2160 yuv420p10 23.976 fps, software decoding".to_string(), true)));
        d.hwdec = Some("drm".into());
        assert!(!d.report().unwrap().1);
        assert!(d.report().unwrap().0.ends_with("hardware decoding (drm)"));
        // HEVC 1080p in 10 bits is too much for the Pi's CPU as well; 8 bits not.
        let hd = Decoder { width: Some(1920), height: Some(1080), ..d.clone() };
        assert!(Decoder { hwdec: None, ..hd.clone() }.report().unwrap().1);
        assert!(!Decoder { hwdec: None, pixfmt: Some("yuv420p".into()), ..hd }.report().unwrap().1);
        // Drop counters: an event at the first and then every 50.
        let mut st = State::default();
        assert!(apply(&mut st, "frame-drop-count", &json!(1)));
        assert!(!apply(&mut st, "frame-drop-count", &json!(2)));
        assert!(apply(&mut st, "frame-drop-count", &json!(50)));
        assert_eq!(st.decoder.dropped, Some(50));
        apply(
            &mut st,
            "video-params",
            &json!({"w": 320, "h": 180, "pixelformat": "drm_prime", "hw-pixelformat": "nv12"}),
        );
        assert_eq!((st.decoder.width, st.decoder.pixfmt.as_deref()), (Some(320), Some("nv12")));
        // No picture: no parameters.
        apply(&mut st, "video-params", &Value::Null);
        assert_eq!(st.decoder.width, None);
    }

    #[test]
    fn held_pause_is_not_shown() {
        let mut st = State::default();
        assert!(apply(&mut st, "pause", &json!(true)));
        assert!(!apply(&mut st, "pause", &json!(true)), "unchanged");
        st.hold = true;
        assert!(!apply(&mut st, "pause", &json!(false)));
        assert!(st.paused && !st.mpv_paused);
    }

    fn test_spec(dir: &Path, clip: PathBuf, args: &[&str]) -> Spec {
        Spec {
            program: "mpv".into(),
            args: args.iter().map(|a| a.to_string()).collect(),
            socket: dir.join("mpv.sock"),
            target: Target::File(clip),
            start_ms: 0,
            volume: None,
            env: vec![],
            window: true,
            forced_subs: None,
            accessible_audio: None,
            picture: None,
            black_bars: false,
        }
    }

    async fn get(mpv: &Mpv, p: &str) -> Value {
        mpv.command(json!(["get_property", p])).await.unwrap_or(Value::Null)
    }

    /// Picture off hides the subtitles (mpv would draw them on its black
    /// window). On again, the picture is back at once where the sound is,
    /// without a seek by the user, and the status never shows the short
    /// internal pause.
    #[tokio::test]
    async fn real_mpv_picture_on_again() {
        if !have_tools() {
            eprintln!("mpv or ffmpeg not installed; skipped");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let clip = make_clip(dir.path());
        let spec = test_spec(dir.path(), clip, &["--vo=null", "--ao=null", "--audio-buffer=0.5", "--sid=1"]);
        let mpv = Mpv::start(&spec).await.unwrap();
        let st = until(&mpv, "playing with picture", |s| {
            s.position_ms.is_some_and(|p| p > 500) && s.decoder.width.is_some()
        })
        .await;
        assert_eq!(
            (st.decoder.codec.as_deref(), st.decoder.width, st.decoder.hwdec.as_deref()),
            (Some("h264"), Some(320), Some("no"))
        );
        assert_eq!(get(&mpv, "sid").await, json!(1));

        mpv.set_picture(false, true).await.unwrap();
        assert_eq!(get(&mpv, "vid").await, json!(false));
        assert_eq!(get(&mpv, "sub-visibility").await, json!(false), "no subtitles on the black window");
        assert_eq!(get(&mpv, "sid").await, json!(1), "the track stays chosen");
        until(&mpv, "no picture parameters", |s| s.decoder.width.is_none()).await;
        let at = mpv.state().position_now().unwrap();
        until(&mpv, "sound plays on", |s| s.position_ms.is_some_and(|p| p > at + 300)).await;

        // Watch what the status would show meanwhile.
        let shown_paused = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let watch = {
            let (mpv, seen) = (mpv.clone(), shown_paused.clone());
            tokio::spawn(async move {
                loop {
                    if mpv.state().paused {
                        seen.store(true, Ordering::SeqCst);
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
        };
        let reloads = mpv.audio_reloads();
        let before = mpv.state().position_now().unwrap();
        let t0 = Instant::now();
        mpv.set_picture(true, true).await.unwrap();
        assert_eq!(get(&mpv, "vid").await, json!(1));
        assert_eq!(get(&mpv, "sub-visibility").await, json!(true));
        assert!(mpv.audio_reloads() > reloads, "audio reopened after the seek");
        // Frames flow again at once: mpv measures their rate.
        assert!(mpv.wait_for(Duration::from_secs(1), |s| s.decoder.width == Some(320)).await);
        let mut fps = Value::Null;
        for _ in 0..20 {
            fps = get(&mpv, "estimated-vf-fps").await;
            if fps.as_f64().is_some_and(|f| f > 1.0) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(fps.as_f64().is_some_and(|f| f > 1.0), "frames shown: {fps}");
        // Where it was: neither back nor ahead.
        let now = mpv.state().position_now().unwrap();
        let elapsed = t0.elapsed().as_millis() as u64;
        assert!(now + 300 >= before && now <= before + elapsed + 600, "{before} -> {now} in {elapsed} ms");
        let st = until(&mpv, "playing on", |s| s.position_ms.is_some_and(|p| p > now + 300)).await;
        assert!(!st.paused && !st.hold);
        watch.abort();
        assert!(!shown_paused.load(Ordering::SeqCst), "the status never showed a pause");
        mpv.quit().await;
    }

    /// The picture plan: every profile option is one mpv knows; the video
    /// track is described before decoding; profiles known only once
    /// decoded are set while playing; seeks and pauses use mpv's OSD.
    #[tokio::test]
    async fn real_mpv_picture_plan() {
        if !have_tools() {
            eprintln!("mpv or ffmpeg not installed; skipped");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let clip = make_clip(dir.path());
        let mut spec = test_spec(dir.path(), clip, &["--vo=null", "--ao=null"]);
        let all: Vec<&str> = super::super::picture::PROFILES.iter().map(|p| p.0).collect();
        let plan = super::super::picture::Plan {
            profile_args: super::super::picture::profile_args(&all, &Default::default(), &[]),
            ..Default::default()
        };
        spec.picture = Some(plan);
        let mpv = Mpv::start(&spec).await.expect("mpv takes every profile option");
        let st = until(&mpv, "video track", |s| s.video_track.is_some() && s.started).await;
        let v = st.video_track.unwrap();
        assert_eq!((v.width, v.height, v.codec.as_deref()), (320, 180, Some("h264")));
        assert!(v.fps.is_some_and(|f| (f - 25.0).abs() < 0.01), "{v:?}");
        // Software decoding: the profile is added while playing.
        until(&mpv, "decoder", |s| s.decoder.pixfmt.is_some() && s.decoder.hwdec.is_some()).await;
        for _ in 0..100 {
            if mpv.picture().is_some_and(|p| !p.profiles.is_empty()) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(mpv.picture().unwrap().profiles, ["software"]);
        assert_eq!(get(&mpv, "framedrop").await, json!("vo"));
        assert_eq!(get(&mpv, "vd-lavc-threads").await, json!(4));
        mpv.seek_shown(&[json!(10.0), json!("absolute")]).await.expect("seek with OSD");
        until(&mpv, "seek", |s| s.position_ms.is_some_and(|p| p >= 9_900)).await;
        assert!(mpv.set_paused(true).await.unwrap());
        mpv.show_progress().await;
        mpv.quit().await;
    }

    /// Black bars are found and removed (on request, and by themselves),
    /// and the picture settings reach mpv.
    #[tokio::test]
    async fn real_mpv_black_bars_and_view() {
        if !have_tools() {
            eprintln!("mpv or ffmpeg not installed; skipped");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        // A 16:9 picture letterboxed in a 4:3 PAL frame, as on many DVDs.
        let clip = dir.path().join("letterbox.mkv");
        let st = std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=size=720x432:rate=25", "-t", "40"])
            .args(["-vf", "pad=720:576:0:72:black,setdar=4/3", "-c:v", "libx264", "-preset", "ultrafast"])
            .arg(&clip)
            .status()
            .unwrap();
        assert!(st.success());
        let mut spec = test_spec(dir.path(), clip, &["--vo=null", "--ao=null", "--hwdec=no"]);
        spec.black_bars = true;
        let mpv = Mpv::start(&spec).await.unwrap();
        // By themselves: after the picture has played a while.
        for _ in 0..900 {
            if mpv.view().crop.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let v = mpv.view();
        assert_eq!((v.crop.as_deref(), v.zoom.as_str()), (Some("720x432+0+72"), "bars"));
        // Back to the whole picture, then on request.
        assert_eq!(mpv.set_view("zoom", "normal").await.unwrap(), "normal");
        assert_eq!(mpv.view().crop, None);
        assert_eq!(mpv.set_view("zoom", "bars").await.unwrap(), "bars");
        assert_eq!(mpv.view().crop.as_deref(), Some("720x432+0+72"));
        assert_eq!(mpv.set_view("zoom", "cycle").await.unwrap(), "fill");
        assert_eq!(get(&mpv, "panscan").await, json!(1.0));
        assert_eq!(mpv.set_view("deinterlace", "cycle").await.unwrap(), "auto");
        assert_eq!(mpv.set_view("aspect", "16:9").await.unwrap(), "16:9");
        assert_eq!(get(&mpv, "video-aspect-override").await.as_f64().map(|a| (a * 100.0).round()), Some(178.0));
        assert_eq!(mpv.set_view("aspect", "auto").await.unwrap(), "auto");
        let scale = get(&mpv, "scale").await;
        assert_eq!(mpv.set_view("quality", "fast").await.unwrap(), "fast");
        assert_eq!(get(&mpv, "scale").await, json!("bilinear"));
        assert_eq!(mpv.set_view("quality", "normal").await.unwrap(), "normal");
        assert_eq!(get(&mpv, "scale").await, scale);
        assert!(mpv.set_view("quality", "ultra").await.is_err());
        mpv.set_audio_delay(120).await.unwrap();
        assert_eq!(get(&mpv, "audio-delay").await.as_f64(), Some(0.12));
        assert_eq!(mpv.view().audio_delay_ms, 120);
        // The information on the TV: prmpd's own text, which mpv expands.
        // (Without the size tag: its control bytes are not UTF-8.)
        let plain = INFO_TEXT.split_once("${osd-ass-cc/1}").map_or(INFO_TEXT, |(_, t)| t);
        let shown = mpv.command(json!(["expand-text", plain])).await.unwrap();
        let shown = shown.as_str().unwrap_or_default();
        assert!(shown.contains("Video: ") && shown.contains("Dropped: 0"), "{shown}");
        assert_eq!(statistics_command()[0], "expand-properties");
        assert!(mpv.toggle_statistics().await.unwrap() && mpv.view().statistics);
        assert!(!mpv.toggle_statistics().await.unwrap() && !mpv.view().statistics);
        mpv.quit().await;
    }

    #[test]
    fn fonts_found_in_subfolders() {
        let d = tempfile::tempdir().unwrap();
        assert!(!has_fonts(&[d.path().to_path_buf(), d.path().join("missing")]));
        std::fs::create_dir_all(d.path().join("truetype/dejavu")).unwrap();
        std::fs::write(d.path().join("truetype/dejavu/README"), "").unwrap();
        assert!(!has_fonts(&[d.path().to_path_buf()]));
        std::fs::write(d.path().join("truetype/dejavu/DejaVuSans.TTF"), "").unwrap();
        assert!(has_fonts(&[d.path().to_path_buf()]));
    }

    /// Play/pause: the state wanted, confirmed before answering, under
    /// rapid presses too; continuing reopens the audio output once, and
    /// Play while playing changes nothing.
    #[tokio::test]
    async fn real_mpv_pause_round_trips() {
        if !have_tools() {
            eprintln!("mpv or ffmpeg not installed; skipped");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let clip = make_clip(dir.path());
        let spec = test_spec(dir.path(), clip, &["--vo=null", "--ao=null", "--audio-buffer=0.5"]);
        let mpv = Mpv::start(&spec).await.unwrap();
        until(&mpv, "start", |s| s.started && s.position_ms.is_some_and(|p| p > 300)).await;
        assert!(!mpv.set_paused(false).await.unwrap(), "already playing");
        assert_eq!(mpv.audio_reloads(), 0, "no audio restart when nothing changes");
        for i in 0..8 {
            let pause = i % 2 == 0;
            assert!(mpv.set_paused(pause).await.unwrap());
            // Confirmed at once: a status read now shows it.
            assert_eq!(mpv.state().paused, pause, "round {i}");
            assert_eq!(mpv.paused_now().await.unwrap(), pause);
            assert!(!mpv.set_paused(pause).await.unwrap(), "the same again: nothing");
        }
        assert_eq!(mpv.audio_reloads(), 4, "once per continue");
        // Presses crossing each other: whatever comes last holds, and the
        // reported state agrees with mpv.
        let mut tasks = Vec::new();
        for i in 0..7 {
            let m = mpv.clone();
            tasks.push(tokio::spawn(async move { m.set_paused(i % 2 == 0).await }));
        }
        for t in tasks {
            t.await.unwrap().unwrap();
        }
        mpv.set_paused(true).await.unwrap();
        assert!(mpv.state().paused && mpv.paused_now().await.unwrap());

        // Without a picture, the sound continues where it paused: not
        // ahead by the dropped audio buffer (0.5 s).
        mpv.set_picture(false, false).await.unwrap();
        mpv.set_paused(false).await.unwrap();
        until(&mpv, "playing without picture", |s| !s.idle && !s.paused).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        for _ in 0..3 {
            mpv.set_paused(true).await.unwrap();
            let at = get(&mpv, "time-pos").await.as_f64().unwrap();
            let t0 = Instant::now();
            mpv.set_paused(false).await.unwrap();
            let now = get(&mpv, "time-pos").await.as_f64().unwrap();
            let elapsed = t0.elapsed().as_secs_f64();
            assert!(now >= at - 0.1 && now <= at + elapsed + 0.25, "paused at {at}, continued at {now} ({elapsed} s)");
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        // A seek while playing without picture: the reopening after it
        // does not jump ahead either.
        mpv.command(json!(["seek", 10.0, "absolute+exact"])).await.unwrap();
        until(&mpv, "seek", |s| s.position_ms.is_some_and(|p| (9_900..10_500).contains(&p))).await;
        let reloads = mpv.audio_reloads();
        let at = get(&mpv, "time-pos").await.as_f64().unwrap();
        let t0 = Instant::now();
        {
            let _ctl = mpv.ctl.lock().await;
            mpv.reopen_audio().await;
        }
        let now = get(&mpv, "time-pos").await.as_f64().unwrap();
        assert!(mpv.audio_reloads() > reloads);
        assert!(now <= at + t0.elapsed().as_secs_f64() + 0.25, "{at} -> {now}");
        assert!(!mpv.state().paused && !mpv.paused_now().await.unwrap(), "playing on");
        mpv.quit().await;
    }

    /// The list says which sound mpv chose only after its first
    /// `playback-restart` (a busy machine): the forced subtitles still
    /// follow the language of the sound.
    #[tokio::test]
    async fn forced_subtitles_when_the_sound_is_known_late() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        // In mpv's place, something that runs; the test speaks for it.
        let program = dir.path().join("mpv");
        std::fs::write(&program, "#!/bin/sh\nexec sleep 20\n").unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut spec = test_spec(dir.path(), dir.path().join("film.mkv"), &[]);
        spec.program = program.to_str().unwrap().into();
        spec.forced_subs = Some(vec![]);
        let socket = spec.socket.clone();
        let (tx, mut asked) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let (stream, _) = tokio::net::UnixListener::bind(&socket).unwrap().accept().await.unwrap();
            let (read, mut write) = stream.into_split();
            let tracks = |chosen: bool| {
                let list = json!([
                    {"id": 1, "type": "audio", "lang": "deu", "selected": chosen},
                    {"id": 1, "type": "sub", "lang": "eng", "forced": true},
                    {"id": 2, "type": "sub", "lang": "deu", "forced": true}
                ]);
                format!("{}\n", json!({"event": "property-change", "name": "track-list", "data": list}))
            };
            write.write_all(tracks(false).as_bytes()).await.unwrap();
            write.write_all(b"{\"event\":\"playback-restart\"}\n").await.unwrap();
            let mut lines = BufReader::new(read).lines();
            let late = tokio::time::sleep(Duration::from_millis(200));
            tokio::pin!(late);
            let mut told = false;
            loop {
                tokio::select! {
                    () = &mut late, if !told => {
                        told = true;
                        write.write_all(tracks(true).as_bytes()).await.unwrap();
                    }
                    line = lines.next_line() => {
                        let Ok(Some(line)) = line else { break };
                        let v: Value = serde_json::from_str(&line).unwrap();
                        let answer = json!({"request_id": v["request_id"], "error": "success"});
                        if write.write_all(format!("{answer}\n").as_bytes()).await.is_err() {
                            break;
                        }
                        if v["command"][1] == "sid" {
                            let _ = tx.send(v["command"][2].clone());
                        }
                    }
                }
            }
        });
        let mpv = Mpv::start(&spec).await.unwrap();
        let first = tokio::time::timeout(Duration::from_secs(5), asked.recv()).await.unwrap();
        assert_eq!(first, Some(json!(2)));
        drop(mpv);
    }

    /// Subtitles "only forced": prmpd picks the forced track of the sound's
    /// language, follows a change of the sound, and keeps a full track the
    /// user chose.
    #[tokio::test]
    async fn real_mpv_forced_subtitles() {
        if !have_tools() {
            eprintln!("mpv or ffmpeg not installed; skipped");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let clip = make_clip(dir.path());
        let mut spec =
            test_spec(dir.path(), clip, &["--vo=null", "--ao=null", "--alang=eng", "--slang=de", "--sid=no"]);
        spec.forced_subs = Some(vec!["de".into()]);
        let mpv = Mpv::start(&spec).await.unwrap();
        let st =
            until(&mpv, "forced English subtitles", |s| s.tracks.iter().any(|t| t.kind == "sub" && t.selected)).await;
        let sub = st.tracks.iter().find(|t| t.kind == "sub" && t.selected).unwrap();
        assert!(sub.forced && sub.lang.as_deref() == Some("eng"), "{sub:?}");
        // German sound: no forced German track, so none.
        mpv.set("aid", json!(1)).await.unwrap();
        mpv.choose_forced_subs(Some(1)).await;
        assert_eq!(get(&mpv, "sid").await, json!(false));
        // A full track the user chose stays.
        mpv.set("sid", json!(1)).await.unwrap();
        until(&mpv, "German subtitles", |s| s.tracks.iter().any(|t| t.kind == "sub" && t.id == 1 && t.selected)).await;
        mpv.set("aid", json!(2)).await.unwrap();
        mpv.choose_forced_subs(Some(2)).await;
        assert_eq!(get(&mpv, "sid").await, json!(1));
        mpv.quit().await;
    }

    /// A stop counts at once while mpv waits until the site sends a video
    /// (its hook made up: mpv itself would go on waiting).
    #[tokio::test]
    async fn stops_while_the_hook_waits() {
        if !have_tools() {
            eprintln!("mpv or ffmpeg not installed; skipped");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let clip = make_clip(dir.path());
        let hook = dir.path().join("ytdl_hook.lua");
        let script = r#"mp.add_hook("on_load", 10, function(hook)
            mp.msg.info("Waiting 20.00 seconds for the stream to become available...")
            hook:defer()
        end)"#;
        std::fs::write(&hook, script).unwrap();
        let mut spec = test_spec(dir.path(), clip, &["--vo=null", "--ao=null", "--ytdl=no"]);
        spec.args.push(format!("--script={}", hook.display()));
        let mpv = Mpv::start(&spec).await.unwrap();
        // Said at once, not only with the next thing mpv reports.
        assert!(mpv.wait_for(Duration::from_secs(10), |s| s.waits().is_some()).await);
        let left = mpv.state().waits().unwrap();
        assert!(left > Duration::from_secs(12) && left <= Duration::from_secs(20), "{left:?}");
        let asked = Instant::now();
        mpv.quit().await;
        assert!(asked.elapsed() < Duration::from_millis(1500), "{:?}", asked.elapsed());
    }

    #[test]
    fn how_long_the_site_makes_it_wait() {
        let said = "[ytdl_hook] Waiting 5.98 seconds for the stream to become available...";
        assert_eq!(hook_waits(said), Some(Duration::from_millis(5980)));
        assert_eq!(hook_waits("[ytdl_hook] Waiting for the stream"), None);
        assert_eq!(hook_waits("[ffmpeg] Waiting 5 seconds"), None);
        assert_eq!(hook_waits("[ytdl_hook] Waiting nan seconds"), None);
        let soon = Instant::now() + Duration::from_secs(5);
        assert!(State { waits_until: Some(soon), ..Default::default() }.waits().is_some());
        assert_eq!(State { waits_until: Some(soon), started: true, ..Default::default() }.waits(), None);
        assert_eq!(State { waits_until: Some(Instant::now()), ..Default::default() }.waits(), None);
    }

    #[test]
    fn yt_dlp_errors_in_the_hook() {
        let l = "[ytdl_hook] ERROR: [youtube] 27is5tVlBHI: Sign in to confirm you’re not a bot. Use --cookies";
        assert_eq!(ytdl_error(l), Some(OnlineError::BotCheck));
        let unsupported = OnlineError::Failed("Unsupported URL".into());
        assert_eq!(ytdl_error("[ytdl_hook] ERROR: Unsupported URL"), Some(unsupported));
        assert_eq!(ytdl_error("[ytdl_hook] youtube-dl failed: unexpected error occurred"), None);
        assert_eq!(ytdl_error("[ffmpeg] tcp: Failed to resolve hostname"), None);
        let st =
            State { ytdl_error: ytdl_error(l), error: Some("unrecognized file format".into()), ..Default::default() };
        assert!(st.not_played().starts_with("YouTube asks to sign in"), "{}", st.not_played());
    }

    /// YouTube refuses the streams: what mpv says then, in short, and that
    /// it is worth another try.
    #[test]
    fn a_site_refuses() {
        let query = format!("expire=1&ip=192.0.2.1&sig={}", "x".repeat(200));
        let url = format!("https://r1.example.org/videoplayback?{query}");
        let said = [
            "[ffmpeg] https: HTTP error 403 Forbidden".to_string(),
            format!("Failed to open {url}."),
            format!("EDL: Could not open source file '{url}'."),
            "No video or audio streams selected.".to_string(),
        ];
        let mut st = State {
            error: Some("no audio or video data played".into()),
            messages: said.iter().map(|l| short_addresses(l)).collect(),
            ..Default::default()
        };
        assert_eq!(st.messages[2], "EDL: Could not open source file 'https://r1.example.org/videoplayback?…'.");
        assert_eq!(st.not_played(), "no audio or video data played: https: HTTP error 403 Forbidden");
        assert!(st.refused() && st.forbidden());
        st.started = true;
        assert!(!st.refused() && !st.forbidden());
        let gone = State { messages: vec!["[ffmpeg] https: HTTP error 404 Not Found".into()], ..Default::default() };
        assert!(!gone.refused() && !gone.forbidden());
        // Short ones stay, and so do those of a box (what it tunes to).
        for l in ["Failed to open http://a/b?c=1.", "", &format!("rtsp://192.0.2.2/?freq=1&{query}")] {
            assert_eq!(short_addresses(l), l);
        }
        assert_eq!(short_addresses(&format!("{url} and {url}")).matches("?…").count(), 2);
    }

    #[test]
    fn why_opening_failed() {
        // A FRITZ!Box refusing RTP over TCP (mpv's own default).
        let messages = [
            "[ffmpeg/demuxer] rtsp: CSeq 3 expected, 0 received.",
            "[ffmpeg/demuxer] rtsp: method SETUP failed: 461Unkown",
            "[lavf] avformat_open_input() failed",
            "Failed to recognize file format.",
            "Exiting... (Errors when loading file)",
        ];
        let st = State {
            error: Some("unrecognized file format".into()),
            messages: messages.map(String::from).to_vec(),
            ..Default::default()
        };
        assert_eq!(
            st.not_played(),
            "unrecognized file format: rtsp: CSeq 3 expected, 0 received.; rtsp: method SETUP failed: 461Unkown"
        );
        // Nothing said before: the error alone.
        let st = State { error: Some("unrecognized file format".into()), ..Default::default() };
        assert_eq!(st.not_played(), "unrecognized file format");
        // An error that says why already stays as it is.
        let st = State {
            error: Some("audio output initialization failed".into()),
            messages: vec!["[ao/alsa] Playback open error: Device or resource busy".into()],
            ..Default::default()
        };
        assert_eq!(st.failure().as_deref(), Some("audio output initialization failed"));
        assert_eq!(without_module("[ffmpeg] tcp: Connection refused"), "tcp: Connection refused");
        assert_eq!(without_module("[vo/gpu] x"), "[vo/gpu] x");
    }

    #[test]
    fn messages_while_playing_are_limited() {
        let t = std::time::Instant::now();
        let mut said = Said::default();
        let logged = (0..15).filter(|_| said.log(t)).count();
        assert_eq!((logged, said.left_out), (MESSAGES_LOGGED as usize, 5));
        assert!(said.log(t + Duration::from_secs(61)));
        assert_eq!((said.logged, said.left_out), (1, 0));
    }
}
