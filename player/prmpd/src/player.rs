//! The shared play queue and transport, connecting the API, the audio
//! engine, the library and power control.
//!
//! [`Player`] owns whatever plays on the TV, one thing at a time: music
//! (the queue, played by `prmp_audio`), a video, live TV channel, recording
//! or online video (mpv, `player_video.rs`, `player_tv.rs`,
//! `player_online.rs`), internet radio (mpv into the music engine,
//! `player_radio.rs`) or a web page (the browser, `player_web.rs`). Those
//! files are submodules of this one (`#[path]`), with access to its
//! private fields; the remote's keys, the guide on the screen and the TV
//! switched off are in `player_remote.rs`, `player_guide.rs` and
//! `player_tvpower.rs`. Starting one thing ends or pauses the others.
//!
//! Contract with the API (`api.rs`): the public `async` methods are the
//! commands; they return [`PlayerError`], which the API maps to its error
//! codes, and the API answers most of them with [`Player::status`]. A
//! `force` argument lets a command switch the TV over even when it shows
//! another source (otherwise [`PlayerError::Power`] with `TvInUse`).
//! Every change is announced on [`Player::events`] (see
//! [`Player::status`] and [`Player::emit`]), which the events WebSocket
//! passes to the apps.
//!
//! Persistence: [`PState`] is saved in `state.db` under the key `player`
//! after each change of the queue or a setting, and read at start.
//!
//! Locking: `op` serialises commands (held across engine calls); `state` is
//! held only briefly. The engine's decoder thread calls the provider, which
//! takes only `state`, so commands may stop the engine while holding `op`.
//! Order: `op` first, then any of the `std` mutexes, each held without an
//! `.await` in between. Methods named `*_locked` expect `op` held by the
//! caller; `op` is not re-entrant.

use crate::config::{Config, OnTvStandby, TvOn, TvOnIdle};
use crate::keys::Phase;
use crate::power::{Power, PowerError};
use crate::state::StateDb;
use prmp_audio::{Engine, Event as EngineEvent, Layout, Provider, TrackSpec, UpmixParams};
use prmp_cec::{BusEvent, LA_TV, PowerStatus, key};
use prmp_library::{Library, Track};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

/// The music's transport state (`state` in the status).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Playing,
    Paused,
    #[default]
    Stopped,
}

/// Repeat mode of the queue (`off`, `all`, `one`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Repeat {
    #[default]
    Off,
    /// The queue again from the start.
    All,
    /// The current track again (automatic advance only; "next" leaves it).
    One,
}

/// One entry of the queue. Item IDs are unique within the queue and never
/// reused (a track queued twice has two items).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueItem {
    pub id: u64,
    /// The library's track ID.
    pub track_id: i64,
}

/// Queue and transport state; persisted (except `status`) in the state DB
/// under `player`. Fields added after the first version have serde
/// defaults; `None` in an option means the default (the configuration's,
/// where it has one).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PState {
    /// The queue in its own order.
    pub items: Vec<QueueItem>,
    /// Play order (item IDs) while shuffle is on.
    pub shuffled: Vec<u64>,
    /// The item playing or to play next.
    pub current: Option<u64>,
    /// Position when paused/stopped.
    pub position_ms: u64,
    #[serde(skip)]
    pub status: Status,
    pub shuffle: bool,
    pub repeat: Repeat,
    /// The last item ID given out.
    pub next_id: u64,
    /// Bumped by every change of the queue or its order (`queue_version`
    /// in the status, `version` in `GET /queue` and the `queue` event).
    pub version: u64,
    /// `auto`, `album`, `track` or `off` (`[audio] replaygain` unless set;
    /// read with [`PState::replaygain`]).
    #[serde(default)]
    pub replaygain: Option<String>,
    /// `stereo` or `5.1` (`[audio] layout` unless set).
    #[serde(default)]
    pub layout: Option<String>,
    /// Upmix preset used with the 5.1 layout (`[audio] upmix` unless set).
    #[serde(default)]
    pub upmix: Option<String>,
    /// What the configuration says of these three.
    #[serde(skip)]
    pub file: SoundFile,
    /// The format of this state: before 0.8.57 (0) the three above were
    /// filled from the configuration when the player first started, and
    /// changing them there had no effect any more.
    #[serde(default)]
    pub format: u8,
    /// The user's own upmix settings ("custom"), field name → value.
    #[serde(default)]
    pub upmix_custom: std::collections::BTreeMap<String, f32>,
    /// Reaction to the TV going to standby during playback.
    #[serde(default)]
    pub tv_standby: Option<OnTvStandby>,
    /// What starts when the TV comes back on (`[cec] tv_on` unless set).
    #[serde(default)]
    pub tv_on: Option<TvOn>,
    /// What starts when the TV comes on and nothing was on before (`[cec]
    /// tv_on_idle` unless set).
    #[serde(default)]
    pub tv_on_idle: Option<TvOnIdle>,
    /// The volume shown on the TV when it changes (`[audio] volume_on_tv`
    /// unless set).
    #[serde(default)]
    pub volume_on_tv: Option<bool>,
    /// Software volume 0–100 (default 50) and mute.
    #[serde(default)]
    pub volume: Option<u8>,
    #[serde(default)]
    pub muted: bool,
    /// With CEC (or no) volume control: the player's own level on top
    /// (0–100, default 100 = unchanged) and mute, e.g. for the phone's
    /// volume keys (0.6.13).
    #[serde(default)]
    pub trim: Option<u8>,
    #[serde(default)]
    pub trim_muted: bool,
    /// Subtitles at the start of a video (unset: only forced).
    #[serde(default)]
    pub subtitles: Option<crate::video::SubtitleMode>,
    /// The display mode for videos: "auto" (unset) or a fixed `WxH@R`.
    #[serde(default)]
    pub video_mode: Option<String>,
    /// When black bars are removed by themselves (0.7.3; unset: DVDs).
    #[serde(default)]
    pub black_bars: Option<crate::video::view::BlackBars>,
    /// Remote keys assigned to actions (0.7.3): the key's name, `_long`
    /// behind it for holding it down → the action (see
    /// [`crate::actions`]).
    #[serde(default)]
    pub remote_keys: std::collections::BTreeMap<String, String>,
    /// How long a channel number's digits wait for more (`[input]
    /// number_wait` unless set), and a long press lasts (`long_press`).
    #[serde(default)]
    pub number_wait_ms: Option<u32>,
    #[serde(default)]
    pub long_press_ms: Option<u32>,
    /// Whether a playlist of online videos goes on to the next video by
    /// itself (0.8.18; unset: yes). Other lists never do.
    #[serde(default)]
    pub online_autoplay: Option<bool>,
}

/// The sound settings of the configuration's `[audio]`.
#[derive(Debug, Clone, Default)]
pub struct SoundFile {
    pub replaygain: String,
    pub layout: String,
    pub upmix: String,
}

impl PState {
    pub fn replaygain(&self) -> &str {
        self.replaygain.as_deref().unwrap_or(&self.file.replaygain)
    }

    pub fn layout(&self) -> &str {
        self.layout.as_deref().unwrap_or(&self.file.layout)
    }

    pub fn upmix(&self) -> &str {
        self.upmix.as_deref().unwrap_or(&self.file.upmix)
    }

    /// After reading: take over the configuration's part, and an older
    /// format.
    fn read_from(&mut self, a: &crate::config::AudioConfig) {
        self.file = SoundFile { replaygain: a.replaygain.clone(), layout: a.layout.clone(), upmix: a.upmix.clone() };
        if self.format == 0 {
            let old = |v: &mut Option<String>, file: &str| {
                if v.as_deref().is_some_and(|v| v.is_empty() || v == file) {
                    *v = None;
                }
            };
            old(&mut self.replaygain, &a.replaygain);
            old(&mut self.layout, &a.layout);
            old(&mut self.upmix, &a.upmix);
            self.format = 1;
        }
        if self.upmix.as_deref().is_some_and(|u| u != "custom" && UpmixParams::preset(u).is_none()) {
            self.upmix = None;
        }
    }

    /// The configuration's settings that do not count, since another value
    /// was chosen in the app.
    fn chosen_in_the_app(&self, c: &Config) -> Vec<&'static str> {
        fn other<T: PartialEq>(app: &Option<T>, file: T) -> bool {
            app.as_ref().is_some_and(|v| *v != file)
        }
        let ms = |s: f64| (s * 1000.0).round() as u32;
        [
            ("[audio] replaygain", other(&self.replaygain, c.audio.replaygain.clone())),
            ("[audio] layout", other(&self.layout, c.audio.layout.clone())),
            ("[audio] upmix", other(&self.upmix, c.audio.upmix.clone())),
            ("[audio] volume_on_tv", other(&self.volume_on_tv, c.audio.volume_on_tv)),
            ("[cec] on_tv_standby", other(&self.tv_standby, c.cec.on_tv_standby)),
            ("[cec] tv_on", other(&self.tv_on, c.cec.tv_on)),
            ("[cec] tv_on_idle", other(&self.tv_on_idle, c.cec.tv_on_idle)),
            ("[input] number_wait", other(&self.number_wait_ms, ms(c.input.number_wait))),
            ("[input] long_press", other(&self.long_press_ms, ms(c.input.long_press))),
        ]
        .into_iter()
        .filter_map(|(name, other)| other.then_some(name))
        .collect()
    }

    /// The player's own volume (level, muted): the software volume, or
    /// with CEC the level on top of the TV's.
    pub fn player_volume(&self, kind: VolumeKind) -> (u8, bool) {
        match kind {
            VolumeKind::Software => (self.volume.unwrap_or(50), self.muted),
            _ => (self.trim.unwrap_or(100), self.trim_muted),
        }
    }

    /// Apply a volume command (`up`, `down`, `mute`, `unmute`, 0–100) to the
    /// player's own volume.
    fn change_player_volume(&mut self, kind: VolumeKind, cmd: &str) -> Result<(), PlayerError> {
        let (level, muted) = self.player_volume(kind);
        let (level, muted) = match cmd {
            "up" => (level.saturating_add(5).min(100), false),
            "down" => (level.saturating_sub(5), muted),
            "mute" => (level, !muted),
            "unmute" => (level, false),
            n => match n.parse::<u8>() {
                Ok(v) if v <= 100 => (v, false),
                _ => return Err(PlayerError::BadRequest(format!("bad volume command {n:?}"))),
            },
        };
        match kind {
            VolumeKind::Software => (self.volume, self.muted) = (Some(level), muted),
            _ => (self.trim, self.trim_muted) = (Some(level), muted),
        }
        Ok(())
    }
}

