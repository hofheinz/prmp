//! Web pages on the TV (§8.13zd): bookmarks, and a browser (Chromium) shown
//! full screen by a kiosk compositor (cage), which prmpd controls through
//! the DevTools protocol over a pipe (`--remote-debugging-pipe`: no port,
//! nothing else can connect).
//!
//! The browser runs inside prmpd's sandbox (see `main.rs`), with its own
//! profile in `state_dir/web`, so a site's login is kept. prmpd finds the
//! page's main video (in any frame) to pause it, set its volume and show it
//! full screen; the app shows the page and sends taps and text to it, to
//! log in or choose a match.
//!
//! Contracts:
//! - Files: `state_dir/web.json` (the bookmarks, [`Store`], format
//!   version [`STORE_VERSION`], older ones migrated on open, written
//!   through a temporary file); `state_dir/web/` (`profile` with the
//!   browser's own settings and the page zoom per site, `run` as
//!   `XDG_RUNTIME_DIR`, `browser.log` with the compositor's and browser's
//!   output); `cache_dir/web` (the browser's cache).
//! - Start ([`Web::launch`]): `compositor -- sh -c SCRIPT …`, where the
//!   script sets `[web] mode` with `randr` and then executes the browser;
//!   arguments are passed as such, never pasted into the script. The
//!   compositor runs in its own process group; [`Browser::close`] asks the
//!   browser to quit, then ends the whole group if it lingers.
//! - DevTools ([`Cdp`]): the browser reads commands on fd 3 and writes
//!   answers and events on fd 4, each message JSON ended by a NUL byte.
//!   [`Cdp::call`] numbers commands and waits for the answer with the same
//!   `id` ([`CALL_TIMEOUT`]); events go to every [`Cdp::events`] receiver.
//! - Page script: [`PAGE_JS`] runs in an isolated world of each frame and
//!   answers what the page shows.

use crate::config::{Config, WebConfig};
use crate::files::Keep;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::os::fd::{AsRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{broadcast, oneshot};

/// Longest URL accepted (bytes).
pub const MAX_URL: usize = 2048;
/// Longest bookmark name kept (characters; longer ones are cut).
pub const MAX_NAME: usize = 100;
/// Most bookmarks kept.
pub const MAX_BOOKMARKS: usize = 200;
/// A DevTools command not answered within this is given up.
const CALL_TIMEOUT: Duration = Duration::from_secs(15);
/// The browser's first page, waited for after its start.
const START_TIMEOUT: Duration = Duration::from_secs(30);
/// How long the browser may take to close before it is killed.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);
/// Largest DevTools message read.
const MAX_MESSAGE: usize = 64 << 20;

/// What went wrong with web pages. The API answers [`WebError::Invalid`]
/// with 400 `bad_request`, [`WebError::Store`] with 500 `internal`, and
/// the others with 503 `web_error`.
#[derive(Debug, thiserror::Error)]
pub enum WebError {
    /// The compositor or browser could not be started.
    #[error("the browser could not be started: {0}")]
    Spawn(String),
    /// The browser ended (or was closed) while a command waited.
    #[error("the browser has ended")]
    Closed,
    /// A DevTools command was not answered in time.
    #[error("the browser did not answer")]
    Timeout,
    /// The browser answered a command with an error.
    #[error("{0}")]
    Protocol(String),
    /// Bad input from the app (address, full-screen setting, key, too
    /// many bookmarks).
    #[error("{0}")]
    Invalid(String),
    /// `web.json` could not be read or written.
    #[error("bookmarks: {0}")]
    Store(String),
}

// ---- bookmarks ----

/// How a page's video is shown full screen (sites often show a stream in
/// full only then).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fullscreen {
    /// The player's own full-screen button, else the video itself.
    Auto,
    /// Never by itself.
    Off,
    /// The video element itself (the site's player controls are gone).
    Video,
    /// Press this key in the page (e.g. "f").
    Key(String),
    /// Click the element this CSS selector finds.
    Click(String),
}

impl Fullscreen {
    pub fn parse(s: &str) -> Result<Self, WebError> {
        let s = s.trim();
        Ok(match s {
            "" | "auto" => Fullscreen::Auto,
            "off" | "none" => Fullscreen::Off,
            "video" => Fullscreen::Video,
            _ => {
                if let Some(k) = s.strip_prefix("key:").map(str::trim).filter(|k| !k.is_empty() && k.len() <= 20) {
                    Fullscreen::Key(k.to_string())
                } else if let Some(c) = s.strip_prefix("click:").map(str::trim).filter(|c| !c.is_empty()) {
                    Fullscreen::Click(c.chars().take(300).collect())
                } else {
                    return Err(WebError::Invalid(format!(
                        "full screen: \"auto\", \"off\", \"video\", \"key:KEY\" or \"click:SELECTOR\", not \"{s}\""
                    )));
                }
            }
        })
    }

    pub fn as_string(&self) -> String {
        match self {
            Fullscreen::Auto => "auto".into(),
            Fullscreen::Off => "off".into(),
            Fullscreen::Video => "video".into(),
            Fullscreen::Key(k) => format!("key:{k}"),
            Fullscreen::Click(c) => format!("click:{c}"),
        }
    }
}

/// Where a page's stream plays.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayIn {
    /// In the page, as the site plays it.
    #[default]
    Browser,
    /// The page finds the stream (HLS or DASH, without DRM), mpv plays it:
    /// only where the provider allows that.
    Mpv,
}

/// When prmpd takes a page over (full screen, or the stream to mpv).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Start {
    /// Once the user says so (the app's "Watch on the TV", or ▶ on the
    /// remote): first sign in and choose, while promotional videos and
    /// previews play as they like.
    #[default]
    Confirm,
    /// As soon as a video plays (pages that show nothing else).
    Auto,
}

/// A page to open on the TV, as stored in `web.json` and listed by
/// `GET /web/bookmarks`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bookmark {
    /// Unique, never reused.
    pub id: i64,
    /// Shown in the app; at most [`MAX_NAME`] characters, the URL's host
    /// when none is given.
    pub name: String,
    /// An http(s) URL ([`valid_url`]).
    pub url: String,
    /// See [`Fullscreen`] (`auto`, `off`, `video`, `key:K`, `click:SEL`).
    #[serde(default = "auto")]
    pub fullscreen: String,
    /// `browser` or `mpv` ([`PlayIn`]).
    #[serde(default)]
    pub play: PlayIn,
    /// `confirm` or `auto` ([`Start`]).
    #[serde(default)]
    pub start: Start,
}

fn auto() -> String {
    "auto".into()
}

/// An http(s) URL the browser may open.
pub fn valid_url(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https")
        && !host.is_empty()
        && url.len() <= MAX_URL
        && !url.chars().any(|c| c.is_control() || c.is_whitespace())
}

/// Whether `url` points at the player itself: `localhost` (and
/// `*.localhost`), 127.0.0.0/8, ::1 and the unspecified addresses, also in
/// the numeric forms browsers accept (`127.1`, `0x7f.1`, `2130706433`).
/// Pages there could reach services meant for the player alone; the API
/// lets only admin devices open them.
pub fn on_this_player(url: &str) -> bool {
    use std::net::{IpAddr, Ipv4Addr};
    let Some(host) = url_host(url) else { return false };
    if host == "localhost" || host.ends_with(".localhost") {
        return true;
    }
    let local = |ip: Ipv4Addr| ip.is_loopback() || ip.is_unspecified();
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => local(ip),
        Ok(IpAddr::V6(ip)) => ip.is_loopback() || ip.is_unspecified() || ip.to_ipv4_mapped().is_some_and(local),
        Err(_) => numeric_ipv4(&host).is_some_and(local),
    }
}

/// The host of an absolute URL, lower case, without brackets, port or a
/// trailing dot; None without `://`.
fn url_host(url: &str) -> Option<String> {
    let (_, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = match host_port.strip_prefix('[') {
        Some(h) => h.split(']').next().unwrap_or(""),
        None => host_port.split(':').next().unwrap_or(""),
    };
    Some(host.trim_end_matches('.').to_ascii_lowercase())
}

/// A host in the IPv4 forms of the WHATWG URL standard: one to four parts,
/// each decimal, hexadecimal (`0x`) or octal (leading `0`); the last part
/// fills the remaining bytes.
fn numeric_ipv4(host: &str) -> Option<std::net::Ipv4Addr> {
    let parts: Vec<&str> = host.split('.').collect();
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }
    let mut nums = Vec::with_capacity(parts.len());
    for p in &parts {
        let n = if let Some(h) = p.strip_prefix("0x") {
            if h.is_empty() { 0 } else { u64::from_str_radix(h, 16).ok()? }
        } else if p.len() > 1 && p.starts_with('0') {
            u64::from_str_radix(&p[1..], 8).ok()?
        } else {
            p.parse::<u64>().ok()?
        };
        nums.push(n);
    }
    let (last, first) = nums.split_last()?;
    if first.iter().any(|&n| n > 255) || *last >= 1u64 << (8 * (5 - nums.len())) {
        return None;
    }
    let mut v: u64 = *last;
    for (i, &n) in first.iter().enumerate() {
        v += n << (8 * (3 - i));
    }
    Some(std::net::Ipv4Addr::from(u32::try_from(v).ok()?))
}

/// What the app sends to add or change a bookmark (`POST /web/bookmarks`,
/// `PUT /web/bookmarks/{id}`): the fields of [`Bookmark`] but `id`, each
/// optional (kept when changing); adding needs `url`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BookmarkEdit {
    pub name: Option<String>,
    pub url: Option<String>,
    pub fullscreen: Option<String>,
    pub play: Option<PlayIn>,
    pub start: Option<Start>,
}

/// The format of `web.json`: 1 (0.8.0), 2 with `start` (0.8.1).
const STORE_VERSION: u32 = 2;

#[derive(Debug, Default, Serialize, Deserialize)]
struct Data {
    version: u32,
    next_id: i64,
    bookmarks: Vec<Bookmark>,
    /// The bookmark opened last.
    #[serde(default)]
    last: Option<i64>,
}

/// The bookmarks (`state_dir/web.json`), shared by all apps.
pub struct Store {
    path: PathBuf,
    data: Mutex<Data>,
}

impl Store {
    pub fn open(path: PathBuf) -> Result<Store, WebError> {
        let mut data: Data = match std::fs::read_to_string(&path) {
            Ok(t) => serde_json::from_str(&t).map_err(|e| WebError::Store(format!("{}: {e}", path.display())))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Data { version: STORE_VERSION, next_id: 1, ..Data::default() }
            }
            Err(e) => return Err(WebError::Store(format!("{}: {e}", path.display()))),
        };
        let store = Store { path, data: Mutex::new(Data::default()) };
        if data.version < STORE_VERSION {
            // 1 → 2: bookmarks get `start`; all wait for the user (0.8.0
            // took over at the first video, promotional ones included).
            for b in &mut data.bookmarks {
                b.start = Start::Confirm;
            }
            tracing::info!("web: bookmarks migrated from version {} to {STORE_VERSION}", data.version);
            data.version = STORE_VERSION;
            store.save(&data)?;
        }
        *store.data.lock().unwrap() = data;
        Ok(store)
    }

    fn save(&self, d: &Data) -> Result<(), WebError> {
        crate::files::write_json(&self.path, d, Keep::Settings)
            .map_err(|e| WebError::Store(format!("{}: {e}", self.path.display())))
    }

    pub fn list(&self) -> Vec<Bookmark> {
        self.data.lock().unwrap().bookmarks.clone()
    }

    pub fn get(&self, id: i64) -> Option<Bookmark> {
        self.data.lock().unwrap().bookmarks.iter().find(|b| b.id == id).cloned()
    }

    pub fn last(&self) -> Option<Bookmark> {
        let d = self.data.lock().unwrap();
        d.last.and_then(|id| d.bookmarks.iter().find(|b| b.id == id).cloned())
    }

    pub fn set_last(&self, id: i64) {
        let mut d = self.data.lock().unwrap();
        if d.last != Some(id) {
            d.last = Some(id);
            if let Err(e) = self.save(&d) {
                tracing::warn!("web: {e}");
            }
        }
    }

    /// Check and tidy an edit applied to `b`.
    fn apply(b: &mut Bookmark, e: BookmarkEdit) -> Result<(), WebError> {
        if let Some(url) = e.url {
            let url = url.trim().to_string();
            if !valid_url(&url) {
                return Err(WebError::Invalid("an http(s) address is needed".into()));
            }
            b.url = url;
        }
        if let Some(name) = e.name {
            b.name = name.chars().filter(|c| !c.is_control()).take(MAX_NAME).collect::<String>().trim().to_string();
        }
        if b.name.is_empty() {
            b.name = b.url.split("://").nth(1).unwrap_or(&b.url).split('/').next().unwrap_or("").to_string();
        }
        if let Some(f) = e.fullscreen {
            b.fullscreen = Fullscreen::parse(&f)?.as_string();
        }
        if let Some(p) = e.play {
            b.play = p;
        }
        if let Some(st) = e.start {
            b.start = st;
        }
        Ok(())
    }

    /// Add a bookmark at the end; [`WebError::Invalid`] without a valid
    /// URL or with [`MAX_BOOKMARKS`] already.
    pub fn add(&self, e: BookmarkEdit) -> Result<Bookmark, WebError> {
        if e.url.is_none() {
            return Err(WebError::Invalid("an http(s) address is needed".into()));
        }
        let mut d = self.data.lock().unwrap();
        if d.bookmarks.len() >= MAX_BOOKMARKS {
            return Err(WebError::Invalid(format!("at most {MAX_BOOKMARKS} bookmarks")));
        }
        let mut b = Bookmark {
            id: d.next_id.max(1),
            name: String::new(),
            url: String::new(),
            fullscreen: auto(),
            play: PlayIn::Browser,
            start: Start::Confirm,
        };
        Self::apply(&mut b, e)?;
        d.next_id = b.id + 1;
        d.bookmarks.push(b.clone());
        self.save(&d)?;
        Ok(b)
    }

    /// Change a bookmark; none if there is no such bookmark.
    pub fn update(&self, id: i64, e: BookmarkEdit) -> Result<Option<Bookmark>, WebError> {
        let mut d = self.data.lock().unwrap();
        let Some(b) = d.bookmarks.iter_mut().find(|b| b.id == id) else { return Ok(None) };
        let mut changed = b.clone();
        Self::apply(&mut changed, e)?;
        *b = changed.clone();
        self.save(&d)?;
        Ok(Some(changed))
    }

    /// Remove a bookmark; false if there was no such bookmark.
    pub fn delete(&self, id: i64) -> Result<bool, WebError> {
        let mut d = self.data.lock().unwrap();
        let n = d.bookmarks.len();
        d.bookmarks.retain(|b| b.id != id);
        if d.bookmarks.len() == n {
            return Ok(false);
        }
        if d.last == Some(id) {
            d.last = None;
        }
        self.save(&d)?;
        Ok(true)
    }

    /// Move bookmark `id` to position `to` (from 0).
    pub fn move_to(&self, id: i64, to: usize) -> Result<bool, WebError> {
        let mut d = self.data.lock().unwrap();
        let Some(from) = d.bookmarks.iter().position(|b| b.id == id) else { return Ok(false) };
        let b = d.bookmarks.remove(from);
        let to = to.min(d.bookmarks.len());
        d.bookmarks.insert(to, b);
        self.save(&d)?;
        Ok(true)
    }
}

/// Web pages: the bookmarks and how the browser is started.
pub struct Web {
    pub store: Store,
    pub cfg: WebConfig,
    /// `state_dir/web`: the browser's profile and runtime directory.
    dir: PathBuf,
    cache: PathBuf,
    audio_device: String,
    connector: Option<String>,
    /// Start the compositor and the browser in their own sandbox
    /// (`[security] sandbox`).
    sandbox: bool,
}

