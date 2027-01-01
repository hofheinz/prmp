//! Online videos (YouTube and the other sites yt-dlp supports; DESIGN.md
//! §8.12): searching and expanding playlists with yt-dlp, and the
//! favourites, playlists, history and resume positions that all apps share
//! (`state_dir/online.db`). Playback is mpv with its yt-dlp hook (see
//! `player_online.rs`); prmpd asks yt-dlp first, for the display mode, and
//! hands the answer to the hook ([`Online::look_up`]).
//!
//! yt-dlp is started directly (never through a shell); a query or URL is
//! one argument after `--`, so it cannot be taken for an option. Only
//! http(s) URLs are accepted.

use crate::clock::now;
use crate::config::OnlineVideoConfig;
use crate::db::Db;
use crate::files::{self, Keep};
use crate::util::{clip, clip_opt, is_false, web_url};
use crate::video::picture::Source;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Longest search query.
pub const MAX_QUERY: usize = 200;
/// Entries taken from an online playlist, and kept in one of ours.
pub const MAX_ENTRIES: usize = 500;
/// Videos kept in the history, and resume positions kept.
pub const HISTORY_LEN: usize = 200;
pub const RESUME_LEN: usize = 500;
/// Resume positions are kept for videos at least this long.
pub const RESUME_MIN_DURATION_MS: u64 = 10 * 60_000;
const SEARCH_TIMEOUT: Duration = Duration::from_secs(30);
const RESOLVE_TIMEOUT: Duration = Duration::from_secs(60);
/// The longest wait for yt-dlp before a video plays; after it, mpv's hook
/// asks again itself.
const LOOK_UP_TIMEOUT: Duration = Duration::from_secs(30);
/// yt-dlp's answer for the video about to play (in the yt-dlp cache).
const LOOKED_UP: &str = "playing.json";
/// Largest JSON read from yt-dlp (a long playlist, a video's formats).
const MAX_OUTPUT: usize = 32 << 20;
/// yt-dlp runs at the same time (each is a Python process).
const PARALLEL: usize = 2;

/// The address of a video file or stream itself (not a page): mpv plays it
/// without yt-dlp, which would only find the same.
pub fn is_media(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
    web_url(url) && [".mp4", ".m4v", ".mkv", ".webm", ".mov", ".ts", ".m3u8", ".mpd"].iter().any(|e| path.ends_with(e))
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Video,
    /// A playlist or channel: played as the list of its videos.
    Playlist,
}

/// A video (or an online playlist) as lists show it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub url: String,
    #[serde(default)]
    pub title: String,
    /// The site's id of the video.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Channel or uploader.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    /// Picture address (loaded by the apps from the web).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<String>,
    #[serde(default)]
    pub kind: Kind,
    /// A live stream.
    #[serde(default, skip_serializing_if = "is_false")]
    pub live: bool,
    /// Where it was left (filled in by the player; ignored when sent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume_ms: Option<u64>,
    /// When it was broadcast (Unix seconds; Mediathek programmes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aired: Option<i64>,
    /// What it is about (Mediathek programmes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The programme's page (Mediathek programmes; its picture comes from
    /// there, see `mediathek.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// The broadcaster does not send it to where the player is (Mediathek
    /// programmes just found; filled in by the player, see `reach.rs`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub blocked: bool,
}

impl Item {
    /// Checked and trimmed: an http(s) URL, texts of sane length, a
    /// thumbnail only if it is an http(s) address.
    pub fn clean(mut self) -> Option<Item> {
        self.url = self.url.trim().to_string();
        if !web_url(&self.url) {
            return None;
        }
        self.title = clip(&self.title, 300);
        if self.title.is_empty() {
            self.title = self.url.clone();
        }
        self.id = clip_opt(self.id.as_deref(), 100);
        self.channel = clip_opt(self.channel.as_deref(), 200);
        self.thumbnail = self.thumbnail.filter(|t| web_url(t));
        self.resume_ms = None;
        self.blocked = false;
        self.description = clip_opt(self.description.as_deref(), 2000);
        self.page = self.page.filter(|p| web_url(p));
        Some(self)
    }
}

// ---- yt-dlp ----

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum OnlineError {
    #[error("cannot run yt-dlp ({0}); is it installed?")]
    Spawn(String),
    #[error("yt-dlp took too long")]
    Timeout,
    /// YouTube's bot check ("Sign in to confirm you're not a bot"): every
    /// video fails alike until it passes, and prmpd has no cookie file.
    #[error(
        "YouTube asks to sign in to confirm this is not a bot. It usually passes after some hours; \
         a cookie file ([online_video] cookies) gets past it"
    )]
    BotCheck,
    /// The same with the cookie file: its sign-in does not count.
    #[error(
        "YouTube does not accept the sign-in in the cookie file ([online_video] cookies): \
         it has probably expired. Export the file again (see INSTALL.md)"
    )]
    CookiesExpired,
    /// Sent only to other countries than the player's.
    #[error("it is not available where the player is")]
    NotHere,
    #[error("{0}")]
    Failed(String),
    #[error("{0}")]
    Bad(String),
}

/// What yt-dlp says, in lower case, of a video that is not for the
/// player's country.
const NOT_HERE: [&str; 5] =
    ["in your country", "from your location", "geo restriction", "geo-restrict", "only available in switzerland"];

impl OnlineError {
    /// The code for the apps (docs/API.md, "Errors").
    pub fn code(&self) -> &'static str {
        match self {
            OnlineError::Spawn(_) => "online_unavailable",
            OnlineError::Timeout => "online_timeout",
            OnlineError::BotCheck => "bot_check",
            OnlineError::CookiesExpired => "cookies_expired",
            OnlineError::NotHere => "not_here",
            OnlineError::Failed(_) => "online_error",
            OnlineError::Bad(_) => "bad_request",
        }
    }

    /// YouTube wants a sign-in for any video: the next one would fail
    /// alike, and each try makes YouTube stricter.
    pub fn for_all(&self) -> bool {
        matches!(self, OnlineError::BotCheck | OnlineError::CookiesExpired)
    }

    /// From yt-dlp's `ERROR:` line (without that word).
    pub fn said(line: &str) -> Self {
        // Not by "sign in to confirm", which also asks for one's age.
        let lower = line.to_ascii_lowercase();
        if lower.contains("not a bot") {
            return OnlineError::BotCheck;
        }
        if NOT_HERE.iter().any(|n| lower.contains(n)) {
            return OnlineError::NotHere;
        }
        // yt-dlp's advice on its own options helps nobody here.
        let line = clip(line.split(" Use --cookies").next().unwrap_or(line), 300);
        OnlineError::Failed(if line.is_empty() { "yt-dlp failed".into() } else { line })
    }
}

/// yt-dlp tells of an answer that means "not for you".
fn refused(why: &str) -> bool {
    ["HTTP Error 403", "HTTP Error 451"].iter().any(|e| why.contains(e))
}

/// The common yt-dlp arguments: JSON of everything at once, playlists
/// only listed (not each video extracted), no files written but the cache.
fn base_args(cache_dir: &Path) -> Vec<String> {
    vec![
        "--no-warnings".into(),
        "--no-progress".into(),
        "--cache-dir".into(),
        cache_dir.display().to_string(),
        "--socket-timeout".into(),
        "15".into(),
        "--flat-playlist".into(),
        "-J".into(),
    ]
}

/// YouTube's search filter "type: playlist" (`sp=EgIQAw==`).
const PLAYLIST_FILTER: &str = "EgIQAw%3D%3D";

/// Arguments for a search for `query`, at most `n` results: videos
/// (`ytsearchN:`), or playlists (YouTube's results page with its playlist
/// filter, which yt-dlp reads as a list of them).
pub fn search_args(cache_dir: &Path, query: &str, n: u32, kind: Kind) -> Result<Vec<String>, OnlineError> {
    let q = query.trim();
    if q.is_empty() || q.chars().count() > MAX_QUERY || q.chars().any(char::is_control) {
        return Err(OnlineError::Bad(format!("a search of 1 to {MAX_QUERY} characters")));
    }
    let n = n.clamp(1, 50);
    let mut a = base_args(cache_dir);
    match kind {
        Kind::Video => {
            a.push("--".into());
            a.push(format!("ytsearch{n}:{q}"));
        }
        Kind::Playlist => {
            a.push("--playlist-items".into());
            a.push(format!("1:{n}"));
            a.push("--".into());
            a.push(format!(
                "https://www.youtube.com/results?search_query={}&sp={PLAYLIST_FILTER}",
                crate::net::encode(q)
            ));
        }
    }
    Ok(a)
}

/// Arguments to list what `url` is: a video, or a playlist's videos.
pub fn resolve_args(cache_dir: &Path, url: &str) -> Result<Vec<String>, OnlineError> {
    if !web_url(url) {
        return Err(OnlineError::Bad("an http(s) address".into()));
    }
    let mut a = base_args(cache_dir);
    a.push("--playlist-items".into());
    a.push(format!("1:{MAX_ENTRIES}"));
    a.push("--".into());
    a.push(url.to_string());
    Ok(a)
}

/// Arguments to look up the video at `url` as mpv's yt-dlp hook does
/// (mpv 0.42, `ytdl_hook.lua`, with `--ytdl-format` and `no-playlist`
/// from [`Online::mpv_args`]): the hook reads the answer in place of its
/// own (`load-info-json`), and chooses the same from it.
pub fn look_up_args(cache_dir: &Path, url: &str, format: &str) -> Result<Vec<String>, OnlineError> {
    if !web_url(url) {
        return Err(OnlineError::Bad("an http(s) address".into()));
    }
    let mut a: Vec<String> =
        ["--no-warnings", "--no-progress", "-J", "--flat-playlist", "--sub-format", "ass/srt/best"]
            .map(String::from)
            .to_vec();
    a.extend(["--format".into(), format.to_string(), "--no-playlist".into()]);
    a.extend(["--sub-langs", "all", "--write-srt", "--socket-timeout", "15", "--cache-dir"].map(String::from));
    a.push(cache_dir.display().to_string());
    a.push("--".into());
    a.push(url.to_string());
    Ok(a)
}

/// What yt-dlp says of a video before it plays ([`Online::look_up`]).
pub struct LookedUp {
    /// Its picture, in the format that plays.
    pub picture: Source,
    /// The file with yt-dlp's answer, for mpv's hook.
    pub info: PathBuf,
    /// It is live now.
    pub live: bool,
    /// A broadcast, live or just ended: its picture is not remembered, as
    /// the same address is an ordinary video later.
    pub broadcast: bool,
    /// The format to play in place of the one chosen ([`one_format`]).
    pub format: Option<String>,
    /// Asked with the cookie file.
    pub signed_in: bool,
}