/// How the volume is controlled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VolumeKind {
    /// The TV or soundbar, by HDMI-CEC.
    Cec,
    /// A gain in the player.
    Software,
    None,
}

/// Software volume steps of 2.5 dB: 100 = 0 dB, 50 = −25 dB, 0 = silent.
pub fn volume_gain(level: u8, muted: bool) -> f32 {
    if muted || level == 0 { 0.0 } else { 10f32.powf((level.min(100) as f32 - 100.0) * 0.5 / 20.0) }
}

impl PState {
    /// The upmix settings in effect: a preset, or the custom values.
    pub fn upmix_params(&self) -> UpmixParams {
        if self.upmix() == "custom" {
            let mut p = UpmixParams::default();
            for (k, v) in &self.upmix_custom {
                p.set(k, *v);
            }
            p
        } else {
            UpmixParams::preset(self.upmix()).unwrap_or_default()
        }
    }

    fn order(&self) -> Vec<u64> {
        if self.shuffle { self.shuffled.clone() } else { self.items.iter().map(|i| i.id).collect() }
    }

    fn track_of(&self, item: u64) -> Option<i64> {
        self.items.iter().find(|i| i.id == item).map(|i| i.track_id)
    }

    /// The item after `item` in play order, honouring repeat (for automatic
    /// advance) or not (`manual`, for "next").
    fn next_of(&self, item: u64, manual: bool) -> Option<u64> {
        if !manual && self.repeat == Repeat::One {
            return self.track_of(item).map(|_| item);
        }
        let order = self.order();
        let i = order.iter().position(|&x| x == item)?;
        match order.get(i + 1) {
            Some(&n) => Some(n),
            None if self.repeat != Repeat::Off => order.first().copied(),
            None => None,
        }
    }

    fn prev_of(&self, item: u64) -> Option<u64> {
        let order = self.order();
        let i = order.iter().position(|&x| x == item)?;
        if i > 0 {
            Some(order[i - 1])
        } else if self.repeat != Repeat::Off {
            order.last().copied()
        } else {
            None
        }
    }

    fn first(&self) -> Option<u64> {
        self.order().first().copied()
    }

    fn bump(&mut self) {
        self.version += 1;
    }

    fn reshuffle(&mut self) {
        let mut ids: Vec<u64> = self.items.iter().map(|i| i.id).filter(|&id| Some(id) != self.current).collect();
        shuffle(&mut ids);
        if let Some(c) = self.current.filter(|c| self.track_of(*c).is_some()) {
            ids.insert(0, c);
        }
        self.shuffled = ids;
    }
}

fn shuffle(v: &mut [u64]) {
    for i in (1..v.len()).rev() {
        let r = u64::from_le_bytes(crate::auth::random_bytes::<8>());
        v.swap(i, (r % (i as u64 + 1)) as usize);
    }
}

/// Gain for a track: output gain + R128 gain (album/track) + target offset.
pub fn track_gain_db(g: &prmp_library::TrackGains, mode: &str, shuffle: bool, target_lufs: f32, untagged: f32) -> f32 {
    let album_mode = match mode {
        "album" => true,
        "track" => false,
        "off" => return g.output_gain_db,
        _ => !shuffle,
    };
    let r128 = if album_mode { g.album_gain_db.or(g.track_gain_db) } else { g.track_gain_db.or(g.album_gain_db) };
    match r128 {
        Some(r) => g.output_gain_db + r + (target_lufs + 23.0),
        None => g.output_gain_db + untagged,
    }
}

struct QueueProvider {
    state: Arc<Mutex<PState>>,
    lib: Arc<Library>,
    target_lufs: f32,
    untagged_gain_db: f32,
}

impl QueueProvider {
    fn spec(&self, st: &PState, item: u64) -> Option<TrackSpec> {
        let track = st.track_of(item)?;
        let src = self.lib.track_source(track).ok()?;
        let gains = self.lib.gains(track).unwrap_or_default();
        let gain_db = track_gain_db(&gains, st.replaygain(), st.shuffle, self.target_lufs, self.untagged_gain_db);
        Some(TrackSpec { seg_start: src.seg_start, seg_end: src.seg_end, ..TrackSpec::file(item, src.file, gain_db) })
    }
}

impl Provider for QueueProvider {
    fn next_after(&self, item: u64) -> Option<TrackSpec> {
        let st = self.state.lock().unwrap();
        let mut cur = item;
        // Skip items whose track vanished from the library.
        for _ in 0..st.items.len().max(1) {
            let next = st.next_of(cur, false)?;
            if let Some(s) = self.spec(&st, next) {
                return Some(s);
            }
            cur = next;
        }
        None
    }
}

/// Why a command failed; `api.rs` maps each to an HTTP status and code
/// (given here).
#[derive(Debug, thiserror::Error)]
pub enum PlayerError {
    /// Nothing to play (409 `empty_queue`).
    #[error("the queue is empty")]
    EmptyQueue,
    /// The queue item, favourite, saved page or open page asked for is not
    /// there (404 `not_found`).
    #[error("no such item")]
    NoSuchItem,
    /// The TV shows another input (409 `tv_in_use`, retry with `force`),
    /// or CEC failed (503 `cec_error`).
    #[error(transparent)]
    Power(#[from] PowerError),
    /// Not possible now or not valid (400 `bad_request`).
    #[error("{0}")]
    BadRequest(String),
    /// mpv could not start or play (503 `video_error`).
    #[error("{0}")]
    Video(String),
    /// The radio stream could not be played (503 `radio_error`).
    #[error("{0}")]
    Radio(String),
    /// The browser failed: it did not start, or did not do what was asked
    /// (503 `web_error`).
    #[error("{0}")]
    Web(String),
}

/// Where `POST /queue` puts the tracks (`end`, `next`, `replace`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AddMode {
    /// After the last item.
    #[default]
    End,
    /// After the current item (in play order too, with shuffle).
    Next,
    /// Instead of the queue, which stops.
    Replace,
}

/// The player: one for the daemon, shared as `Arc<Player>`.
pub struct Player {
    /// The music library's index.
    pub lib: Arc<Library>,
    /// TV and soundbar power and volume (CEC).
    pub power: Arc<Power>,
    /// Events for the apps (the events WebSocket subscribes); JSON objects
    /// with a `type`. 256 deep: a slow receiver gets the full status again.
    pub events: broadcast::Sender<Value>,
    engine: Engine,
    provider: Arc<QueueProvider>,
    state: Arc<Mutex<PState>>,
    /// Serialises commands (see the module's locking rules).
    op: tokio::sync::Mutex<()>,
    /// `state.db`: the saved [`PState`], playlists and favourites.
    pub db: Arc<StateDb>,
    cfg: Config,
    tv: Mutex<TvWatch>,
    tv_back: Mutex<tvpower_ctl::TvBack>,
    /// Volume keys whose level is being asked for (0.8.33).
    volume_keys: Mutex<volume_ctl::VolumeKeys>,
    /// The volume control configured (`[audio] volume`; "auto": CEC if
    /// the adapter opened, else software).
    volume_cfg: VolumeKind,
    /// `[audio] volume = "auto"` with CEC: when neither the TV nor a
    /// soundbar takes volume commands, the player's own volume stands in
    /// ([`Player::volume_kind`]) until one does again.
    volume_auto: bool,
    cec_volume_silent: std::sync::atomic::AtomicBool,
    display: Arc<crate::display::Display>,
    videos: Option<Arc<crate::video::Videos>>,
    /// The lights (when `[lights] enabled` and reachable).
    pub lights: Option<Arc<crate::lights::LightsCtl>>,
    /// The keys of remote controls (0.8.47).
    pub keys: keys_ctl::Keys,
    /// How often the channel was opened again by itself since it was
    /// chosen, or since it last played for a while (0.8.35).
    tv_tries: std::sync::atomic::AtomicUsize,
    /// Channels up (or down) asked for and not yet gone (0.8.43).
    tv_steps: std::sync::atomic::AtomicI32,
    /// Keys that came from remote controls, for the log.
    keys_seen: std::sync::atomic::AtomicU64,
    /// Chapter keys pressed in a row: (chapter to count from, steps, press counter).
    chapter_steps: Mutex<(i64, i64, u64)>,
    /// Counts statuses (`seq`).
    status_seq: std::sync::atomic::AtomicU64,
    /// A video being started (see [`Starting`]), shown until it plays.
    starting: Mutex<Option<Value>>,
    /// Internet radio (when `[radio] enabled` and mpv is there).
    radio: Option<Arc<crate::radio::Radio>>,
    /// The station playing, paused or failed.
    radio_now: Mutex<Option<Arc<radio_ctl::RadioSession>>>,
    /// The programme guide on the TV screen, when open.
    screen_guide: Mutex<Option<guide_ctl::Open>>,
    /// Web pages (when `[web] enabled`), and the one open on the TV.
    web: Option<Arc<crate::web::Web>>,
    web_now: Mutex<Option<Arc<web_ctl::WebSession>>>,
    /// Teletext of the channel playing (0.8.16), and the page on the TV.
    pub teletext: Arc<crate::teletext::Teletext>,
    teletext_screen: Mutex<Option<ttx_ctl::Shown>>,
    teletext_shows: std::sync::atomic::AtomicU64,
    /// Information pages (0.8.40, when `[info_pages] enabled`), the one on
    /// the TV, how many were shown, the task drawing it, and what wakes
    /// that task.
    info: Option<Arc<crate::info::Info>>,
    info_screen: Mutex<Option<info_ctl::Shown>>,
    info_poke: tokio::sync::Notify,
    /// The same for the illustrated TV guide (0.8.53), its small pictures,
    /// and a recording to be stopped if the key is pressed again.
    guide_page: Mutex<Option<guide_page_ctl::Open>>,
    guide_page_poke: tokio::sync::Notify,
    /// Those of the page last shown, for opening it again.
    guide_page_pictures: Mutex<crate::guide_page::Pictures>,
    guide_images: std::sync::OnceLock<Arc<crate::guide_images::GuideImages>>,
    record_asked: Mutex<Option<(i64, Instant)>>,
    /// Counts the pages opened; one task draws at a time.
    page_shows: std::sync::atomic::AtomicU64,
    page_running: tokio::sync::Mutex<()>,
}