/// What the compositor and the browser may reach, in a Landlock sandbox
/// of their own inside prmpd's (§5): their files (`state_dir/web`,
/// `cache_dir/web`), temporary files and shared memory, the display, the
/// sound, the input devices, the video decoders, system files read-only,
/// and outgoing TCP to `[web] tcp_ports` only. Not the music, the videos,
/// prmpd's other state (its keys and paired devices) or its socket.
/// `dir` and `cache` are the browser's folders in the state and cache
/// directories.
pub fn browser_paths(cfg: &WebConfig, dir: &Path, cache: &Path) -> crate::sandbox::Paths {
    let mut rw: Vec<PathBuf> = vec![dir.to_path_buf(), cache.to_path_buf()];
    rw.extend(
        [
            "/tmp",
            "/dev/shm",
            "/dev/null",
            "/dev/urandom",
            "/dev/random",
            "/dev/dri",
            "/dev/snd",
            "/dev/input",
            "/dev/tty",
        ]
        .map(PathBuf::from),
    );
    rw.extend(crate::sandbox::hw_decoder_devices());
    rw.push("/dev/dma_heap".into());
    let mut ro: Vec<PathBuf> =
        ["/usr", "/bin", "/sbin", "/lib", "/etc", "/proc", "/sys", "/run/udev", "/run/seatd.sock", "/var/lib/dbus"]
            .map(PathBuf::from)
            .to_vec();
    ro.extend(crate::sandbox::FONT_CACHES.map(PathBuf::from));
    // Programs given with a path outside the system folders (e.g. a
    // browser in /opt): their folder, read-only.
    for program in [&cfg.browser, &cfg.compositor, &cfg.randr] {
        if program.contains('/')
            && let Ok(p) = std::fs::canonicalize(program)
            && let Some(dir) = p.parent()
        {
            ro.push(dir.to_path_buf());
        }
    }
    crate::sandbox::Paths { read_only: ro, read_write: rw, connect_tcp: cfg.tcp_ports.clone(), bind_tcp: vec![] }
}

impl Web {
    /// mpv options to fetch `s` as the page did ([`mpv_stream_args`], in
    /// `cache_dir/web`).
    pub fn stream_args(&self, s: &Stream) -> std::io::Result<Vec<String>> {
        mpv_stream_args(s, &self.cache)
    }

    pub fn open(cfg: &Config) -> Result<Web, WebError> {
        let dir = cfg.state.dir.join("web");
        let cache = cfg.state.cache_dir.join("web");
        for d in [&dir, &cache] {
            std::fs::create_dir_all(d).map_err(|e| WebError::Store(format!("{}: {e}", d.display())))?;
        }
        Ok(Web {
            store: Store::open(cfg.state.dir.join("web.json"))?,
            cfg: cfg.web.clone(),
            dir,
            cache,
            audio_device: cfg.audio.device.clone(),
            connector: cfg.display.connector.clone(),
            sandbox: cfg.security.sandbox,
        })
    }

    /// The display mode for web pages on `output`, as `wlr-randr` takes
    /// it (none: the TV's preferred mode), and the lines the pages are drawn
    /// in. `[web] mode` is matched against the modes the TV offers
    /// ([`web_mode`]); with them not known, it is passed on as written.
    async fn display_mode(&self, output: &str) -> (Option<String>, u32) {
        let wanted = self.cfg.mode.trim().to_string();
        let o = output.to_string();
        let modes = tokio::task::spawn_blocking(move || prmp_display::output(Some(&o)).ok())
            .await
            .ok()
            .flatten()
            .map(|o| o.modes)
            .unwrap_or_default();
        let preferred = modes.iter().find(|m| m.preferred).or(modes.first()).map(|m| m.height);
        let no_randr = self.cfg.randr.trim().is_empty();
        if wanted.is_empty() || no_randr {
            return (None, preferred.unwrap_or(1080));
        }
        if modes.is_empty() {
            let height = parse_mode(&wanted).map(|(_, h, _)| h).unwrap_or(1080);
            let m = if wanted.ends_with("Hz") || !wanted.contains('@') { wanted } else { format!("{wanted}Hz") };
            return (Some(m), height);
        }
        match web_mode(&wanted, &modes) {
            Some(m) => {
                let exact = parse_mode(&wanted).is_some_and(|(w, h, r)| {
                    (w, h) == (m.width, m.height) && r.is_none_or(|r| (r - m.refresh).abs() < 0.01)
                });
                if exact {
                    tracing::info!("web: pages in {}", m.name());
                } else {
                    tracing::info!("web: the TV has no mode {wanted}; pages in {}", m.name());
                }
                (Some(randr_mode(m)), m.height)
            }
            None => {
                tracing::info!("web: the TV has no mode like {wanted}; pages in its preferred mode");
                (None, preferred.unwrap_or(1080))
            }
        }
    }

    /// The browser's command line (after the compositor's `--`).
    fn browser_args(&self, url: &str) -> Vec<String> {
        let has = |p: &str| self.cfg.args.iter().any(|a| a.starts_with(p));
        let mut a = vec![
            self.cfg.browser.clone(),
            "--remote-debugging-pipe".into(),
            format!("--user-data-dir={}", self.dir.join("profile").display()),
            "--ozone-platform=wayland".into(),
            "--kiosk".into(),
            "--no-first-run".into(),
            "--no-default-browser-check".into(),
            "--noerrdialogs".into(),
            "--hide-crash-restore-bubble".into(),
            "--password-store=basic".into(),
            "--autoplay-policy=no-user-gesture-required".into(),
            "--disable-features=Translate,MediaRouter".into(),
            // No updates, syncing or reports in the background.
            "--disable-background-networking".into(),
            "--disable-component-update".into(),
            "--disable-sync".into(),
            "--disable-domain-reliability".into(),
        ];
        // The sound goes where the music's goes (ALSA; without a sound
        // server, Chromium plays to ALSA directly).
        if !self.audio_device.is_empty() && !has("--alsa-output-device") {
            a.push(format!("--alsa-output-device={}", self.audio_device));
        }
        a.extend(self.cfg.args.iter().cloned());
        a.push("--".into());
        a.push(url.to_string());
        a
    }

    /// Start the compositor with the browser on `url`. The display must be
    /// free (prmpd's black screen released).
    pub async fn launch(&self, url: &str) -> Result<Browser, WebError> {
        let output = match &self.connector {
            Some(c) => c.clone(),
            None => tokio::task::spawn_blocking(|| prmp_display::output(None).map(|o| o.connector))
                .await
                .ok()
                .and_then(|r| r.ok())
                .unwrap_or_else(|| "HDMI-A-1".into()),
        };
        let (mode, height) = self.display_mode(&output).await;
        let zoom = self.cfg.zoom.percent(height);
        tracing::info!("web: pages at {zoom} % unless zoomed for their site");
        if let Err(e) = quiet_profile(&self.dir.join("profile"), zoom) {
            tracing::warn!("web: could not set the browser's settings: {e}");
        }
        let run = self.dir.join("run");
        std::fs::create_dir_all(&run).map_err(|e| WebError::Spawn(format!("{}: {e}", run.display())))?;
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o700));
        }
        // fd 3: the browser reads commands; fd 4: it writes answers.
        let (to_browser_r, to_browser_w) = pipe()?;
        let (from_browser_r, from_browser_w) = pipe()?;
        let log = std::fs::File::create(self.dir.join("browser.log")).map_err(|e| WebError::Spawn(e.to_string()))?;
        // The display mode is set inside the compositor, then the browser
        // replaces the shell; arguments are passed, never interpolated.
        // With more than one display connected, the others are switched
        // off (0.8.6): the compositor would stretch the page across all.
        const SCRIPT: &str = r#"out="$1"; mode="$2"; randr="$3"; shift 3
if [ -n "$randr" ]; then
  names=$("$randr" 2>/dev/null | while IFS= read -r l; do case "$l" in ""|" "*|"	"*) ;; *) echo "${l%% *}";; esac; done)
  case " $(echo $names) " in *" $out "*) for o in $names; do [ "$o" = "$out" ] || "$randr" --output "$o" --off; done;; esac
fi
if [ -n "$mode" ]; then "$randr" --output "$out" --mode "$mode" || "$randr" --output "$out" --mode "${mode%@*}" || echo "prmp: could not set the mode $mode on $out" >&2; fi
exec "$@""#;
        let mut cmd = tokio::process::Command::new(&self.cfg.compositor);
        cmd.arg("--")
            .args(["sh", "-c", SCRIPT, "sh", &output])
            .arg(mode.unwrap_or_default())
            .arg(&self.cfg.randr)
            .args(self.browser_args("about:blank"))
            .env("XDG_RUNTIME_DIR", &run)
            .env("HOME", &self.dir)
            .env("XDG_CONFIG_HOME", self.dir.join("config"))
            .env("XDG_CACHE_HOME", &self.cache)
            .env("WLR_LIBINPUT_NO_DEVICES", "1")
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("DISPLAY")
            .stdin(std::process::Stdio::null())
            .stdout(log.try_clone().map_err(|e| WebError::Spawn(e.to_string()))?)
            .stderr(log)
            .kill_on_drop(true)
            .process_group(0);
        let (r, w) = (to_browser_r.as_raw_fd(), from_browser_w.as_raw_fd());
        // The compositor and the browser in a sandbox of their own.
        let rules = match self.sandbox {
            true => crate::sandbox::ChildRules::new(&browser_paths(&self.cfg, &self.dir, &self.cache)),
            false => crate::sandbox::ChildRules::none(),
        };
        let rules_fd = rules.fd();
        // SAFETY: only async-signal-safe calls between fork and exec.
        unsafe {
            cmd.pre_exec(move || {
                // First, while the rule set's descriptor cannot have been
                // replaced by the dup2 below.
                if let Some(fd) = rules_fd {
                    crate::sandbox::restrict_child(fd)?;
                }
                // dup2 leaves the copies open across exec (no CLOEXEC).
                if libc::dup2(r, 3) < 0 || libc::dup2(w, 4) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = cmd.spawn().map_err(|e| WebError::Spawn(format!("{}: {e}", self.cfg.compositor)))?;
        drop((to_browser_r, from_browser_w, rules));
        let cdp = Cdp::start(from_browser_r, to_browser_w)?;
        let browser = Browser {
            child: tokio::sync::Mutex::new(child),
            cdp,
            pages: Mutex::new(Vec::new()),
            frames: Mutex::new(Vec::new()),
            requests: Mutex::new(HashMap::new()),
            streams: Mutex::new(Vec::new()),
            pointer: Mutex::new(Pointer::default()),
            top_world: Mutex::new(None),
            scrolling: Mutex::new(ScrollQueue::default()),
            exited: AtomicBool::new(false),
        };
        // The page opens once prmpd watches it (a stream it loads at once
        // is seen too).
        let opened = async {
            browser.attach_first().await?;
            browser.navigate(url).await
        };
        match tokio::time::timeout(START_TIMEOUT, opened).await {
            Ok(Ok(())) => Ok(browser),
            // Ended at once (0.8.23): why, from its messages; before, the
            // log said only "the browser has ended".
            Ok(Err(WebError::Closed)) => {
                browser.close().await;
                let log = self.dir.join("browser.log");
                let why = std::fs::read(&log).map(|b| last_lines(&String::from_utf8_lossy(&b))).unwrap_or_default();
                Err(WebError::Spawn(format!("it ended at once: {why} (see {})", log.display())))
            }
            Ok(Err(e)) => {
                browser.close().await;
                Err(e)
            }
            Err(_) => {
                browser.close().await;
                Err(WebError::Spawn("no page within 30 s (see state_dir/web/browser.log)".into()))
            }
        }
    }
}

/// The last messages of the compositor and browser (at most three lines,
/// 400 characters): why they ended, usually.
fn last_lines(log: &str) -> String {
    let lines: Vec<&str> = log.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let mut s = lines[lines.len().saturating_sub(3)..].join(" | ");
    if s.chars().count() > 400 {
        s = s.chars().skip(s.chars().count() - 400).collect();
        s.insert(0, '…');
    }
    if s.is_empty() { "no messages".into() } else { s }
}

fn pipe() -> Result<(OwnedFd, OwnedFd), WebError> {
    nix::unistd::pipe2(nix::fcntl::OFlag::O_CLOEXEC).map_err(|e| WebError::Spawn(format!("pipe: {e}")))
}

// ---- the DevTools protocol over the pipe ----

/// An event from the browser: method, parameters, and the session (page
/// or frame) it comes from.
#[derive(Debug, Clone)]
pub struct Event {
    pub method: String,
    pub params: Value,
    pub session: Option<String>,
}

type Reply = Result<Value, String>;

/// The DevTools connection over the two pipes. Messages are JSON, each
/// ended by a NUL byte; a longer one than [`MAX_MESSAGE`] ends the
/// connection. When it ends, waiting calls fail and the event
/// `prmp.closed` goes out.
pub struct Cdp {
    writer: tokio::sync::Mutex<tokio::net::unix::pipe::Sender>,
    pending: Mutex<HashMap<u64, oneshot::Sender<Reply>>>,
    next: AtomicU64,
    events: broadcast::Sender<Event>,
    closed: AtomicBool,
}

impl Cdp {
    /// Talk over these pipes (prmpd's ends of fd 4 and fd 3), reading in a
    /// task of its own until the browser closes its end.
    pub fn start(read: OwnedFd, write: OwnedFd) -> Result<Arc<Cdp>, WebError> {
        let io = |e: std::io::Error| WebError::Spawn(format!("pipe: {e}"));
        let reader = tokio::net::unix::pipe::Receiver::from_owned_fd(read).map_err(io)?;
        let writer = tokio::net::unix::pipe::Sender::from_owned_fd(write).map_err(io)?;
        let cdp = Arc::new(Cdp {
            writer: tokio::sync::Mutex::new(writer),
            pending: Mutex::default(),
            next: AtomicU64::new(1),
            events: broadcast::channel(1024).0,
            closed: AtomicBool::new(false),
        });
        tokio::spawn(cdp.clone().read_loop(reader));
        Ok(cdp)
    }

    async fn read_loop(self: Arc<Self>, mut reader: tokio::net::unix::pipe::Receiver) {
        let mut buf: Vec<u8> = Vec::new();
        let mut chunk = vec![0u8; 64 * 1024];
        'read: loop {
            match reader.read(&mut chunk).await {
                Ok(0) | Err(_) => break,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
            }
            while let Some(end) = buf.iter().position(|&b| b == 0) {
                let msg: Vec<u8> = buf.drain(..=end).collect();
                self.dispatch(&msg[..msg.len() - 1]);
            }
            if buf.len() > MAX_MESSAGE {
                tracing::warn!("web: a message from the browser is too large");
                break 'read;
            }
        }
        self.closed.store(true, Ordering::SeqCst);
        // Everyone waiting learns that the browser is gone.
        self.pending.lock().unwrap().clear();
        let _ = self.events.send(Event { method: "prmp.closed".into(), params: Value::Null, session: None });
    }

    fn dispatch(&self, msg: &[u8]) {
        let Ok(v) = serde_json::from_slice::<Value>(msg) else { return };
        if let Some(id) = v.get("id").and_then(Value::as_u64) {
            if let Some(tx) = self.pending.lock().unwrap().remove(&id) {
                let r = match v.get("error") {
                    Some(e) => Err(e.get("message").and_then(Value::as_str).unwrap_or("error").to_string()),
                    None => Ok(v.get("result").cloned().unwrap_or(Value::Null)),
                };
                let _ = tx.send(r);
            }
        } else if let Some(m) = v.get("method").and_then(Value::as_str) {
            let _ = self.events.send(Event {
                method: m.to_string(),
                params: v.get("params").cloned().unwrap_or(Value::Null),
                session: v.get("sessionId").and_then(Value::as_str).map(String::from),
            });
        }
    }

    /// Every event from now on (a slow receiver loses the oldest).
    pub fn events(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    pub fn closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// Send a command (to a page's or frame's `session`, or the browser)
    /// and wait for its answer.
    pub async fn call(&self, method: &str, params: Value, session: Option<&str>) -> Result<Value, WebError> {
        if self.closed() {
            return Err(WebError::Closed);
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let mut msg = json!({"id": id, "method": method, "params": params});
        if let Some(s) = session {
            msg["sessionId"] = json!(s);
        }
        let (tx, rx) = oneshot::channel();
        self.pending.lock().unwrap().insert(id, tx);
        let mut bytes = serde_json::to_vec(&msg).map_err(|e| WebError::Protocol(e.to_string()))?;
        bytes.push(0);
        {
            let mut w = self.writer.lock().await;
            if w.write_all(&bytes).await.is_err() {
                self.pending.lock().unwrap().remove(&id);
                return Err(WebError::Closed);
            }
        }
        match tokio::time::timeout(CALL_TIMEOUT, rx).await {
            Ok(Ok(Ok(v))) => Ok(v),
            Ok(Ok(Err(e))) => Err(WebError::Protocol(format!("{method}: {e}"))),
            Ok(Err(_)) => Err(WebError::Closed),
            Err(_) => {
                self.pending.lock().unwrap().remove(&id);
                Err(WebError::Timeout)
            }
        }
    }
}

// ---- the browser ----

/// A stream the page loaded (HLS or DASH): its address and the headers
/// to fetch it with.
#[derive(Debug, Clone, PartialEq)]
pub struct Stream {
    pub url: String,
    pub headers: Vec<(String, String)>,
}

/// A stream manifest a page loaded: when first, and in which frame.
#[derive(Debug, Clone)]
pub struct Seen {
    pub at: Instant,
    pub frame: String,
    pub stream: Stream,
}

/// Streams kept per browser (a page with previews loads many).
const MAX_STREAMS: usize = 50;
/// Manifests loaded within this time of each other start one video (a
/// master playlist and its variants).
const STREAM_BURST: Duration = Duration::from_secs(3);

/// The stream of the video started last: among those loaded in `frame`
/// (if any were; else among all), the group loaded last, and in it the
/// first (the master playlist, which the variants follow). Promotional
/// videos that played before the chosen one are older.
pub fn pick_stream<'a>(seen: &'a [Seen], frame: Option<&str>) -> Option<&'a Stream> {
    let in_frame: Vec<&Seen> = seen.iter().filter(|s| Some(s.frame.as_str()) == frame).collect();
    let mut list = if in_frame.is_empty() { seen.iter().collect() } else { in_frame };
    list.sort_by_key(|s| s.at);
    let mut i = list.len().checked_sub(1)?;
    while i > 0 && list[i].at.duration_since(list[i - 1].at) <= STREAM_BURST {
        i -= 1;
    }
    Some(&list[i].stream)
}