/// Whether the video is live now, as yt-dlp says.
fn is_live(v: &Value) -> bool {
    v["live_status"].as_str() == Some("is_live") || v["is_live"].as_bool() == Some(true)
}

/// Whether a format (or the answer, for one format) has this kind of
/// track: `vcodec` or `acodec`. Unknown (absent): no.
fn has(f: &Value, codec: &str) -> bool {
    f[codec].as_str().is_some_and(|c| c != "none")
}

/// The formats yt-dlp chose: a pair, or the one with both.
fn chosen(v: &Value) -> &[Value] {
    v["requested_formats"].as_array().map_or(std::slice::from_ref(v), Vec::as_slice)
}

/// Live streams: the HLS format with both picture and sound to play in
/// place of the pair chosen, of the same height. mpv opens a pair as one
/// file and gives up if either stream does not open ("unrecognized file
/// format"); they also run from two playlists that move on. YouTube has the
/// same pictures with sound. Just ended (`post_live`), its other formats
/// still point at the broadcast and do not open: HLS, if need be with fewer
/// lines, until the recording is there.
fn one_format(v: &Value) -> Option<&Value> {
    let hls = |f: &Value| f["protocol"].as_str().is_some_and(|p| p.starts_with("m3u8"));
    let ended = v["live_status"].as_str() == Some("post_live");
    let parts = chosen(v);
    if !(is_live(v) || ended) || (parts.len() == 1 && (!ended || hls(v))) {
        return None;
    }
    let height = |f: &Value| f["height"].as_u64().unwrap_or(0);
    let fps = |f: &Value| f["fps"].as_f64().unwrap_or(0.0);
    let picture = parts.iter().find(|f| has(f, "vcodec"))?;
    // Its name goes into a format selection.
    let plain = |f: &Value| {
        f["format_id"].as_str().is_some_and(|i| {
            !i.is_empty() && i.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        })
    };
    v["formats"]
        .as_array()?
        .iter()
        .filter(|f| hls(f) && has(f, "vcodec") && has(f, "acodec") && plain(f))
        .filter(|f| height(f) == height(picture) || (ended && height(f) < height(picture)))
        .filter(|f| fps(picture) == 0.0 || fps(f) <= fps(picture) + 1.0)
        .max_by(|a, b| {
            let rate = |f: &Value| f["tbr"].as_f64().unwrap_or(0.0);
            height(a).cmp(&height(b)).then(fps(a).total_cmp(&fps(b))).then(rate(a).total_cmp(&rate(b)))
        })
}

/// The picture of a video as yt-dlp chose it (`-J` with a format): the
/// video format of a pair, or the one format with both.
pub fn picture_of(v: &Value) -> Option<Source> {
    if v["_type"].as_str().is_some_and(|t| t != "video") {
        return None;
    }
    picture_in(chosen(v).iter().find(|f| has(f, "vcodec"))?, v)
}

/// The picture of one format of yt-dlp's answer `v`.
fn picture_in(f: &Value, v: &Value) -> Option<Source> {
    let size = |k: &str| f[k].as_u64().and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0);
    let range = f["dynamic_range"].as_str().or(v["dynamic_range"].as_str());
    Some(Source {
        width: size("width")?,
        height: size("height")?,
        fps: f["fps"].as_f64().filter(|r| r.is_finite() && *r > 0.0),
        interlaced: false,
        codec: f["vcodec"].as_str().and_then(codec_name),
        hdr: range.map(|r| !r.eq_ignore_ascii_case("SDR")),
        hlg: range.is_some_and(|r| r.eq_ignore_ascii_case("HLG")),
    })
}

/// mpv's codec name for one in yt-dlp's (RFC 6381) form: `vp09.00.40.08`
/// is `vp9`.
fn codec_name(vcodec: &str) -> Option<String> {
    let base = vcodec.split('.').next()?.to_ascii_lowercase();
    let name = match base.as_str() {
        "avc1" | "avc3" | "h264" => "h264",
        "hev1" | "hvc1" | "hevc" | "h265" => "hevc",
        "vp09" | "vp9" => "vp9",
        "vp08" | "vp8" => "vp8",
        "av01" | "av1" => "av1",
        _ => return None,
    };
    Some(name.into())
}

/// Seconds (a number) as milliseconds.
fn ms(v: &Value) -> Option<u64> {
    v.as_f64().filter(|s| s.is_finite() && *s >= 0.0).map(|s| (s * 1000.0).round() as u64)
}

fn http(v: &Value) -> Option<&str> {
    v.as_str().filter(|u| web_url(u))
}

/// A picture of about 320–640 pixels wide (lists show it small).
fn thumbnail(v: &Value) -> Option<String> {
    let list: Vec<(&str, u64)> = v["thumbnails"]
        .as_array()
        .map(|a| a.iter().filter_map(|t| Some((http(&t["url"])?, t["width"].as_u64().unwrap_or(0)))).collect())
        .unwrap_or_default();
    let fit = list.iter().filter(|(_, w)| (320..=640).contains(w)).min_by_key(|(_, w)| *w);
    let pick = fit.or_else(|| list.iter().max_by_key(|(_, w)| *w)).map(|(u, _)| u.to_string());
    http(&v["thumbnail"]).map(str::to_string).or(pick)
}

/// One video or playlist of yt-dlp's JSON (a full description or a flat
/// playlist entry).
pub fn parse_item(v: &Value) -> Option<Item> {
    let id = v["id"].as_str();
    let ie = v["ie_key"].as_str().or(v["extractor_key"].as_str()).unwrap_or("");
    let url = http(&v["webpage_url"])
        .or(http(&v["url"]))
        .or(http(&v["original_url"]))
        .map(str::to_string)
        // Flat YouTube entries of older versions carry only the id.
        .or_else(|| (ie == "Youtube").then(|| id.map(|i| format!("https://www.youtube.com/watch?v={i}"))).flatten())?;
    let kind = match (v["_type"].as_str(), ie) {
        (Some("playlist"), _) | (_, "YoutubeTab") => Kind::Playlist,
        _ => Kind::Video,
    };
    Item {
        url,
        title: v["title"].as_str().unwrap_or("").to_string(),
        id: id.map(str::to_string),
        channel: v["channel"]
            .as_str()
            .or(v["uploader"].as_str())
            .or(v["playlist_uploader"].as_str())
            .map(str::to_string),
        duration_ms: ms(&v["duration"]),
        thumbnail: thumbnail(v),
        kind,
        live: is_live(v),
        ..Item::default()
    }
    .clean()
}

/// The videos of a playlist (search results are one too).
pub fn parse_entries(v: &Value) -> Vec<Item> {
    v["entries"].as_array().map(|a| a.iter().filter_map(parse_item).take(MAX_ENTRIES).collect()).unwrap_or_default()
}

/// What an address stands for: a video, or a playlist with its videos.
#[derive(Debug, Clone, Serialize)]
pub struct Resolved {
    pub item: Item,
    pub entries: Vec<Item>,
    /// The entry the address pointed to (`watch?v=…&list=…`), else 0.
    pub start: usize,
}

/// yt-dlp's JSON for `url` (see [`resolve_args`]).
pub fn parse_resolved(v: &Value, url: &str) -> Option<Resolved> {
    let mut item = parse_item(v).or_else(|| {
        Item { url: url.to_string(), title: v["title"].as_str().unwrap_or("").to_string(), ..Item::default() }.clean()
    })?;
    if v["_type"].as_str() != Some("playlist") {
        item.kind = Kind::Video;
        return Some(Resolved { item, entries: Vec::new(), start: 0 });
    }
    item.kind = Kind::Playlist;
    // The address of the playlist as given (yt-dlp's webpage_url may be
    // another form of it).
    item.url = url.to_string();
    let entries = parse_entries(v);
    item.duration_ms = None;
    if item.thumbnail.is_none() {
        item.thumbnail = entries.first().and_then(|e| e.thumbnail.clone());
    }
    let wanted = query_param(url, "v");
    let start = wanted.and_then(|w| entries.iter().position(|e| e.id.as_deref() == Some(w.as_str()))).unwrap_or(0);
    Some(Resolved { item, entries, start })
}

/// A query parameter of a URL (not decoded; ids need no decoding).
fn query_param(url: &str, name: &str) -> Option<String> {
    let q = url.split_once('?')?.1.split('#').next()?;
    q.split('&').find_map(|kv| kv.split_once('=').filter(|(k, _)| *k == name).map(|(_, v)| v.to_string()))
}

/// The error line of yt-dlp's output (`ERROR: [youtube] x: Video unavailable`),
/// without that word.
fn error_line(stderr: &str) -> &str {
    let lines: Vec<&str> = stderr.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let line = lines.iter().rev().find(|l| l.starts_with("ERROR:")).or(lines.last()).copied().unwrap_or("");
    line.trim_start_matches("ERROR:").trim()
}

/// yt-dlp's error is one that a sign-in may help with: it then advises its
/// options for that. A private playlist "does not exist" for a guest.
fn wants_sign_in(line: &str) -> bool {
    line.contains("--cookies") || line.contains("does not exist") || OnlineError::said(line) == OnlineError::BotCheck
}

/// yt-dlp's warning that the site took the sign-in in the cookie file back.
fn sign_in_expired(stderr: &str) -> bool {
    stderr.contains("cookies are no longer valid")
}

/// The format if nothing matches `[online_video] format`; `<=?`: also one
/// whose height is not known.
const OTHER_FORMAT: &str = "bestvideo[height<=?1080]+bestaudio/best[height<=?1080]";

/// yt-dlp found the video, but no format, or none that was asked for.
fn is_no_format(msg: &str) -> bool {
    msg.contains("Requested format is not available")
}

/// The cookie file for yt-dlp (`[online_video] cookies`): a fresh copy of
/// the user's file for each use, since yt-dlp writes the cookies back when
/// it ends, and two at once would spoil a shared file.
#[derive(Debug, Clone, Default)]
pub struct Cookies {
    source: Option<PathBuf>,
}

impl Cookies {
    pub fn new(source: &str) -> Self {
        Cookies { source: (!source.trim().is_empty()).then(|| PathBuf::from(source.trim())) }
    }