/// While a video, channel or recording is being started (waking the TV,
/// reading a disc, opening the stream), the status says so in `starting`:
/// `{kind, id, name, phase}`; dropped (success or failure), it is gone.
pub(crate) struct Starting<'a> {
    player: &'a Player,
}

impl Starting<'_> {
    /// The step under way: `preparing`, `tv` (switching the TV on) or `opening`.
    pub fn phase(&self, phase: &str) {
        if let Some(v) = self.player.starting.lock().unwrap().as_mut() {
            v["phase"] = json!(phase);
        }
        self.player.emit_status();
    }
}

impl Drop for Starting<'_> {
    fn drop(&mut self) {
        self.player.starting.lock().unwrap().take();
        self.player.emit_status();
    }
}

#[path = "player_guide.rs"]
pub mod guide_ctl;
#[path = "player_guide_page.rs"]
pub mod guide_page_ctl;
#[path = "player_info.rs"]
pub mod info_ctl;
#[path = "player_keys.rs"]
pub mod keys_ctl;
#[path = "player_online.rs"]
pub mod online_ctl;
#[path = "player_page.rs"]
mod page_ctl;
#[path = "player_radio.rs"]
pub mod radio_ctl;
#[path = "player_remote.rs"]
pub mod remote_ctl;
#[path = "player_teletext.rs"]
pub mod ttx_ctl;
#[path = "player_tv.rs"]
pub mod tv_ctl;
#[path = "player_tvpower.rs"]
mod tvpower_ctl;
#[path = "player_video.rs"]
mod video_ctl;
#[path = "player_volume.rs"]
mod volume_ctl;
#[path = "player_web.rs"]
pub mod web_ctl;

/// What we saw of the TV, to tell an automatic standby from the user's.
#[derive(Debug, Default, Clone, Copy)]
struct TvWatch {
    on_since: Option<Instant>,
    last_key: Option<Instant>,
    last_rewake: Option<Instant>,
    /// When it last took our `<Standby>` (0.8.34).
    sent_off: Option<Instant>,
    /// Counts the TV's own standby reports (another device's `<Standby>`
    /// waits to see whether the TV's follows).
    standbys: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reaction {
    Pause,
    Stop,
    Rewake,
}

/// A key from a remote control is waited for this long before the next one
/// has its turn.
const KEY_WAIT: Duration = Duration::from_millis(400);
/// A key waits this long at most for what is being started.
const KEY_START: Duration = Duration::from_secs(5);
/// One that takes this long is mentioned in the log.
const KEY_SLOW: Duration = Duration::from_secs(3);

/// A second standby this soon after we woke the TV is the user's answer.
const REWAKE_GUARD: Duration = Duration::from_secs(10 * 60);
/// How long to wait for the display after one video, before the next.
const DISPLAY_SETTLE: Duration = Duration::from_secs(4);
/// How long the hotplug line may stay down before the TV counts as off.
const HOTPLUG_GONE: Duration = Duration::from_secs(8);

fn standby_reaction(mode: OnTvStandby, tv: TvWatch, now: Instant, min_on: Duration) -> Reaction {
    match mode {
        OnTvStandby::Pause => Reaction::Pause,
        OnTvStandby::Stop => Reaction::Stop,
        OnTvStandby::Rewake => {
            let recent = |t: Option<Instant>, d: Duration| t.is_some_and(|t| now.saturating_duration_since(t) < d);
            // The TV's auto-standby follows hours without user input; a
            // standby soon after power-on, a key press or our last re-wake is
            // the user's.
            if recent(tv.last_rewake, REWAKE_GUARD)
                || recent(tv.last_key, min_on)
                || tv.on_since.is_none()
                || recent(tv.on_since, min_on)
            {
                Reaction::Pause
            } else {
                Reaction::Rewake
            }
        }
    }
}

/// Player options to change; `None` keeps the current value.
#[derive(Debug, Default)]
pub struct Options {
    pub shuffle: Option<bool>,
    pub repeat: Option<Repeat>,
    pub replaygain: Option<String>,
    pub layout: Option<String>,
    pub upmix: Option<String>,
    /// Individual upmix values (field → value); makes the upmix "custom".
    pub upmix_params: Option<std::collections::BTreeMap<String, f32>>,
    pub tv_standby: Option<OnTvStandby>,
    pub tv_on: Option<TvOn>,
    pub tv_on_idle: Option<TvOnIdle>,
    pub volume_on_tv: Option<bool>,
    pub subtitles: Option<crate::video::SubtitleMode>,
    pub video_mode: Option<String>,
    pub black_bars: Option<crate::video::view::BlackBars>,
    pub online_autoplay: Option<bool>,
}

/// Upmix settings as a JSON object (field name → value).
pub fn upmix_json(p: &UpmixParams) -> Value {
    Value::Object(
        UpmixParams::FIELDS.iter().map(|f| (f.name.to_string(), json!(p.get(f.name).unwrap_or(0.0)))).collect(),
    )
}

fn upmix_map(p: &UpmixParams) -> std::collections::BTreeMap<String, f32> {
    UpmixParams::FIELDS.iter().map(|f| (f.name.to_string(), p.get(f.name).unwrap_or(0.0))).collect()
}

fn layout_of(s: &str) -> Layout {
    if s == "5.1" { Layout::Surround51 } else { Layout::Stereo }
}

fn blocking<T>(f: impl FnOnce() -> T) -> T {
    tokio::task::block_in_place(f)
}

impl Player {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        cfg: &Config,
        lib: Arc<Library>,
        power: Arc<Power>,
        db: Arc<StateDb>,
        sink: Arc<dyn prmp_audio::SinkFactory>,
        display: Arc<crate::display::Display>,
        videos: Option<Arc<crate::video::Videos>>,
        lights: Option<Arc<crate::lights::LightsCtl>>,
        radio: Option<Arc<crate::radio::Radio>>,
    ) -> (Arc<Self>, tokio::sync::mpsc::UnboundedReceiver<EngineEvent>) {
        let mut st: PState = db.get("player").unwrap_or_default();
        // With the music library off nothing of it may start (a play key, a saved queue).
        st.items.retain(|i| cfg.music.enabled && lib.track(i.track_id).is_ok());
        st.shuffled.retain(|id| st.items.iter().any(|i| i.id == *id));
        if st.current.is_some_and(|c| st.track_of(c).is_none()) {
            st.current = None;
            st.position_ms = 0;
        }
        // Actions as an older player called them.
        let (keys, bad) = crate::actions::read_assigned(&st.remote_keys);
        for b in bad {
            tracing::warn!("a remote key's assignment is dropped: {b}");
        }
        st.remote_keys = keys;
        st.status = if st.current.is_some() && st.position_ms > 0 { Status::Paused } else { Status::Stopped };
        st.read_from(&cfg.audio);
        let own = st.chosen_in_the_app(cfg);
        if !own.is_empty() {
            tracing::info!("chosen in the app, so prmp.toml does not count for: {}", own.join(", "));
        }
        let layout = layout_of(st.layout());
        let upmix = st.upmix_params();
        if let Some(v) = &videos {
            *v.subtitles.lock().unwrap() = st.subtitles.unwrap_or_default();
            *v.video_mode.lock().unwrap() = st.video_mode.clone().unwrap_or_else(|| crate::video::picture::AUTO.into());
            *v.black_bars.lock().unwrap() = st.black_bars.unwrap_or_default();
        }
        let state = Arc::new(Mutex::new(st));
        let provider = Arc::new(QueueProvider {
            state: state.clone(),
            lib: lib.clone(),
            target_lufs: cfg.audio.target_lufs,
            untagged_gain_db: cfg.audio.untagged_gain_db,
        });
        let (etx, erx) = tokio::sync::mpsc::unbounded_channel();
        let engine = Engine::new(
            sink,
            provider.clone(),
            Arc::new(move |e| {
                let _ = etx.send(e);
            }),
        );
        engine.set_layout(layout);
        engine.set_upmix(upmix);
        if let Some(l) = &lights {
            engine.set_tap(Some(l.tap()));
        }
        let volume_auto = !matches!(cfg.audio.volume.as_str(), "cec" | "software" | "none");
        let volume_kind = match cfg.audio.volume.as_str() {
            "cec" => VolumeKind::Cec,
            "software" => VolumeKind::Software,
            "none" => VolumeKind::None,
            _ if power.status().cec => VolumeKind::Cec,
            _ => VolumeKind::Software,
        };
        {
            let st = state.lock().unwrap();
            let (level, muted) = st.player_volume(volume_kind);
            engine.set_volume(volume_gain(level, muted));
        }
        match cfg.audible.load() {
            Ok(activation_bytes) => engine.set_open_options(prmp_audio::OpenOptions { activation_bytes }),
            Err(e) => tracing::warn!("{e}; Audible files will not play"),
        }
        let (events, _) = broadcast::channel(256);
        let p = Arc::new(Player {
            lib,
            power,
            events,
            engine,
            provider,
            state,
            op: tokio::sync::Mutex::new(()),
            info: (cfg.info_pages.enabled && cfg.downloads.enabled)
                .then(|| Arc::new(crate::info::Info::open(db.clone(), crate::net::Net::new(&cfg.downloads)))),
            info_screen: Mutex::new(None),
            info_poke: Default::default(),
            guide_page: Mutex::new(None),
            guide_page_poke: Default::default(),
            guide_page_pictures: Default::default(),
            guide_images: Default::default(),
            record_asked: Mutex::new(None),
            page_shows: Default::default(),
            page_running: tokio::sync::Mutex::new(()),
            db,
            cfg: cfg.clone(),
            tv: Mutex::new(TvWatch::default()),
            tv_back: Mutex::new(Default::default()),
            volume_keys: Mutex::new(Default::default()),
            volume_cfg: volume_kind,
            volume_auto,
            cec_volume_silent: Default::default(),
            display,
            videos,
            lights,
            keys: keys_ctl::Keys::new(&cfg.input),
            tv_tries: Default::default(),
            tv_steps: Default::default(),
            keys_seen: Default::default(),
            chapter_steps: Mutex::new((0, 0, 0)),
            status_seq: Default::default(),
            starting: Mutex::new(None),
            radio,
            radio_now: Mutex::new(None),
            screen_guide: Mutex::new(None),
            web: cfg.web.enabled.then(|| crate::web::Web::open(cfg)).and_then(|r| match r {
                Ok(w) => Some(Arc::new(w)),
                Err(e) => {
                    tracing::warn!("web pages are off: {e}");
                    None
                }
            }),
            web_now: Mutex::new(None),
            teletext: Arc::new(crate::teletext::Teletext::new(
                cfg.live_tv.enabled && cfg.live_tv.teletext,
                cfg.downloads.enabled,
                crate::recordings::find_program("ffmpeg"),
                crate::recordings::find_program("ffprobe"),
            )),
            teletext_screen: Mutex::new(None),
            teletext_shows: Default::default(),
        });
        (p, erx)
    }