/// An address that names a stream manifest (HLS or DASH).
pub fn is_manifest(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
    (url.starts_with("http://") || url.starts_with("https://")) && (path.ends_with(".m3u8") || path.ends_with(".mpd"))
}

/// What the page shows, as [`PAGE_JS`]'s `state` reports it.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct PageState {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub url: String,
    /// A video (or audio) is there.
    #[serde(default)]
    pub media: bool,
    #[serde(default)]
    pub playing: bool,
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    pub fullscreen: bool,
    /// The main video's size on the page (CSS pixels²).
    #[serde(default)]
    pub area: f64,
    /// When the main video started or was touched last (ms since 1970; 0:
    /// never): the one the user chose, over previews.
    #[serde(default)]
    pub recent: f64,
    /// Back leads somewhere: an earlier page (not the browser's empty
    /// start page), or a window the site opened closes (0.8.10).
    #[serde(skip)]
    pub back: bool,
    /// Forward leads to a later page (0.8.10).
    #[serde(skip)]
    pub forward: bool,
}

/// Whether a history entry is not a page: the browser's empty start page
/// (every session starts there before the address is opened) and its
/// own pages.
fn not_a_page(url: &str) -> bool {
    url.is_empty() || url.starts_with("about:") || url.starts_with("chrome:") || url.starts_with("chrome-error:")
}

/// The history entry `step` (-1: back, 1: forward) leads to from
/// `current`: the nearest page in that direction, skipping the empty start
/// page (0.8.10; before, back from the first page went to it, and
/// nothing led on from there).
pub fn history_target(entries: &[(i64, String)], current: usize, step: i32) -> Option<i64> {
    let mut i = current as i64;
    loop {
        i += i64::from(step.signum());
        let (id, url) = entries.get(usize::try_from(i).ok()?)?;
        if !not_a_page(url) {
            return Some(*id);
        }
    }
}

/// The page script: one function called with a command and an argument.
/// Runs in an isolated world of each frame, so it reaches videos in
/// frames of other origins too, without the page seeing it.
pub const PAGE_JS: &str = r#"(function prmp(cmd, arg) {
  // Once per document: when each video last started, and the last touch
  // (tap, click), to tell the video the user chose from previews; the
  // script itself, for the pointer's frequent calls (see `draw_pointer`).
  if (!window.__prmp) {
    window.__prmp = { touch: null, at: 0, run: prmp };
    document.addEventListener('playing', (e) => { if (e.target) e.target.__prmpStarted = Date.now(); }, true);
    document.addEventListener('pointerdown', (e) => { window.__prmp.touch = e.target; window.__prmp.at = Date.now(); }, true);
  }
  // Into the top layer, again after the page went full screen (later
  // ones lie above earlier ones).
  const raise = (c, key) => {
    if (!c.showPopover) return;
    try {
      const p = window.__prmp;
      const open = c.matches(':popover-open');
      if (open && p[key] !== document.fullscreenElement) c.hidePopover();
      if (!open || p[key] !== document.fullscreenElement) c.showPopover();
      p[key] = document.fullscreenElement;
    } catch (e) {}
  };
  if (cmd === 'message') {
    // A message as the card over a video (the volume after a change,
    // 0.8.33): a heading, a text, and perhaps a level's bar.
    const p = window.__prmp;
    let c = p.message;
    if (!c || !c.isConnected) {
      c = document.createElement('prmp-message');
      c.style.cssText = 'all: initial !important; position: fixed !important; left: 50vw !important; '
        + 'top: auto !important; right: auto !important; bottom: 6.7vh !important; margin: 0 0 0 -16vw !important; '
        + 'padding: 0 !important; border: 0 !important; background: transparent !important; '
        + 'width: 32vw !important; height: auto !important; overflow: visible !important; '
        + 'pointer-events: none !important; z-index: 2147483647 !important; display: block !important;';
      const el = (style) => { const e = document.createElement('div'); e.style.cssText = style; return e; };
      const card = el('box-sizing: border-box; border-left: 0.42vw solid #FFC800; border-radius: 0.9vw; '
        + 'padding: 1.35vw 1.7vw; background: rgba(10, 12, 16, 0.87); font-family: sans-serif; font-weight: bold;');
      const kicker = el('color: #FFC800; font-size: 1.15vw; line-height: 1.98vw; text-transform: uppercase;');
      const row = el('display: flex; align-items: center; height: 3.2vw;');
      const text = el('color: #FFFFFF; font-size: 2.1vw; min-width: 6vw; white-space: nowrap;');
      const bar = el('flex: 1; height: 0.73vw; border-radius: 0.37vw; background: rgba(160, 160, 160, 0.44); overflow: hidden;');
      const fill = el('height: 100%; background: #FFC800;');
      bar.appendChild(fill);
      row.append(text, bar);
      card.append(kicker, row);
      try { c.attachShadow({ mode: 'closed' }).appendChild(card); } catch (e) { c.appendChild(card); }
      if (c.showPopover) c.setAttribute('popover', 'manual');
      document.documentElement.appendChild(c);
      p.message = c;
      p.messageParts = { kicker, text, bar, fill };
      p.messageFs = undefined;
    }
    const v = p.messageParts;
    v.kicker.textContent = arg.kicker;
    v.text.textContent = arg.text;
    v.bar.style.visibility = arg.level === null ? 'hidden' : 'inherit';
    v.fill.style.width = (arg.level || 0) + '%';
    raise(c, 'messageFs');
    c.style.setProperty('visibility', 'visible', 'important');
    clearTimeout(p.messageHide);
    p.messageHide = setTimeout(() => c.style.setProperty('visibility', 'hidden', 'important'), arg.ms);
    return true;
  }
  if (cmd === 'cursor') {
    // The mouse pointer the app moves, drawn above the page (in the top
    // layer, so above full screen too) and hidden after a few seconds
    // without moving, like a mouse's. It takes no clicks.
    const p = window.__prmp;
    let c = p.cursor;
    if (arg && arg.hide) {
      if (c) c.style.setProperty('visibility', 'hidden', 'important');
      return null;
    }
    if (!c || !c.isConnected) {
      c = document.createElement('prmp-pointer');
      c.style.cssText = 'all: initial !important; position: fixed !important; left: 0 !important; '
        + 'top: 0 !important; right: auto !important; bottom: auto !important; margin: 0 !important; '
        + 'padding: 0 !important; border: 0 !important; background: transparent !important; '
        + 'width: 48px !important; height: 48px !important; overflow: visible !important; '
        + 'pointer-events: none !important; z-index: 2147483647 !important; display: block !important; '
        // Glide to each new place (updates come in steps): on the
        // compositor, so smooth while the page is busy.
        + 'will-change: transform !important; transition: transform 70ms linear !important;';
      const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
      svg.setAttribute('width', '48');
      svg.setAttribute('height', '48');
      svg.setAttribute('viewBox', '0 0 24 24');
      const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
      path.setAttribute('d', 'M3 2 L3 19 L7.5 14.8 L10.5 21.5 L13.6 20.1 L10.7 13.6 L17 13.4 Z');
      path.setAttribute('fill', 'white');
      path.setAttribute('stroke', 'black');
      path.setAttribute('stroke-width', '1.4');
      path.setAttribute('stroke-linejoin', 'round');
      svg.appendChild(path);
      try { c.attachShadow({ mode: 'closed' }).appendChild(svg); } catch (e) { c.appendChild(svg); }
      if (c.showPopover) c.setAttribute('popover', 'manual');
      document.documentElement.appendChild(c);
      p.cursor = c;
      p.cursorFs = undefined;
    }
    raise(c, 'cursorFs');
    c.style.setProperty('transform', 'translate(' + (arg.x - 6) + 'px, ' + (arg.y - 4) + 'px)', 'important');
    c.style.setProperty('visibility', 'visible', 'important');
    clearTimeout(p.cursorHide);
    p.cursorHide = setTimeout(() => c.style.setProperty('visibility', 'hidden', 'important'), 5000);
    return { w: window.innerWidth, h: window.innerHeight };
  }
  const media = Array.from(document.querySelectorAll('video, audio'));
  const area = (m) => { const r = m.getBoundingClientRect(); return r.width * r.height; };
  // Started, or touched in its player (the video or a few levels around
  // it), last: when (0: never).
  const recent = (m) => {
    let t = m.__prmpStarted || 0;
    const p = window.__prmp;
    let box = m;
    for (let i = 0; p.touch && i < 5 && box; i++, box = box.parentElement) {
      if (box.contains(p.touch)) { t = Math.max(t, p.at); break; }
    }
    return t;
  };
  const visible = (m) => m.tagName !== 'VIDEO' || (m.videoWidth > 0 && area(m) > 0);
  const size = (m) => m.tagName === 'VIDEO' ? area(m) : 0;
  // The main video: the one started or touched last, else the largest shown.
  const ranked = media.map((m) => [recent(m), visible(m) ? 1 : 0, size(m), m]);
  ranked.sort((a, b) => (b[0] - a[0]) || (b[1] - a[1]) || (b[2] - a[2]));
  const main = ranked.length ? ranked[0][3] : null;
  const fs = () => !!document.fullscreenElement;
  switch (cmd) {
    case 'state':
      return { title: document.title || '', url: location.href, media: !!main,
               playing: !!main && !main.paused && main.readyState > 2,
               paused: !!main && main.paused, fullscreen: fs(),
               area: main && main.tagName === 'VIDEO' ? area(main) : 0, recent: main ? recent(main) : 0 };
    case 'toggle':
      if (!main) return false;
      if (main.paused) { main.play().catch(() => {}); } else { main.pause(); }
      return true;
    case 'play': if (main) main.play().catch(() => {}); return !!main;
    case 'pause': if (main) main.pause(); return !!main;
    case 'volume':
      for (const m of media) { m.volume = arg.volume; m.muted = arg.muted; }
      return media.length;
    case 'fullscreen': {
      if (fs()) return 'already';
      if (arg.mode === 'click') {
        const e = document.querySelector(arg.selector);
        if (!e) return 'none';
        e.click();
        return 'clicked';
      }
      if (!main || main.tagName !== 'VIDEO') return 'none';
      if (arg.mode === 'auto') {
        // The player's own button: near the video, named so.
        const re = /full.?screen|vollbild|plein.?[ée]cran|pantalla.?completa/i;
        let box = main;
        for (let i = 0; i < 6 && box.parentElement; i++) {
          box = box.parentElement;
          for (const b of box.querySelectorAll('button, [role=button], [class*=fullscreen i], [class*=full-screen i]')) {
            const name = [b.getAttribute('aria-label'), b.getAttribute('title'), b.className && b.className.baseVal === undefined ? b.className : '', b.getAttribute('data-title')].join(' ');
            if (re.test(name) && !/exit|leave|verlassen|beenden/i.test(name)) { b.click(); return 'button'; }
          }
        }
      }
      main.requestFullscreen().catch(() => {});
      return 'video';
    }
    case 'exit_fullscreen':
      if (fs()) document.exitFullscreen().catch(() => {});
      return true;
    case 'field': {
      // The text field the focus is in (in this frame, if it has the focus).
      if (!document.hasFocus()) return null;
      const e = document.activeElement;
      if (!e) return null;
      if (e.isContentEditable || e.tagName === 'TEXTAREA') return 'text';
      if (e.tagName !== 'INPUT') return null;
      const t = (e.type || 'text').toLowerCase();
      if (t === 'password') return 'password';
      return ['text', 'email', 'search', 'tel', 'url', 'number'].includes(t) ? 'text' : null;
    }
    case 'rect': {
      // The middle of an element (or the main video), in this frame.
      const e = arg && arg.selector ? document.querySelector(arg.selector) : main;
      if (!e) return null;
      const r = e.getBoundingClientRect();
      if (r.width <= 0 || r.height <= 0) return null;
      return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
    }
    case 'frame_fullscreen': {
      // The largest frame, from its parent (a player in a frame that
      // cannot be reached otherwise).
      if (fs()) return 'already';
      const frames = Array.from(document.querySelectorAll('iframe')).filter((f) => area(f) > 0);
      frames.sort((a, b) => area(b) - area(a));
      if (!frames.length) return 'none';
      frames[0].requestFullscreen().catch(() => {});
      return 'frame';
    }
  }
  return null;
})"#;

/// Set the browser's own settings that keep its prompts away: they are
/// the browser's, outside the page, and neither the touchpad nor keys sent
/// to the page reach them. No offer to translate the page, to save a
/// password, an address or a card; no "restore pages?" after a crash
/// (prmpd ends the browser by force); sites may not ask to show
/// notifications, to know the location or to use devices (they are
/// refused without asking). Pages open at `zoom` percent unless zoomed
/// for their site. Other settings are kept.
fn quiet_profile(profile: &Path, zoom: u32) -> std::io::Result<()> {
    let dir = profile.join("Default");
    std::fs::create_dir_all(&dir)?;
    let file = dir.join("Preferences");
    let mut prefs: Value = std::fs::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}));
    for (path, v) in [
        ("translate.enabled", json!(false)),
        ("credentials_enable_service", json!(false)),
        ("credentials_enable_autosignin", json!(false)),
        ("profile.password_manager_enabled", json!(false)),
        ("autofill.profile_enabled", json!(false)),
        ("autofill.credit_card_enabled", json!(false)),
        ("profile.exit_type", json!("Normal")),
        ("profile.exited_cleanly", json!(true)),
        ("profile.default_content_setting_values.notifications", json!(2)),
        ("profile.default_content_setting_values.geolocation", json!(2)),
        // Nor to use a camera, a microphone or other devices, to read the
        // clipboard, or to download several files.
        ("profile.default_content_setting_values.media_stream_camera", json!(2)),
        ("profile.default_content_setting_values.media_stream_mic", json!(2)),
        ("profile.default_content_setting_values.midi_sysex", json!(2)),
        ("profile.default_content_setting_values.usb_guard", json!(2)),
        ("profile.default_content_setting_values.serial_guard", json!(2)),
        ("profile.default_content_setting_values.hid_guard", json!(2)),
        ("profile.default_content_setting_values.bluetooth_guard", json!(2)),
        ("profile.default_content_setting_values.clipboard", json!(2)),
        ("profile.default_content_setting_values.automatic_downloads", json!(2)),
        // Chromium's zoom levels: factor 1.2 per level; "x" is the default
        // storage partition.
        ("partition.default_zoom_level.x", json!(zoom_level(zoom))),
    ] {
        let mut at = &mut prefs;
        let mut keys = path.split('.').peekable();
        while let Some(k) = keys.next() {
            if !at.is_object() {
                *at = json!({});
            }
            let map = at.as_object_mut().expect("an object");
            if keys.peek().is_none() {
                map.insert(k.to_string(), v.clone());
                break;
            }
            at = map.entry(k).or_insert_with(|| json!({}));
        }
    }
    std::fs::write(&file, serde_json::to_vec(&prefs).map_err(std::io::Error::other)?)
}