    /// Copy the file to `to` (readable only by us).
    fn copy_to(&self, to: &Path) -> Result<PathBuf, OnlineError> {
        let from = self.source.as_deref().unwrap_or(Path::new(""));
        std::fs::read(from).and_then(|data| files::write(to, &data, Keep::Secret)).map_err(|e| {
            let why = format!("the cookie file {} cannot be read: {e}", from.display());
            tracing::warn!("online: {why}");
            OnlineError::Failed(why)
        })?;
        Ok(to.to_path_buf())
    }
}

/// A file removed when dropped.
struct TempFile(Option<PathBuf>);

impl Drop for TempFile {
    fn drop(&mut self) {
        if let Some(p) = &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// How long after YouTube's bot check videos are asked for signed in at
/// once: it lasts for hours, and each video would begin with a refusal.
const CHECK_LASTS: Duration = Duration::from_secs(3 * 3600);

/// Runs yt-dlp.
pub struct YtDlp {
    program: String,
    cache_dir: PathBuf,
    slots: tokio::sync::Semaphore,
    cookies: Cookies,
    /// When a guest last met YouTube's bot check.
    checked: Mutex<Option<Instant>>,
    runs: std::sync::atomic::AtomicU64,
}

/// yt-dlp's answer, and whether it was asked with the cookie file.
struct Answer {
    json: Value,
    signed_in: bool,
}

/// Why one run of yt-dlp gave none.
struct Failure {
    error: OnlineError,
    /// Asked the other way (signed in, or as a guest) it may give one.
    other_way: bool,
}

impl From<OnlineError> for Failure {
    fn from(error: OnlineError) -> Self {
        Failure { error, other_way: false }
    }
}

impl YtDlp {
    pub fn new(program: &str, cache_dir: PathBuf, cookies: Cookies) -> Self {
        YtDlp {
            program: program.to_string(),
            cache_dir,
            slots: tokio::sync::Semaphore::new(PARALLEL),
            cookies,
            checked: Mutex::new(None),
            runs: Default::default(),
        }
    }

    /// There is a cookie file to sign in with.
    pub fn can_sign_in(&self) -> bool {
        self.cookies.source.is_some()
    }

    /// The next video is asked for with the cookie file at once: YouTube's
    /// bot check was met not long ago.
    fn signs_in(&self) -> bool {
        self.can_sign_in() && self.checked.lock().unwrap().is_some_and(|t| t.elapsed() < CHECK_LASTS)
    }

    /// Run yt-dlp for its answer: as a guest, and with the cookie file only
    /// where the site wants a sign-in, for YouTube may block an account
    /// that asks much. After its bot check, signed in at once for a while.
    /// Signed in, yt-dlp asks as another kind of client, which may be given
    /// no format it can use for a video others can watch: then as a guest.
    async fn run(&self, args: Vec<String>, timeout: Duration) -> Result<Answer, OnlineError> {
        let signed_in = self.signs_in();
        let first = match self.run_once(&args, timeout, signed_in).await {
            Ok(json) => return Ok(Answer { json, signed_in }),
            Err(e) => e,
        };
        if !(first.other_way && self.can_sign_in()) {
            return Err(first.error);
        }
        let how = |signed_in| if signed_in { "with the cookie file" } else { "without the cookie file" };
        tracing::info!("online: refused {}; asking {}", how(signed_in), how(!signed_in));
        match self.run_once(&args, timeout, !signed_in).await {
            Ok(json) => Ok(Answer { json, signed_in: !signed_in }),
            // The guest meets the bot check, of course.
            Err(e) if signed_in && e.error.for_all() => Err(first.error),
            Err(e) => Err(e.error),
        }
    }

    async fn run_once(&self, args: &[String], timeout: Duration, signed_in: bool) -> Result<Value, Failure> {
        use tokio::io::AsyncReadExt;
        let _slot = self.slots.acquire().await.map_err(|e| OnlineError::Failed(e.to_string()))?;
        let cache = self.cache_dir.display().to_string();
        let n = self.runs.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let cookies = match signed_in.then(|| self.cookies.copy_to(&self.cache_dir.join(format!("cookies-{n}.txt")))) {
            Some(Err(error)) => return Err(Failure { error, other_way: true }),
            copy => TempFile(copy.and_then(Result::ok)),
        };
        let mut cmd = tokio::process::Command::new(&self.program);
        if let Some(c) = &cookies.0 {
            cmd.arg("--cookies").arg(c);
        }
        // Signed in, its warnings say that the sign-in has expired.
        cmd.args(args.iter().filter(|a| !(signed_in && *a == "--no-warnings")))
            // Inside the sandbox only the cache directory is writable.
            .env("HOME", &cache)
            .env("XDG_CACHE_HOME", &cache)
            .env("TMPDIR", &cache)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        let mut child = cmd.spawn().map_err(|e| OnlineError::Spawn(e.to_string()))?;
        let (mut out, mut err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
        let work = async {
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            let read_out = async {
                (&mut out).take(MAX_OUTPUT as u64 + 1).read_to_end(&mut stdout).await?;
                Ok::<_, std::io::Error>(())
            };
            let read_err = async {
                (&mut err).take(1 << 20).read_to_end(&mut stderr).await?;
                Ok::<_, std::io::Error>(())
            };
            let (a, b) = tokio::join!(read_out, read_err);
            a.and(b).map_err(|e| OnlineError::Failed(e.to_string()))?;
            let status = child.wait().await.map_err(|e| OnlineError::Failed(e.to_string()))?;
            Ok::<_, OnlineError>((status, stdout, stderr))
        };
        let (status, stdout, stderr) =
            tokio::time::timeout(timeout, work).await.map_err(|_| OnlineError::Timeout)??;
        if stdout.len() > MAX_OUTPUT {
            return Err(OnlineError::Failed("yt-dlp's answer is too large".into()).into());
        }
        let stderr = String::from_utf8_lossy(&stderr);
        let expired = signed_in && sign_in_expired(&stderr);
        if expired {
            tracing::warn!("online: the sign-in in the cookie file has expired: export it again (see INSTALL.md)");
        }
        match serde_json::from_slice::<Value>(&stdout) {
            Ok(v) if v.is_object() => Ok(v),
            _ if !status.success() => {
                tracing::info!("yt-dlp failed ({status}): {}", stderr.trim());
                let line = error_line(&stderr);
                let error = match OnlineError::said(line) {
                    OnlineError::BotCheck if signed_in => OnlineError::CookiesExpired,
                    OnlineError::BotCheck => {
                        *self.checked.lock().unwrap() = Some(Instant::now());
                        OnlineError::BotCheck
                    }
                    _ if expired && wants_sign_in(line) => OnlineError::CookiesExpired,
                    e => e,
                };
                Err(Failure { error, other_way: is_no_format(line) || (!signed_in && wants_sign_in(line)) })
            }
            _ => Err(OnlineError::Failed("yt-dlp gave no usable answer".into()).into()),
        }
    }

    /// Videos or (`Kind::Playlist`) playlists found for `query`.
    pub async fn search(&self, query: &str, n: u32, kind: Kind) -> Result<Vec<Item>, OnlineError> {
        let v = self.run(search_args(&self.cache_dir, query, n, kind)?, SEARCH_TIMEOUT).await?.json;
        Ok(parse_entries(&v).into_iter().filter(|i| i.kind == kind).collect())
    }

    pub async fn resolve(&self, url: &str) -> Result<Resolved, OnlineError> {
        let v = match self.run(resolve_args(&self.cache_dir, url)?, RESOLVE_TIMEOUT).await {
            // A video file itself that its server refuses.
            Err(OnlineError::Failed(why)) if is_media(url) && refused(&why) => return Err(OnlineError::NotHere),
            answer => answer?.json,
        };
        parse_resolved(&v, url).ok_or_else(|| OnlineError::Failed("yt-dlp found nothing to play there".into()))
    }

    /// The online playlist at `url` and its videos, to keep as one of ours.
    pub async fn playlist(&self, url: &str) -> Result<(Item, Vec<Item>), OnlineError> {
        playlist_videos(self.resolve(url).await?)
    }
}

/// An online playlist and its videos (playlists in it, as a channel's
/// list of playlists has, are left out).
pub fn playlist_videos(r: Resolved) -> Result<(Item, Vec<Item>), OnlineError> {
    if r.item.kind != Kind::Playlist {
        return Err(OnlineError::Bad("that address is a single video, not a playlist".into()));
    }
    let videos: Vec<Item> = r.entries.into_iter().filter(|e| e.kind == Kind::Video).collect();
    if videos.is_empty() {
        return Err(OnlineError::Failed("the playlist has no videos".into()));
    }
    Ok((r.item, videos))
}

// ---- the store ----

/// Schema steps; `PRAGMA user_version` counts those applied.
const MIGRATIONS: &[&str] = &[
    // v1
    r#"
    CREATE TABLE favorites(
        id INTEGER PRIMARY KEY,
        url TEXT NOT NULL UNIQUE,
        item TEXT NOT NULL,
        added INTEGER NOT NULL
    );
    CREATE TABLE playlists(
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        created INTEGER NOT NULL,
        modified INTEGER NOT NULL,
        version INTEGER NOT NULL DEFAULT 1
    );
    CREATE TABLE playlist_entries(
        playlist INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
        position INTEGER NOT NULL,
        item TEXT NOT NULL,
        PRIMARY KEY(playlist, position)
    );
    CREATE TABLE history(
        url TEXT PRIMARY KEY,
        item TEXT NOT NULL,
        played INTEGER NOT NULL
    );
    CREATE TABLE resume(
        url TEXT PRIMARY KEY,
        position_ms INTEGER NOT NULL,
        updated INTEGER NOT NULL
    );
    "#,
    // v2: the online playlist one of ours was taken from (its address).
    "ALTER TABLE playlists ADD COLUMN source TEXT;",
];

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Favorite {
    pub fav_id: i64,
    pub added: i64,
    #[serde(flatten)]
    pub item: Item,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PlaylistInfo {
    pub id: i64,
    pub name: String,
    pub length: usize,
    /// Sum of the known durations.
    pub duration_ms: u64,
    /// The first entry's picture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<String>,
    pub created: i64,
    pub modified: i64,
    pub version: i64,
    /// The online playlist it was taken from (its address), if any: it
    /// can be updated from there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct HistoryEntry {
    pub played: i64,
    #[serde(flatten)]
    pub item: Item,
}

#[derive(Debug, thiserror::Error)]
pub enum EditError {
    #[error("not found")]
    NotFound,
    #[error("the playlist was changed meanwhile (version {0})")]
    Conflict(i64),
    #[error("{0}")]
    Bad(String),
    #[error(transparent)]
    Db(#[from] rusqlite::Error),
}

fn to_json(i: &Item) -> String {
    serde_json::to_string(i).unwrap_or_default()
}

fn from_json(s: &str) -> Option<Item> {
    serde_json::from_str::<Item>(s).ok()
}

fn clean_name(name: &str) -> Result<String, EditError> {
    let n = clip(name, 200);
    if n.is_empty() { Err(EditError::Bad("a name is needed".into())) } else { Ok(n) }
}

pub struct OnlineStore {
    db: Db,
}

impl OnlineStore {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        Ok(OnlineStore { db: Db::open(path, MIGRATIONS)? })
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.conn()
    }

    // -- favourites --

    pub fn favorites(&self) -> rusqlite::Result<Vec<Favorite>> {
        let conn = self.conn();
        let mut q = conn.prepare("SELECT id, item, added FROM favorites ORDER BY added DESC, id DESC")?;
        let rows = q.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?;
        let mut out = Vec::new();
        for r in rows {
            let (fav_id, item, added) = r?;
            if let Some(item) = from_json(&item) {
                out.push(Favorite { fav_id, added, item });
            }
        }
        drop(q);
        Self::annotate(&conn, out.iter_mut().map(|f| &mut f.item))?;
        Ok(out)
    }

    /// Add a favourite (an address already there is updated, keeping its id).
    pub fn add_favorite(&self, item: Item) -> Result<Favorite, EditError> {
        let item = item.clean().ok_or_else(|| EditError::Bad("an http(s) address".into()))?;
        let conn = self.conn();
        let added = now();
        conn.execute(
            "INSERT INTO favorites(url, item, added) VALUES(?1, ?2, ?3)
             ON CONFLICT(url) DO UPDATE SET item = excluded.item",
            params![item.url, to_json(&item), added],
        )?;
        let (fav_id, added): (i64, i64) =
            conn.query_row("SELECT id, added FROM favorites WHERE url = ?1", [&item.url], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?;
        Ok(Favorite { fav_id, added, item })
    }

    pub fn remove_favorite(&self, id: i64) -> rusqlite::Result<bool> {
        Ok(self.conn().execute("DELETE FROM favorites WHERE id = ?1", [id])? > 0)
    }

    // -- playlists --

    fn entries_of(conn: &Connection, id: i64) -> rusqlite::Result<Vec<Item>> {
        let mut q = conn.prepare("SELECT item FROM playlist_entries WHERE playlist = ?1 ORDER BY position")?;
        let rows = q.query_map([id], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            if let Some(i) = from_json(&r?) {
                out.push(i);
            }
        }
        Ok(out)
    }

    fn info(conn: &Connection, id: i64) -> rusqlite::Result<Option<PlaylistInfo>> {
        let head = conn
            .query_row("SELECT name, created, modified, version, source FROM playlists WHERE id = ?1", [id], |r| {
                Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get::<_, Option<String>>(4)?))
            })
            .optional()?;
        let Some((name, created, modified, version, source)) = head else { return Ok(None) };
        let entries = Self::entries_of(conn, id)?;
        Ok(Some(PlaylistInfo {
            id,
            name,
            length: entries.len(),
            duration_ms: entries.iter().filter_map(|e| e.duration_ms).sum(),
            thumbnail: entries.iter().find_map(|e| e.thumbnail.clone()),
            created,
            modified,
            version,
            source,
        }))
    }

    pub fn playlists(&self) -> rusqlite::Result<Vec<PlaylistInfo>> {
        let conn = self.conn();
        let ids: Vec<i64> = conn
            .prepare("SELECT id FROM playlists ORDER BY name COLLATE NOCASE, id")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        ids.into_iter().filter_map(|id| Self::info(&conn, id).transpose()).collect()
    }

    /// A playlist and its entries (with their resume positions).
    pub fn playlist(&self, id: i64) -> rusqlite::Result<Option<(PlaylistInfo, Vec<Item>)>> {
        let conn = self.conn();
        let Some(info) = Self::info(&conn, id)? else { return Ok(None) };
        let mut entries = Self::entries_of(&conn, id)?;
        Self::annotate(&conn, entries.iter_mut())?;
        Ok(Some((info, entries)))
    }

    /// A new playlist; `source`: the online playlist its entries come from.
    pub fn create_playlist(
        &self,
        name: &str,
        entries: Vec<Item>,
        source: Option<&str>,
    ) -> Result<PlaylistInfo, EditError> {
        let name = clean_name(name)?;
        if source.is_some_and(|s| !web_url(s)) {
            return Err(EditError::Bad("the source must be an http(s) address".into()));
        }
        let entries: Vec<Item> = entries.into_iter().filter_map(Item::clean).take(MAX_ENTRIES).collect();
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let t = now();
        tx.execute(
            "INSERT INTO playlists(name, created, modified, source) VALUES(?1, ?2, ?2, ?3)",
            params![name, t, source],
        )?;
        let id = tx.last_insert_rowid();
        Self::write_entries(&tx, id, &entries)?;
        tx.commit()?;
        Self::info(&conn, id)?.ok_or(EditError::NotFound)
    }

    fn write_entries(conn: &Connection, id: i64, entries: &[Item]) -> rusqlite::Result<()> {
        conn.execute("DELETE FROM playlist_entries WHERE playlist = ?1", [id])?;
        let mut ins = conn.prepare("INSERT INTO playlist_entries(playlist, position, item) VALUES(?1, ?2, ?3)")?;
        for (i, e) in entries.iter().enumerate() {
            ins.execute(params![id, i as i64, to_json(e)])?;
        }
        Ok(())
    }

    /// Change a playlist's entries (and/or name) with `f`, checking the
    /// version the client saw (`If-Match`), if it sent one.
    pub fn edit(
        &self,
        id: i64,
        expected: Option<i64>,
        f: impl FnOnce(&mut String, &mut Vec<Item>) -> Result<(), EditError>,
    ) -> Result<PlaylistInfo, EditError> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let (mut name, version): (String, i64) = tx
            .query_row("SELECT name, version FROM playlists WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
            .ok_or(EditError::NotFound)?;
        if expected.is_some_and(|v| v != version) {
            return Err(EditError::Conflict(version));
        }
        let mut entries = Self::entries_of(&tx, id)?;
        f(&mut name, &mut entries)?;
        if entries.len() > MAX_ENTRIES {
            return Err(EditError::Bad(format!("a playlist holds at most {MAX_ENTRIES} videos")));
        }
        tx.execute(
            "UPDATE playlists SET name = ?2, modified = ?3, version = version + 1 WHERE id = ?1",
            params![id, name, now()],
        )?;
        Self::write_entries(&tx, id, &entries)?;
        tx.commit()?;
        Self::info(&conn, id)?.ok_or(EditError::NotFound)
    }

    pub fn rename_playlist(&self, id: i64, name: &str) -> Result<PlaylistInfo, EditError> {
        let n = clean_name(name)?;
        self.edit(id, None, |name, _| {
            *name = n;
            Ok(())
        })
    }

    /// Insert videos at `index` (default: at the end).
    pub fn add_entries(
        &self,
        id: i64,
        items: Vec<Item>,
        index: Option<usize>,
        expected: Option<i64>,
    ) -> Result<PlaylistInfo, EditError> {
        let items: Vec<Item> = items.into_iter().filter_map(Item::clean).collect();
        if items.is_empty() {
            return Err(EditError::Bad("no videos with an http(s) address".into()));
        }
        self.edit(id, expected, |_, entries| {
            let at = index.unwrap_or(entries.len()).min(entries.len());
            entries.splice(at..at, items);
            Ok(())
        })
    }

    /// The online playlist one of ours was taken from (`Ok(None)`: none).
    pub fn source(&self, id: i64) -> Result<Option<String>, EditError> {
        self.conn()
            .query_row("SELECT source FROM playlists WHERE id = ?1", [id], |r| r.get::<_, Option<String>>(0))
            .optional()?
            .ok_or(EditError::NotFound)
    }

    /// All entries anew (a playlist updated from its source).
    pub fn replace_entries(&self, id: i64, items: Vec<Item>) -> Result<PlaylistInfo, EditError> {
        let items: Vec<Item> = items.into_iter().filter_map(Item::clean).take(MAX_ENTRIES).collect();
        self.edit(id, None, |_, entries| {
            *entries = items;
            Ok(())
        })
    }

    pub fn remove_entry(&self, id: i64, index: usize, expected: Option<i64>) -> Result<PlaylistInfo, EditError> {
        self.edit(id, expected, |_, entries| {
            if index >= entries.len() {
                return Err(EditError::NotFound);
            }
            entries.remove(index);
            Ok(())
        })
    }

    pub fn move_entry(
        &self,
        id: i64,
        from: usize,
        to: usize,
        expected: Option<i64>,
    ) -> Result<PlaylistInfo, EditError> {
        self.edit(id, expected, |_, entries| {
            if from >= entries.len() {
                return Err(EditError::Bad("no such entry".into()));
            }
            let e = entries.remove(from);
            entries.insert(to.min(entries.len()), e);
            Ok(())
        })
    }

    pub fn delete_playlist(&self, id: i64) -> rusqlite::Result<bool> {
        Ok(self.conn().execute("DELETE FROM playlists WHERE id = ?1", [id])? > 0)
    }

    // -- history and resume positions --

    /// The videos played, newest first.
    pub fn history(&self) -> rusqlite::Result<Vec<HistoryEntry>> {
        let conn = self.conn();
        let mut q = conn.prepare("SELECT item, played FROM history ORDER BY played DESC, rowid DESC")?;
        let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        let mut out = Vec::new();
        for r in rows {
            let (item, played) = r?;
            if let Some(item) = from_json(&item) {
                out.push(HistoryEntry { played, item });
            }
        }
        drop(q);
        Self::annotate(&conn, out.iter_mut().map(|h| &mut h.item))?;
        Ok(out)
    }

    /// A video was played: first in the history (at most [`HISTORY_LEN`]).
    pub fn add_history(&self, item: &Item) -> rusqlite::Result<()> {
        let Some(item) = item.clone().clean() else { return Ok(()) };
        let conn = self.conn();
        conn.execute(
            "INSERT INTO history(url, item, played) VALUES(?1, ?2, ?3)
             ON CONFLICT(url) DO UPDATE SET item = excluded.item, played = excluded.played",
            params![item.url, to_json(&item), now()],
        )?;
        conn.execute(
            "DELETE FROM history WHERE url NOT IN (SELECT url FROM history ORDER BY played DESC, rowid DESC LIMIT ?1)",
            [HISTORY_LEN as i64],
        )?;
        Ok(())
    }

    /// Forget one video of the history, or (`None`) all of it.
    pub fn clear_history(&self, url: Option<&str>) -> rusqlite::Result<usize> {
        let conn = self.conn();
        match url {
            Some(u) => conn.execute("DELETE FROM history WHERE url = ?1", [u]),
            None => conn.execute("DELETE FROM history", []),
        }
    }

    pub fn resume(&self, url: &str) -> rusqlite::Result<Option<u64>> {
        self.conn()
            .query_row("SELECT position_ms FROM resume WHERE url = ?1", [url], |r| r.get::<_, i64>(0))
            .optional()
            .map(|p| p.map(|p| p.max(0) as u64))
    }

    /// Keep where a video stopped (`None`: watched, forget it).
    pub fn set_resume(&self, url: &str, position_ms: Option<u64>) -> rusqlite::Result<()> {
        let conn = self.conn();
        match position_ms {
            Some(p) => {
                conn.execute(
                    "INSERT INTO resume(url, position_ms, updated) VALUES(?1, ?2, ?3)
                     ON CONFLICT(url) DO UPDATE SET position_ms = excluded.position_ms, updated = excluded.updated",
                    params![url, p as i64, now()],
                )?;
                conn.execute(
                    "DELETE FROM resume WHERE url NOT IN (SELECT url FROM resume ORDER BY updated DESC, rowid DESC LIMIT ?1)",
                    [RESUME_LEN as i64],
                )?;
            }
            None => {
                conn.execute("DELETE FROM resume WHERE url = ?1", [url])?;
            }
        }
        Ok(())
    }

    /// Fill in the resume positions.
    fn annotate<'a>(conn: &Connection, items: impl Iterator<Item = &'a mut Item>) -> rusqlite::Result<()> {
        let mut q = conn.prepare_cached("SELECT position_ms FROM resume WHERE url = ?1")?;
        for i in items {
            i.resume_ms = q.query_row([&i.url], |r| r.get::<_, i64>(0)).optional()?.map(|p| p.max(0) as u64);
        }
        Ok(())
    }

    /// Resume positions of a list (for playing it).
    pub fn with_resume(&self, mut items: Vec<Item>) -> Vec<Item> {
        let conn = self.conn();
        if let Err(e) = Self::annotate(&conn, items.iter_mut()) {
            tracing::warn!("online: resume positions: {e}");
        }
        items
    }
}

/// Online videos: the settings, yt-dlp and the store.
pub struct Online {
    pub cfg: OnlineVideoConfig,
    pub ytdlp: YtDlp,
    pub store: OnlineStore,
    /// The Mediathek search, unless switched off.
    pub mediathek: Option<std::sync::Arc<crate::mediathek::Mediathek>>,
}

impl Online {
    pub fn open(cfg: &OnlineVideoConfig, state_dir: &Path, cache_dir: &Path) -> anyhow::Result<Self> {
        let cache = cache_dir.join("yt-dlp");
        std::fs::create_dir_all(&cache)?;
        Ok(Online {
            cfg: cfg.clone(),
            ytdlp: YtDlp::new(&cfg.yt_dlp, cache, Cookies::new(&cfg.cookies)),
            store: OnlineStore::open(&state_dir.join("online.db"))?,
            mediathek: cfg.mediathek.then(|| std::sync::Arc::new(crate::mediathek::Mediathek::new(&cfg.mediathek_srg))),
        })
    }

    /// The video at `url`, looked up with yt-dlp before it plays, for its
    /// picture and how to play it, with yt-dlp's answer for mpv's hook
    /// (see [`look_up_args`]). An error: yt-dlp found none in time.
    pub async fn look_up(&self, url: &str) -> Result<LookedUp, OnlineError> {
        let began = Instant::now();
        let args = look_up_args(&self.ytdlp.cache_dir, url, &self.format())?;
        let Answer { json: v, signed_in } = self.ytdlp.run(args, LOOK_UP_TIMEOUT).await?;
        let failed = |why: String| OnlineError::Failed(why);
        let one = one_format(&v).and_then(|f| Some((picture_in(f, &v)?, f["format_id"].as_str()?.to_string())));
        let (picture, format) = match one {
            Some((p, id)) => (p, Some(id)),
            None => (picture_of(&v).ok_or_else(|| failed("no picture in yt-dlp's answer".into()))?, None),
        };
        let live = is_live(&v);
        let broadcast = live || v["live_status"].as_str() == Some("post_live");
        let path = self.ytdlp.cache_dir.join(LOOKED_UP);
        let json = serde_json::to_vec(&v).map_err(|e| failed(e.to_string()))?;
        let p = path.clone();
        let written = tokio::task::spawn_blocking(move || files::write(&p, &json, Keep::Secret)).await;
        written
            .map_err(std::io::Error::other)
            .and_then(|r| r)
            .map_err(|e| failed(format!("{}: {e}", path.display())))?;
        tracing::info!(
            "online: {}{}{}{} ({:.1} s)",
            picture.describe(),
            if live { ", live" } else { "" },
            format.as_ref().map(|f| format!(", format {f}")).unwrap_or_default(),
            if signed_in { ", signed in" } else { "" },
            began.elapsed().as_secs_f64()
        );
        // The hook asks yt-dlp to choose from the answer: this one first.
        let format = format.map(|id| format!("{id}/{}", self.format()));
        Ok(LookedUp { picture, info: path, live, broadcast, format, signed_in })
    }

    /// The cookie file for mpv's yt-dlp hook (a copy: one mpv runs at a
    /// time), if the video is played signed in: as it was `looked_up`, or
    /// when the hook has to ask itself, as prmpd would.
    pub fn mpv_cookies(&self, looked_up: Option<&LookedUp>) -> Option<PathBuf> {
        if !looked_up.map_or(self.ytdlp.signs_in(), |l| l.signed_in) {
            return None;
        }
        self.ytdlp.cookies.copy_to(&self.ytdlp.cache_dir.join("cookies-mpv.txt")).ok()
    }

    /// The yt-dlp format selection: the one configured, else what there is
    /// up to 1080 lines, rather than nothing.
    fn format(&self) -> String {
        format!("{}/{OTHER_FORMAT}", self.cfg.format)
    }

    /// mpv options to play a page address through its yt-dlp hook: the
    /// format chosen, one video (not the playlist an address may also
    /// name), and our yt-dlp. A video file's or stream's own address (a
    /// Mediathek programme) mpv opens itself.
    pub fn mpv_args(&self, url: &str) -> Vec<String> {
        if is_media(url) {
            return vec!["--ytdl=no".into()];
        }
        vec![
            "--ytdl=yes".into(),
            format!("--ytdl-format={}", self.format()),
            "--ytdl-raw-options=no-playlist=".into(),
            // Only the formats chosen, not a track for each one there is.
            format!(
                "--script-opts=ytdl_hook-ytdl_path={},ytdl_hook-try_ytdl_first=yes,ytdl_hook-all_formats=no",
                self.cfg.yt_dlp
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A search as yt-dlp 2024–2025 answers it (`--flat-playlist -J
    /// "ytsearch3:…"`), shortened.
    const SEARCH: &str = r#"{
      "id": "big buck bunny", "title": "big buck bunny", "_type": "playlist",
      "entries": [
        {"_type": "url", "ie_key": "Youtube", "id": "aqz-KE-bpKQ",
         "url": "https://www.youtube.com/watch?v=aqz-KE-bpKQ",
         "title": "Big Buck Bunny 60fps 4K - Official Blender Foundation Short Film",
         "description": null, "duration": 635.0, "channel_id": "UCSMOQeBJ2RAnuFungnQOxLg",
         "channel": "Blender", "channel_url": "https://www.youtube.com/channel/UCSMOQeBJ2RAnuFungnQOxLg",
         "uploader": "Blender", "uploader_id": "@BlenderOfficial",
         "thumbnails": [
           {"url": "https://i.ytimg.com/vi/aqz-KE-bpKQ/hqdefault.jpg?sqp=-oaymw", "height": 202, "width": 360},
           {"url": "https://i.ytimg.com/vi/aqz-KE-bpKQ/hqdefault.jpg?sqp=-oaymx", "height": 404, "width": 720}
         ],
         "timestamp": null, "release_timestamp": null, "availability": null, "view_count": 21000000,
         "live_status": null, "channel_is_verified": true, "__x_forwarded_for_ip": null},
        {"_type": "url", "ie_key": "Youtube", "id": "LIVE123abcd",
         "url": "https://www.youtube.com/watch?v=LIVE123abcd", "title": "Bunny cam (live)",
         "duration": null, "channel": "Some Zoo", "live_status": "is_live",
         "thumbnails": [{"url": "https://i.ytimg.com/vi/LIVE123abcd/hq720_live.jpg", "height": 404, "width": 720}]},
        {"_type": "url", "ie_key": "Youtube", "id": "YE7VzlLtp-4", "url": "YE7VzlLtp-4",
         "title": "Old flat entry", "duration": 596, "uploader": "Uploader only"},
        {"_type": "url", "ie_key": "Generic", "url": "file:///etc/passwd", "title": "not http"}
      ],
      "extractor": "youtube:search", "extractor_key": "YoutubeSearch", "webpage_url": "ytsearch3:big buck bunny",
      "epoch": 1765000000
    }"#;

    #[test]
    fn urls() {
        assert!(web_url("https://www.youtube.com/watch?v=aqz-KE-bpKQ"));
        assert!(web_url("HTTP://vimeo.com/1"));
        for bad in [
            "file:///etc/passwd",
            "ftp://x/y",
            "https://",
            "https:///path",
            "https://-oexec/x",
            "https://a b/",
            "https://a/\nb",
            "--exec=sh",
            "youtube.com/watch",
        ] {
            assert!(!web_url(bad), "{bad}");
        }
        assert!(!web_url(&format!("https://x/{}", "a".repeat(crate::util::MAX_URL))));
    }

    #[test]
    fn arguments() {
        let dir = Path::new("/var/cache/prmp/yt-dlp");
        let a = search_args(dir, "  --exec rm  ", 99, Kind::Video).unwrap();
        // The query is one argument after "--": never an option.
        assert_eq!(&a[a.len() - 2..], ["--", "ytsearch50:--exec rm"]);
        assert!(a.contains(&"--flat-playlist".to_string()) && a.contains(&"-J".to_string()));
        assert_eq!(a[a.iter().position(|x| x == "--cache-dir").unwrap() + 1], "/var/cache/prmp/yt-dlp");
        assert!(search_args(dir, " ", 5, Kind::Video).is_err());
        assert!(search_args(dir, "a\u{7}b", 5, Kind::Video).is_err());
        assert!(search_args(dir, &"x".repeat(MAX_QUERY + 1), 5, Kind::Playlist).is_err());
        assert_eq!(search_args(dir, "cats", 0, Kind::Video).unwrap().last().unwrap(), "ytsearch1:cats");
        // Playlists: YouTube's results page, filtered, the query encoded.
        let p = search_args(dir, " --exec rm & Söhne ", 99, Kind::Playlist).unwrap();
        assert_eq!(
            &p[p.len() - 4..],
            [
                "--playlist-items",
                "1:50",
                "--",
                "https://www.youtube.com/results?search_query=--exec%20rm%20%26%20S%C3%B6hne&sp=EgIQAw%3D%3D"
            ]
        );
        let r = resolve_args(dir, "https://www.youtube.com/playlist?list=PL1").unwrap();
        assert_eq!(&r[r.len() - 4..], ["--playlist-items", "1:500", "--", "https://www.youtube.com/playlist?list=PL1"]);
        assert!(resolve_args(dir, "--exec=x").is_err());
        assert!(resolve_args(dir, "file:///etc/passwd").is_err());
    }

    #[test]
    fn search_results() {
        let v: Value = serde_json::from_str(SEARCH).unwrap();
        let r = parse_entries(&v);
        assert_eq!(r.len(), 3, "{r:?}");
        let b = &r[0];
        assert_eq!(b.url, "https://www.youtube.com/watch?v=aqz-KE-bpKQ");
        assert_eq!(b.id.as_deref(), Some("aqz-KE-bpKQ"));
        assert_eq!(b.channel.as_deref(), Some("Blender"));
        assert_eq!(b.duration_ms, Some(635_000));
        assert_eq!(b.thumbnail.as_deref(), Some("https://i.ytimg.com/vi/aqz-KE-bpKQ/hqdefault.jpg?sqp=-oaymw"));
        assert_eq!((b.kind, b.live), (Kind::Video, false));
        assert!(r[1].live && r[1].duration_ms.is_none());
        // Only the id: the watch address is built; the uploader as channel.
        assert_eq!(r[2].url, "https://www.youtube.com/watch?v=YE7VzlLtp-4");
        assert_eq!(r[2].channel.as_deref(), Some("Uploader only"));
        assert!(r[2].thumbnail.is_none());
        let j = json!(r[0]);
        assert_eq!(j["kind"], "video");
        assert!(j.get("live").is_none() && j.get("resume_ms").is_none());
    }

    #[test]
    fn resolved() {
        // A single video (full description; formats left out).
        let video = json!({
            "id": "aqz-KE-bpKQ", "title": "Big Buck Bunny", "duration": 634.5,
            "webpage_url": "https://www.youtube.com/watch?v=aqz-KE-bpKQ",
            "original_url": "https://youtu.be/aqz-KE-bpKQ",
            "thumbnail": "https://i.ytimg.com/vi/aqz-KE-bpKQ/maxresdefault.jpg",
            "uploader": "Blender", "channel": "Blender", "is_live": false, "extractor_key": "Youtube",
            "formats": [{"format_id": "18"}]
        });
        let r = parse_resolved(&video, "https://youtu.be/aqz-KE-bpKQ").unwrap();
        assert_eq!(r.item.kind, Kind::Video);
        assert_eq!(r.item.url, "https://www.youtube.com/watch?v=aqz-KE-bpKQ");
        assert_eq!(r.item.duration_ms, Some(634_500));
        assert!(r.entries.is_empty());
        // A playlist; the address names its second video.
        let list = json!({
            "_type": "playlist", "id": "PLx", "title": "Open movies", "uploader": "Blender",
            "webpage_url": "https://www.youtube.com/playlist?list=PLx",
            "entries": [
                {"_type": "url", "ie_key": "Youtube", "id": "a1", "url": "https://www.youtube.com/watch?v=a1", "title": "One", "duration": 60,
                 "thumbnails": [{"url": "https://i.ytimg.com/vi/a1/hqdefault.jpg", "width": 168}]},
                {"_type": "url", "ie_key": "Youtube", "id": "b2", "url": "https://www.youtube.com/watch?v=b2", "title": "Two"}
            ]
        });
        let url = "https://www.youtube.com/watch?v=b2&list=PLx";
        let r = parse_resolved(&list, url).unwrap();
        assert_eq!((r.item.kind, r.item.title.as_str(), r.item.url.as_str()), (Kind::Playlist, "Open movies", url));
        assert_eq!(r.entries.len(), 2);
        assert_eq!(r.start, 1);
        assert_eq!(r.item.thumbnail.as_deref(), Some("https://i.ytimg.com/vi/a1/hqdefault.jpg"));
        assert_eq!(query_param("https://x/?a=1&list=L#t", "list").as_deref(), Some("L"));
        // A channel's tab in a search: a playlist entry.
        let tab = json!({"_type": "url", "ie_key": "YoutubeTab", "url": "https://www.youtube.com/@Blender", "title": "Blender"});
        assert_eq!(parse_item(&tab).unwrap().kind, Kind::Playlist);
        // Kept as one of ours: the videos only.
        let (item, videos) = playlist_videos(r).unwrap();
        assert_eq!((item.title.as_str(), videos.len()), ("Open movies", 2));
        let mut mixed = parse_resolved(&list, url).unwrap();
        mixed.entries.push(parse_item(&tab).unwrap());
        assert_eq!(playlist_videos(mixed).unwrap().1.len(), 2);
        let lists_only = Resolved { entries: vec![parse_item(&tab).unwrap()], ..parse_resolved(&list, url).unwrap() };
        assert!(matches!(playlist_videos(lists_only), Err(OnlineError::Failed(_))));
        assert!(matches!(
            playlist_videos(parse_resolved(&video, "https://youtu.be/x").unwrap()),
            Err(OnlineError::Bad(_))
        ));
    }

    #[test]
    fn playlist_search_results() {
        // yt-dlp's answer for a results page with the playlist filter (flat).
        let v = json!({
            "_type": "playlist", "id": "blender", "title": "blender",
            "entries": [
                {"_type": "url", "ie_key": "YoutubeTab", "id": "PLa", "url": "https://www.youtube.com/playlist?list=PLa",
                 "title": "Blender tutorials", "channel": "Blender", "channel_id": "UCx",
                 "thumbnails": [{"url": "https://i.ytimg.com/vi/a1/hqdefault.jpg", "width": 480}]},
                {"_type": "url", "ie_key": "Youtube", "id": "v1", "url": "https://www.youtube.com/watch?v=v1", "title": "A video"}
            ]
        });
        let r = parse_entries(&v);
        assert_eq!(r[0].kind, Kind::Playlist);
        assert_eq!(r[0].url, "https://www.youtube.com/playlist?list=PLa");
        assert_eq!(r[0].channel.as_deref(), Some("Blender"));
        assert_eq!(r[0].thumbnail.as_deref(), Some("https://i.ytimg.com/vi/a1/hqdefault.jpg"));
        assert_eq!(r[1].kind, Kind::Video);
    }

    #[test]
    fn errors() {
        let e = "WARNING: x\nERROR: [youtube] zzz: Video unavailable. This video is private\n";
        assert_eq!(error_line(e), "[youtube] zzz: Video unavailable. This video is private");
        assert_eq!(OnlineError::said(error_line("")), OnlineError::Failed("yt-dlp failed".into()));
        let bot = "[youtube] x: Sign in to confirm you’re not a bot. Use --cookies-from-browser or --cookies for the authentication. See  https://example.org  for more";
        assert_eq!(OnlineError::said(bot), OnlineError::BotCheck);
        assert!(wants_sign_in(bot) && wants_sign_in("Sign in to confirm you're not a bot"));
        // Its advice on its own options is left out.
        let age = "[youtube] x: Sign in to confirm your age. This video may be inappropriate for some users. Use --cookies-from-browser or --cookies for the authentication";
        let said = "[youtube] x: Sign in to confirm your age. This video may be inappropriate for some users.";
        assert_eq!(OnlineError::said(age), OnlineError::Failed(said.into()));
        assert!(wants_sign_in(age) && !OnlineError::said(age).for_all());
        for elsewhere in [
            "[youtube] x: Video unavailable. The uploader has not made this video available in your country",
            "[zdf] x: This video is not available from your location due to geo restriction",
            "[srgssr] x: For legal reasons, this video is only available in Switzerland.",
        ] {
            assert_eq!(OnlineError::said(elsewhere), OnlineError::NotHere);
        }
        assert!(refused("[generic] a: Unable to download webpage: HTTP Error 403: Forbidden (caused by …)"));
        assert!(!refused("[generic] a: Unable to download webpage: HTTP Error 404: Not Found"));
        assert!(!wants_sign_in("[youtube] x: Video unavailable"));
        assert!(wants_sign_in("[youtube:tab] PL1: YouTube said: The playlist does not exist."));
    }

    /// A stand-in for yt-dlp that notes how it is asked, and answers a
    /// guest and one signed in with the shell commands given.
    struct Site(tempfile::TempDir);

    const FINE: &str = "echo '{\"id\": \"x\"}'";
    const BOT: &str = "echo 'ERROR: [youtube] x: Sign in to confirm you’re not a bot. Use --cookies' >&2; exit 1";
    const NO_FORMAT: &str = "echo 'ERROR: [youtube] x: Requested format is not available' >&2; exit 1";
    const GONE: &str = "echo 'ERROR: [youtube] x: Video unavailable' >&2; exit 1";

    impl Site {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            std::fs::write(dir.path().join("jar.txt"), "# Netscape HTTP Cookie File\n").unwrap();
            Site(dir)
        }

        fn answers(&self, guest: &str, signed_in: &str) {
            use std::os::unix::fs::PermissionsExt;
            let (prog, log) = (self.0.path().join("fake"), self.0.path().join("log"));
            let s = format!(
                "#!/bin/sh\ncase \"$1\" in\n--cookies) echo \"in $3\" >> {0}; {signed_in};;\n*) echo \"guest $1\" >> {0}; {guest};;\nesac\n",
                log.display()
            );
            std::fs::write(&prog, s).unwrap();
            std::fs::set_permissions(&prog, std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        fn ytdlp(&self, jar: &str) -> YtDlp {
            let jar = if jar.is_empty() { String::new() } else { self.0.path().join(jar).display().to_string() };
            YtDlp::new(&self.0.path().join("fake").display().to_string(), self.0.path().into(), Cookies::new(&jar))
        }

        /// How `y` asked, and what came of it.
        async fn ask(&self, y: &YtDlp) -> (String, Result<bool, OnlineError>) {
            let _ = std::fs::remove_file(self.0.path().join("log"));
            let args = vec!["--no-warnings".into(), "-J".into()];
            let r = y.run(args, Duration::from_secs(10)).await.map(|a| a.signed_in);
            (std::fs::read_to_string(self.0.path().join("log")).unwrap().replace('\n', ", "), r)
        }
    }

    /// The cookie file is used only where the site wants a sign-in, and
    /// after YouTube's bot check at once.
    #[tokio::test]
    async fn signed_in_only_when_asked() {
        let site = Site::new();
        let y = site.ytdlp("jar.txt");
        site.answers(FINE, FINE);
        assert_eq!(site.ask(&y).await, ("guest --no-warnings, ".into(), Ok(false)));
        site.answers(GONE, FINE);
        let gone = OnlineError::Failed("[youtube] x: Video unavailable".into());
        assert_eq!(site.ask(&y).await, ("guest --no-warnings, ".into(), Err(gone)));
        // Signed in, yt-dlp's warnings are wanted.
        site.answers(BOT, FINE);
        assert_eq!(site.ask(&y).await, ("guest --no-warnings, in -J, ".into(), Ok(true)));
        assert_eq!(site.ask(&y).await, ("in -J, ".into(), Ok(true)));
        // No format for the account: as a guest, whose bot check says no more.
        site.answers(FINE, NO_FORMAT);
        assert_eq!(site.ask(&y).await, ("in -J, guest --no-warnings, ".into(), Ok(false)));
        site.answers(BOT, NO_FORMAT);
        assert!(matches!(site.ask(&y).await.1, Err(OnlineError::Failed(m)) if m.contains("Requested format")));
        // Hours later: as a guest again.
        *y.checked.lock().unwrap() = Instant::now().checked_sub(CHECK_LASTS);
        site.answers(FINE, FINE);
        assert_eq!(site.ask(&y).await, ("guest --no-warnings, ".into(), Ok(false)));
        // The copies are gone; the user's file stays.
        let files = |n: &str| std::fs::read_dir(site.0.path()).unwrap().any(|f| f.unwrap().file_name() == n);
        assert!(files("jar.txt") && !(0..9).any(|n| files(&format!("cookies-{n}.txt"))));
    }

    /// The sign-in in the cookie file does not count (any more): said so,
    /// not that a cookie file would help.
    #[tokio::test]
    async fn cookies_expired() {
        let site = Site::new();
        site.answers(BOT, BOT);
        assert_eq!(
            site.ask(&site.ytdlp("")).await,
            ("guest --no-warnings, ".into(), Err(OnlineError::BotCheck)),
            "no cookie file"
        );
        let y = site.ytdlp("jar.txt");
        assert_eq!(site.ask(&y).await.1, Err(OnlineError::CookiesExpired));
        // yt-dlp says it itself; a private video then only seems not to be for us.
        let private = "echo 'ERROR: [youtube] x: Private video. Use --cookies' >&2; exit 1";
        let warns = "echo 'WARNING: [youtube] The provided YouTube account cookies are no longer valid. They' >&2";
        site.answers(private, &format!("{warns}; {private}"));
        assert_eq!(site.ask(&site.ytdlp("jar.txt")).await.1, Err(OnlineError::CookiesExpired));
        site.answers(private, private);
        let not_ours = OnlineError::Failed("[youtube] x: Private video.".into());
        assert_eq!(site.ask(&site.ytdlp("jar.txt")).await.1, Err(not_ours));
        // No such file: that is what is wrong.
        site.answers(BOT, FINE);
        let y = site.ytdlp("missing.txt");
        assert!(matches!(site.ask(&y).await.1, Err(OnlineError::Failed(m)) if m.contains("cannot be read")));
        // And after the bot check, still as a guest.
        site.answers(FINE, FINE);
        assert_eq!(site.ask(&y).await, ("guest --no-warnings, ".into(), Ok(false)));
    }

    /// yt-dlp and mpv's hook get copies of the cookie file.
    #[tokio::test]
    async fn cookies_reach_yt_dlp() {
        let site = Site::new();
        std::fs::write(site.0.path().join("jar.txt"), "made-up").unwrap();
        let title = r#"printf '{"_type":"playlist","entries":[{"url":"https://e.org/v","title":"%s"}]}' "$(cat "$2")""#;
        site.answers(BOT, title);
        let cfg = OnlineVideoConfig {
            enabled: true,
            yt_dlp: site.0.path().join("fake").display().to_string(),
            cookies: site.0.path().join("jar.txt").display().to_string(),
            ..OnlineVideoConfig::default()
        };
        let o = Online::open(&cfg, site.0.path(), site.0.path()).unwrap();
        assert_eq!(o.mpv_cookies(None), None);
        assert_eq!(o.ytdlp.search("x", 1, Kind::Video).await.unwrap()[0].title, "made-up");
        // The hook has to ask itself: signed in, too, after the bot check.
        let copy = o.mpv_cookies(None).unwrap();
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "made-up");
        assert_ne!(copy, site.0.path().join("jar.txt"));
    }

    #[tokio::test]
    async fn runs_a_program() {
        // A stand-in for yt-dlp: prints its last argument as a search.
        let dir = tempfile::tempdir().unwrap();
        let prog = dir.path().join("fake-yt-dlp");
        std::fs::write(
            &prog,
            "#!/bin/sh\nfor a; do last=\"$a\"; done\ncase \"$last\" in\n  ytsearch*) printf '{\"_type\":\"playlist\",\"entries\":[{\"url\":\"https://e.org/v\",\"title\":\"%s\"}]}' \"$last\";;\n  *) echo 'ERROR: Unsupported URL' >&2; exit 1;;\nesac\n",
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&prog, std::fs::Permissions::from_mode(0o755)).unwrap();
        let y = YtDlp::new(&prog.display().to_string(), dir.path().to_path_buf(), Cookies::default());
        let r = y.search("it's $(rm -rf /)", 2, Kind::Video).await.unwrap();
        assert_eq!(r[0].title, "ytsearch2:it's $(rm -rf /)");
        match y.resolve("https://e.org/nothing").await {
            Err(OnlineError::Failed(m)) => assert_eq!(m, "Unsupported URL"),
            other => panic!("{other:?}"),
        }
        let missing = YtDlp::new("/nonexistent/yt-dlp", dir.path().to_path_buf(), Cookies::default());
        assert!(matches!(missing.search("x", 1, Kind::Video).await, Err(OnlineError::Spawn(_))));
    }

    fn item(n: u32) -> Item {
        Item {
            url: format!("https://www.youtube.com/watch?v=v{n}"),
            title: format!("Video {n}"),
            duration_ms: Some(1000 * n as u64),
            thumbnail: Some(format!("https://i.ytimg.com/vi/v{n}/hqdefault.jpg")),
            ..Item::default()
        }
    }

    #[test]
    fn store() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("online.db");
        let s = OnlineStore::open(&path).unwrap();
        // Favourites: by address, newest first, updated in place.
        let f1 = s.add_favorite(item(1)).unwrap();
        s.add_favorite(item(2)).unwrap();
        let again = s.add_favorite(Item { title: "Renamed".into(), ..item(1) }).unwrap();
        assert_eq!(again.fav_id, f1.fav_id);
        let favs = s.favorites().unwrap();
        assert_eq!(favs.len(), 2);
        assert!(favs.iter().any(|f| f.item.title == "Renamed"));
        assert!(s.add_favorite(Item { url: "javascript:alert(1)".into(), ..item(3) }).is_err());
        assert!(s.remove_favorite(f1.fav_id).unwrap());
        assert!(!s.remove_favorite(f1.fav_id).unwrap());
        let j = json!(s.favorites().unwrap()[0]);
        assert_eq!((j["title"].as_str(), j["fav_id"].is_i64()), (Some("Video 2"), true));

        // Playlists.
        let p = s.create_playlist("  Evening ", vec![item(1), item(2)], None).unwrap();
        assert_eq!((p.name.as_str(), p.length, p.duration_ms, p.version), ("Evening", 2, 3000, 1));
        assert!(s.create_playlist(" ", vec![], None).is_err());
        assert!(p.source.is_none() && json!(p).get("source").is_none());
        assert!(s.source(p.id).unwrap().is_none());
        let p = s.add_entries(p.id, vec![item(3)], Some(0), Some(1)).unwrap();
        assert_eq!((p.length, p.version), (3, 2));
        assert!(matches!(s.add_entries(p.id, vec![item(4)], None, Some(1)), Err(EditError::Conflict(2))));
        let p = s.move_entry(p.id, 0, 2, None).unwrap();
        let (_, e) = s.playlist(p.id).unwrap().unwrap();
        assert_eq!(e.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(), ["Video 1", "Video 2", "Video 3"]);
        assert!(matches!(s.remove_entry(p.id, 9, None), Err(EditError::NotFound)));
        s.remove_entry(p.id, 1, None).unwrap();
        let p = s.rename_playlist(p.id, "Late").unwrap();
        assert_eq!((p.name.as_str(), p.length), ("Late", 2));
        assert_eq!(s.playlists().unwrap().len(), 1);
        assert!(matches!(s.add_entries(999, vec![item(1)], None, None), Err(EditError::NotFound)));
        assert!(matches!(s.add_entries(p.id, vec![Item::default()], None, None), Err(EditError::Bad(_))));
        let many: Vec<Item> = (0..MAX_ENTRIES as u32).map(item).collect();
        assert!(matches!(s.add_entries(p.id, many, None, None), Err(EditError::Bad(_))));

        // Resume positions show in the lists.
        s.set_resume(&item(1).url, Some(90_000)).unwrap();
        assert_eq!(s.resume(&item(1).url).unwrap(), Some(90_000));
        let (_, e) = s.playlist(p.id).unwrap().unwrap();
        assert_eq!(e[0].resume_ms, Some(90_000));
        assert_eq!(s.with_resume(vec![item(1), item(2)])[0].resume_ms, Some(90_000));
        s.set_resume(&item(1).url, None).unwrap();
        assert_eq!(s.resume(&item(1).url).unwrap(), None);

        // History: newest first, capped, one entry per address.
        for n in 0..(HISTORY_LEN as u32 + 5) {
            s.add_history(&item(n)).unwrap();
        }
        s.add_history(&item(3)).unwrap();
        let h = s.history().unwrap();
        assert_eq!(h.len(), HISTORY_LEN);
        assert_eq!(h[0].item.url, item(3).url);
        assert_eq!(s.clear_history(Some(&item(3).url)).unwrap(), 1);
        assert_eq!(s.clear_history(None).unwrap(), HISTORY_LEN - 1);

        // Taken from an online playlist: its address is kept, the entries can be replaced.
        let yt = "https://www.youtube.com/playlist?list=PLa";
        let q = s.create_playlist("Tutorials", vec![item(1)], Some(yt)).unwrap();
        assert_eq!(q.source.as_deref(), Some(yt));
        assert_eq!(s.source(q.id).unwrap().as_deref(), Some(yt));
        assert!(matches!(s.source(999), Err(EditError::NotFound)));
        let q = s.replace_entries(q.id, vec![item(5), item(6), Item::default()]).unwrap();
        assert_eq!((q.name.as_str(), q.length, q.version, q.source.as_deref()), ("Tutorials", 2, 2, Some(yt)));
        assert!(s.create_playlist("x", vec![], Some("file:///etc/passwd")).is_err());
        assert!(s.delete_playlist(q.id).unwrap());

        // Deleting a playlist takes its entries along; the schema survives reopening.
        assert!(s.delete_playlist(p.id).unwrap());
        drop(s);
        let s = OnlineStore::open(&path).unwrap();
        assert!(s.playlists().unwrap().is_empty());
        let n: i64 = s.conn().query_row("SELECT COUNT(*) FROM playlist_entries", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
        assert_eq!(s.favorites().unwrap().len(), 1);
    }

    #[test]
    fn migrates_v1() {
        // An online.db of 0.7.15 and before: playlists without a source.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("online.db");
        {
            let c = Connection::open(&path).unwrap();
            c.execute_batch(&format!("{} PRAGMA user_version = 1;", MIGRATIONS[0])).unwrap();
            c.execute("INSERT INTO playlists(name, created, modified) VALUES('Old', 1, 1)", []).unwrap();
        }
        let s = OnlineStore::open(&path).unwrap();
        let v: i64 = s.conn().pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        assert_eq!(v, MIGRATIONS.len() as i64);
        let p = &s.playlists().unwrap()[0];
        assert_eq!((p.name.as_str(), p.source.as_deref()), ("Old", None));
    }

    #[test]
    fn mpv_options() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = OnlineVideoConfig { enabled: true, ..OnlineVideoConfig::default() };
        let o = Online::open(&cfg, dir.path(), dir.path()).unwrap();
        assert_eq!(o.mpv_args("https://cdn.example.org/a/b_hd.mp4?x=1"), ["--ytdl=no"]);
        assert!(is_media("https://cdn.example.org/hls/index.m3u8"));
        assert!(!is_media("https://www.youtube.com/watch?v=x.mp4"));
        assert!(!is_media("https://www.example.org/video/x.mp4/page"));
        assert_eq!(
            o.mpv_args("https://www.youtube.com/watch?v=x"),
            [
                "--ytdl=yes",
                &format!(
                    "--ytdl-format={}/bestvideo[height<=?1080]+bestaudio/best[height<=?1080]",
                    crate::config::ONLINE_VIDEO_FORMAT
                ),
                "--ytdl-raw-options=no-playlist=",
                "--script-opts=ytdl_hook-ytdl_path=yt-dlp,ytdl_hook-try_ytdl_first=yes,ytdl_hook-all_formats=no",
            ]
        );
        assert!(dir.path().join("yt-dlp").is_dir() && dir.path().join("online.db").is_file());
    }

    /// yt-dlp's `-J` answer with a format (2025), shortened: a VP9 picture
    /// and Opus sound, chosen apart.
    #[test]
    fn picture_of_a_chosen_pair() {
        let v = json!({
            "id": "x", "_type": "video", "format_id": "248+251", "fps": 25,
            "requested_formats": [
                {"format_id": "248", "vcodec": "vp09.00.40.08", "acodec": "none",
                 "width": 1920, "height": 1080, "fps": 25, "dynamic_range": "SDR"},
                {"format_id": "251", "vcodec": "none", "acodec": "opus", "fps": null}
            ]
        });
        let s = picture_of(&v).unwrap();
        assert_eq!((s.width, s.height, s.fps, s.codec.as_deref()), (1920, 1080, Some(25.0), Some("vp9")));
        assert_eq!((s.hdr, s.hlg, s.interlaced), (Some(false), false, false));
        // One format with both; HDR.
        let one = json!({"vcodec": "avc1.640028", "acodec": "mp4a.40.2", "width": 1280, "height": 720,
                         "fps": 29.97, "dynamic_range": "HLG"});
        let s = picture_of(&one).unwrap();
        assert_eq!((s.codec.as_deref(), s.fps, s.hdr, s.hlg), (Some("h264"), Some(29.97), Some(true), true));
        let hdr = json!({"requested_formats": [{"vcodec": "vp09.02.51.10", "width": 3840, "height": 2160,
                         "fps": 60, "dynamic_range": "HDR10"}]});
        assert_eq!(picture_of(&hdr).map(|s| (s.hdr, s.hlg)), Some((Some(true), false)));
        // Unknown rate and codec, but a size: still a picture.
        let bare = json!({"vcodec": "theora", "width": 640, "height": 360});
        assert_eq!(picture_of(&bare).map(|s| (s.fps, s.codec)), Some((None, None)));
        // Not a picture: sound only, no size, a playlist.
        assert!(picture_of(&json!({"vcodec": "none", "acodec": "opus"})).is_none());
        assert!(picture_of(&json!({"url": "https://example.org/v.mp4", "ext": "mp4"})).is_none());
        assert!(picture_of(&json!({"_type": "playlist", "entries": []})).is_none());
    }

    /// yt-dlp's answer for a live stream on YouTube (2026), shortened: HLS
    /// only, each picture with and without sound; the codec of the sound
    /// alone is not known.
    fn live_answer(status: &str) -> Value {
        let f = |id: &str, h: u32, fps: f64, tbr: f64, a: &str| {
            json!({"format_id": id, "protocol": "m3u8_native", "vcodec": "avc1.4D401F", "acodec": a,
                   "width": h * 16 / 9, "height": h, "fps": fps, "tbr": tbr, "dynamic_range": "SDR"})
        };
        let sound = json!({"format_id": "234", "protocol": "m3u8_native", "vcodec": "none", "acodec": null});
        let picture = f("270", 1080, 30.0, 4561.0, "none");
        json!({
            "_type": "video", "id": "x", "live_status": status, "is_live": status == "is_live",
            "formats": [
                sound, f("91", 144, 15.0, 269.0, "mp4a.40.5"), f("232", 720, 30.0, 2448.0, "none"),
                f("95", 720, 30.0, 2448.0, "mp4a.40.2"), picture, f("96", 1080, 30.0, 4561.0, "mp4a.40.2"),
                f("301", 1080, 60.0, 6000.0, "mp4a.40.2")
            ],
            "requested_formats": [picture, sound]
        })
    }

    /// A live stream plays from the one format with both, with as many
    /// lines and no more pictures a second than the pair chosen.
    #[test]
    fn live_streams_play_one_format() {
        let id = |v: &Value| one_format(v).map(|f| f["format_id"].as_str().unwrap().to_string());
        let v = live_answer("is_live");
        assert_eq!(id(&v).as_deref(), Some("96"));
        let p = picture_in(one_format(&v).unwrap(), &v).unwrap();
        assert_eq!((p.width, p.height, p.fps, p.codec.as_deref()), (1920, 1080, Some(30.0), Some("h264")));
        // The configured choice was for fewer lines.
        let mut hd = v.clone();
        hd["requested_formats"][0] = v["formats"][2].clone();
        assert_eq!(id(&hd).as_deref(), Some("95"));
        // An ordinary video, and one format already: as chosen.
        assert_eq!(id(&live_answer("not_live")), None);
        let mut one = v.clone();
        one.as_object_mut().unwrap().remove("requested_formats");
        one.as_object_mut().unwrap().extend(v["formats"][5].as_object().unwrap().clone());
        assert_eq!(id(&one), None);
        assert_eq!(picture_of(&one).map(|p| p.height), Some(1080));
        // None as tall with sound, or a name unfit for a selection: the pair.
        let mut other = v.clone();
        other["formats"] = json!([v["formats"][3]]);
        assert_eq!(id(&other), None);
        other["formats"] = json!([v["formats"][5]]);
        other["formats"][0]["format_id"] = json!("96/best");
        assert_eq!(id(&other), None);
    }

    /// Just ended: from HLS, not from the files still named after the
    /// broadcast; fewer lines if there is nothing else.
    #[test]
    fn just_ended_streams_play_from_hls() {
        let mut v = live_answer("post_live");
        v["requested_formats"][0]["protocol"] = json!("https");
        assert_eq!(one_format(&v).unwrap()["format_id"], "96");
        v["formats"] = json!([v["formats"][1], v["formats"][3]]);
        assert_eq!(one_format(&v).unwrap()["format_id"], "95");
        // One file with both, as chosen: HLS too.
        let mut one = live_answer("post_live");
        one.as_object_mut().unwrap().remove("requested_formats");
        one.as_object_mut().unwrap().extend(
            json!({"format_id": "18", "protocol": "https", "vcodec": "avc1.42001E", "acodec": "mp4a.40.2",
                   "width": 640, "height": 360, "fps": 30})
            .as_object()
            .unwrap()
            .clone(),
        );
        assert_eq!(one_format(&one).unwrap()["format_id"], "91");
        assert!(!is_live(&one) && is_live(&live_answer("is_live")));
    }

    #[test]
    fn look_up_asks_as_mpv_does() {
        let a = look_up_args(Path::new("/c/yt-dlp"), "https://example.org/v?x=1", "best[height<=1080]").unwrap();
        let i = |s: &str| a.iter().position(|x| x == s).unwrap();
        assert_eq!(a[i("--format") + 1], "best[height<=1080]");
        assert_eq!(a[i("--cache-dir") + 1], "/c/yt-dlp");
        assert!(
            a.contains(&"-J".into()) && a.contains(&"--no-playlist".into()) && a.contains(&"--flat-playlist".into())
        );
        assert_eq!(&a[a.len() - 2..], ["--", "https://example.org/v?x=1"]);
        assert!(look_up_args(Path::new("/c"), "-x", "best").is_err());
    }

    #[test]
    fn looked_up_answer_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join(LOOKED_UP);
        files::write(&p, b"{}", Keep::Secret).unwrap();
        files::write(&p, b"{\"a\":1}", Keep::Secret).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"{\"a\":1}");
        assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
    }
}