    fn save(&self) {
        let st = self.state.lock().unwrap().clone();
        if let Err(e) = self.db.put("player", &st) {
            tracing::warn!("cannot save player state: {e}");
        }
    }

    /// Save the current position (e.g. at shutdown).
    pub fn save_position(&self) {
        if let Some((item, ms)) = self.music_position() {
            let mut st = self.state.lock().unwrap();
            st.current = Some(item);
            st.position_ms = ms;
        }
        self.save();
    }

    /// The queue item the engine plays and its position in ms. `None`
    /// without music: the engine plays the radio too, as an item that is in
    /// no queue.
    pub(super) fn music_position(&self) -> Option<(u64, u64)> {
        self.engine.position().filter(|p| p.0 != radio_ctl::RADIO_ITEM)
    }

    fn emit_status(&self) {
        let _ = self.events.send(self.status());
    }

    /// Mark a video as being started; see [`Starting`].
    /// Whoever chose it wants to see it: a page over the picture closes.
    pub(crate) fn starting(&self, kind: &str, id: Value, name: &str) -> Starting<'_> {
        self.page_hide();
        *self.starting.lock().unwrap() = Some(json!({"kind": kind, "id": id, "name": name, "phase": "preparing"}));
        self.emit_status();
        Starting { player: self }
    }

    /// After a video ended for the next: black until the next has the
    /// display, waiting until it is free (see
    /// [`crate::display::Display::acquire_settled`]); otherwise the next
    /// mpv may fail to start its video output.
    pub(super) async fn display_back(&self) {
        let d = self.display.clone();
        let _ = tokio::task::spawn_blocking(move || d.acquire_settled(DISPLAY_SETTLE)).await;
    }

    /// Before something starts: the TV on and showing the player
    /// ([`crate::power::Power::prepare_blocking`]). Called before what
    /// plays is ended, so a refusal ("the TV shows another source")
    /// changes nothing; skipped while a video or the radio plays, as the TV
    /// shows the player then.
    ///
    /// Someone chose what to play: what the TV coming on (woken here) would
    /// start by itself is forgotten (0.8.32; before, the channel watched
    /// before the TV went off could follow and replace it).
    pub(super) async fn prepare_tv(&self, force: bool) -> Result<(), PlayerError> {
        let was = self.tv_back.lock().unwrap().take();
        let power = self.power.clone();
        let r = tokio::task::spawn_blocking(move || power.prepare_blocking(force))
            .await
            .map_err(|e| PlayerError::BadRequest(e.to_string()))
            .and_then(|r| r.map_err(PlayerError::from));
        if r.is_err() {
            // Refused (the TV shows another source): as before.
            self.tv_back.lock().unwrap().restore(was);
        }
        r
    }

    /// Whether a video or the radio plays (or is paused) and the TV is not
    /// known to be off: the TV shows the player. Until 0.7.16 a video
    /// paused because the TV was switched off with its remote still
    /// counted, so choosing another channel (or video) in the app did not
    /// wake the TV; until 0.8.57 one paused because the TV went to another
    /// input did, so the next one played unseen.
    pub(super) fn on_screen(&self) -> bool {
        (self.active_video().is_some() || self.radio_session().is_some() || self.web_session().is_some())
            && !self.power.tv_off()
            && !(self.cfg.cec.pause_on_source_change && self.power.tv_elsewhere())
    }

    fn emit_queue(&self) {
        let v = self.state.lock().unwrap().version;
        let _ = self.events.send(json!({"type": "queue", "version": v}));
    }

    /// Send an event to the apps: a JSON object whose `type` says what
    /// changed (`docs/API.md` lists them). Nobody listening is fine.
    pub fn emit(&self, v: Value) {
        let _ = self.events.send(v);
    }

    /// The full status (`GET /status`, the answer of transport commands,
    /// and the `status` event): `type: "status"`, the music's `state`,
    /// `current` track and position, the queue's version and length, the
    /// player settings, `power`, `volume`, and what plays besides music
    /// (`mode`: `music`, `radio`, `video` or `web`, with `video`, `radio`
    /// or `web` filled in), `starting` while something starts. `seq` rises
    /// with every status, so an app keeps the newest of two that arrive out
    /// of order.
    pub fn status(&self) -> Value {
        let video = self.video_status();
        let radio = if video.is_none() { self.radio_status() } else { None };
        let web = self.web_status();
        let st = self.state.lock().unwrap().clone();
        let (current, position_ms) = match (st.status, self.music_position()) {
            (Status::Playing, Some((item, ms))) => (Some(item), ms),
            _ => (st.current, st.position_ms),
        };
        let track: Option<Track> = current.and_then(|c| st.track_of(c)).and_then(|t| self.lib.track(t).ok());
        let index = current.and_then(|c| st.items.iter().position(|i| i.id == c));
        let volume = {
            let kind = self.volume_kind();
            let (level, muted) = st.player_volume(kind);
            let player = json!({"level": level, "muted": muted});
            match kind {
                VolumeKind::Software => json!({"kind": "software", "level": level, "muted": muted, "player": player}),
                k => json!({"kind": k, "player": player}),
            }
        };
        json!({
            "type": "status",
            "state": st.status,
            "current": current.map(|c| json!({"item_id": c, "index": index, "track": track})),
            "position_ms": position_ms,
            "duration_ms": track.as_ref().and_then(|t| t.duration_ms),
            "shuffle": st.shuffle,
            "repeat": st.repeat,
            "replaygain": st.replaygain(),
            "layout": st.layout(),
            "upmix": st.upmix(),
            "upmix_params": upmix_json(&st.upmix_params()),
            "tv_standby": st.tv_standby.unwrap_or(self.cfg.cec.on_tv_standby),
            "tv_on": st.tv_on.unwrap_or(self.cfg.cec.tv_on),
            "tv_on_idle": st.tv_on_idle.unwrap_or(self.cfg.cec.tv_on_idle),
            "volume_on_tv": st.volume_on_tv.unwrap_or(self.cfg.audio.volume_on_tv),
            "subtitles": st.subtitles.unwrap_or_default(),
            "video_mode": st.video_mode.as_deref().unwrap_or(crate::video::picture::AUTO),
            "black_bars": st.black_bars.unwrap_or_default(),
            "online_autoplay": st.online_autoplay.unwrap_or(true),
            // Rises with every status: an app keeps the newest when the
            // answer to a command and an event arrive out of order.
            "seq": self.status_seq.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1,
            "queue_version": st.version,
            "queue_length": st.items.len(),
            "power": self.power.status(),
            "volume": volume,
            "mode": if web.is_some() { "web" } else if video.is_some() { "video" } else if radio.is_some() { "radio" } else { "music" },
            "video": video,
            "starting": self.starting.lock().unwrap().clone(),
            "radio": radio,
            "web": web,
            "info": self.info_shown(),
            "guide_page": self.guide_page_open(),
        })
    }

    /// The volume control in use: the one configured, or with "auto" the
    /// player's own while CEC volume finds no taker.
    pub fn volume_kind(&self) -> VolumeKind {
        if self.volume_auto && self.cec_volume_silent.load(std::sync::atomic::Ordering::Relaxed) {
            VolumeKind::Software
        } else {
            self.volume_cfg
        }
    }

    /// Set the engine's, mpv's and the browser's gain to the volume of
    /// `kind`, and tell the apps.
    async fn apply_player_volume(&self) {
        {
            let st = self.state.lock().unwrap();
            let (level, muted) = st.player_volume(self.volume_kind());
            self.engine.set_volume(volume_gain(level, muted));
        }
        self.video_apply_volume().await;
        self.web_apply_volume().await;
        self.save();
        self.emit_status();
    }

    /// Volume command: `up`, `down`, `mute` (toggle), `unmute`, or a level
    /// 0–100 (not for CEC). `target`: `tv` (the TV or soundbar by CEC),
    /// `player` (the player's own volume, also with CEC), or none: the
    /// configured volume control.
    pub async fn volume(self: &Arc<Self>, cmd: &str, target: Option<&str>) -> Result<(), PlayerError> {
        use std::sync::atomic::Ordering;
        let cec_set_up = self.volume_cfg == VolumeKind::Cec;
        let cec = match (target, self.volume_cfg) {
            (Some("tv"), VolumeKind::Cec) => true,
            (Some("tv"), _) => return Err(PlayerError::BadRequest("the TV's volume is not controlled by CEC".into())),
            (Some("player"), _) => false,
            (Some(t), _) => return Err(PlayerError::BadRequest(format!("bad volume target {t:?}"))),
            (None, VolumeKind::Cec) => true,
            (None, VolumeKind::Software) => false,
            (None, VolumeKind::None) => return Err(PlayerError::BadRequest("no volume control configured".into())),
        };
        let step = match cmd {
            "up" => Some(crate::power::VolumeCmd::Up),
            "down" => Some(crate::power::VolumeCmd::Down),
            "mute" => Some(crate::power::VolumeCmd::Mute),
            _ => None,
        };
        // With "auto", the player's own volume stands in for CEC volume no
        // device takes; a step is still tried on CEC first, to notice when
        // one does again.
        let standing_in = target.is_none() && self.volume_auto && cec_set_up;
        if cec && let Some(c) = step {
            let power = self.power.clone();
            let r = tokio::task::spawn_blocking(move || power.volume_blocking(c))
                .await
                .map_err(|e| PlayerError::BadRequest(e.to_string()))?;
            match r {
                Ok(()) => {
                    if standing_in && self.cec_volume_silent.swap(false, Ordering::Relaxed) {
                        tracing::info!("CEC volume answers again: the TV or soundbar sets the volume");
                        self.apply_player_volume().await;
                    }
                    self.show_volume_key(c);
                    return Ok(());
                }
                Err(
                    PowerError::NoVolume | PowerError::Unavailable | PowerError::Cec(prmp_cec::Error::NotConnected),
                ) if standing_in => {
                    if !self.cec_volume_silent.swap(true, Ordering::Relaxed) {
                        tracing::warn!(
                            "CEC volume: neither the TV nor a soundbar takes it; the player's own volume stands in \
                             ([audio] volume = \"auto\")"
                        );
                    }
                }
                Err(e) => return Err(e.into()),
            }
        } else if cec && !(standing_in && self.volume_kind() == VolumeKind::Software) {
            return Err(PlayerError::BadRequest("CEC volume: up, down or mute".into()));
        }
        {
            let mut st = self.state.lock().unwrap();
            st.change_player_volume(self.volume_kind(), cmd)?;
        }
        self.apply_player_volume().await;
        self.show_player_volume().await;
        Ok(())
    }

    /// `GET /queue`: `version`, `current_item`, the `items` (`{id, track}`,
    /// `track` null if it left the library) and, with shuffle, the
    /// `play_order` of item IDs.
    pub fn queue(&self) -> Value {
        let st = self.state.lock().unwrap().clone();
        let ids: Vec<i64> = st.items.iter().map(|i| i.track_id).collect();
        let tracks = self.lib.tracks(&ids).unwrap_or_default();
        let by_id: std::collections::HashMap<i64, &Track> = tracks.iter().map(|t| (t.id, t)).collect();
        let items: Vec<Value> = st.items.iter().map(|i| json!({"id": i.id, "track": by_id.get(&i.track_id)})).collect();
        json!({
            "version": st.version,
            "current_item": st.current,
            "items": items,
            "play_order": if st.shuffle { Some(st.shuffled.clone()) } else { None },
        })
    }

    /// Track IDs of the queue in play order.
    pub fn queue_tracks(&self) -> Vec<i64> {
        let st = self.state.lock().unwrap();
        st.order().iter().filter_map(|&i| st.track_of(i)).collect()
    }

    fn start(&self, item: u64, start_ms: u64) -> Result<(), PlayerError> {
        let spec = {
            let st = self.state.lock().unwrap();
            self.provider.spec(&st, item).ok_or(PlayerError::NoSuchItem)?
        };
        blocking(|| self.engine.play(spec, start_ms));
        {
            let mut st = self.state.lock().unwrap();
            st.current = Some(item);
            st.position_ms = start_ms;
            st.status = Status::Playing;
        }
        self.power.playback_started();
        Ok(())
    }

    /// Stop the engine and remember where it was. While the radio plays,
    /// the engine is the radio's: only the music's state changes.
    fn halt(&self, new_status: Status) {
        let pos = self.music_position();
        if self.radio_session().is_none() {
            blocking(|| self.engine.stop());
        }
        let mut st = self.state.lock().unwrap();
        if let Some((item, ms)) = pos {
            st.current = Some(item);
            st.position_ms = ms;
        }
        st.status = new_status;
        if new_status == Status::Stopped {
            st.position_ms = 0;
        }
        drop(st);
        self.idle_from_now();
    }

    /// The idle time counts from now, unless something plays or is about to
    /// (0.8.57: the queue may be cleared while a film plays).
    pub(super) fn idle_from_now(&self) {
        let opens = self.starting.lock().unwrap().is_some()
            || self.active_video().is_some_and(|a| !a.mpv.has_exited() && !a.mpv.state().started);
        if !opens && !self.something_plays() {
            self.power.playback_idle();
        }
    }

    /// Play: `item` of the queue from its start, or (`None`) go on with
    /// what is on or was on last.
    pub async fn play(self: &Arc<Self>, item: Option<u64>, force: bool) -> Result<(), PlayerError> {
        self.play_or(item, item.is_none(), force).await
    }

    /// Go on with the music, whatever else is on (0.8.47).
    pub async fn play_music(self: &Arc<Self>, force: bool) -> Result<(), PlayerError> {
        if !self.music_enabled() {
            return Err(PlayerError::BadRequest("music is switched off".into()));
        }
        if self.state.lock().unwrap().first().is_none() {
            return Err(PlayerError::EmptyQueue);
        }
        self.play_or(None, false, force).await
    }

    /// `any`: a video, the radio or a web page that is on goes on;
    /// otherwise it ends for the music.
    async fn play_or(self: &Arc<Self>, item: Option<u64>, any: bool, force: bool) -> Result<(), PlayerError> {
        let _op = self.op.lock().await;
        let on_screen = self.on_screen();
        if let Some(s) = self.web_session() {
            if any {
                self.web_media(&s, "play").await;
                return Ok(());
            }
            self.web_stop_locked().await;
        }
        if let Some(a) = self.active_video() {
            if any {
                return self.video_resume(&a, force).await;
            }
            self.video_stop_locked().await;
        }
        if self.radio_session().is_some() {
            if any {
                return if self.radio_active() { Ok(()) } else { self.radio_resume_locked(force).await };
            }
            self.radio_yield().await;
        }
        let (target, start_ms) = {
            let st = self.state.lock().unwrap();
            match item {
                Some(i) => (st.track_of(i).map(|_| i).ok_or(PlayerError::NoSuchItem)?, 0),
                None => match (st.status, st.current) {
                    (Status::Playing, Some(_)) => return Ok(()),
                    (Status::Paused, Some(c)) => (c, st.position_ms),
                    (_, Some(c)) => (c, 0),
                    (_, None) => (st.first().ok_or(PlayerError::EmptyQueue)?, 0),
                },
            }
        };
        if !on_screen {
            self.prepare_tv(force).await?;
        }
        self.start(target, start_ms)?;
        self.save();
        self.emit_status();
        Ok(())
    }

    /// Current upmix name, the settings in effect, and the stored custom values.
    pub fn upmix_state(&self) -> (String, UpmixParams, Option<Value>) {
        let st = self.state.lock().unwrap();
        let custom = (!st.upmix_custom.is_empty()).then(|| json!(st.upmix_custom));
        (st.upmix().to_string(), st.upmix_params(), custom)
    }

    /// Pink noise on one speaker (`fl`, `fr`, `c`, `lfe`, `sl`, `sr`) or on
    /// each in turn (`all`), in the current layout. Pauses playback first.
    pub async fn speaker_test(&self, channel: &str, force: bool) -> Result<(), PlayerError> {
        let _op = self.op.lock().await;
        if self.video_active() {
            return Err(PlayerError::BadRequest("a video is playing".into()));
        }
        self.web_yield().await;
        self.radio_yield().await;
        let surround = layout_of(self.state.lock().unwrap().layout()) == Layout::Surround51;
        // HDMI (CEA-861) order: FL FR LFE FC RL RR.
        let seq = match (channel, surround) {
            ("all", true) => vec![0, 3, 1, 5, 4, 2],
            ("all", false) => vec![0, 1],
            ("fl", _) => vec![0],
            ("fr", _) => vec![1],
            ("lfe", true) => vec![2],
            ("c", true) => vec![3],
            ("sl", true) => vec![4],
            ("sr", true) => vec![5],
            _ => {
                return Err(PlayerError::BadRequest(
                    "channel must be all, fl, fr, or (with 5.1) c, lfe, sl, sr".into(),
                ));
            }
        };
        if self.state.lock().unwrap().status == Status::Playing {
            self.halt(Status::Paused);
            self.save();
            self.emit_status();
        }
        self.prepare_tv(force).await?;
        blocking(|| self.engine.speaker_test(seq));
        Ok(())
    }

    /// Test the lights against clicks (`None`: stop the test).
    pub async fn lights_test(&self, kind: Option<prmp_lights::TestKind>, force: bool) -> Result<(), PlayerError> {
        let Some(l) = self.lights.clone() else {
            return Err(PlayerError::BadRequest("no lights configured".into()));
        };
        let _op = self.op.lock().await;
        let Some(kind) = kind else {
            l.lights.stop_test();
            // The engine plays the signal unless music (or radio) took over.
            if self.state.lock().unwrap().status != Status::Playing && self.radio_session().is_none() {
                blocking(|| {
                    self.engine.stop();
                });
            }
            return Ok(());
        };
        if self.video_active() {
            return Err(PlayerError::BadRequest("a video is playing".into()));
        }
        l.test_ready().map_err(|e| PlayerError::BadRequest(e.to_string()))?;
        self.web_yield().await;
        self.radio_yield().await;
        if self.state.lock().unwrap().status == Status::Playing {
            self.halt(Status::Paused);
            self.save();
            self.emit_status();
        }
        self.prepare_tv(force).await?;
        let plan = l.lights.test(kind);
        let frames = plan.frames();
        let lights = l.lights.clone();
        let pos = std::sync::atomic::AtomicU64::new(0);
        let tap: prmp_audio::TapFn = Arc::new(move |buf: &[f32], ch: usize, at: std::time::Instant| {
            let p = pos.fetch_add((buf.len() / ch.max(1)) as u64, std::sync::atomic::Ordering::Relaxed);
            lights.test_signal(p, at);
        });
        let render: prmp_audio::RenderFn = Box::new(move |first, out| plan.render(first, out));
        blocking(|| self.engine.signal(frames, render, Some(tap)));
        Ok(())
    }

    pub async fn pause(&self) {
        let _op = self.op.lock().await;
        if let Some(s) = self.web_session() {
            self.web_media(&s, "pause").await;
            return;
        }
        if let Some(a) = self.active_video() {
            let _ = self.video_pause(&a, true).await;
            return;
        }
        if self.radio_session().is_some() {
            self.radio_pause_locked().await;
            return;
        }
        if self.state.lock().unwrap().status == Status::Playing {
            self.halt(Status::Paused);
            self.save();
            self.emit_status();
        }
    }

    pub async fn toggle(self: &Arc<Self>, force: bool) -> Result<(), PlayerError> {
        if let Some(s) = self.web_session() {
            let _op = self.op.lock().await;
            self.web_media(&s, "toggle").await;
            return Ok(());
        }
        if self.radio_session().is_some() && self.active_video().is_none() {
            if self.radio_active() {
                self.pause().await;
                return Ok(());
            }
            return self.play(None, force).await;
        }
        if let Some(a) = self.active_video() {
            let _op = self.op.lock().await;
            // mpv's own state now: the reported one may lag a command behind.
            let paused = a.mpv.paused_now().await.map_err(|e| PlayerError::Video(e.to_string()))?;
            return if paused { self.video_resume(&a, force).await } else { self.video_pause(&a, true).await };
        }
        let playing = self.state.lock().unwrap().status == Status::Playing;
        if playing {
            self.pause().await;
            Ok(())
        } else {
            self.play(None, force).await
        }
    }

    /// Stop what plays. `by`: who or what asked, for the log ("why did the
    /// TV go black?").
    pub async fn stop(&self, by: &str) {
        let _op = self.op.lock().await;
        if let Some(what) = self.now_named() {
            tracing::info!("stopped by {by}: {what}");
        }
        if self.web_session().is_some() {
            self.web_stop_locked().await;
            return;
        }
        if self.video_active() {
            self.video_stop_locked().await;
            return;
        }
        if self.radio_session().is_some() {
            self.radio_stop_locked().await;
            return;
        }
        self.halt(Status::Stopped);
        self.save();
        self.emit_status();
    }

    /// The next of whatever plays: the next channel on live TV, the next
    /// online item, the next chapter or episode of a video, the next radio
    /// favourite, or the next track of the queue (stopping after the last
    /// unless the queue repeats). Nothing on a web page.
    pub async fn next(self: &Arc<Self>) -> Result<(), PlayerError> {
        let _op = self.op.lock().await;
        if let Some(a) = self.active_video() {
            if a.channel.is_some() {
                return self.tv_play_locked(tv_ctl::Pick::Step(1), true).await;
            }
            if a.online.as_ref().is_some_and(|o| o.items.len() > 1) {
                return self.online_step_locked(&a, true).await;
            }
            return self.video_step(&a, true).await;
        }
        if let Some(r) = self.radio_next_locked(1).await {
            return r;
        }
        // A web page has nothing to step through (and the music queue,
        // not playing, stays as it is).
        if self.web_session().is_some() {
            return Ok(());
        }
        let (status, next) = {
            let st = self.state.lock().unwrap();
            let cur = self.music_position().map(|p| p.0).or(st.current);
            (st.status, cur.and_then(|c| st.next_of(c, true)))
        };
        match next {
            Some(n) if status == Status::Playing => self.start(n, 0)?,
            Some(n) => {
                let mut st = self.state.lock().unwrap();
                st.current = Some(n);
                st.position_ms = 0;
            }
            None => self.halt(Status::Stopped),
        }
        self.save();
        self.emit_status();
        Ok(())
    }

    /// As [`next`](Self::next), backwards; a track more than 3 s in starts
    /// again instead.
    pub async fn previous(self: &Arc<Self>) -> Result<(), PlayerError> {
        let _op = self.op.lock().await;
        if let Some(a) = self.active_video() {
            if a.channel.is_some() {
                return self.tv_play_locked(tv_ctl::Pick::Step(-1), true).await;
            }
            if a.online.as_ref().is_some_and(|o| o.items.len() > 1) {
                return self.online_step_locked(&a, false).await;
            }
            return self.video_step(&a, false).await;
        }
        if let Some(r) = self.radio_next_locked(-1).await {
            return r;
        }
        // A web page has nothing to step through (and the music queue,
        // not playing, stays as it is).
        if self.web_session().is_some() {
            return Ok(());
        }
        let (status, cur, pos) = {
            let st = self.state.lock().unwrap();
            match self.music_position() {
                Some((i, ms)) if st.status == Status::Playing => (st.status, Some(i), ms),
                _ => (st.status, st.current, st.position_ms),
            }
        };
        let Some(cur) = cur else { return Ok(()) };
        let target = if pos > 3000 { cur } else { self.state.lock().unwrap().prev_of(cur).unwrap_or(cur) };
        if status == Status::Playing {
            self.start(target, 0)?;
        } else {
            let mut st = self.state.lock().unwrap();
            st.current = Some(target);
            st.position_ms = 0;
        }
        self.save();
        self.emit_status();
        Ok(())
    }

    pub async fn seek(&self, position_ms: u64) -> Result<(), PlayerError> {
        let _op = self.op.lock().await;
        if let Some(a) = self.active_video() {
            if a.channel.is_some() {
                return Err(PlayerError::BadRequest("live TV cannot seek".into()));
            }
            return self.video_seek(&a, position_ms).await;
        }
        if self.radio_session().is_some() {
            return Err(PlayerError::BadRequest("internet radio cannot seek".into()));
        }
        if self.web_session().is_some() {
            return Err(PlayerError::BadRequest("a web page cannot seek".into()));
        }
        let (status, cur) = {
            let st = self.state.lock().unwrap();
            (st.status, self.music_position().map(|p| p.0).or(st.current))
        };
        let cur = cur.ok_or(PlayerError::EmptyQueue)?;
        if status == Status::Playing {
            self.start(cur, position_ms)?;
        } else {
            let mut st = self.state.lock().unwrap();
            st.current = Some(cur);
            st.position_ms = position_ms;
            if st.status == Status::Stopped {
                st.status = Status::Paused;
            }
        }
        self.emit_status();
        Ok(())
    }

    pub async fn set_options(&self, o: Options) -> Result<(), PlayerError> {
        let Options {
            shuffle,
            repeat,
            replaygain,
            layout,
            upmix,
            upmix_params,
            tv_standby,
            tv_on,
            tv_on_idle,
            volume_on_tv,
            subtitles,
            video_mode,
            black_bars,
            online_autoplay,
        } = o;
        if let Some(m) = &video_mode
            && !crate::video::picture::valid_setting(m)
        {
            return Err(PlayerError::BadRequest("video_mode must be auto or a mode like 1920x1080@50.00".into()));
        }
        let _op = self.op.lock().await;
        if let Some(r) = &replaygain
            && !matches!(r.as_str(), "auto" | "album" | "track" | "off")
        {
            return Err(PlayerError::BadRequest("replaygain must be auto, album, track or off".into()));
        }
        if let Some(l) = &layout
            && !matches!(l.as_str(), "stereo" | "5.1")
        {
            return Err(PlayerError::BadRequest("layout must be stereo or 5.1".into()));
        }
        if let Some(u) = &upmix
            && u != "custom"
            && UpmixParams::preset(u).is_none()
        {
            return Err(PlayerError::BadRequest(format!(
                "upmix must be custom or one of {}",
                UpmixParams::PRESETS.join(", ")
            )));
        }
        if let Some(m) = &upmix_params
            && let Some(k) = m.keys().find(|k| UpmixParams::default().get(k).is_none())
        {
            return Err(PlayerError::BadRequest(format!("unknown upmix setting {k}")));
        }
        let restart = {
            let mut st = self.state.lock().unwrap();
            if let Some(s) = shuffle {
                if s && !st.shuffle {
                    st.shuffle = true;
                    st.reshuffle();
                    st.bump();
                } else if !s && st.shuffle {
                    st.shuffle = false;
                    st.shuffled.clear();
                    st.bump();
                }
            }
            if let Some(r) = repeat {
                st.repeat = r;
            }
            if let Some(r) = replaygain {
                st.replaygain = Some(r);
            }
            let layout_changed = layout.as_ref().is_some_and(|l| l != st.layout());
            if let Some(l) = layout {
                st.layout = Some(l);
            }
            if let Some(u) = upmix {
                if u == "custom" && st.upmix_custom.is_empty() {
                    st.upmix_custom = upmix_map(&st.upmix_params());
                }
                st.upmix = Some(u);
            }
            // Individual values: start from what is in effect, become "custom".
            if let Some(m) = upmix_params {
                let mut p = st.upmix_params();
                for (k, v) in m {
                    p.set(&k, v);
                }
                st.upmix_custom = upmix_map(&p);
                st.upmix = Some("custom".into());
            }
            if tv_standby.is_some() {
                st.tv_standby = tv_standby;
            }
            if tv_on.is_some() {
                st.tv_on = tv_on;
            }
            if tv_on_idle.is_some() {
                st.tv_on_idle = tv_on_idle;
            }
            if volume_on_tv.is_some() {
                st.volume_on_tv = volume_on_tv;
            }
            if let Some(m) = subtitles {
                st.subtitles = Some(m);
                if let Some(v) = &self.videos {
                    *v.subtitles.lock().unwrap() = m;
                }
            }
            // From the next video on.
            if let Some(m) = video_mode {
                if let Some(v) = &self.videos {
                    *v.video_mode.lock().unwrap() = m.clone();
                }
                st.video_mode = (m != crate::video::picture::AUTO).then_some(m);
            }
            if let Some(b) = black_bars {
                if let Some(v) = &self.videos {
                    *v.black_bars.lock().unwrap() = b;
                }
                st.black_bars = Some(b);
            }
            if let Some(on) = online_autoplay {
                st.online_autoplay = Some(on);
            }
            layout_changed && st.status == Status::Playing
        };
        let layout = layout_of(self.state.lock().unwrap().layout());
        self.engine.set_layout(layout);
        // Applied live by the running chain; no restart needed.
        let upmix = self.state.lock().unwrap().upmix_params();
        self.engine.set_upmix(upmix);
        if restart && let Some((item, ms)) = blocking(|| self.engine.stop()) {
            self.start(item, ms)?;
        }
        self.save();
        self.emit_queue();
        self.emit_status();
        Ok(())
    }

    pub async fn queue_add(
        self: &Arc<Self>,
        tracks: Vec<i64>,
        mode: AddMode,
        play: bool,
        force: bool,
    ) -> Result<(u64, u64), PlayerError> {
        let tracks: Vec<i64> = tracks.into_iter().filter(|&t| self.lib.track(t).is_ok()).collect();
        if tracks.is_empty() {
            return Err(PlayerError::BadRequest("no playable tracks".into()));
        }
        let first_new = {
            let _op = self.op.lock().await;
            if mode == AddMode::Replace {
                self.halt(Status::Stopped);
            }
            let mut st = self.state.lock().unwrap();
            if mode == AddMode::Replace {
                st.items.clear();
                st.shuffled.clear();
                st.current = None;
                st.position_ms = 0;
            }
            let new: Vec<QueueItem> = tracks
                .iter()
                .map(|&t| {
                    st.next_id += 1;
                    QueueItem { id: st.next_id, track_id: t }
                })
                .collect();
            let new_ids: Vec<u64> = new.iter().map(|i| i.id).collect();
            let cur_idx = st.current.and_then(|c| st.items.iter().position(|i| i.id == c));
            match (mode, cur_idx) {
                (AddMode::Next, Some(i)) => {
                    st.items.splice(i + 1..i + 1, new);
                }
                _ => st.items.extend(new),
            }
            if st.shuffle {
                let cur_s = st.current.and_then(|c| st.shuffled.iter().position(|&x| x == c));
                if mode == AddMode::Next {
                    let at = cur_s.map(|i| i + 1).unwrap_or(0);
                    st.shuffled.splice(at..at, new_ids.iter().copied());
                } else if mode == AddMode::Replace {
                    st.reshuffle();
                } else {
                    // Insert new items at random positions after the current one.
                    let start = cur_s.map(|i| i + 1).unwrap_or(0);
                    for id in &new_ids {
                        let span = (st.shuffled.len() - start + 1) as u64;
                        let at = start + (u64::from_le_bytes(crate::auth::random_bytes::<8>()) % span) as usize;
                        st.shuffled.insert(at, *id);
                    }
                }
            }
            st.bump();
            new_ids[0]
        };
        if play {
            self.play(Some(first_new), force).await?;
        } else {
            self.save();
        }
        self.emit_queue();
        self.emit_status();
        Ok((self.state.lock().unwrap().version, first_new))
    }

    pub async fn queue_remove(&self, item: u64) -> Result<(), PlayerError> {
        let _op = self.op.lock().await;
        let (was_current, playing, next) = {
            let st = self.state.lock().unwrap();
            st.track_of(item).ok_or(PlayerError::NoSuchItem)?;
            let cur = self.music_position().map(|p| p.0).or(st.current);
            (cur == Some(item), st.status == Status::Playing, st.next_of(item, true))
        };
        if was_current && playing {
            self.halt(Status::Stopped);
        }
        {
            let mut st = self.state.lock().unwrap();
            st.items.retain(|i| i.id != item);
            st.shuffled.retain(|&i| i != item);
            if was_current {
                st.current = next.filter(|&n| n != item);
                st.position_ms = 0;
            }
            st.bump();
        }
        if was_current
            && playing
            && let Some(n) = next.filter(|&n| n != item)
        {
            self.start(n, 0)?;
        }
        self.save();
        self.emit_queue();
        self.emit_status();
        Ok(())
    }

    pub async fn queue_move(&self, item: u64, to: usize) -> Result<(), PlayerError> {
        let _op = self.op.lock().await;
        {
            // `to` is an index in play order (the shuffled order while
            // shuffle is on), after removing the item.
            let mut st = self.state.lock().unwrap();
            let from = st.items.iter().position(|i| i.id == item).ok_or(PlayerError::NoSuchItem)?;
            if st.shuffle {
                st.shuffled.retain(|&x| x != item);
                let to = to.min(st.shuffled.len());
                st.shuffled.insert(to, item);
            } else {
                let it = st.items.remove(from);
                let to = to.min(st.items.len());
                st.items.insert(to, it);
            }
            st.bump();
        }
        self.save();
        self.emit_queue();
        Ok(())
    }

    pub async fn queue_clear(&self) {
        let _op = self.op.lock().await;
        self.halt(Status::Stopped);
        {
            let mut st = self.state.lock().unwrap();
            st.items.clear();
            st.shuffled.clear();
            st.current = None;
            st.position_ms = 0;
            st.bump();
        }
        self.save();
        self.emit_queue();
        self.emit_status();
    }

    /// Process an audio engine event.
    pub async fn on_engine_event(&self, ev: EngineEvent) {
        match ev {
            EngineEvent::TrackStarted { item: radio_ctl::RADIO_ITEM, .. } => {
                self.radio_heard();
                self.emit_status();
            }
            EngineEvent::TrackStarted { item, .. } => {
                {
                    let mut st = self.state.lock().unwrap();
                    if st.status == Status::Playing {
                        st.current = Some(item);
                    }
                    if let (Some(l), Some(t)) = (&self.lights, st.track_of(item)) {
                        l.track_started(t);
                    }
                }
                self.emit_status();
            }
            EngineEvent::Finished => {
                let _op = self.op.lock().await;
                // The radio ends its sessions itself.
                if !self.engine.is_active() && self.radio_session().is_none() {
                    // It would go on naming the last track's end.
                    blocking(|| self.engine.stop());
                    {
                        let mut st = self.state.lock().unwrap();
                        st.status = Status::Stopped;
                        st.current = st.first();
                        st.position_ms = 0;
                    }
                    self.idle_from_now();
                    self.save();
                    self.emit_status();
                }
            }
            EngineEvent::TrackError { item, message } => {
                tracing::warn!("cannot play queue item {item}: {message}");
                self.emit(json!({"type": "error", "code": "track_error", "item_id": item, "message": message}));
            }
            EngineEvent::OutputError(message) => {
                tracing::error!("audio output: {message}");
                let _op = self.op.lock().await;
                if self.radio_session().is_some() {
                    self.radio_output_failed(&message).await;
                } else {
                    self.halt(Status::Paused);
                }
                self.emit(json!({"type": "error", "code": "output_error", "message": message}));
                self.emit_status();
            }
        }
    }

    /// React to CEC bus events.
    pub async fn on_bus_event(self: &Arc<Self>, ev: BusEvent) {
        match &ev {
            BusEvent::TvPower(PowerStatus::On) => {
                let mut tv = self.tv.lock().unwrap();
                tv.on_since.get_or_insert_with(Instant::now);
            }
            BusEvent::Key(_) | BusEvent::VendorKey(_) => self.tv.lock().unwrap().last_key = Some(Instant::now()),
            BusEvent::AddressChanged(Some(_)) => self.power.address_seen(),
            _ => {}
        }
        // The TV back on: what was on, or the default, starts again.
        match ev {
            BusEvent::TvPower(PowerStatus::On) => self.on_tv_on(),
            BusEvent::StreamPathToUs | BusEvent::ActiveSource { ours: true, .. } => self.on_tv_input(true),
            BusEvent::ActiveSource { ours: false, .. } => self.on_tv_input(false),
            _ => {}
        }
        // The TV remote's keys (see `keys_ctl`).
        let key = match &ev {
            BusEvent::Key(k) => Some((Some(crate::keys::Key::cec(*k)), Phase::Down)),
            BusEvent::VendorKey(code) => Some((Some(crate::keys::Key::Vendor(code.clone())), Phase::Down)),
            BusEvent::KeyReleased => Some((None, Phase::Up)),
            _ => None,
        };
        if let Some((k, phase)) = key {
            if self.cfg.cec.remote_keys {
                self.keys.tv_key(k, phase);
            }
            return;
        }
        match ev {
            BusEvent::TvPower(PowerStatus::Standby) | BusEvent::Standby { from: LA_TV } => {
                self.power.tv_went_off();
                let tv = {
                    let mut w = self.tv.lock().unwrap();
                    let seen = *w;
                    w.on_since = None;
                    w.last_key = None;
                    w.standbys += 1;
                    seen
                };
                self.on_tv_off(tvpower_ctl::Away::Standby(Some(tv))).await;
            }
            // Another device's <Standby> (0.7.19): a soundbar's or another
            // remote's "all off". If the TV does not report its own within
            // a moment and does not say it is on, it went dark without
            // saying so (some TVs do): pause (or stop) what plays, as for
            // the TV's standby, but never wake it again.
            BusEvent::Standby { from } if self.tv_off_matters() => {
                let seen = self.tv.lock().unwrap().standbys;
                let p = self.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_secs(3)).await;
                    if p.tv.lock().unwrap().standbys != seen {
                        return; // the TV's own came: handled there
                    }
                    let power = p.power.clone();
                    let on = tokio::task::spawn_blocking(move || power.cec().map(|c| c.tv_power()))
                        .await
                        .ok()
                        .flatten()
                        .is_some_and(|r| r.is_ok_and(|s| s.is_on()));
                    if on {
                        tracing::info!("CEC: standby from device {from}, but the TV is on: playing on");
                        return;
                    }
                    tracing::info!("CEC: standby from device {from}, the TV is off or silent");
                    p.power.tv_went_off();
                    p.on_tv_off(tvpower_ctl::Away::Standby(None)).await;
                });
            }
            // Hotplug dropped (0.8.6): some TVs go to standby without a
            // word on the bus, only taking the hotplug line down (and with
            // it our address, so their <Standby> could not reach us). If it
            // is still down after a moment, the TV is off: pause (or stop)
            // what plays, as for its standby, but never wake it again. A
            // short drop (a mode change, an AV receiver switching) is not.
            BusEvent::AddressChanged(None) if self.tv_off_matters() => {
                let seen = self.tv.lock().unwrap().standbys;
                let p = self.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(HOTPLUG_GONE).await;
                    let back = p.power.cec().is_none_or(|c| c.has_address());
                    if back || p.tv.lock().unwrap().standbys != seen || !p.tv_off_matters() {
                        return;
                    }
                    tracing::info!("CEC: no hotplug for {} s: the TV is off", HOTPLUG_GONE.as_secs());
                    p.power.tv_went_off();
                    p.on_tv_off(tvpower_ctl::Away::Standby(None)).await;
                });
            }
            // Another input or one of the TV's own apps (0.7.27): as if
            // the TV went off; it comes back as `tv_on` says when the TV
            // shows us again.
            BusEvent::ActiveSource { ours: false, .. }
                if self.cfg.cec.pause_on_source_change && self.tv_off_matters() =>
            {
                self.on_tv_off(tvpower_ctl::Away::Input).await;
            }
            BusEvent::AddressChanged(_) | BusEvent::TvPower(_) | BusEvent::ActiveSource { .. } => {
                self.emit_status();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prmp_library::TrackGains;

    fn st(n: u64) -> PState {
        PState { items: (1..=n).map(|i| QueueItem { id: i, track_id: i as i64 * 10 }).collect(), ..Default::default() }
    }

    /// The configuration counts until something else is chosen in the app
    /// (until 0.8.57, three settings were copied from it once).
    #[test]
    fn sound_settings_from_the_file() {
        let mut c = Config::default();
        let old = |layout: &str| -> PState {
            serde_json::from_value(json!({
                "items": [], "shuffled": [], "current": null, "position_ms": 0, "shuffle": false, "repeat": "off",
                "next_id": 0, "version": 0, "replaygain": "auto", "layout": layout, "upmix": ""
            }))
            .unwrap()
        };
        let mut st = old("5.1");
        st.read_from(&c.audio);
        assert_eq!((st.replaygain(), st.layout(), st.upmix()), ("auto", "5.1", c.audio.upmix.as_str()));
        assert_eq!(st.chosen_in_the_app(&c), ["[audio] layout"]);
        let mut st = old(&c.audio.layout);
        st.read_from(&c.audio);
        assert!(st.chosen_in_the_app(&c).is_empty());
        // Saved and read again, with another configuration.
        let kept = serde_json::to_value(&st).unwrap();
        (c.audio.layout, c.audio.replaygain) = ("5.1".into(), "off".into());
        let mut st: PState = serde_json::from_value(kept).unwrap();
        st.read_from(&c.audio);
        assert_eq!((st.replaygain(), st.layout(), st.format), ("off", "5.1", 1));
        // Chosen in the app, as the file has it now: stays when the file changes.
        st.layout = Some("5.1".into());
        c.audio.layout = "stereo".into();
        let mut st: PState = serde_json::from_value(serde_json::to_value(&st).unwrap()).unwrap();
        st.read_from(&c.audio);
        assert_eq!(st.layout(), "5.1");
    }

    #[test]
    fn tv_standby_reaction() {
        let now = Instant::now() + Duration::from_secs(10 * 3600);
        let min = Duration::from_secs(200 * 60);
        let ago = |m: u64| Some(now - Duration::from_secs(m * 60));
        let tv = TvWatch { on_since: ago(240), ..Default::default() };
        assert_eq!(standby_reaction(OnTvStandby::Pause, tv, now, min), Reaction::Pause);
        assert_eq!(standby_reaction(OnTvStandby::Stop, tv, now, min), Reaction::Stop);
        assert_eq!(standby_reaction(OnTvStandby::Rewake, tv, now, min), Reaction::Rewake);
        // Switched off soon after power-on, after a key press, or right after
        // our re-wake: the user's decision.
        let soon = TvWatch { on_since: ago(30), ..tv };
        assert_eq!(standby_reaction(OnTvStandby::Rewake, soon, now, min), Reaction::Pause);
        let key = TvWatch { last_key: ago(5), ..tv };
        assert_eq!(standby_reaction(OnTvStandby::Rewake, key, now, min), Reaction::Pause);
        let again = TvWatch { last_rewake: ago(3), ..tv };
        assert_eq!(standby_reaction(OnTvStandby::Rewake, again, now, min), Reaction::Pause);
        let unknown = TvWatch { on_since: None, ..tv };
        assert_eq!(standby_reaction(OnTvStandby::Rewake, unknown, now, min), Reaction::Pause);
    }

    #[test]
    fn order_and_repeat() {
        let mut s = st(3);
        assert_eq!(s.next_of(1, false), Some(2));
        assert_eq!(s.next_of(3, false), None);
        assert_eq!(s.prev_of(1), None);
        s.repeat = Repeat::All;
        assert_eq!(s.next_of(3, false), Some(1));
        assert_eq!(s.prev_of(1), Some(3));
        s.repeat = Repeat::One;
        assert_eq!(s.next_of(2, false), Some(2));
        assert_eq!(s.next_of(2, true), Some(3), "manual next leaves the track");
    }

    #[test]
    fn shuffle_keeps_current_first() {
        let mut s = st(50);
        s.current = Some(17);
        s.shuffle = true;
        s.reshuffle();
        assert_eq!(s.shuffled.len(), 50);
        assert_eq!(s.shuffled[0], 17);
        let mut sorted = s.shuffled.clone();
        sorted.sort();
        assert_eq!(sorted, (1..=50).collect::<Vec<_>>());
        assert_eq!(s.order(), s.shuffled);
    }

    #[test]
    fn player_volume_with_cec() {
        let mut st = PState { volume: Some(30), ..Default::default() };
        // With CEC the player's own volume starts at full scale, whatever an
        // old software volume says, and changes apart from it.
        assert_eq!(st.player_volume(VolumeKind::Cec), (100, false));
        st.change_player_volume(VolumeKind::Cec, "down").unwrap();
        st.change_player_volume(VolumeKind::Cec, "mute").unwrap();
        assert_eq!(st.player_volume(VolumeKind::Cec), (95, true));
        st.change_player_volume(VolumeKind::Cec, "up").unwrap();
        assert_eq!(st.player_volume(VolumeKind::Cec), (100, false));
        assert_eq!(st.player_volume(VolumeKind::Software), (30, false));
        st.change_player_volume(VolumeKind::Software, "42").unwrap();
        assert_eq!((st.volume, st.trim), (Some(42), Some(100)));
        assert!(st.change_player_volume(VolumeKind::Software, "loud").is_err());
    }

    #[test]
    fn software_volume_curve() {
        assert_eq!(volume_gain(100, false), 1.0);
        assert!((volume_gain(50, false) - 0.0562).abs() < 1e-3, "−25 dB");
        assert_eq!(volume_gain(0, false), 0.0);
        assert_eq!(volume_gain(80, true), 0.0);
    }

    #[test]
    fn gains() {
        let g = TrackGains { output_gain_db: -1.0, track_gain_db: Some(-4.0), album_gain_db: Some(-3.0) };
        assert_eq!(track_gain_db(&g, "auto", false, -18.0, 0.0), -1.0 - 3.0 + 5.0);
        assert_eq!(track_gain_db(&g, "auto", true, -18.0, 0.0), -1.0 - 4.0 + 5.0);
        assert_eq!(track_gain_db(&g, "off", false, -18.0, 0.0), -1.0);
        let none = TrackGains { output_gain_db: 0.0, track_gain_db: None, album_gain_db: None };
        assert_eq!(track_gain_db(&none, "album", false, -18.0, -2.0), -2.0);
    }
}