/// "1920x1080", "1920x1080@50" or "1920x1080@59.94Hz": width, height and
/// rate (if given).
fn parse_mode(text: &str) -> Option<(u32, u32, Option<f64>)> {
    let text = text.trim().trim_end_matches("Hz");
    let (size, rate) = match text.split_once('@') {
        Some((s, r)) => (s, Some(r.trim().parse::<f64>().ok()?)),
        None => (text, None),
    };
    let (w, h) = size.split_once(['x', 'X'])?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?, rate))
}

/// The TV's mode for `[web] mode` (`wanted`), among its progressive modes
/// up to 60.5 Hz: that mode; else the same size at the rate nearest to the
/// one wanted, from 49 Hz up (a TV of a 60 Hz region has no 50 Hz); else the
/// largest of the TV's shape that is not taller, at such a rate. None: no
/// such mode, or `wanted` not a mode (the TV's preferred mode then).
pub fn web_mode<'a>(wanted: &str, modes: &'a [prmp_display::Mode]) -> Option<&'a prmp_display::Mode> {
    use prmp_display::Mode;
    let (w, h, rate) = parse_mode(wanted)?;
    let usable = || modes.iter().filter(|m| !m.interlaced && m.refresh <= 60.5);
    // Nearest to the rate wanted, a whole rate before its 1000/1001 one
    // (50 Hz wanted takes 60 before 59.94); with none wanted, the highest.
    let rate_order = |m: &&Mode| match rate {
        Some(r) => (((m.refresh.round() - r).abs() * 1000.0) as i64, (m.refresh - m.refresh.round()).abs() > 0.01),
        None => (-((m.refresh * 1000.0) as i64), false),
    };
    let fast = |m: &&Mode| m.refresh >= 49.0;
    if let Some(r) = rate
        && let Some(m) = usable().find(|m| m.width == w && m.height == h && (m.refresh - r).abs() < 0.01)
    {
        return Some(m);
    }
    if let Some(m) = usable().filter(|m| m.width == w && m.height == h).filter(fast).min_by_key(rate_order) {
        return Some(m);
    }
    let preferred = modes.iter().find(|m| m.preferred)?;
    let shape = preferred.width as f64 / preferred.height.max(1) as f64;
    let same_shape = |m: &&Mode| ((m.width as f64 / m.height.max(1) as f64) / shape - 1.0).abs() < 0.03;
    let largest = usable().filter(same_shape).filter(fast).filter(|m| m.height <= h).map(|m| m.height).max()?;
    usable().filter(|m| m.height == largest).filter(same_shape).filter(fast).min_by_key(rate_order)
}

/// A mode as `wlr-randr --mode` takes it. The rate is written a tenth of
/// a millihertz above the mode's, so it gives the mode's millihertz
/// whether the tool rounds or truncates.
fn randr_mode(m: &prmp_display::Mode) -> String {
    let mhz = (m.refresh * 1000.0).round() as u64;
    format!("{}x{}@{}.{:03}1Hz", m.width, m.height, mhz / 1000, mhz % 1000)
}

/// Chromium's zoom level for a zoom in percent (100 % = level 0).
fn zoom_level(percent: u32) -> f64 {
    (percent.max(1) as f64 / 100.0).ln() / 1.2f64.ln()
}

/// One frame of a page: the session it is reached through (the page's or
/// that of a frame in another process) and its id.
#[derive(Debug, Clone, PartialEq)]
struct FrameRef {
    session: String,
    frame: String,
}

/// A running browser: the compositor's process group and the DevTools
/// connection. [`Browser::close`] ends both; so does dropping it (the
/// compositor is killed).
pub struct Browser {
    child: tokio::sync::Mutex<tokio::process::Child>,
    pub cdp: Arc<Cdp>,
    /// Page sessions (target id, session id), the newest (shown) last.
    pages: Mutex<Vec<(String, String)>>,
    /// Sessions of frames in their own processes: (session, its parent).
    frames: Mutex<Vec<(String, String)>>,
    /// Requests seen, for their cookies: request id → (url, frame, headers).
    requests: Mutex<HashMap<String, (String, String, Headers)>>,
    /// The stream manifests the pages loaded, oldest first (each once).
    streams: Mutex<Vec<Seen>>,
    /// The mouse pointer the app moves.
    pointer: Mutex<Pointer>,
    /// prmp's world in the top frame, for drawing the pointer: (page
    /// session, context id).
    top_world: Mutex<Option<(String, i64)>>,
    /// Scrolling still to be given out.
    scrolling: Mutex<ScrollQueue>,
    exited: AtomicBool,
}

/// Scrolling not given out yet, in pixels, and whether frames give it out.
#[derive(Debug, Default)]
struct ScrollQueue {
    dx: f64,
    dy: f64,
    running: bool,
}

/// One frame of smooth scrolling.
const SCROLL_FRAME: Duration = Duration::from_millis(16);

/// What a frame scrolls of `left` pixels: a third, or the rest when only
/// a little is left. Even input comes out at its own pace; a burst (a
/// late network packet) is spread over about 0.1 s.
fn scroll_step(left: f64) -> f64 {
    if left.abs() <= 4.0 { left } else { left * 0.35 }
}

/// A change of the page's zoom (Chromium's own steps, kept per site in the
/// profile): `zoom` of the web pad, `in`, `out`, `reset` or `get`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoomStep {
    /// One step larger.
    In,
    /// One step smaller.
    Out,
    /// Back to the default (`[web] zoom`).
    Reset,
    /// No change: only tell it.
    Get,
}

impl ZoomStep {
    pub fn parse(s: &str) -> Option<ZoomStep> {
        Some(match s {
            "in" => ZoomStep::In,
            "out" => ZoomStep::Out,
            "reset" => ZoomStep::Reset,
            "get" => ZoomStep::Get,
            _ => return None,
        })
    }
}

/// The mouse pointer on the page and the page's size, in CSS pixels (no
/// size: not shown yet).
#[derive(Debug, Default, Clone, Copy)]
struct Pointer {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    /// The left button is held (a drag).
    down: bool,
}

impl Browser {
    /// Wait for the first page, attach to it, and follow new pages and
    /// frames from then on.
    async fn attach_first(&self) -> Result<(), WebError> {
        let mut events = self.cdp.events();
        // Nothing is saved from the web: downloads are refused (the
        // browser's own download bar could not be used either).
        if let Err(e) = self.cdp.call("Browser.setDownloadBehavior", json!({"behavior": "deny"}), None).await {
            tracing::warn!("web: could not refuse downloads: {e}");
        }
        self.cdp.call("Target.setDiscoverTargets", json!({"discover": true}), None).await?;
        loop {
            let targets = self.cdp.call("Target.getTargets", json!({}), None).await?;
            let page = targets["targetInfos"]
                .as_array()
                .and_then(|t| t.iter().find(|t| t["type"] == "page"))
                .and_then(|t| t["targetId"].as_str())
                .map(String::from);
            if let Some(id) = page {
                self.attach_page(&id).await?;
                return Ok(());
            }
            // Wait for one to appear.
            loop {
                match events.recv().await {
                    Ok(e) if e.method == "Target.targetCreated" => break,
                    Ok(e) if e.method == "prmp.closed" => return Err(WebError::Closed),
                    Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(_) => return Err(WebError::Closed),
                }
            }
        }
    }

    async fn attach_page(&self, target: &str) -> Result<(), WebError> {
        let r = self.cdp.call("Target.attachToTarget", json!({"targetId": target, "flatten": true}), None).await?;
        let session = r["sessionId"].as_str().ok_or_else(|| WebError::Protocol("no session".into()))?.to_string();
        self.prepare_session(&session).await;
        self.pages.lock().unwrap().push((target.to_string(), session));
        Ok(())
    }

    /// Frames in other processes attach by themselves; requests are seen
    /// (for a stream to hand over).
    async fn prepare_session(&self, session: &str) {
        let s = Some(session);
        let _ = self
            .cdp
            .call(
                "Target.setAutoAttach",
                json!({"autoAttach": true, "waitForDebuggerOnStart": false, "flatten": true}),
                s,
            )
            .await;
        let _ = self.cdp.call("Network.enable", json!({}), s).await;
        let _ = self.cdp.call("Page.enable", json!({}), s).await;
    }

    /// Follow the browser's events: new pages and frames, streams loaded.
    /// Runs until the browser ends.
    pub async fn follow(self: Arc<Self>) {
        let mut events = self.cdp.events();
        loop {
            let e = match events.recv().await {
                Ok(e) => e,
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            };
            match e.method.as_str() {
                "prmp.closed" => break,
                // A new page (a window the site opens): it is shown, so it
                // is the page from now on.
                "Target.targetCreated" if e.params["targetInfo"]["type"] == "page" => {
                    let id = e.params["targetInfo"]["targetId"].as_str().unwrap_or("").to_string();
                    let known = self.pages.lock().unwrap().iter().any(|(t, _)| *t == id);
                    if !known
                        && !id.is_empty()
                        && let Err(e) = self.attach_page(&id).await
                    {
                        tracing::debug!("web: new page: {e}");
                    }
                }
                "Target.targetDestroyed" => {
                    let id = e.params["targetId"].as_str().unwrap_or("");
                    self.pages.lock().unwrap().retain(|(t, _)| t != id);
                }
                "Target.attachedToTarget" if e.params["targetInfo"]["type"] == "iframe" => {
                    if let (Some(s), Some(parent)) = (e.params["sessionId"].as_str(), e.session.clone()) {
                        self.frames.lock().unwrap().push((s.to_string(), parent));
                        let me = self.clone();
                        let s = s.to_string();
                        tokio::spawn(async move { me.prepare_session(&s).await });
                    }
                }
                "Target.detachedFromTarget" => {
                    if let Some(s) = e.params["sessionId"].as_str() {
                        self.frames.lock().unwrap().retain(|(f, _)| f != s);
                    }
                }
                "Network.requestWillBeSent" => {
                    let url = e.params["request"]["url"].as_str().unwrap_or("");
                    if is_manifest(url) {
                        let id = e.params["requestId"].as_str().unwrap_or("").to_string();
                        let frame = e.params["frameId"].as_str().unwrap_or("").to_string();
                        let headers = header_list(&e.params["request"]["headers"]);
                        self.requests.lock().unwrap().insert(id, (url.to_string(), frame, headers));
                    }
                }
                // The headers as sent, cookies included.
                "Network.requestWillBeSentExtraInfo" => {
                    let id = e.params["requestId"].as_str().unwrap_or("");
                    let extra = header_list(&e.params["headers"]);
                    if let Some((_, _, headers)) = self.requests.lock().unwrap().get_mut(id) {
                        merge_headers(headers, extra);
                    }
                }
                "Network.responseReceived" => {
                    let id = e.params["requestId"].as_str().unwrap_or("");
                    let ok = e.params["response"]["status"].as_u64().is_some_and(|s| (200..300).contains(&s));
                    let found = self.requests.lock().unwrap().remove(id);
                    if let (true, Some((url, frame, headers))) = (ok, found) {
                        let mut s = self.streams.lock().unwrap();
                        // A live playlist is fetched again and again: the
                        // first time counts.
                        if !s.iter().any(|x| x.stream.url == url) {
                            tracing::info!("web: the page loads the stream {}", crate::net::short_url(&url));
                            s.push(Seen { at: Instant::now(), frame, stream: Stream { url, headers } });
                            if s.len() > MAX_STREAMS {
                                s.remove(0);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// The stream of the video that plays now, if the page loaded one:
    /// the one that started last in the main video's frame (see
    /// [`pick_stream`]).
    pub async fn stream(&self) -> Option<Stream> {
        let frame = self.main_frame().await.map(|(f, _)| f.frame);
        pick_stream(&self.streams.lock().unwrap(), frame.as_deref()).cloned()
    }

    /// Whether the page loaded any stream.
    pub fn has_stream(&self) -> bool {
        !self.streams.lock().unwrap().is_empty()
    }

    /// The text field the page's focus is in: "password", "text", or None.
    pub async fn field(&self) -> Option<String> {
        for f in self.all_frames().await {
            if let Ok(Value::String(kind)) = self.eval_in(&f, "field", &Value::Null).await {
                return Some(kind);
            }
        }
        None
    }

    fn page(&self) -> Option<String> {
        self.pages.lock().unwrap().last().map(|(_, s)| s.clone())
    }

    /// The page's frames, each in the session that reaches it: the page's
    /// own (with frames of the same process) and those of frames in their
    /// own processes.
    async fn all_frames(&self) -> Vec<FrameRef> {
        let Some(page) = self.page() else { return Vec::new() };
        let mut sessions = vec![page.clone()];
        {
            // Frame sessions under this page (and under those).
            let frames = self.frames.lock().unwrap();
            let mut i = 0;
            while i < sessions.len() {
                let parent = sessions[i].clone();
                sessions.extend(frames.iter().filter(|(_, p)| *p == parent).map(|(s, _)| s.clone()));
                i += 1;
            }
        }
        let mut out = Vec::new();
        for s in sessions {
            let Ok(tree) = self.cdp.call("Page.getFrameTree", json!({}), Some(&s)).await else { continue };
            let mut stack = vec![&tree["frameTree"]];
            while let Some(node) = stack.pop() {
                if let Some(id) = node["frame"]["id"].as_str() {
                    out.push(FrameRef { session: s.clone(), frame: id.to_string() });
                }
                if let Some(children) = node["childFrames"].as_array() {
                    stack.extend(children.iter());
                }
            }
        }
        // Frames of other processes also appear (empty) in their parent's
        // tree: keep each frame once, from its own session (listed later).
        let mut seen = std::collections::HashSet::new();
        let mut unique: Vec<FrameRef> = out.into_iter().rev().filter(|f| seen.insert(f.frame.clone())).collect();
        unique.reverse();
        unique
    }

    /// Run [`PAGE_JS`] with `cmd` in one frame (in prmp's own world).
    async fn eval_in(&self, f: &FrameRef, cmd: &str, arg: &Value) -> Result<Value, WebError> {
        let world = self
            .cdp
            .call("Page.createIsolatedWorld", json!({"frameId": f.frame, "worldName": "prmp"}), Some(&f.session))
            .await?;
        let ctx = world["executionContextId"].as_i64().ok_or_else(|| WebError::Protocol("no context".into()))?;
        let expr = format!("({PAGE_JS})({}, {})", json!(cmd), arg);
        let r = self
            .cdp
            .call(
                "Runtime.evaluate",
                json!({"expression": expr, "contextId": ctx, "returnByValue": true, "awaitPromise": true, "userGesture": true}),
                Some(&f.session),
            )
            .await?;
        if let Some(ex) = r.get("exceptionDetails") {
            return Err(WebError::Protocol(ex["text"].as_str().unwrap_or("script error").to_string()));
        }
        Ok(r["result"]["value"].clone())
    }

    /// The frame with the page's main video (the one started or touched
    /// last, then playing, then the largest), and its state.
    async fn main_frame(&self) -> Option<(FrameRef, PageState)> {
        let mut best: Option<(FrameRef, PageState)> = None;
        for f in self.all_frames().await {
            let Ok(v) = self.eval_in(&f, "state", &Value::Null).await else { continue };
            let Ok(st) = serde_json::from_value::<PageState>(v) else { continue };
            if !st.media {
                continue;
            }
            let better = match &best {
                None => true,
                Some((_, b)) => (st.recent, st.playing, st.area) > (b.recent, b.playing, b.area),
            };
            if better {
                best = Some((f, st));
            }
        }
        best
    }

    /// The page's title and address, and its main video's state (playing,
    /// paused, full screen: of the whole page).
    pub async fn state(&self) -> Option<PageState> {
        let frames = self.all_frames().await;
        let top = frames.first()?;
        let page: PageState = serde_json::from_value(self.eval_in(top, "state", &Value::Null).await.ok()?).ok()?;
        let main = self.main_frame().await.map(|(_, s)| s).unwrap_or_default();
        let (back, forward) = self.can_go().await;
        Some(PageState {
            title: page.title,
            url: page.url,
            fullscreen: page.fullscreen || main.fullscreen,
            back,
            forward,
            ..main
        })
    }

    /// Play or pause the main video (`cmd`: toggle, play, pause).
    pub async fn media(&self, cmd: &str) -> Result<bool, WebError> {
        let Some((f, _)) = self.main_frame().await else { return Ok(false) };
        Ok(self.eval_in(&f, cmd, &Value::Null).await?.as_bool().unwrap_or(false))
    }

    /// The volume of every video and audio of the page (0–1).
    pub async fn volume(&self, volume: f64, muted: bool) {
        let arg = json!({"volume": volume.clamp(0.0, 1.0), "muted": muted});
        for f in self.all_frames().await {
            let _ = self.eval_in(&f, "volume", &arg).await;
        }
    }

    /// Show the main video full screen, as `how` says. What was done:
    /// "button", "video", "frame", "key", "clicked", "already" or "none".
    pub async fn fullscreen(&self, how: &Fullscreen) -> Result<String, WebError> {
        let main = self.main_frame().await;
        let frames = self.all_frames().await;
        let Some(top) = frames.first().cloned() else { return Err(WebError::Closed) };
        let r = match how {
            Fullscreen::Off => "none".to_string(),
            Fullscreen::Key(k) => {
                self.key(k).await?;
                "key".to_string()
            }
            Fullscreen::Click(sel) => {
                let mut done = "none".to_string();
                for f in &frames {
                    if !self.activate(f, Some(sel)).await {
                        continue;
                    }
                    let v = self.eval_in(f, "fullscreen", &json!({"mode": "click", "selector": sel})).await?;
                    if v != "none" {
                        done = v.as_str().unwrap_or("clicked").to_string();
                        break;
                    }
                }
                done
            }
            Fullscreen::Auto | Fullscreen::Video => {
                let mode = if *how == Fullscreen::Auto { "auto" } else { "video" };
                match &main {
                    Some((f, _)) => {
                        self.activate(f, None).await;
                        let v = self.eval_in(f, "fullscreen", &json!({"mode": mode})).await?;
                        let v = v.as_str().unwrap_or("none").to_string();
                        // A video in a frame that may not go full screen
                        // itself: its frame does, from the page.
                        if f.frame != top.frame && v == "video" {
                            tokio::time::sleep(Duration::from_millis(500)).await;
                            if !self.is_fullscreen(&top).await {
                                return Ok(self
                                    .eval_in(&top, "frame_fullscreen", &Value::Null)
                                    .await?
                                    .as_str()
                                    .unwrap_or("none")
                                    .to_string());
                            }
                        }
                        v
                    }
                    None => self
                        .eval_in(&top, "frame_fullscreen", &Value::Null)
                        .await?
                        .as_str()
                        .unwrap_or("none")
                        .to_string(),
                }
            }
        };
        Ok(r)
    }

    /// Give frame `f` a user activation, as full screen needs one: a real
    /// (middle button) click on its main video, or on `selector`. Middle,
    /// as players take a left click to pause and a right one opens a menu.
    /// False if there is nothing there to click.
    async fn activate(&self, f: &FrameRef, selector: Option<&str>) -> bool {
        let Ok(at) = self.eval_in(f, "rect", &json!({"selector": selector})).await else { return false };
        let (Some(x), Some(y)) = (at["x"].as_f64(), at["y"].as_f64()) else { return false };
        let Some(page) = self.page() else { return false };
        let (dx, dy) = self.frame_offset(f).await;
        for t in ["mouseMoved", "mousePressed", "mouseReleased"] {
            let mut p = json!({"type": t, "x": x + dx, "y": y + dy});
            if t != "mouseMoved" {
                p["button"] = json!("middle");
                p["clickCount"] = json!(1);
            }
            if self.cdp.call("Input.dispatchMouseEvent", p, Some(&page)).await.is_err() {
                return false;
            }
        }
        true
    }

    /// Where frame `f`'s viewport starts on the page (CSS pixels).
    async fn frame_offset(&self, f: &FrameRef) -> (f64, f64) {
        let mut off = (0.0, 0.0);
        let mut cur = f.clone();
        for _ in 0..8 {
            // The root frame of a session: its owner is in the parent
            // session (a frame of another process), or it is the page.
            let root = self
                .cdp
                .call("Page.getFrameTree", json!({}), Some(&cur.session))
                .await
                .ok()
                .and_then(|t| t["frameTree"]["frame"]["id"].as_str().map(str::to_string));
            let owner_session = if root.as_deref() == Some(cur.frame.as_str()) {
                let parent =
                    self.frames.lock().unwrap().iter().find(|(s, _)| *s == cur.session).map(|(_, p)| p.clone());
                match parent {
                    Some(p) => p,
                    None => return off,
                }
            } else {
                cur.session.clone()
            };
            let Ok(owner) =
                self.cdp.call("DOM.getFrameOwner", json!({"frameId": cur.frame}), Some(&owner_session)).await
            else {
                return off;
            };
            let Ok(model) = self
                .cdp
                .call("DOM.getBoxModel", json!({"backendNodeId": owner["backendNodeId"]}), Some(&owner_session))
                .await
            else {
                return off;
            };
            let q = &model["model"]["content"];
            off.0 += q[0].as_f64().unwrap_or(0.0);
            off.1 += q[1].as_f64().unwrap_or(0.0);
            if owner_session == cur.session {
                // Box models are of the session's root viewport.
                let r = root.unwrap_or_default();
                if r == cur.frame {
                    return off;
                }
                cur = FrameRef { session: cur.session.clone(), frame: r };
            } else {
                let tree = self.cdp.call("Page.getFrameTree", json!({}), Some(&owner_session)).await;
                let Some(r) = tree.ok().and_then(|t| t["frameTree"]["frame"]["id"].as_str().map(str::to_string)) else {
                    return off;
                };
                cur = FrameRef { session: owner_session, frame: r };
            }
        }
        off
    }

    async fn is_fullscreen(&self, top: &FrameRef) -> bool {
        self.eval_in(top, "state", &Value::Null).await.is_ok_and(|v| v["fullscreen"] == true)
    }

    pub async fn exit_fullscreen(&self) {
        for f in self.all_frames().await {
            let _ = self.eval_in(&f, "exit_fullscreen", &Value::Null).await;
        }
    }

    /// The page's top frame.
    async fn top_frame(&self) -> Result<FrameRef, WebError> {
        let page = self.page().ok_or(WebError::Closed)?;
        let tree = self.cdp.call("Page.getFrameTree", json!({}), Some(&page)).await?;
        let frame = tree["frameTree"]["frame"]["id"].as_str().ok_or_else(|| WebError::Protocol("no frame".into()))?;
        Ok(FrameRef { session: page, frame: frame.to_string() })
    }

    /// Move the mouse pointer by (`dx`, `dy`), both in widths of the page
    /// (so the same on any screen), and show it there. The pointer stays
    /// on the page; a move of (0, 0) only shows it.
    pub async fn pointer_move(&self, dx: f64, dy: f64) -> Result<(), WebError> {
        let page = self.page().ok_or(WebError::Closed)?;
        let (x, y, down) = {
            let mut p = self.pointer.lock().unwrap();
            if p.w <= 0.0 {
                // Not drawn yet: start in the middle (of a 1920 page until
                // the page tells its size).
                *p = Pointer { x: 960.0, y: 540.0, w: 1920.0, h: 1080.0, down: false };
            }
            p.x = (p.x + dx * p.w).clamp(0.0, (p.w - 1.0).max(0.0));
            p.y = (p.y + dy * p.w).clamp(0.0, (p.h - 1.0).max(0.0));
            (p.x, p.y, p.down)
        };
        // The move (a menu opens under the pointer) and the pointer drawn
        // there, at the same time.
        let mut ev = json!({"type": "mouseMoved", "x": x, "y": y});
        if down {
            ev["button"] = json!("left");
            ev["buttons"] = json!(1);
        }
        let at = json!({"x": x, "y": y});
        let (moved, drawn) =
            tokio::join!(self.cdp.call("Input.dispatchMouseEvent", ev, Some(&page)), self.draw_pointer(&at));
        moved?;
        let v = drawn?;
        if let (Some(w), Some(h)) = (v["w"].as_f64(), v["h"].as_f64()) {
            let mut p = self.pointer.lock().unwrap();
            if (w, h) != (p.w, p.h) && w > 0.0 && h > 0.0 {
                // The page's size changed (zoomed): the same place on the
                // screen, in the new page pixels.
                let (sx, sy) = if p.w > 0.0 && p.h > 0.0 { (w / p.w, h / p.h) } else { (1.0, 1.0) };
                p.w = w;
                p.h = h;
                p.x = (p.x * sx).clamp(0.0, w - 1.0);
                p.y = (p.y * sy).clamp(0.0, h - 1.0);
            }
        }
        Ok(())
    }

    /// Draw (or hide) the pointer. Answers the page's size.
    async fn draw_pointer(&self, arg: &Value) -> Result<Value, WebError> {
        self.draw("cursor", arg).await
    }

    /// A message over the page for `ms`: a heading, a text, and a level
    /// for a bar (the volume after a change, 0.8.33).
    pub async fn show_message(&self, kicker: &str, text: &str, level: Option<u8>, ms: u64) {
        let arg = json!({"kicker": kicker, "text": text, "level": level, "ms": ms});
        if let Err(e) = self.draw("message", &arg).await {
            tracing::debug!("web: showing a message: {e}");
        }
    }

    /// Draw over the page: [`PAGE_JS`]'s `cursor` or `message` in the top
    /// frame, through the function the script keeps there (not the whole
    /// script each time) and in a world kept while it lasts.
    async fn draw(&self, cmd: &str, arg: &Value) -> Result<Value, WebError> {
        let page = self.page().ok_or(WebError::Closed)?;
        for _ in 0..2 {
            let cached = self.top_world.lock().unwrap().clone().filter(|(s, _)| *s == page);
            let ctx = match cached {
                Some((_, ctx)) => ctx,
                None => {
                    let top = self.top_frame().await?;
                    let world = self
                        .cdp
                        .call(
                            "Page.createIsolatedWorld",
                            json!({"frameId": top.frame, "worldName": "prmp"}),
                            Some(&page),
                        )
                        .await?;
                    let ctx =
                        world["executionContextId"].as_i64().ok_or_else(|| WebError::Protocol("no context".into()))?;
                    *self.top_world.lock().unwrap() = Some((page.clone(), ctx));
                    ctx
                }
            };
            let quick = format!("window.__prmp && window.__prmp.run ? window.__prmp.run('{cmd}', {arg}) : 'load'");
            let mut r = self
                .cdp
                .call(
                    "Runtime.evaluate",
                    json!({"expression": quick, "contextId": ctx, "returnByValue": true}),
                    Some(&page),
                )
                .await;
            if r.as_ref().is_ok_and(|v| v["result"]["value"] == "load") {
                // A new document has no function yet: the whole script, once.
                let expr = format!("({PAGE_JS})('{cmd}', {arg})");
                r = self
                    .cdp
                    .call(
                        "Runtime.evaluate",
                        json!({"expression": expr, "contextId": ctx, "returnByValue": true}),
                        Some(&page),
                    )
                    .await;
            }
            match r {
                Ok(v) if v.get("exceptionDetails").is_none() => return Ok(v["result"]["value"].clone()),
                Ok(v) => {
                    return Err(WebError::Protocol(
                        v["exceptionDetails"]["text"].as_str().unwrap_or("script error").into(),
                    ));
                }
                // The world went with its document (the page moved on):
                // a new one, once.
                Err(WebError::Protocol(_)) => *self.top_world.lock().unwrap() = None,
                Err(e) => return Err(e),
            }
        }
        Err(WebError::Protocol("no world to draw in".into()))
    }

    /// Press (`down`) or release the left button where the pointer is: a
    /// press, moves and a release drag (a slider, a seek bar).
    pub async fn pointer_button(&self, down: bool) -> Result<(), WebError> {
        let top = self.top_frame().await?;
        let (x, y) = {
            let mut p = self.pointer.lock().unwrap();
            p.down = down;
            (p.x, p.y)
        };
        let t = if down { "mousePressed" } else { "mouseReleased" };
        self.cdp
            .call(
                "Input.dispatchMouseEvent",
                json!({"type": t, "x": x, "y": y, "button": "left", "buttons": if down { 1 } else { 0 }, "clickCount": 1}),
                Some(&top.session),
            )
            .await
            .map(|_| ())
    }

    /// A left click where the pointer is.
    pub async fn click(&self) -> Result<(), WebError> {
        self.pointer_button(true).await?;
        self.pointer_button(false).await
    }

    /// Scroll by (`dx`, `dy`) pixels (right and down are positive) where
    /// the pointer is: the list or frame under it scrolls. Given out over
    /// the next frames (a wheel event per frame, a part of what is left
    /// each), as the page applies each event at once: large steps would
    /// jump, uneven ones stutter.
    pub fn scroll(self: &Arc<Self>, dx: f64, dy: f64) {
        let start = {
            let mut q = self.scrolling.lock().unwrap();
            q.dx += dx;
            q.dy += dy;
            !std::mem::replace(&mut q.running, true)
        };
        if start {
            let b = self.clone();
            tokio::spawn(async move { b.scroll_frames().await });
        }
    }

    async fn scroll_frames(&self) {
        let mut frame = tokio::time::interval(SCROLL_FRAME);
        frame.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            frame.tick().await;
            let step = {
                let mut q = self.scrolling.lock().unwrap();
                let (sx, sy) = (scroll_step(q.dx), scroll_step(q.dy));
                if (sx, sy) == (0.0, 0.0) {
                    *q = ScrollQueue::default();
                    return;
                }
                q.dx -= sx;
                q.dy -= sy;
                (sx, sy)
            };
            let (x, y) = {
                let p = self.pointer.lock().unwrap();
                if p.w > 0.0 { (p.x, p.y) } else { (960.0, 540.0) }
            };
            let sent = match self.page() {
                Some(page) => self
                    .cdp
                    .call(
                        "Input.dispatchMouseEvent",
                        json!({"type": "mouseWheel", "x": x, "y": y, "deltaX": step.0, "deltaY": step.1}),
                        Some(&page),
                    )
                    .await
                    .is_ok(),
                None => false,
            };
            if !sent {
                *self.scrolling.lock().unwrap() = ScrollQueue::default();
                return;
            }
        }
    }

    /// Hide the pointer (the page is being watched).
    pub async fn hide_pointer(&self) {
        let _ = self.draw_pointer(&json!({"hide": true})).await;
    }

    /// Type `text` where the focus is.
    pub async fn text(&self, text: &str) -> Result<(), WebError> {
        let page = self.page().ok_or(WebError::Closed)?;
        self.cdp.call("Input.insertText", json!({"text": text}), Some(&page)).await.map(|_| ())
    }

    /// Press a key: a name as in [`key_info`] ("Enter", "ArrowUp", …) or a
    /// single character.
    pub async fn key(&self, name: &str) -> Result<(), WebError> {
        let page = self.page().ok_or(WebError::Closed)?;
        let (key, code, vk, text) =
            key_info(name).ok_or_else(|| WebError::Invalid(format!("unknown key \"{name}\"")))?;
        let mut down = json!({"type": if text.is_empty() { "rawKeyDown" } else { "keyDown" }, "key": key, "code": code, "windowsVirtualKeyCode": vk});
        if !text.is_empty() {
            down["text"] = json!(text);
        }
        self.cdp.call("Input.dispatchKeyEvent", down, Some(&page)).await?;
        self.cdp
            .call(
                "Input.dispatchKeyEvent",
                json!({"type": "keyUp", "key": key, "code": code, "windowsVirtualKeyCode": vk}),
                Some(&page),
            )
            .await
            .map(|_| ())
    }

    /// Zoom the page (Chromium's own zoom, remembered for its site:
    /// Ctrl+plus, Ctrl+minus, Ctrl+0 back to the default) and answer the
    /// zoom in percent. The pointer stays where it is on the screen.
    pub async fn zoom(&self, step: ZoomStep) -> Result<u32, WebError> {
        let page = self.page().ok_or(WebError::Closed)?;
        let ratio = || async {
            let v = self
                .cdp
                .call("Runtime.evaluate", json!({"expression": "devicePixelRatio", "returnByValue": true}), Some(&page))
                .await?;
            v["result"]["value"].as_f64().ok_or_else(|| WebError::Protocol("no zoom".into()))
        };
        let before = ratio().await?;
        let key = match step {
            ZoomStep::In => Some(("=", "Equal", 187)),
            ZoomStep::Out => Some(("-", "Minus", 189)),
            ZoomStep::Reset => Some(("0", "Digit0", 48)),
            ZoomStep::Get => None,
        };
        let mut now = before;
        if let Some((key, code, vk)) = key {
            // The browser (not the page) acts on these keys: it needs the
            // native key code as well.
            for t in ["rawKeyDown", "keyUp"] {
                let ev = json!({"type": t, "modifiers": 2, "key": key, "code": code,
                    "windowsVirtualKeyCode": vk, "nativeVirtualKeyCode": vk});
                self.cdp.call("Input.dispatchKeyEvent", ev, Some(&page)).await?;
            }
            // The page takes its new size a little later.
            for _ in 0..12 {
                tokio::time::sleep(Duration::from_millis(50)).await;
                now = ratio().await?;
                if now != before {
                    break;
                }
            }
            if now != before {
                // Page pixels shrink as the zoom grows: the pointer at the
                // same place on the screen.
                {
                    let mut p = self.pointer.lock().unwrap();
                    if p.w > 0.0 {
                        let k = before / now;
                        (p.x, p.y, p.w, p.h) = (p.x * k, p.y * k, p.w * k, p.h * k);
                    }
                }
                let _ = self.pointer_move(0.0, 0.0).await;
            }
        }
        Ok((now * 100.0).round() as u32)
    }

    pub async fn navigate(&self, url: &str) -> Result<(), WebError> {
        let page = self.page().ok_or(WebError::Closed)?;
        self.cdp.call("Page.navigate", json!({"url": url}), Some(&page)).await.map(|_| ())
    }

    /// The page's history: its entries (id, address) and the current one.
    async fn history(&self, session: &str) -> Result<(Vec<(i64, String)>, usize), WebError> {
        let h = self.cdp.call("Page.getNavigationHistory", json!({}), Some(session)).await?;
        let entries = h["entries"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|e| (e["id"].as_i64().unwrap_or(-1), e["url"].as_str().unwrap_or("").to_string()))
                    .collect()
            })
            .unwrap_or_default();
        Ok((entries, h["currentIndex"].as_u64().unwrap_or(0) as usize))
    }

    /// Whether back and forward lead anywhere (see [`Browser::back`]).
    pub async fn can_go(&self) -> (bool, bool) {
        let (pages, page) = {
            let p = self.pages.lock().unwrap();
            (p.len(), p.last().map(|(_, s)| s.clone()))
        };
        let Some(session) = page else { return (false, false) };
        let Ok((entries, i)) = self.history(&session).await else { return (pages > 1, false) };
        (history_target(&entries, i, -1).is_some() || pages > 1, history_target(&entries, i, 1).is_some())
    }

    /// Back in the page's history, never to the empty start page; with
    /// no earlier page, a window the site opened is closed.
    pub async fn back(&self) -> Result<(), WebError> {
        let (pages, page) = {
            let p = self.pages.lock().unwrap();
            (p.len(), p.last().cloned())
        };
        let Some((target, session)) = page else { return Err(WebError::Closed) };
        let (entries, i) = self.history(&session).await?;
        if let Some(id) = history_target(&entries, i, -1) {
            self.cdp.call("Page.navigateToHistoryEntry", json!({"entryId": id}), Some(&session)).await?;
        } else if pages > 1 {
            self.cdp.call("Target.closeTarget", json!({"targetId": target}), None).await?;
        }
        Ok(())
    }

    /// Forward in the page's history (after back).
    pub async fn forward(&self) -> Result<(), WebError> {
        let session = self.page().ok_or(WebError::Closed)?;
        let (entries, i) = self.history(&session).await?;
        if let Some(id) = history_target(&entries, i, 1) {
            self.cdp.call("Page.navigateToHistoryEntry", json!({"entryId": id}), Some(&session)).await?;
        }
        Ok(())
    }

    pub async fn reload(&self) -> Result<(), WebError> {
        let page = self.page().ok_or(WebError::Closed)?;
        self.cdp.call("Page.reload", json!({}), Some(&page)).await.map(|_| ())
    }

    /// The browser (or the compositor) has ended.
    pub async fn wait(&self) {
        let mut c = self.child.lock().await;
        let _ = c.wait().await;
        self.exited.store(true, Ordering::SeqCst);
    }

    pub fn has_exited(&self) -> bool {
        self.exited.load(Ordering::SeqCst) || self.cdp.closed()
    }

    /// Close the browser (it keeps the profile) and the compositor.
    pub async fn close(&self) {
        let _ = tokio::time::timeout(Duration::from_secs(2), self.cdp.call("Browser.close", json!({}), None)).await;
        let mut c = self.child.lock().await;
        if tokio::time::timeout(CLOSE_TIMEOUT, c.wait()).await.is_err() {
            if let Some(pid) = c.id() {
                // The compositor's process group: it and the browser.
                // SAFETY: a plain system call.
                unsafe {
                    libc::killpg(pid as i32, libc::SIGTERM);
                }
            }
            if tokio::time::timeout(Duration::from_secs(2), c.wait()).await.is_err() {
                let _ = c.kill().await;
            }
        }
        self.exited.store(true, Ordering::SeqCst);
    }
}

/// HTTP headers, name and value, in order.
type Headers = Vec<(String, String)>;

fn header_list(v: &Value) -> Headers {
    v.as_object()
        .map(|o| o.iter().filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string()))).collect())
        .unwrap_or_default()
}

/// `extra` replaces headers of the same name (case ignored).
fn merge_headers(headers: &mut Vec<(String, String)>, extra: Vec<(String, String)>) {
    for (k, v) in extra {
        headers.retain(|(h, _)| !h.eq_ignore_ascii_case(&k));
        headers.push((k, v));
    }
}

/// Headers mpv sends itself or that do not apply to it.
const SKIPPED_HEADERS: &[&str] = &[
    "host",
    "connection",
    "content-length",
    "accept-encoding",
    "range",
    "origin",
    "sec-fetch-dest",
    "sec-fetch-mode",
    "sec-fetch-site",
    "sec-ch-ua",
    "sec-ch-ua-mobile",
    "sec-ch-ua-platform",
    "if-none-match",
    "if-modified-since",
];

/// mpv options to fetch `s` as the page did: its cookies, referrer,
/// browser name and other headers. They are given in files in `dir` that
/// only prmpd's user may read (a command line is visible to every local
/// user): the headers in `stream.conf` (for `--include`), the cookies in
/// `cookies.txt` (Netscape format, for `--cookies-file`) for the stream's
/// host only, so mpv sends them to no other host the stream's parts come
/// from. Files a stream does not need are removed.
pub fn mpv_stream_args(s: &Stream, dir: &Path) -> std::io::Result<Vec<String>> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    // ffmpeg (which fetches for mpv) matches a cookie's domain against the
    // host, with the port if the address names one.
    let host = s
        .url
        .split_once("://")
        .map(|(_, rest)| rest.split(['/', '?', '#', '\\']).next().unwrap_or(""))
        .map(|a| a.rsplit('@').next().unwrap_or(a).to_ascii_lowercase())
        .filter(|h| !h.is_empty() && !h.contains(['\t', '\n']));
    let mut conf = String::new();
    let mut cookies = String::new();
    // mpv's config files take a value of any text as %length%text.
    let mut set = |option: &str, v: &str| conf.push_str(&format!("{option}=%{}%{v}\n", v.len()));
    for (k, v) in &s.headers {
        let lower = k.to_ascii_lowercase();
        if k.starts_with(':') || SKIPPED_HEADERS.contains(&lower.as_str()) || v.contains(['\r', '\n']) {
            continue;
        }
        match lower.as_str() {
            "user-agent" => set("user-agent", v),
            "referer" => set("referrer", v),
            "cookie" => {
                let Some(host) = &host else { continue };
                for pair in v.split(';') {
                    let Some((name, value)) = pair.trim().split_once('=') else { continue };
                    if name.is_empty() || name.contains(['\t', ' ']) || value.contains('\t') {
                        continue;
                    }
                    // Domain, its subdomains too, path, secure only, expiry
                    // (none), name, value.
                    cookies.push_str(&format!("{host}\tFALSE\t/\tFALSE\t0\t{name}\t{value}\n"));
                }
            }
            _ => set("http-header-fields-append", &format!("{k}: {v}")),
        }
    }
    let mut args = Vec::new();
    for (name, text) in [("stream.conf", &conf), ("cookies.txt", &cookies)] {
        let path = dir.join(name);
        if text.is_empty() {
            let _ = std::fs::remove_file(&path);
            continue;
        }
        std::fs::create_dir_all(dir)?;
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&path)?;
        f.write_all(text.as_bytes())?;
        if name == "stream.conf" {
            args.push(format!("--include={}", path.display()));
        } else {
            args.push("--cookies=yes".into());
            args.push(format!("--cookies-file={}", path.display()));
        }
    }
    Ok(args)
}

/// The variants of a stream (what its manifest lists), before mpv opens
/// it: so the variant played, the display mode and the picture settings
/// fit as for a film. The manifest is fetched with the page's headers (its
/// cookies); blocking, at most [`MANIFEST_TIMEOUT`]. Empty: not known (mpv
/// then plays the best in the display mode as it is).
pub fn stream_variants(s: &Stream) -> Vec<StreamVariant> {
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(MANIFEST_TIMEOUT))
        .http_status_as_error(true)
        .build()
        .new_agent();
    let mut req = agent.get(&s.url);
    for (k, v) in &s.headers {
        let lower = k.to_ascii_lowercase();
        if k.starts_with(':') || SKIPPED_HEADERS.contains(&lower.as_str()) || v.contains(['\r', '\n']) {
            continue;
        }
        req = req.header(k.as_str(), v.as_str());
    }
    let text = match req.call() {
        Ok(r) => r.into_body().with_config().limit(MANIFEST_MAX).read_to_string(),
        Err(e) => Err(e),
    };
    match text {
        Ok(t) => {
            let variants = manifest_variants(&t);
            if variants.is_empty() {
                tracing::info!("web: the stream's manifest does not say what it shows");
            }
            variants
        }
        Err(e) => {
            tracing::info!("web: the stream's manifest could not be read: {e}");
            Vec::new()
        }
    }
}

/// One picture a stream offers, and its bandwidth (bits/s).
#[derive(Debug, Clone, PartialEq)]
pub struct StreamVariant {
    pub source: crate::video::picture::Source,
    pub bandwidth: u64,
}

/// Of `variants`, the one to play: the highest bandwidth among those
/// `allowed` (mpv's choice too with `--hls-bitrate` set to it), else the
/// smallest picture. `true` with it: a better one was left out.
pub fn pick_variant(
    variants: &[StreamVariant],
    allowed: impl Fn(&crate::video::picture::Source) -> bool,
) -> Option<(StreamVariant, bool)> {
    let area = |v: &StreamVariant| v.source.width as u64 * v.source.height as u64;
    let best = variants.iter().max_by_key(|v| (v.bandwidth, area(v)))?;
    let chosen = variants
        .iter()
        .filter(|v| allowed(&v.source))
        .max_by_key(|v| (v.bandwidth, area(v)))
        .or_else(|| variants.iter().min_by_key(|v| (area(v), v.bandwidth)))?;
    Some((chosen.clone(), chosen != best))
}

/// How long the manifest may take (the hand-over waits for it).
pub const MANIFEST_TIMEOUT: Duration = Duration::from_secs(4);

/// Largest manifest read.
const MANIFEST_MAX: u64 = 2_000_000;

/// The pictures an HLS master playlist or a DASH manifest offers: their
/// size, frame rate, codec, range (PQ, HLG: HDR) and bandwidth. None for a
/// media playlist (no variants); variants without a size are left out.
pub fn manifest_variants(text: &str) -> Vec<StreamVariant> {
    let variants = if text.trim_start().starts_with("#EXTM3U") { hls_variants(text) } else { dash_variants(text) };
    variants
        .into_iter()
        .filter(|v| v.width > 0 && v.height > 0)
        .map(|v| {
            let codec = v.codecs.split(',').map(str::trim).find_map(video_codec);
            let hdr = match v.range.as_deref() {
                Some("PQ" | "HLG") => Some(true),
                Some("SDR") => Some(false),
                // H.264 streams are SDR in practice; others are not known yet.
                _ if codec == Some("h264") => Some(false),
                _ => None,
            };
            let source = crate::video::picture::Source {
                width: v.width,
                height: v.height,
                fps: v.fps,
                interlaced: false,
                codec: codec.map(str::to_string),
                hdr,
                hlg: v.range.as_deref() == Some("HLG"),
            };
            StreamVariant { source, bandwidth: v.bandwidth }
        })
        .collect()
}

/// The picture mpv plays by itself (the highest bandwidth, as
/// `--hls-bitrate=max`; for DASH the same).
#[cfg(test)]
fn manifest_source(text: &str) -> Option<crate::video::picture::Source> {
    pick_variant(&manifest_variants(text), |_| true).map(|(v, _)| v.source)
}

/// One variant of a stream, as its manifest lists it.
#[derive(Debug, Default)]
struct Variant {
    bandwidth: u64,
    width: u32,
    height: u32,
    fps: Option<f64>,
    codecs: String,
    range: Option<String>,
}

/// mpv's name of the video codec in an RFC 6381 codec string ("avc1.640028"
/// → "h264"); None for audio codecs.
fn video_codec(c: &str) -> Option<&'static str> {
    let tag = c.split('.').next().unwrap_or(c).to_ascii_lowercase();
    Some(match tag.as_str() {
        "avc1" | "avc3" => "h264",
        "hvc1" | "hev1" | "dvh1" | "dvhe" => "hevc",
        "av01" => "av1",
        "vp09" | "vp9" => "vp9",
        "vp8" => "vp8",
        "mp4v" => "mpeg4",
        _ => return None,
    })
}

/// A frame rate: "50", "29.970", "30000/1001".
fn frame_rate(v: &str) -> Option<f64> {
    let f = match v.split_once('/') {
        Some((a, b)) => a.trim().parse::<f64>().ok()? / b.trim().parse::<f64>().ok().filter(|d| *d > 0.0)?,
        None => v.trim().parse().ok()?,
    };
    (f > 0.0 && f.is_finite()).then_some(f)
}

/// The variants of an HLS master playlist (`#EXT-X-STREAM-INF`).
fn hls_variants(text: &str) -> Vec<Variant> {
    let mut out = Vec::new();
    for line in text.lines() {
        let Some(attrs) = line.trim().strip_prefix("#EXT-X-STREAM-INF:") else { continue };
        let mut v = Variant::default();
        for (k, val) in hls_attributes(attrs) {
            match k.as_str() {
                "BANDWIDTH" => v.bandwidth = val.parse().unwrap_or(0),
                "RESOLUTION" => {
                    if let Some((w, h)) = val.split_once(['x', 'X']) {
                        v.width = w.trim().parse().unwrap_or(0);
                        v.height = h.trim().parse().unwrap_or(0);
                    }
                }
                "FRAME-RATE" => v.fps = frame_rate(&val),
                "CODECS" => v.codecs = val,
                "VIDEO-RANGE" => v.range = Some(val.to_ascii_uppercase()),
                _ => {}
            }
        }
        out.push(v);
    }
    out
}

/// `KEY=value,KEY="quoted, value"` → pairs (quotes removed).
fn hls_attributes(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = s;
    while !rest.is_empty() {
        let Some((key, after)) = rest.split_once('=') else { break };
        let (val, next) = if let Some(q) = after.strip_prefix('"') {
            match q.split_once('"') {
                Some((v, n)) => (v, n.strip_prefix(',').unwrap_or(n)),
                None => (q, ""),
            }
        } else {
            match after.split_once(',') {
                Some((v, n)) => (v, n),
                None => (after, ""),
            }
        };
        out.push((key.trim().to_ascii_uppercase(), val.trim().to_string()));
        rest = next;
    }
    out
}

/// The video representations of a DASH manifest (attributes of an
/// `AdaptationSet` apply to its representations unless they give their own).
fn dash_variants(text: &str) -> Vec<Variant> {
    let mut out = Vec::new();
    let mut set: Vec<(String, String)> = Vec::new();
    let mut at = 0;
    while let Some(i) = text[at..].find('<') {
        let start = at + i + 1;
        let Some(end) = text[start..].find('>').map(|e| start + e) else { break };
        let tag = &text[start..end];
        at = end + 1;
        let name: String = tag.chars().take_while(|c| !c.is_whitespace() && *c != '/').collect();
        let local = name.rsplit(':').next().unwrap_or(&name);
        match local {
            "AdaptationSet" => set = xml_attributes(tag),
            "Representation" => {
                let own = xml_attributes(tag);
                let get = |k: &str| {
                    own.iter().chain(set.iter()).find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str())
                };
                let video = get("mimeType").is_some_and(|m| m.starts_with("video"))
                    || get("contentType") == Some("video")
                    || get("width").is_some();
                if !video {
                    continue;
                }
                out.push(Variant {
                    bandwidth: get("bandwidth").and_then(|b| b.parse().ok()).unwrap_or(0),
                    width: get("width").and_then(|w| w.parse().ok()).unwrap_or(0),
                    height: get("height").and_then(|h| h.parse().ok()).unwrap_or(0),
                    fps: get("frameRate").and_then(frame_rate),
                    codecs: get("codecs").unwrap_or_default().to_string(),
                    range: None,
                });
            }
            _ => {}
        }
    }
    out
}

/// `name="value"` pairs of an XML tag.
fn xml_attributes(tag: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = tag;
    while let Some(eq) = rest.find('=') {
        let name = rest[..eq].split_whitespace().last().unwrap_or("").to_string();
        let after = rest[eq + 1..].trim_start();
        let Some(quote) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else { break };
        let Some(close) = after[1..].find(quote) else { break };
        out.push((name, after[1..1 + close].to_string()));
        rest = &after[close + 2..];
    }
    out
}

/// A key's DevTools description: key, code, Windows key code and the text
/// it types.
pub fn key_info(name: &str) -> Option<(String, String, i64, String)> {
    let k =
        |key: &str, code: &str, vk: i64, text: &str| Some((key.to_string(), code.to_string(), vk, text.to_string()));
    match name {
        "Enter" => k("Enter", "Enter", 13, "\r"),
        "Backspace" => k("Backspace", "Backspace", 8, ""),
        "Tab" => k("Tab", "Tab", 9, ""),
        "Escape" => k("Escape", "Escape", 27, ""),
        "Space" | " " => k(" ", "Space", 32, " "),
        "ArrowUp" => k("ArrowUp", "ArrowUp", 38, ""),
        "ArrowDown" => k("ArrowDown", "ArrowDown", 40, ""),
        "ArrowLeft" => k("ArrowLeft", "ArrowLeft", 37, ""),
        "ArrowRight" => k("ArrowRight", "ArrowRight", 39, ""),
        "PageUp" => k("PageUp", "PageUp", 33, ""),
        "PageDown" => k("PageDown", "PageDown", 34, ""),
        "Home" => k("Home", "Home", 36, ""),
        "End" => k("End", "End", 35, ""),
        _ => {
            let mut chars = name.chars();
            let c = chars.next()?;
            if chars.next().is_some() || c.is_control() {
                return None;
            }
            let (code, vk) = if c.is_ascii_alphabetic() {
                (format!("Key{}", c.to_ascii_uppercase()), c.to_ascii_uppercase() as i64)
            } else if c.is_ascii_digit() {
                (format!("Digit{c}"), c as i64)
            } else {
                (String::new(), 0)
            };
            Some((c.to_string(), code, vk, c.to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What draws over the page answers before the media commands: a name
    /// used by both would take the other's work (0.8.33 to 0.8.56, the
    /// player's own volume did nothing on web pages).
    #[test]
    fn page_commands_have_names_of_their_own() {
        let names = |before: &str| -> Vec<&str> {
            PAGE_JS.split(before).skip(1).filter_map(|r| r.split('\'').next()).collect()
        };
        let (draw, media) = (names("cmd === '"), names("case '"));
        assert!(draw.contains(&"message") && draw.contains(&"cursor") && media.contains(&"volume"));
        let twice: Vec<_> = draw.iter().filter(|n| media.contains(n)).collect();
        assert!(twice.is_empty(), "{twice:?}");
    }

    #[test]
    fn why_the_browser_ended() {
        let log = "a\n\n00:00:00.000 [ERROR] [libseat] [libseat.c:83] No backend was able to open a seat\n\
            00:00:00.001 [ERROR] [backend/session/session.c:248] Unable to create the libseat session\n\
            Unable to create the wlroots backend\n";
        assert_eq!(
            last_lines(log),
            "00:00:00.000 [ERROR] [libseat] [libseat.c:83] No backend was able to open a seat | \
             00:00:00.001 [ERROR] [backend/session/session.c:248] Unable to create the libseat session | \
             Unable to create the wlroots backend"
        );
        assert_eq!(last_lines(""), "no messages");
        assert!(last_lines(&"x".repeat(1000)).starts_with('…'));
    }

    #[test]
    fn history_skips_the_start_page() {
        let h: Vec<(i64, String)> = [(1, "about:blank"), (2, "https://a.example/"), (3, "https://a.example/b")]
            .into_iter()
            .map(|(i, u)| (i, u.to_string()))
            .collect();
        assert_eq!(history_target(&h, 2, -1), Some(2));
        assert_eq!(history_target(&h, 1, -1), None, "not back to the empty page");
        assert_eq!(history_target(&h, 1, 1), Some(3));
        assert_eq!(history_target(&h, 2, 1), None);
        assert_eq!(history_target(&h, 0, 1), Some(2));
        assert_eq!(history_target(&[], 0, -1), None);
    }

    #[test]
    fn pages_on_the_player_itself() {
        for url in [
            "http://localhost/",
            "http://LOCALHOST:8080/x",
            "https://a.localhost/",
            "http://127.0.0.1:631/",
            "http://127.1/",
            "http://0x7f.1/",
            "http://2130706433/",
            "http://0177.0.0.1/",
            "http://0.0.0.0/",
            "http://[::1]:80/",
            "http://[::ffff:127.0.0.1]/",
            "http://user@127.0.0.1./",
        ] {
            assert!(on_this_player(url), "{url}");
        }
        for url in [
            "https://example.org/",
            "http://192.168.178.1/",
            "http://10.0.0.127/",
            "https://localhost.example.org/",
            "http://[2001:db8::1]/",
            "http://1.2.3.4.5/",
            "http://127.0.0.1.example/",
        ] {
            assert!(!on_this_player(url), "{url}");
        }
    }

    #[test]
    fn fullscreen_modes() {
        assert_eq!(Fullscreen::parse("").unwrap(), Fullscreen::Auto);
        assert_eq!(Fullscreen::parse("key:f").unwrap(), Fullscreen::Key("f".into()));
        assert_eq!(
            Fullscreen::parse("click: .vjs-fullscreen-control").unwrap(),
            Fullscreen::Click(".vjs-fullscreen-control".into())
        );
        assert!(Fullscreen::parse("key:").is_err());
        assert!(Fullscreen::parse("maybe").is_err());
        for s in ["auto", "off", "video", "key:f", "click:#fs"] {
            assert_eq!(Fullscreen::parse(s).unwrap().as_string(), s);
        }
    }

    #[test]
    fn hls_master_picture() {
        let m = "#EXTM3U\n#EXT-X-VERSION:6\n\
            #EXT-X-STREAM-INF:BANDWIDTH=2500000,RESOLUTION=1280x720,FRAME-RATE=50.000,CODECS=\"avc1.64001f,mp4a.40.2\"\nlow.m3u8\n\
            #EXT-X-STREAM-INF:BANDWIDTH=6500000,AVERAGE-BANDWIDTH=6000000,CODECS=\"mp4a.40.2,avc1.640028\",RESOLUTION=1920x1080,FRAME-RATE=59.940\nhigh.m3u8\n\
            #EXT-X-STREAM-INF:BANDWIDTH=128000,CODECS=\"mp4a.40.2\"\naudio.m3u8\n";
        let s = manifest_source(m).unwrap();
        assert_eq!(
            (s.width, s.height, s.fps, s.codec.as_deref(), s.hdr),
            (1920, 1080, Some(59.94), Some("h264"), Some(false))
        );
        // HDR from the range; a media playlist says nothing.
        let hdr = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=20000000,RESOLUTION=3840x2160,CODECS=\"hvc1.2.4.L153.B0\",VIDEO-RANGE=PQ\nuhd.m3u8\n";
        let s = manifest_source(hdr).unwrap();
        assert_eq!((s.height, s.fps, s.codec.as_deref(), s.hdr), (2160, None, Some("hevc"), Some(true)));
        assert!(manifest_source("#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXTINF:6,\nseg1.ts\n").is_none());
    }

    #[test]
    fn variant_within_a_limit() {
        let m = "#EXTM3U\n\
            #EXT-X-STREAM-INF:BANDWIDTH=2500000,RESOLUTION=1280x720,FRAME-RATE=50,CODECS=\"avc1.64001f,mp4a.40.2\"\n720.m3u8\n\
            #EXT-X-STREAM-INF:BANDWIDTH=6000000,RESOLUTION=1920x1080,FRAME-RATE=50,CODECS=\"avc1.640028,mp4a.40.2\"\n1080.m3u8\n\
            #EXT-X-STREAM-INF:BANDWIDTH=16000000,RESOLUTION=3840x2160,FRAME-RATE=50,CODECS=\"avc1.640033,mp4a.40.2\"\n2160.m3u8\n";
        let v = manifest_variants(m);
        assert_eq!(v.len(), 3);
        let (hd, limited) = pick_variant(&v, |s| s.height <= 1080).unwrap();
        assert_eq!((hd.source.height, hd.bandwidth, limited), (1080, 6_000_000, true));
        let (best, limited) = pick_variant(&v, |_| true).unwrap();
        assert_eq!((best.source.height, limited), (2160, false));
        // Nothing small enough: the smallest.
        assert_eq!(pick_variant(&v, |s| s.height <= 480).unwrap().0.source.height, 720);
        assert!(pick_variant(&[], |_| true).is_none());
    }

    #[test]
    fn dash_manifest_picture() {
        let m = r#"<?xml version="1.0"?><MPD xmlns="urn:mpeg:dash:schema:mpd:2011"><Period>
            <AdaptationSet mimeType="video/mp4" frameRate="25" codecs="avc1.4d401f">
              <Representation id="v1" bandwidth="1500000" width="1024" height="576"/>
              <Representation id="v2" bandwidth="5000000" width="1920" height="1080" frameRate="50"/>
            </AdaptationSet>
            <AdaptationSet mimeType="audio/mp4"><Representation id="a" bandwidth="9000000" codecs="mp4a.40.2"/></AdaptationSet>
            </Period></MPD>"#;
        let s = manifest_source(m).unwrap();
        assert_eq!((s.width, s.height, s.fps, s.codec.as_deref()), (1920, 1080, Some(50.0), Some("h264")));
        assert_eq!(frame_rate("30000/1001").map(|f| (f * 1000.0).round()), Some(29970.0));
    }

    #[test]
    fn profile_settings_keep_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = dir.path().join("Default/Preferences");
        std::fs::create_dir_all(prefs.parent().unwrap()).unwrap();
        std::fs::write(&prefs, r#"{"translate":{"enabled":true,"x":1},"profile":{"name":"P","exit_type":"Crashed"}}"#)
            .unwrap();
        quiet_profile(dir.path(), 125).unwrap();
        let v: Value = serde_json::from_slice(&std::fs::read(&prefs).unwrap()).unwrap();
        assert_eq!(v["translate"], json!({"enabled": false, "x": 1}));
        assert_eq!(v["profile"]["name"], "P");
        assert_eq!(v["profile"]["exit_type"], "Normal");
        assert_eq!(v["credentials_enable_service"], false);
        assert_eq!(v["profile"]["default_content_setting_values"]["notifications"], 2);
        // 125 %: 1.2^level = 1.25.
        let level = v["partition"]["default_zoom_level"]["x"].as_f64().unwrap();
        assert!((1.2f64.powf(level) - 1.25).abs() < 1e-9 && zoom_level(100) == 0.0);
        // A broken file starts over.
        std::fs::write(&prefs, "{oops").unwrap();
        quiet_profile(dir.path(), 125).unwrap();
        let v: Value = serde_json::from_slice(&std::fs::read(&prefs).unwrap()).unwrap();
        assert_eq!(v["autofill"]["profile_enabled"], false);
    }

    #[test]
    fn scrolling_given_out_in_steps() {
        let mut left = 300.0;
        let mut steps = 0;
        while left != 0.0 {
            let s = scroll_step(left);
            assert!(s.abs() <= left.abs());
            left -= s;
            steps += 1;
        }
        assert!((5..=15).contains(&steps), "{steps}");
        assert_eq!(scroll_step(-3.0), -3.0);
    }

    #[test]
    fn streams_started_last() {
        let t0 = Instant::now();
        let seen = |secs: u64, frame: &str, url: &str| Seen {
            at: t0 + Duration::from_secs(secs),
            frame: frame.into(),
            stream: Stream { url: url.into(), headers: Vec::new() },
        };
        let url = |s: Option<&Stream>| s.map(|s| s.url.clone());
        assert_eq!(url(pick_stream(&[], None)), None);
        // A preview (master, variant) in the page, later the chosen match
        // (master, variant) in the player's frame.
        let list = [
            seen(0, "top", "https://cdn/promo/master.m3u8"),
            seen(1, "top", "https://cdn/promo/720.m3u8"),
            seen(30, "player", "https://cdn/match/master.m3u8"),
            seen(31, "player", "https://cdn/match/1080.m3u8"),
        ];
        assert_eq!(url(pick_stream(&list, Some("player"))).unwrap(), "https://cdn/match/master.m3u8");
        // The frame unknown (or none of its own): the one started last.
        assert_eq!(url(pick_stream(&list, None)).unwrap(), "https://cdn/match/master.m3u8");
        assert_eq!(url(pick_stream(&list, Some("other"))).unwrap(), "https://cdn/match/master.m3u8");
        // The main video is the preview's (still in the page): its own.
        assert_eq!(url(pick_stream(&list, Some("top"))).unwrap(), "https://cdn/promo/master.m3u8");
        // Another preview after the match started, in the page: the
        // match's frame still decides.
        let mut more = list.to_vec();
        more.push(seen(60, "top", "https://cdn/promo2/master.m3u8"));
        assert_eq!(url(pick_stream(&more, Some("player"))).unwrap(), "https://cdn/match/master.m3u8");
    }

    #[test]
    fn bookmarks_version_1_migrates() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("web.json");
        std::fs::write(
            &path,
            r#"{"version":1,"next_id":2,"bookmarks":[{"id":1,"name":"F","url":"https://f.example/","fullscreen":"auto","play":"browser"}],"last":1}"#,
        )
        .unwrap();
        let s = Store::open(path.clone()).unwrap();
        assert_eq!(s.get(1).unwrap().start, Start::Confirm);
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved["version"], STORE_VERSION);
        assert_eq!(saved["bookmarks"][0]["start"], "confirm");
        let b = s.update(1, BookmarkEdit { start: Some(Start::Auto), ..Default::default() }).unwrap().unwrap();
        assert_eq!(b.start, Start::Auto);
    }

    #[test]
    fn manifests_and_headers() {
        assert!(is_manifest("https://cdn.example.com/live/master.m3u8?token=x"));
        assert!(is_manifest("https://cdn.example.com/a/manifest.mpd"));
        assert!(!is_manifest("https://cdn.example.com/a/seg1.ts"));
        assert!(!is_manifest("file:///x.m3u8"));
        let s = Stream {
            url: "https://cdn.example.com/x.m3u8".into(),
            headers: vec![
                ("User-Agent".into(), "Mozilla/5.0 (X11, Linux)".into()),
                ("Referer".into(), "https://www.example.com/".into()),
                ("Cookie".into(), "a=1; b=2".into()),
                ("Accept-Encoding".into(), "gzip".into()),
                (":authority".into(), "cdn.example.com".into()),
            ],
        };
        let dir = tempfile::tempdir().unwrap();
        let args = mpv_stream_args(&s, dir.path()).unwrap();
        let (conf, cookies) = (dir.path().join("stream.conf"), dir.path().join("cookies.txt"));
        assert_eq!(
            args,
            [
                format!("--include={}", conf.display()),
                "--cookies=yes".into(),
                format!("--cookies-file={}", cookies.display())
            ]
        );
        assert_eq!(
            std::fs::read_to_string(&conf).unwrap(),
            "user-agent=%24%Mozilla/5.0 (X11, Linux)\nreferrer=%24%https://www.example.com/\n"
        );
        assert_eq!(
            std::fs::read_to_string(&cookies).unwrap(),
            "cdn.example.com\tFALSE\t/\tFALSE\t0\ta\t1\ncdn.example.com\tFALSE\t/\tFALSE\t0\tb\t2\n"
        );
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&cookies).unwrap().permissions().mode() & 0o777, 0o600);
        // The port, if the address names one (as ffmpeg matches it).
        let ported = Stream {
            url: "http://User@CDN.example.com:8080/a.m3u8".into(),
            headers: vec![("Cookie".into(), "k=v".into())],
        };
        assert_eq!(mpv_stream_args(&ported, dir.path()).unwrap().len(), 2);
        assert_eq!(std::fs::read_to_string(&cookies).unwrap(), "cdn.example.com:8080\tFALSE\t/\tFALSE\t0\tk\tv\n");
        assert!(!conf.exists());
        // Without headers: no files, no options.
        let bare = Stream { url: s.url.clone(), headers: vec![] };
        assert!(mpv_stream_args(&bare, dir.path()).unwrap().is_empty());
        assert!(!conf.exists() && !cookies.exists());
        let mut h = vec![("cookie".to_string(), "old".to_string())];
        merge_headers(&mut h, vec![("Cookie".into(), "new".into())]);
        assert_eq!(h, [("Cookie".to_string(), "new".to_string())]);
    }

    #[test]
    fn web_modes() {
        let m =
            |w, h, r: f64| prmp_display::Mode { width: w, height: h, refresh: r, preferred: false, interlaced: false };
        let mut tv = vec![m(3840, 2160, 60.0), m(1920, 1080, 60.0), m(1920, 1080, 59.94), m(1920, 1080, 50.0)];
        tv[0].preferred = true;
        let pick = |want: &str, modes: &[prmp_display::Mode]| web_mode(want, modes).map(|m| m.name());
        assert_eq!(pick("1920x1080@50", &tv).as_deref(), Some("1920x1080@50.00"));
        assert_eq!(pick("1920x1080@59.94Hz", &tv).as_deref(), Some("1920x1080@59.94"));
        assert_eq!(pick("1920x1080", &tv).as_deref(), Some("1920x1080@60.00"));
        // A 60 Hz TV: 1080p at 60 Hz for 50.
        let mut us = vec![m(3840, 2160, 60.0), m(1920, 1080, 60.0), m(1920, 1080, 59.94), m(1920, 1080, 30.0)];
        us[0].preferred = true;
        assert_eq!(pick("1920x1080@50", &us).as_deref(), Some("1920x1080@60.00"));
        // A 720p panel: its largest mode below 1080 lines.
        let hd = vec![
            prmp_display::Mode { preferred: true, ..m(1280, 720, 60.0) },
            m(1280, 720, 50.0),
            m(1024, 768, 60.0),
            m(720, 576, 50.0),
        ];
        assert_eq!(pick("1920x1080@50", &hd).as_deref(), Some("1280x720@50.00"));
        // Nothing like it: none (the preferred mode).
        assert_eq!(pick("1280x720@50", &[prmp_display::Mode { preferred: true, ..m(3840, 2160, 30.0) }]), None);
        assert_eq!(pick("big", &tv), None);
        // Millihertz whether wlr-randr rounds or truncates.
        assert_eq!(randr_mode(&m(1920, 1080, 60000.0 / 1001.0)), "1920x1080@59.9401Hz");
        assert_eq!(randr_mode(&m(1920, 1080, 50.0)), "1920x1080@50.0001Hz");
        assert_eq!(parse_mode("1280x720@50Hz"), Some((1280, 720, Some(50.0))));
    }

    #[test]
    fn keys() {
        assert_eq!(key_info("Enter").unwrap().3, "\r");
        assert_eq!(key_info("f").unwrap(), ("f".into(), "KeyF".into(), 70, "f".into()));
        assert_eq!(key_info("5").unwrap().1, "Digit5");
        assert!(key_info("Hyper").is_none());
    }

    #[test]
    fn bookmarks() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("web.json");
        let s = Store::open(path.clone()).unwrap();
        let edit = |url: &str| BookmarkEdit { url: Some(url.into()), ..Default::default() };
        assert!(s.add(edit("ftp://x")).is_err());
        let a = s.add(edit("https://www.leagues.football/")).unwrap();
        assert_eq!((a.id, a.name.as_str(), a.fullscreen.as_str()), (1, "www.leagues.football", "auto"));
        let b = s
            .add(BookmarkEdit {
                name: Some(" Sport ".into()),
                fullscreen: Some("key:f".into()),
                ..edit("https://s.example/")
            })
            .unwrap();
        assert_eq!((b.id, b.name.as_str()), (2, "Sport"));
        assert!(s.update(1, BookmarkEdit { fullscreen: Some("nope".into()), ..Default::default() }).is_err());
        s.update(1, BookmarkEdit { name: Some("LEAGUES".into()), play: Some(PlayIn::Mpv), ..Default::default() })
            .unwrap();
        s.set_last(2);
        assert!(s.move_to(2, 0).unwrap());
        let s = Store::open(path).unwrap();
        assert_eq!(s.list().iter().map(|b| b.id).collect::<Vec<_>>(), [2, 1]);
        assert_eq!((s.get(1).unwrap().name.as_str(), s.get(1).unwrap().play), ("LEAGUES", PlayIn::Mpv));
        assert_eq!(s.last().unwrap().id, 2);
        assert!(s.delete(2).unwrap() && !s.delete(2).unwrap());
        assert!(s.last().is_none());
    }

    /// A tiny web server for the live test: a page with a video and a
    /// full-screen button, the same in a frame of another origin, and a
    /// stream manifest.
    async fn serve(dir: PathBuf) -> u16 {
        let l = tokio::net::TcpListener::bind("0.0.0.0:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let Ok((mut c, _)) = l.accept().await else { break };
                let dir = dir.clone();
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 8192];
                    let n = c.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
                    let player = r#"<div id="player" style="width:640px;height:360px;background:#000">
                        <video id="v" src="/v.webm" muted autoplay loop style="width:640px;height:360px"></video>
                        <button aria-label="Vollbild" onclick="document.getElementById('player').requestFullscreen()">FS</button></div>"#;
                    let (ctype, body): (&str, Vec<u8>) = match path.split('?').next().unwrap() {
                        "/" => ("text/html", format!(r#"<html><head><title>Match</title></head><body>
                            <input id="q" autofocus style="width:300px">{player}
                            <div style="height:4000px"></div>
                            <script>fetch('/live/master.m3u8?token=abc', {{credentials: 'include'}})</script></body></html>"#).into_bytes()),
                        "/framed" => ("text/html", format!(r#"<html><head><title>Framed</title></head><body>
                            <iframe src="http://127.0.0.2:{port}/frame" width="700" height="420" allow="fullscreen" allowfullscreen></iframe></body></html>"#).into_bytes()),
                        "/frame" => ("text/html", format!("<html><body>{player}</body></html>").into_bytes()),
                        "/v.webm" => ("video/webm", std::fs::read(dir.join("v.webm")).unwrap()),
                        "/live/master.m3u8" => ("application/vnd.apple.mpegurl", b"#EXTM3U\n".to_vec()),
                        _ => ("text/plain", b"not found".to_vec()),
                    };
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nSet-Cookie: s=1\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = c.write_all(head.as_bytes()).await;
                    let _ = c.write_all(&body).await;
                });
            }
        });
        port
    }

    async fn until<F: std::future::Future<Output = bool>>(mut f: impl FnMut() -> F) -> bool {
        for _ in 0..40 {
            if f().await {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        false
    }

    /// With a real Chromium: PRMP_TEST_CHROMIUM=path PRMP_TEST_WEBDIR=dir
    /// (holding v.webm and `fakecage`, which drops "--" and runs the rest)
    /// cargo test -- --ignored web_live
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn web_live() {
        let (Ok(chromium), Ok(dir)) = (std::env::var("PRMP_TEST_CHROMIUM"), std::env::var("PRMP_TEST_WEBDIR")) else {
            panic!("set PRMP_TEST_CHROMIUM and PRMP_TEST_WEBDIR");
        };
        let dir = PathBuf::from(dir);
        let real_cage = std::env::var("PRMP_TEST_CAGE").is_ok();
        let port = serve(dir.clone()).await;
        let state = tempfile::tempdir().unwrap();
        let web = Web {
            store: Store::open(state.path().join("web.json")).unwrap(),
            cfg: WebConfig {
                enabled: true,
                browser: chromium,
                // PRMP_TEST_CAGE=1: the real cage (e.g. with WLR_BACKENDS=headless).
                compositor: if real_cage { "cage".into() } else { dir.join("fakecage").display().to_string() },
                randr: if real_cage { "wlr-randr".into() } else { String::new() },
                mode: if real_cage { "1280x720".into() } else { String::new() },
                args: if real_cage {
                    vec!["--no-sandbox".into()]
                } else {
                    vec![
                        "--headless=new".into(),
                        "--ozone-platform=headless".into(),
                        "--no-sandbox".into(),
                        "--window-size=1280,720".into(),
                    ]
                },
                // The test's own web server (the browser's sandbox allows
                // these ports only).
                tcp_ports: vec![port],
                zoom: crate::config::PageZoom::Percent(150),
                stream_limit: Default::default(),
            },
            dir: state.path().join("web"),
            cache: state.path().join("cache"),
            audio_device: String::new(),
            connector: Some("HDMI-A-1".into()),
            // The browser's own sandbox, where the kernel has Landlock.
            sandbox: true,
        };
        let b = Arc::new(web.launch(&format!("http://127.0.0.1:{port}/")).await.expect("launch"));
        tokio::spawn(b.clone().follow());
        // The page, its video, and the stream it loads.
        assert!(
            until(|| {
                let b = b.clone();
                async move { b.state().await.is_some_and(|s| s.playing) }
            })
            .await,
            "video plays"
        );
        let st = b.state().await.unwrap();
        assert_eq!((st.title.as_str(), st.media, st.fullscreen), ("Match", true, false));
        assert!(
            until(|| {
                let b = b.clone();
                async move { b.has_stream() }
            })
            .await,
            "stream seen"
        );
        let stream = b.stream().await.unwrap();
        assert!(stream.url.ends_with("/live/master.m3u8?token=abc"), "{}", stream.url);
        // Full screen with no input before it (no user activation yet).
        assert_eq!(b.fullscreen(&Fullscreen::Auto).await.unwrap(), "button");
        tokio::time::sleep(Duration::from_millis(800)).await;
        let st = b.state().await.unwrap();
        assert!(st.fullscreen && !st.paused, "{st:?}");
        b.exit_fullscreen().await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(b.state().await.map(|s| s.fullscreen), Some(false));
        // The default zoom (from the profile); in a real window, Chromium's
        // own zoom keys (and the pointer keeps its place on the screen).
        assert_eq!(b.zoom(ZoomStep::Get).await.unwrap(), 150);
        if real_cage {
            b.pointer_move(0.0, 0.0).await.unwrap();
            let before = *b.pointer.lock().unwrap();
            assert_eq!(b.zoom(ZoomStep::In).await.unwrap(), 175);
            let after = *b.pointer.lock().unwrap();
            assert!((after.x * 1.75 - before.x * 1.5).abs() < 3.0 && after.w < before.w, "{before:?} {after:?}");
            assert_eq!(b.zoom(ZoomStep::Reset).await.unwrap(), 150);
        }
        // The pointer: shown on the page, moved onto the field, a click
        // there, typing and a key.
        b.pointer_move(0.0, 0.0).await.unwrap();
        let (x, y, w) = {
            let p = *b.pointer.lock().unwrap();
            assert!(p.w > 300.0 && p.h > 200.0 && p.x < p.w && p.y < p.h, "{p:?}");
            (p.x, p.y, p.w)
        };
        b.pointer_move((40.0 - x) / w, (14.0 - y) / w).await.unwrap();
        b.click().await.unwrap();
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert_eq!(b.field().await.as_deref(), Some("text"));
        b.text("Bayern").await.unwrap();
        b.key("!").await.unwrap();
        let typed = b.eval_in(&b.all_frames().await[0], "state", &Value::Null).await.unwrap();
        assert!(typed["title"] == "Match");
        let f = b.all_frames().await[0].clone();
        let world = b
            .cdp
            .call("Page.createIsolatedWorld", json!({"frameId": f.frame, "worldName": "prmp"}), Some(&f.session))
            .await
            .unwrap();
        let v = b.cdp.call("Runtime.evaluate", json!({"expression": "document.getElementById('q').value", "contextId": world["executionContextId"], "returnByValue": true}), Some(&f.session)).await.unwrap();
        assert_eq!(v["result"]["value"], "Bayern!");
        let v = b.cdp.call("Runtime.evaluate", json!({"expression": "(() => { const c = document.querySelector('prmp-pointer'); return [c.matches(':popover-open'), c.style.transform, c.style.visibility]; })()", "contextId": world["executionContextId"], "returnByValue": true}), Some(&f.session)).await.unwrap();
        assert_eq!(v["result"]["value"], json!([true, "translate(34px, 10px)", "visible"]));
        // Scrolling, given out over frames: all of it arrives.
        b.scroll(0.0, 300.0);
        b.scroll(0.0, 200.0);
        tokio::time::sleep(Duration::from_millis(600)).await;
        let v = b
            .cdp
            .call(
                "Runtime.evaluate",
                json!({"expression": "scrollY", "contextId": world["executionContextId"], "returnByValue": true}),
                Some(&f.session),
            )
            .await
            .unwrap();
        assert_eq!(v["result"]["value"], 500);
        b.scroll(0.0, -500.0);
        tokio::time::sleep(Duration::from_millis(600)).await;
        // Pause and play.
        assert!(b.media("pause").await.unwrap());
        assert!(
            until(|| {
                let b = b.clone();
                async move { b.state().await.is_some_and(|s| s.paused) }
            })
            .await,
            "paused"
        );
        assert!(b.media("toggle").await.unwrap());
        assert!(
            until(|| {
                let b = b.clone();
                async move { b.state().await.is_some_and(|s| s.playing) }
            })
            .await,
            "playing again"
        );
        // Full screen through the player's own button.
        assert_eq!(b.fullscreen(&Fullscreen::Auto).await.unwrap(), "button");
        assert!(
            until(|| {
                let b = b.clone();
                async move { b.state().await.is_some_and(|s| s.fullscreen) }
            })
            .await,
            "full screen"
        );
        b.exit_fullscreen().await;
        assert!(
            until(|| {
                let b = b.clone();
                async move { b.state().await.is_some_and(|s| !s.fullscreen) }
            })
            .await,
            "left full screen"
        );
        // A player in a frame of another origin.
        b.navigate(&format!("http://127.0.0.1:{port}/framed")).await.unwrap();
        assert!(
            until(|| {
                let b = b.clone();
                async move { b.state().await.is_some_and(|s| s.title == "Framed" && s.playing) }
            })
            .await,
            "framed video plays"
        );
        // The pointer on the new document (its world is a new one).
        b.pointer_move(0.01, 0.0).await.unwrap();
        assert!(b.media("pause").await.unwrap());
        assert!(
            until(|| {
                let b = b.clone();
                async move { b.state().await.is_some_and(|s| s.paused) }
            })
            .await,
            "framed paused"
        );
        b.media("play").await.unwrap();
        let done = b.fullscreen(&Fullscreen::Auto).await.unwrap();
        assert!(
            until(|| {
                let b = b.clone();
                async move { b.state().await.is_some_and(|s| s.fullscreen) }
            })
            .await,
            "framed full screen ({done})"
        );
        b.back().await.unwrap();
        assert!(
            until(|| {
                let b = b.clone();
                async move { b.state().await.is_some_and(|s| s.title == "Match") }
            })
            .await,
            "back"
        );
        b.close().await;
        assert!(b.has_exited());
        if real_cage {
            eprintln!(
                "{}",
                std::fs::read_to_string(state.path().join("web/browser.log"))
                    .unwrap_or_default()
                    .lines()
                    .filter(|l| l.contains("prmp") || l.contains("rror"))
                    .take(20)
                    .collect::<Vec<_>>()
                    .join("\n")
            );
        }
    }
}
