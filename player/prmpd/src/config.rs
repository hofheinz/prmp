//! Configuration file (`/etc/prmp/prmp.toml`). Every setting has a default.
//!
//! The file carries a format `version` (none: version 1). An older file is
//! read by migrating it step by step to [`CONFIG_VERSION`];
//! `prmpd --migrate-config` also rewrites it (keeping a backup), which the
//! package does on upgrade.
//!
//! Contract: [`Config`] is read once at start-up ([`Config::load`]);
//! changing the file needs a restart. Unknown keys are an error
//! (`deny_unknown_fields`), so a typo is not silently ignored; a missing
//! key takes its default (the same as `deploy/prmp.toml.example`). A
//! migration step changes both the parsed table (what prmpd uses) and the
//! text (what `--migrate-config` writes back, comments kept); the two must
//! agree.

use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

/// The configuration format this prmpd reads natively.
pub const CONFIG_VERSION: u32 = 34;

/// The whole file: one field per `[section]`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Config {
    /// Format version of the file (set by [`Config::parse`]).
    pub version: u32,
    pub music: MusicConfig,
    pub video: VideoConfig,
    pub live_tv: LiveTvConfig,
    pub audio: AudioConfig,
    pub mpv: MpvConfig,
    pub display: DisplayConfig,
    pub cec: CecConfig,
    pub lights: LightsConfig,
    pub audible: AudibleConfig,
    pub network: NetworkConfig,
    pub security: SecurityConfig,
    pub state: StateConfig,
    pub metadata: MetadataConfig,
    pub recordings: RecordingsConfig,
    pub online_video: OnlineVideoConfig,
    pub downloads: DownloadsConfig,
    pub radio: RadioConfig,
    pub web: WebConfig,
    pub input: InputConfig,
    pub info_pages: InfoPagesConfig,
    pub photos: PhotosConfig,
}

/// A setting that may be left out: `""` is the same.
fn set<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: From<String>,
{
    let s = String::deserialize(d)?;
    Ok(Some(s.trim()).filter(|s| !s.is_empty()).map(|s| T::from(s.to_string())))
}

/// Pages with the weather, football and the like, on the TV (since config
/// version 29; see [`crate::info`]).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct InfoPagesConfig {
    /// Default true. Off (or without `[downloads]`): the `/info` routes
    /// answer 404 `no_info_pages`.
    pub enabled: bool,
}

impl Default for InfoPagesConfig {
    fn default() -> Self {
        InfoPagesConfig { enabled: true }
    }
}

/// Photos: a folder of them, only read, the albums made of them, where phones
/// upload new ones, and where the copies of people's libraries are (since
/// config version 32; see [`crate::photos`]).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct PhotosConfig {
    /// Default false (needs `path`).
    pub enabled: bool,
    /// Folder with the photos, scanned recursively and only read.
    pub path: PathBuf,
    /// Folder with the album files; default `albums` in the metadata folder.
    #[serde(deserialize_with = "set")]
    pub albums: Option<PathBuf>,
    /// Folder within `path` for uploaded photos; `""`: none can be
    /// uploaded.
    pub uploads: String,
    /// Folder within `path` for the copies of the libraries people have on
    /// their computers; `""`: none are taken.
    pub libraries: String,
}

/// A folder within the photo library as a path with `/` between its parts;
/// `None`: none is named.
fn folder_in_library(name: &str) -> Option<String> {
    let parts: Vec<&str> = name.trim().split('/').filter(|p| !p.is_empty() && *p != ".").collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

impl PhotosConfig {
    /// The folder for uploads; `None` if nothing can be uploaded.
    pub fn uploads_in_library(&self) -> Option<String> {
        folder_in_library(&self.uploads)
    }

    /// The folder for the copies of libraries; `None`: none are taken.
    pub fn libraries_in_library(&self) -> Option<String> {
        folder_in_library(&self.libraries)
    }

    /// The folders within the library that prmpd writes to.
    pub fn written(&self) -> Vec<PathBuf> {
        [self.uploads_in_library(), self.libraries_in_library()]
            .into_iter()
            .flatten()
            .map(|f| self.path.join(f))
            .collect()
    }
}
impl Default for PhotosConfig {
    fn default() -> Self {
        PhotosConfig {
            enabled: false,
            path: PathBuf::new(),
            albums: None,
            uploads: "Uploads".into(),
            libraries: "Libraries".into(),
        }
    }
}

/// Remote controls: which ones connected to the player itself it takes
/// (since config version 26; Bluetooth or USB input devices, see
/// [`crate::input`]), and what the keys of these and of the TV's remote do
/// (since 30, see [`crate::player::keys_ctl`]).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct InputConfig {
    /// Default true.
    pub enabled: bool,
    /// The devices to take, by (a part of) their names, case ignored;
    /// empty: every Bluetooth input device.
    pub devices: Vec<String>,
    /// What keys do: a key's name ([`crate::keys::Slot`]) → an action
    /// ([`crate::actions::Do`]). What is assigned in an app goes before.
    pub keys: std::collections::BTreeMap<String, String>,
    /// Seconds a channel number's digits wait for more ([`NUMBER_WAIT`]).
    pub number_wait: f64,
    /// Seconds a key is held for a long press ([`LONG_PRESS`]).
    pub long_press: f64,
}

/// What `[input] number_wait` and `long_press` can be, in seconds.
pub const NUMBER_WAIT: std::ops::RangeInclusive<f64> = 0.5..=10.0;
pub const LONG_PRESS: std::ops::RangeInclusive<f64> = 0.3..=3.0;

impl Default for InputConfig {
    fn default() -> Self {
        InputConfig { enabled: true, devices: Vec::new(), keys: Default::default(), number_wait: 2.0, long_press: 0.6 }
    }
}

/// Internet radio (since config version 9): stations from the
/// radio-browser.info directory or by their stream address, decoded by mpv
/// and played by the music engine.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct RadioConfig {
    /// Default true. Off: no Radio tab, and `/radio` routes answer 404
    /// `no_radio`.
    pub enabled: bool,
    /// TCP ports mpv may connect to for streams (the sandbox blocks all
    /// others).
    pub tcp_ports: Vec<u16>,
    /// The radio-browser.info server to ask: "auto" (one of those that
    /// `all.api.radio-browser.info` names) or a host name.
    pub directory: String,
}

impl Default for RadioConfig {
    fn default() -> Self {
        RadioConfig { enabled: true, tcp_ports: vec![80, 443, 8000, 8080, 8443, 8888, 9000], directory: "auto".into() }
    }
}

/// Web pages on the TV (DESIGN.md §8.13): a browser
/// (Chromium) full screen in a kiosk compositor (cage), controlled by
/// prmpd; for sites with live streams of their own, such as sports.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct WebConfig {
    /// Default false. Off: no Web tab, and `/web` routes answer 404
    /// `no_web`.
    pub enabled: bool,
    /// The browser (Chromium or a browser built on it; it must speak the
    /// DevTools protocol over `--remote-debugging-pipe`). Default
    /// "chromium"; a name is looked up in PATH.
    pub browser: String,
    /// The Wayland compositor that shows it full screen (run as
    /// `compositor -- sh -c …`). Default "cage".
    pub compositor: String,
    /// The program that sets the display mode inside the compositor, run
    /// as `randr --output CONNECTOR --mode MODE` (wlr-randr's options).
    /// Default "wlr-randr"; "" = the mode is not set.
    pub randr: String,
    /// The display mode for web pages, e.g. "1920x1080@50" ("" = the
    /// TV's preferred mode, often 4K, which a Pi draws too slowly).
    pub mode: String,
    /// More browser options.
    pub args: Vec<String>,
    /// TCP ports the browser may connect to (the sandbox blocks all
    /// others).
    pub tcp_ports: Vec<u16>,
    /// The pages' default size (since config version 18): Chromium's page
    /// zoom, changed per site from the app.
    pub zoom: PageZoom,
    /// The largest picture of a stream handed to mpv (since version 18).
    pub stream_limit: StreamLimit,
}

/// The default page zoom of web pages: "auto" (by the display's height, as
/// a 1536x864 screen: 125 % at 1080 lines, 250 % at 2160) or a percentage.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum PageZoom {
    /// By the display's height (see [`PageZoom::percent`]).
    #[default]
    Auto,
    /// A fixed zoom, 25–500 %.
    Percent(u32),
}

/// Chromium's zoom steps, in percent.
pub const ZOOM_STEPS: &[u32] = &[25, 33, 50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300, 400, 500];

impl PageZoom {
    /// The zoom in percent on a display `height` lines high.
    pub fn percent(self, height: u32) -> u32 {
        match self {
            PageZoom::Percent(p) => p,
            PageZoom::Auto => {
                let want = height as f64 / 864.0 * 100.0;
                ZOOM_STEPS
                    .iter()
                    .copied()
                    .filter(|&z| z >= 100)
                    .min_by(|a, b| (*a as f64 - want).abs().total_cmp(&(*b as f64 - want).abs()))
                    .unwrap_or(100)
            }
        }
    }
}

impl<'de> Deserialize<'de> for PageZoom {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            N(i64),
            S(String),
        }
        let bad = || serde::de::Error::custom("zoom: \"auto\" or a percentage from 25 to 500");
        let n = match Raw::deserialize(d)? {
            Raw::S(s) if s.trim().eq_ignore_ascii_case("auto") => return Ok(PageZoom::Auto),
            Raw::S(s) => s.trim().trim_end_matches('%').trim().parse::<i64>().map_err(|_| bad())?,
            Raw::N(n) => n,
        };
        if (25..=500).contains(&n) { Ok(PageZoom::Percent(n as u32)) } else { Err(bad()) }
    }
}

/// The largest picture of a web page's stream that mpv plays: "auto" (up
/// to the TV's largest mode, and up to 1920x1080 for what the Pi decodes
/// in software, all but HEVC), "none" (the best the stream has) or a size,
/// "WxH" or "WxH@R" (R: the highest frame rate).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum StreamLimit {
    /// Up to the display, and up to 1920x1080 in software.
    #[default]
    Auto,
    /// No limit.
    None,
    /// At most this size (either orientation) and, if given, frame rate.
    Max { width: u32, height: u32, fps: Option<f64> },
}

impl StreamLimit {
    /// Parse the configuration's value; none if it is not one of the forms
    /// above.
    pub fn parse(s: &str) -> Option<StreamLimit> {
        let s = s.trim();
        if s.eq_ignore_ascii_case("auto") {
            return Some(StreamLimit::Auto);
        }
        if s.eq_ignore_ascii_case("none") {
            return Some(StreamLimit::None);
        }
        let (size, fps) = match s.split_once('@') {
            Some((size, r)) => (size, Some(r.trim().trim_end_matches("Hz").parse::<f64>().ok().filter(|r| *r > 0.0)?)),
            None => (s, None),
        };
        let (w, h) = size.split_once(['x', 'X'])?;
        let (width, height) = (w.trim().parse().ok()?, h.trim().parse().ok()?);
        (width > 0 && height > 0).then_some(StreamLimit::Max { width, height, fps })
    }

    /// Whether mpv may play a picture of this size, rate and codec
    /// (`hardware`: decoded in hardware) on a display whose largest mode
    /// is `display` (`None`: not known).
    pub fn allows(
        self,
        width: u32,
        height: u32,
        fps: Option<f64>,
        hardware: bool,
        display: Option<(u32, u32)>,
    ) -> bool {
        let within = |w: u32, h: u32, r: Option<f64>| {
            // Either orientation of the frame (a portrait stream fits too).
            let size = (width <= w && height <= h) || (width <= h && height <= w);
            size && match (r, fps) {
                (Some(r), Some(f)) => f <= r * 1.001,
                _ => true,
            }
        };
        match self {
            StreamLimit::None => true,
            StreamLimit::Auto => {
                (hardware || within(1920, 1080, None)) && display.is_none_or(|(w, h)| within(w, h, None))
            }
            StreamLimit::Max { width: w, height: h, fps: r } => within(w, h, r),
        }
    }
}

impl<'de> Deserialize<'de> for StreamLimit {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        StreamLimit::parse(&s).ok_or_else(|| {
            serde::de::Error::custom(format!(
                "stream_limit: \"auto\", \"none\" or a size such as \"1920x1080\" or \"1920x1080@50\", not \"{s}\""
            ))
        })
    }
}

impl Default for WebConfig {
    fn default() -> Self {
        WebConfig {
            enabled: false,
            browser: "chromium".into(),
            compositor: "cage".into(),
            randr: "wlr-randr".into(),
            mode: "1920x1080@50".into(),
            args: Vec::new(),
            tcp_ports: vec![80, 443],
            zoom: PageZoom::Auto,
            stream_limit: StreamLimit::Auto,
        }
    }
}

/// Downloads the player makes itself (since config version 8): the TV
/// guide, details of films and series, pictures of artists, the radio
/// directory and station logos, each only when asked in the app (the guide
/// also on the schedule set there). Off: the player makes no such
/// connections.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct DownloadsConfig {
    /// Default true. Off: the routes that would download answer 503
    /// `downloads_off`.
    pub enabled: bool,
    /// TCP ports the player may connect to for them (the sandbox blocks
    /// all others).
    pub tcp_ports: Vec<u16>,
}

impl Default for DownloadsConfig {
    fn default() -> Self {
        DownloadsConfig { enabled: true, tcp_ports: vec![443, 80] }
    }
}

/// Online videos (YouTube and the other sites yt-dlp supports), played by
/// mpv. Off by default: it makes the player connect to the internet.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct OnlineVideoConfig {
    /// Default false. Off: no Online videos tab, and `/online` routes
    /// answer 404 `no_online_video`.
    pub enabled: bool,
    /// The yt-dlp program (a name is looked up in PATH).
    pub yt_dlp: String,
    /// yt-dlp format selection for playback (mpv `--ytdl-format`); by
    /// default [`ONLINE_VIDEO_FORMAT`].
    pub format: String,
    /// TCP ports mpv and yt-dlp may connect to (the sandbox blocks all
    /// others).
    pub tcp_ports: Vec<u16>,
    /// Results of a search (default 20).
    pub search_results: u32,
    /// A cookie file (Netscape format, exported from a browser signed in to
    /// the site) for yt-dlp; "" (default): none.
    pub cookies: String,
    /// Search in the public broadcasters' Mediatheken through
    /// MediathekViewWeb (default true).
    pub mediathek: bool,
    /// The units of Swiss television (SRG SSR) whose catch-up TV that
    /// search asks as well ([`crate::srg::UNITS`]; default: all).
    pub mediathek_srg: Vec<String>,
}

impl Default for OnlineVideoConfig {
    fn default() -> Self {
        OnlineVideoConfig {
            enabled: false,
            yt_dlp: "yt-dlp".into(),
            format: ONLINE_VIDEO_FORMAT.into(),
            tcp_ports: vec![443, 80],
            search_results: 20,
            cookies: String::new(),
            mediathek: true,
            mediathek_srg: crate::srg::UNITS.map(String::from).to_vec(),
        }
    }
}

/// The metadata folder: details, posters and the TV guide the player
/// downloaded, lyrics and MusicBrainz pages the apps fetched (see `metadata.rs`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct MetadataConfig {
    /// Default: `metadata` in the state directory.
    #[serde(deserialize_with = "set")]
    pub path: Option<PathBuf>,
}

/// Live TV recordings: the stream as sent (no transcoding).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct RecordingsConfig {
    /// Whether live TV programmes can be recorded (default false; needs
    /// `path`, and `[live_tv] enabled` to have channels).
    pub enabled: bool,
    /// Folder for recordings.
    #[serde(deserialize_with = "set")]
    pub path: Option<PathBuf>,
    /// Most space all recordings may take (GB); 0: no limit but `keep_free_gb`.
    pub max_gb: u64,
    /// Space to leave free on the disk (GB): no recording starts below it,
    /// and a running one stops.
    pub keep_free_gb: u64,
    /// Recordings at the same time.
    pub max_parallel: usize,
    /// Minutes recorded before a programme's start (default 2).
    pub start_early_minutes: u32,
    /// Minutes recorded after a programme's end (default 5).
    pub end_late_minutes: u32,
}

impl RecordingsConfig {
    /// The folder recordings go to, if recording is on.
    pub fn dir(&self) -> Option<&PathBuf> {
        self.path.as_ref().filter(|_| self.enabled)
    }
}

impl Default for RecordingsConfig {
    fn default() -> Self {
        RecordingsConfig {
            enabled: false,
            path: None,
            max_gb: 300,
            keep_free_gb: 20,
            max_parallel: 2,
            start_early_minutes: 2,
            end_late_minutes: 5,
        }
    }
}

impl Config {
    /// The folder with the photo albums: `[photos] albums`, else `albums` in
    /// the metadata folder.
    pub fn photo_albums_dir(&self) -> PathBuf {
        self.photos.albums.clone().unwrap_or_else(|| self.metadata_dir().join("albums"))
    }

    /// The metadata folder: `[metadata] path`, else `metadata` in the
    /// state directory.
    pub fn metadata_dir(&self) -> PathBuf {
        self.metadata.path.clone().unwrap_or_else(|| self.state.dir.join("metadata"))
    }
}

/// Live TV (IPTV): channels from an M3U playlist, played by mpv.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct LiveTvConfig {
    /// Default false. Off: no Live TV tab, and `/tv` routes answer 404
    /// `no_tv`.
    pub enabled: bool,
    /// TCP ports mpv may connect to for http(s)/rtsp channels; the sandbox
    /// blocks all others. Multicast channels (udp://, rtp://) need none.
    pub tcp_ports: Vec<u16>,
    /// Teletext (since config version 21; default on): from the stream
    /// (ffmpeg) or from the broadcaster's web site.
    pub teletext: bool,
}

impl Default for LiveTvConfig {
    fn default() -> Self {
        LiveTvConfig { enabled: false, tcp_ports: Vec::new(), teletext: true }
    }
}

/// Zigbee lights that follow what plays: either prmpd's own coordinator on
/// a Zigbee stick, or Zigbee2MQTT through an MQTT broker.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct LightsConfig {
    /// Zigbee lights (since config version 13; before, set by naming a
    /// stick or a broker).
    pub enabled: bool,
    /// The Zigbee stick (deCONZ firmware: ConBee II/III) that prmpd drives
    /// itself: "auto" finds it under /dev/serial/by-id, or a device path;
    /// empty: none.
    pub zigbee_device: String,
    /// Channel for the network prmpd forms (11–26; 15, 20 or 25 keep clear
    /// of most Wi-Fi). Used when the network is formed; changed later, it
    /// counts as long as no device is paired.
    pub zigbee_channel: u8,
    /// Log every frame to and from the stick.
    pub zigbee_log_frames: bool,
    /// Instead: the MQTT broker that Zigbee2MQTT uses; empty: none.
    pub mqtt_host: String,
    /// The broker's TCP port (default 1883; plain MQTT, no TLS).
    pub mqtt_port: u16,
    /// Zigbee2MQTT's base topic.
    pub mqtt_base_topic: String,
    /// MQTT user name; empty: none.
    pub mqtt_username: String,
    /// File holding the MQTT password (keep it mode 0600).
    #[serde(deserialize_with = "set")]
    pub mqtt_password_file: Option<PathBuf>,
}

impl Default for LightsConfig {
    fn default() -> Self {
        LightsConfig {
            enabled: false,
            zigbee_device: String::new(),
            zigbee_channel: 15,
            zigbee_log_frames: false,
            mqtt_host: String::new(),
            mqtt_port: 1883,
            mqtt_base_topic: "zigbee2mqtt".into(),
            mqtt_username: String::new(),
            mqtt_password_file: None,
        }
    }
}

impl LightsConfig {
    /// prmpd's own coordinator.
    pub fn builtin(&self) -> bool {
        self.enabled && !self.zigbee_device.trim().is_empty()
    }

    /// Zigbee2MQTT over MQTT.
    pub fn mqtt(&self) -> bool {
        self.enabled && !self.mqtt_host.trim().is_empty()
    }

    /// The stick's device: the configured path, or for "auto" the one
    /// found (resolved, so the sandbox can allow it).
    pub fn zigbee_path(&self) -> Option<PathBuf> {
        if !self.builtin() {
            return None;
        }
        match self.zigbee_device.trim() {
            "" => None,
            "auto" => prmp_zigbee::serial::find(),
            p => Some(std::fs::canonicalize(p).unwrap_or_else(|_| PathBuf::from(p))),
        }
    }
}

/// The video library (Films tab).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct VideoConfig {
    /// The video library (since config version 13; before, set by giving
    /// a path).
    pub enabled: bool,
    /// Root folder of the video library (disc images and video files).
    pub path: PathBuf,
    /// Rescan at start-up.
    pub scan_on_start: bool,
}

impl Default for VideoConfig {
    fn default() -> Self {
        VideoConfig { enabled: false, path: PathBuf::new(), scan_on_start: true }
    }
}

/// mpv, which plays videos and live TV.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct MpvConfig {
    /// The mpv program; "auto" = prmp's build for the Raspberry Pi 5
    /// ([`RPI_MPV`], package prmp-mpv-rpi) if installed, else /usr/bin/mpv.
    pub program: PathBuf,
    /// Output and decoding options for mpv (default: full-screen on the
    /// DRM output without a desktop, hardware decoding where safe).
    pub args: Vec<String>,
    /// Options only for videos from files: the library's files and disc
    /// images, and recordings (not live TV, radio or online videos); after
    /// `args` (since config version 14).
    pub file_args: Vec<String>,
    /// HDR films: converted to SDR by mpv, or passed to the TV as HDR
    /// (since config version 15).
    pub hdr_mode: HdrMode,
    /// Audio formats passed through to the soundbar undecoded
    /// (mpv `--audio-spdif`), e.g. "ac3,eac3,dts,truehd,dts-hd"; "" = decode all.
    /// Of these, only the formats the HDMI device announces (its ELD).
    pub audio_passthrough: String,
    /// Preferred audio languages (mpv `--alang`), e.g. "de,en"; "" = the
    /// file's default.
    pub audio_languages: String,
    /// Preferred subtitle languages (mpv `--slang`), as above. Whether
    /// subtitles show at all is a player setting (the app's Settings).
    pub subtitle_languages: String,
    /// Start with the audio description (for the blind) where a video has
    /// one, instead of the ordinary sound (default false: away from one
    /// that mpv would choose).
    pub audio_description: bool,
    /// Options per kind of video (`hevc`, `software`, `hdr`), replacing
    /// prmpd's own (see `video::picture::PROFILES`); `args` apply to every
    /// video and win over them.
    pub profiles: std::collections::BTreeMap<String, Vec<String>>,
}

/// What happens to HDR films (PQ or HLG).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HdrMode {
    /// mpv converts them to SDR (tone mapping, the `hdr` profile).
    #[default]
    Convert,
    /// The decoded picture goes to the TV unconverted, which is told it is
    /// HDR: with prmp's mpv for the Raspberry Pi (prmp-mpv-rpi,
    /// `--drm-video-colorspace`) and a TV that announces HDR; else as
    /// `convert`.
    Passthrough,
}

/// mpv built against the Raspberry Pi's FFmpeg (hardware HEVC decoding on
/// the Pi 5), installed by the package prmp-mpv-rpi.
pub const RPI_MPV: &str = "/usr/lib/prmp-mpv/mpv";
/// The distribution's mpv.
pub const SYSTEM_MPV: &str = "/usr/bin/mpv";

impl MpvConfig {
    /// Replace "auto" by the mpv to use.
    pub fn resolve_program(&mut self) {
        if self.program.as_os_str() == "auto" {
            self.program = Self::auto_program(Path::new(RPI_MPV));
        }
    }

    fn auto_program(rpi: &Path) -> PathBuf {
        if rpi.is_file() { rpi.to_path_buf() } else { PathBuf::from(SYSTEM_MPV) }
    }
}

impl Default for MpvConfig {
    fn default() -> Self {
        MpvConfig {
            program: "auto".into(),
            args: vec!["--vo=gpu".into(), "--gpu-context=drm".into(), "--hwdec=auto-safe".into()],
            file_args: Vec::new(),
            hdr_mode: HdrMode::Convert,
            audio_passthrough: "ac3,eac3,dts".into(),
            audio_languages: String::new(),
            subtitle_languages: String::new(),
            audio_description: false,
            profiles: Default::default(),
        }
    }
}

/// The music library (Music tab).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct MusicConfig {
    /// The music library (since config version 13; before, always on).
    /// Off: no Music tab, nothing scanned, and no path needed.
    pub enabled: bool,
    /// Root folder of the music library.
    pub path: PathBuf,
    /// Rescan at start-up.
    pub scan_on_start: bool,
}

/// Where the API listens and who may connect (the network filter).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct NetworkConfig {
    /// Address(es) to listen on (default `[::]:7443`). `[::]` accepts IPv4
    /// and IPv6.
    pub listen: Vec<SocketAddr>,
    /// Interface whose directly connected subnets may connect ("*" = all
    /// non-loopback interfaces).
    pub interface: String,
    /// Additional client networks in CIDR notation, e.g. "10.8.0.0/24" (VPN).
    pub extra_allowed: Vec<String>,
    /// Unix socket for `prmpctl`.
    pub admin_socket: PathBuf,
}

/// prmpd's own audio engine (music and radio); mpv uses the same device.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct AudioConfig {
    /// ALSA device. vc4-hdmi needs the `hdmi:` device (IEC958 conversion).
    pub device: String,
    /// "stereo" or "5.1".
    pub layout: String,
    /// Upmix preset for the 5.1 layout (see `deploy/prmp.toml.example`).
    pub upmix: String,
    /// Volume control: "auto" (HDMI-CEC if available, else software),
    /// "cec", "software" (in the player, for DACs without a remote) or "none".
    pub volume: String,
    /// Loudness normalisation: "auto" (album gain, track gain in shuffle),
    /// "album", "track", "off".
    pub replaygain: String,
    /// Loudness target in LUFS for R128 normalisation.
    pub target_lufs: f32,
    /// Extra gain (dB) for files without loudness tags.
    pub untagged_gain_db: f32,
    /// The volume shown on the TV, over a video or web page, when it
    /// changes. Also a player setting (`volume_on_tv` in the status), which
    /// overrides this one.
    pub volume_on_tv: bool,
}

/// Playing the user's own Audible `.aax` files.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct AudibleConfig {
    /// Activation bytes for playing your own Audible `.aax` files: 8 hex digits.
    pub activation_bytes: String,
    /// Or a file holding them (read once at start-up; keep it mode 0600).
    #[serde(deserialize_with = "set")]
    pub activation_bytes_file: Option<PathBuf>,
}

impl AudibleConfig {
    /// The activation bytes, if set (the file wins over the value).
    pub fn load(&self) -> anyhow::Result<Option<[u8; 4]>> {
        let text = match (&self.activation_bytes_file, self.activation_bytes.trim()) {
            (Some(f), _) => std::fs::read_to_string(f).map_err(|e| anyhow::anyhow!("{}: {e}", f.display()))?,
            (None, "") => return Ok(None),
            (None, s) => s.to_string(),
        };
        prmp_media::parse_activation_bytes(&text)
            .map(Some)
            .ok_or_else(|| anyhow::anyhow!("audible: activation bytes must be 8 hex digits"))
    }
}

/// Where CEC volume keys are sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VolumeTarget {
    /// `auto` (default): the TV, except for a TV that takes volume keys
    /// from players without acting on them (Panasonic's, which only its own
    /// remote changes): its audio system first.
    Auto,
    /// `tv`: the TV (which passes them on to its audio system, if any).
    Tv,
    /// `audio_system`: the soundbar or receiver directly.
    AudioSystem,
}

/// What happens when the TV goes to standby while a film, a recording or
/// music plays (live TV, radio and web pages always stop). Also a player setting
/// (`tv_standby` in the status), which overrides the configured one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TvStandby {
    /// `pause`: playback pauses.
    Pause,
    /// `stop`: playback stops.
    Stop,
    /// `rewake`: a standby the TV made itself (see
    /// [`CecConfig::rewake_min_on_minutes`]) is undone by switching the TV
    /// back on; an earlier one pauses.
    Rewake,
}

/// What starts when the TV comes back on after it went off while something
/// was on. Live TV, radio and web pages stop when the TV goes off; nothing
/// comes back paused from live.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TvOn {
    /// Live TV on the last channel, whatever was on; a film keeps its
    /// position.
    #[default]
    LiveTv,
    /// What was on: live TV or radio start again fresh; a film or music
    /// waits, paused, where it was.
    Resume,
    /// A blank screen: nothing starts, and a paused film or music stops
    /// (keeping its position).
    Blank,
}

/// What starts when the TV comes on (or shows the player again) and nothing
/// was on before.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TvOnIdle {
    /// Nothing: the screen stays black.
    #[default]
    Blank,
    /// Live TV on the channel watched last, or the first one of the list.
    LiveTv,
    /// The radio station played last, or the first favourite.
    Radio,
}

/// HDMI-CEC: TV power, input switching, volume and remote keys.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct CecConfig {
    /// Default true. Off: prmpd neither switches the TV nor follows it.
    pub enabled: bool,
    /// The kernel CEC device (default `/dev/cec0`).
    pub device: PathBuf,
    /// The name the TV shows for the player (CEC allows up to 14 ASCII
    /// characters; default "prmp").
    pub osd_name: String,
    /// Where volume keys go (the TV is the more reliable; `auto` is the TV,
    /// except for Panasonic TVs).
    pub volume_target: VolumeTarget,
    /// Wait this long after the TV reports "on" before starting audio, so the
    /// eARC link to the soundbar is up and the first second is not lost.
    pub power_on_delay_ms: u64,
    /// When the TV goes to standby (default `pause`).
    pub tv_standby: TvStandby,
    /// With `rewake`, a standby counts as automatic (and is undone) only if
    /// the TV has been on this long without a remote key seen by us; an
    /// earlier standby is taken as the user's and pauses.
    pub rewake_min_on_minutes: u64,
    /// The TV switching to another input counts as it going off (live TV,
    /// radio and web pages stop, a film pauses), and showing the player again as it
    /// coming back on. false: playback goes on unseen.
    pub pause_on_source_change: bool,
    /// When the TV comes back on (since config version 16).
    pub tv_on: TvOn,
    /// When the TV comes on and nothing was on before (since config
    /// version 27).
    pub tv_on_idle: TvOnIdle,
    /// A TV that comes on without saying which input it shows: wait this
    /// long (ms) for another device to take it before starting (0: at
    /// once, even if the TV then shows another input).
    pub tv_on_wait_ms: u64,
    /// Take the keys the TV passes on from its remote control.
    pub remote_keys: bool,
}

/// The HDMI output while nothing plays (DRM/KMS).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct DisplayConfig {
    /// Hold a black picture on the HDMI output.
    pub black_screen: bool,
    /// Connector name such as "HDMI-A-1" (default: first connected HDMI).
    #[serde(deserialize_with = "set")]
    pub connector: Option<String>,
    /// After this many minutes without playback, stop the HDMI picture and
    /// put the TV in standby (if prmp is what it shows). 0 = never.
    pub idle_off_minutes: u64,
}

impl Default for DisplayConfig {
    fn default() -> Self {
        DisplayConfig { black_screen: true, connector: None, idle_off_minutes: 10 }
    }
}

/// Where prmpd keeps its files.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct StateConfig {
    /// Persistent state (devices, queue, settings, TLS key); default
    /// `/var/lib/prmp`.
    pub dir: PathBuf,
    /// Rebuildable data (library index, thumbnails); default
    /// `/var/cache/prmp`.
    pub cache_dir: PathBuf,
}

/// The daemon's own protection.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SecurityConfig {
    /// Restrict the daemon's own file and network access with Landlock
    /// (default true; see `sandbox.rs`).
    pub sandbox: bool,
    /// Minutes a pairing code stays valid.
    pub pairing_minutes: u64,
}

impl Default for MusicConfig {
    fn default() -> Self {
        MusicConfig { enabled: true, path: "/srv/music".into(), scan_on_start: true }
    }
}

impl Default for NetworkConfig {
    fn default() -> Self {
        NetworkConfig {
            listen: vec!["[::]:7443".parse().unwrap()],
            interface: "eth0".into(),
            extra_allowed: vec![],
            admin_socket: "/run/prmp/admin.sock".into(),
        }
    }
}

impl Default for AudioConfig {
    fn default() -> Self {
        AudioConfig {
            device: "hdmi:CARD=vc4hdmi0,DEV=0".into(),
            layout: "stereo".into(),
            upmix: "natural".into(),
            volume: "auto".into(),
            replaygain: "auto".into(),
            target_lufs: -18.0,
            untagged_gain_db: 0.0,
            volume_on_tv: true,
        }
    }
}

impl Default for CecConfig {
    fn default() -> Self {
        CecConfig {
            enabled: true,
            device: "/dev/cec0".into(),
            osd_name: "prmp".into(),
            volume_target: VolumeTarget::Auto,
            power_on_delay_ms: 3000,
            tv_standby: TvStandby::Pause,
            rewake_min_on_minutes: 200,
            pause_on_source_change: true,
            remote_keys: true,
            tv_on: TvOn::LiveTv,
            tv_on_idle: TvOnIdle::Blank,
            tv_on_wait_ms: 0,
        }
    }
}

impl Default for StateConfig {
    fn default() -> Self {
        StateConfig { dir: "/var/lib/prmp".into(), cache_dir: "/var/cache/prmp".into() }
    }
}

impl Default for SecurityConfig {
    fn default() -> Self {
        SecurityConfig { sandbox: true, pairing_minutes: 5 }
    }
}

/// The `[metadata]` section as `--migrate-config` adds it (version 6).
const METADATA_SECTION: &str = r#"
[metadata]
# Details and posters of films and series and the TV guide (downloaded by
# the player when asked in an app, see [downloads]), and the lyrics and
# MusicBrainz pages the apps fetched, as plain files that can be backed up.
# The libraries themselves are never written to.
# Default: "metadata" in the state directory.
#path = "/srv/prmp-metadata"
"#;

const RECORDINGS_SECTION: &str = r#"
[recordings]
# Recording live TV programmes (needs [live_tv] and a path).
enabled = false
# Live TV recordings, stored as sent (MPEG-TS, no transcoding).
#path = "/srv/recordings"
# Most space all recordings may take, and space to leave free (GB).
max_gb = 300
keep_free_gb = 20
# Recordings at the same time.
max_parallel = 2
# Minutes recorded before a programme's start and after its end.
start_early_minutes = 2
end_late_minutes = 5
"#;

/// The `[online_video]` section as `--migrate-config` adds it (version 7).
const ONLINE_VIDEO_SECTION: &str = r#"
[online_video]
# Online videos (YouTube and every other site yt-dlp supports), searched
# and played on the TV by mpv; the app gets a tab Online videos. This
# makes the player connect to the internet. Needs yt-dlp (apk add yt-dlp;
# keep it up to date, sites change often).
enabled = false
# The yt-dlp program (a name is looked up in PATH).
yt_dlp = "yt-dlp"
# Which format to play (yt-dlp format selection). The Pi 5 decodes only HEVC
# in hardware; H.264 up to 1080p plays well, VP9 and AV1 do not.
format = "bestvideo[height<=1080][vcodec^=avc1]+bestaudio/best[height<=1080]"
# TCP ports mpv and yt-dlp may connect to (the sandbox blocks all others).
tcp_ports = [443, 80]
# Results of a search.
search_results = 20
"#;

const DOWNLOADS_SECTION: &str = r#"
[downloads]
# Downloads the player makes itself, each only when asked in the app: the
# TV guide (also on a schedule, if switched on in the app), details of
# films and series (Wikidata, Wikipedia, TVmaze) and pictures of artists
# (MusicBrainz, Wikidata, Wikimedia Commons). false: the
# player makes no such connections at all.
enabled = true
# TCP ports the player may connect to for them (the sandbox blocks all
# others; add the port of a TV guide address that uses another one).
tcp_ports = [443, 80]
"#;

/// The `[radio]` section as `--migrate-config` adds it (version 9).
const RADIO_SECTION: &str = r#"
[radio]
# Internet radio: stations found in the radio-browser.info directory (asked
# only when you search in the app, and only with [downloads] enabled) or
# added by their stream address. mpv (apk add mpv) receives and decodes the
# stream; prmpd plays it like music (5.1 upmix, volume, lights).
enabled = true
# TCP ports mpv may connect to for streams (the sandbox blocks all others).
# Many stations use ports besides 80 and 443.
tcp_ports = [80, 443, 8000, 8080, 8443, 8888, 9000]
# The directory server: "auto" (one of those all.api.radio-browser.info
# names) or a host name such as "de1.api.radio-browser.info".
directory = "auto"
"#;

pub const WEB_SECTION: &str = r#"
[web]
# Web pages on the TV (sites with live streams of their own, e.g. football):
# Chromium full screen in cage (apk add chromium cage wlr-randr seatd; the
# prmp user in the seat group, seatd running). DRM-protected streams do not
# play.
enabled = false
browser = "chromium"
compositor = "cage"
# Sets the display mode inside cage; "" leaves the TV's preferred mode.
randr = "wlr-randr"
# The display mode for web pages: a Pi draws 4K too slowly.
mode = "1920x1080@50"
# More browser options, e.g. ["--alsa-output-device=default"].
args = []
# TCP ports the browser may connect to (the sandbox blocks all others).
tcp_ports = [80, 443]
"#;

/// The `[input]` section, added by the migration to version 26, as it
/// was until version 29.
const INPUT_SECTION_26: &str = r#"
[input]
# Remote controls connected to the player itself: a Bluetooth
# remote, paired with bluetoothctl, or a USB one. prmpd takes their keys
# (the user it runs as needs the group "input"); they do what the TV
# remote's keys do, and also switch the TV on and off (power), set the
# volume and show subtitles. The app's Settings assign keys to actions.
enabled = true
# Which input devices: their names, or parts of them (the log names each
# remote control it takes); empty: every Bluetooth input device.
devices = []
# Keys the player does not know by itself, such as a remote's app keys:
# the log names each key that does nothing ("KEY_… (code)"); give it one of
# the player's key names: app1 to app4, home, settings, info, subtitles,
# power. E.g.:
# keys = { KEY_PROG1 = "app1", "217" = "app2" }
"#;

/// The `[input]` section as it is since version 30.
pub const INPUT_SECTION: &str = r#"
[input]
# Remote controls connected to the player itself: a Bluetooth
# remote, paired with bluetoothctl, or a USB one. prmpd takes their keys
# (the user it runs as needs the group "input"); they do what the TV
# remote's keys do, and also switch the TV on and off (power), set the
# volume and show subtitles.
enabled = true
# Which input devices: their names, or parts of them (the log names each
# remote control it takes); empty: every Bluetooth input device.
devices = []
# What keys do, on the TV's remote and on the player's own: a key
# and an action, some with a value; "_long" behind the key: held down.
# `prmpctl keys learn` says what a key is called, `prmpctl keys actions`
# lists what keys can do. What is assigned in the app or with prmpctl goes
# before what is said here. E.g.:
# keys = { red = "info_page", app1 = "channel:Arte", app1_long = "radio" }
# Seconds the digits of a channel number wait for more (0.5 to 10).
# number_wait = 2.0
# Seconds a key is held for a long press (0.3 to 3).
# long_press = 0.6
"#;

/// The names keys had in `[input] keys` until version 29, where a Linux key
/// was given one of them; since 30 it is given an action, such as acting
/// as that key.
const V30_KEYS: [&str; 22] = [
    "up",
    "down",
    "left",
    "right",
    "select",
    "back",
    "volume_up",
    "volume_down",
    "mute",
    "red",
    "green",
    "yellow",
    "blue",
    "power",
    "home",
    "settings",
    "info",
    "subtitles",
    "app1",
    "app2",
    "app3",
    "app4",
];

/// 29 → 30 on the text: `[input] keys` gives actions (`"app1"` becomes
/// `"key:app1"`), and the comments say so.
fn v30_input_text(text: &str) -> String {
    let comment = |s: &'static str, from: &str| -> &'static str {
        let at = s.find(from).unwrap_or(0);
        &s[at..]
    };
    let (old, new) =
        (comment(INPUT_SECTION_26, "# Keys the player does not know"), comment(INPUT_SECTION, "# What keys do, on"));
    let mut in_keys = false;
    let mut in_input = false;
    let lines: Vec<String> = text
        .lines()
        .map(|l| {
            if let Some(h) = header_name(l) {
                in_input = h == "input";
                in_keys = h == "input.keys";
            }
            let t = l.trim_start();
            if t.starts_with('#') || !(in_input || in_keys || t.starts_with("input.")) {
                return l.to_string();
            }
            let mut out = String::new();
            for (i, part) in l.split('=').enumerate() {
                if i > 0 {
                    out.push('=');
                }
                let value = part.trim_start();
                let old = V30_KEYS.iter().find(|k| {
                    ['"', '\'']
                        .iter()
                        .any(|q| value.strip_prefix(*q).is_some_and(|v| v.starts_with(&format!("{k}{q}"))))
                });
                match old {
                    Some(_) if i > 0 => {
                        out.push_str(&part[..part.len() - value.len()]);
                        out.push_str(&value[..1]);
                        out.push_str("key:");
                        out.push_str(&value[1..]);
                    }
                    _ => out.push_str(part),
                }
            }
            out
        })
        .collect();
    let mut out = lines.join("\n");
    if text.ends_with('\n') {
        out.push('\n');
    }
    out = out.replace(
        " set the\n# volume and show subtitles. The app's Settings assign keys to actions.\n",
        " set the\n# volume and show subtitles.\n",
    );
    if out.contains(old) { out.replace(old, new) } else { add_to_section(&out, "input", new) }
}

/// The `[info_pages]` section, added by the migration to version 29 (and
/// in the example configuration).
pub const INFO_PAGES_SECTION: &str = r#"
[info_pages]
# Pages on the TV with the weather, football, fuel prices and motorway
# closures, put together in the app and shown at the press of a
# button. What they show is fetched only while a page is on the TV or
# looked at in the app; the providers get the places and leagues chosen
# there, nothing else. Needs [downloads].
enabled = true
"#;

/// The `[photos]` section, added by the migration to version 32 (and in the
/// example configuration).
pub const PHOTOS_SECTION: &str = r#"
[photos]
# Photos on this host, shown as slideshows on the TV and looked at in the
# app: a folder with folders of photos (JPEG, PNG, WebP; HEIC and AVIF
# with ffmpeg). They are only read; albums are lists of photos in files
# of their own (docs/PHOTO-ALBUMS.md).
enabled = false
path = ""
# The folder with the albums (default: "albums" in the metadata folder).
# albums = "/srv/photo-albums"
# The folder in path for new photos the app uploads from a phone: the
# only one prmpd writes to. Nothing in it is changed or removed. "":
# phones cannot upload.
uploads = "Uploads"
"#;

const TV_SECTION: &str = r#"
[tv]
# Live TV (IPTV), played by mpv with the [video] settings. Channels come
# from an M3U playlist (e.g. your provider's), imported with
# `prmpctl tv import FILE` or from the app.
enabled = false
# TCP ports mpv may connect to for http://, https:// or rtsp:// channels
# (the sandbox blocks all others). Multicast channels (udp://, rtp://)
# need none.
tcp_ports = []
"#;

/// The format version of a parsed file (none: 1).
fn file_version(t: &toml::Table) -> anyhow::Result<u32> {
    let v = match t.get("version") {
        None => 1,
        Some(toml::Value::Integer(v)) if *v >= 1 => *v as u32,
        Some(_) => anyhow::bail!("version must be a positive number"),
    };
    anyhow::ensure!(
        v <= CONFIG_VERSION,
        "the file is for a newer prmpd (format version {v}; this one reads up to {CONFIG_VERSION})"
    );
    Ok(v)
}

/// Bring a parsed file of version `from` up to [`CONFIG_VERSION`], one
/// version at a time. Settings that were renamed or moved are carried over.
fn migrate_table(t: &mut toml::Table, from: u32) {
    migrate_table_to(t, from, CONFIG_VERSION)
}

/// [`migrate_table`] up to version `to` (the tests check one step at a time).
fn migrate_table_to(t: &mut toml::Table, from: u32, to: u32) {
    for v in from..to {
        match v {
            // 1 → 2: the [tv] section is new; nothing renamed.
            1 => {}
            // 3 → 4: [lights] zigbee_* are new; nothing renamed.
            3 => {}
            // 5 → 6: [metadata] and [recordings] are new; nothing renamed
            // (the text gets them with comments, so the table does too).
            5 => {
                for (name, text) in [("metadata", METADATA_SECTION), ("recordings", RECORDINGS_SECTION)] {
                    if !t.contains_key(name)
                        && let Ok(mut s) = toml::from_str::<toml::Table>(text)
                        && let Some(v) = s.remove(name)
                    {
                        t.insert(name.into(), v);
                    }
                }
            }
            // 6 → 7: [online_video] is new; nothing renamed.
            6 => {
                if !t.contains_key("online_video")
                    && let Ok(mut s) = toml::from_str::<toml::Table>(ONLINE_VIDEO_SECTION)
                    && let Some(v) = s.remove("online_video")
                {
                    t.insert("online_video".into(), v);
                }
            }
            // 7 → 8: [downloads] is new; nothing renamed.
            7 => {
                if !t.contains_key("downloads")
                    && let Ok(mut s) = toml::from_str::<toml::Table>(DOWNLOADS_SECTION)
                    && let Some(v) = s.remove("downloads")
                {
                    t.insert("downloads".into(), v);
                }
            }
            // 8 → 9: [radio] is new; nothing renamed.
            8 => {
                if !t.contains_key("radio")
                    && let Ok(mut s) = toml::from_str::<toml::Table>(RADIO_SECTION)
                    && let Some(v) = s.remove("radio")
                {
                    t.insert("radio".into(), v);
                }
            }
            // 9 → 10: the distribution's mpv, the old default, becomes
            // "auto" (prmp's Raspberry Pi build when it is installed).
            9 => {
                if let Some(m) = t.get_mut("mpv").and_then(|m| m.as_table_mut())
                    && m.get("program").and_then(|p| p.as_str()) == Some(SYSTEM_MPV)
                {
                    m.insert("program".into(), toml::Value::String("auto".into()));
                }
            }
            // 10 → 11: [mpv.profiles] is new (optional); nothing renamed.
            // 11 → 12: profile "software-hd" split off "software"; only the
            // comment that lists the profiles changes. 13 → 14: [mpv]
            // file_args is new (optional); nothing renamed. 14 → 15: [mpv]
            // hdr_mode is new (optional); nothing renamed. 15 → 16: [cec]
            // tv_on and tv_on_wait_ms are new (optional). 17 → 18: [web]
            // zoom and stream_limit are new (optional). 20 → 21: [live_tv]
            // teletext is new (optional, on). 21 → 22: [online_video]
            // cookies is new (optional).
            10 | 11 | 13 | 14 | 15 | 17 | 20 | 21 => {}
            // 23 → 24: [online_video] mediathek is new (optional, on).
            // 24 → 25: [mpv] audio_description is new (optional, off).
            23 | 24 => {}
            // 25 → 26: [input] is new (the text gets it with comments).
            25 => {
                if !t.contains_key("input")
                    && let Ok(mut s) = toml::from_str::<toml::Table>(INPUT_SECTION_26)
                    && let Some(v) = s.remove("input")
                {
                    t.insert("input".into(), v);
                }
            }
            // 26 → 27: [cec] tv_on_idle is new (optional, "blank").
            // 27 → 28: [audio] volume_on_tv is new (optional, true).
            26 | 27 => {}
            // 28 → 29: [info_pages] is new (the text gets it with
            // comments).
            28 => {
                if !t.contains_key("info_pages")
                    && let Ok(mut s) = toml::from_str::<toml::Table>(INFO_PAGES_SECTION)
                    && let Some(v) = s.remove("info_pages")
                {
                    t.insert("info_pages".into(), v);
                }
            }
            // 32 → 33: [photos] libraries is new (optional, "Libraries").
            32 => {}
            // 31 → 32: [photos] is new.
            31 => {
                if !t.contains_key("photos")
                    && let Ok(mut s) = toml::from_str::<toml::Table>(PHOTOS_SECTION)
                    && let Some(v) = s.remove("photos")
                {
                    t.insert("photos".into(), v);
                }
            }
            // 33 → 34: online videos in the largest size first; the
            // decoder no longer drops pictures (profile "software").
            // [online_video] mediathek_srg is new (optional, on).
            33 => {
                if let Some(o) = t.get_mut("online_video").and_then(|o| o.as_table_mut())
                    && o.get("format").and_then(|f| f.as_str()) == Some(ONLINE_VIDEO_FORMAT_20)
                {
                    o.insert("format".into(), toml::Value::String(ONLINE_VIDEO_FORMAT.into()));
                }
                if let Some(p) = t.get_mut("mpv").and_then(|m| m.get_mut("profiles")).and_then(|p| p.as_table_mut())
                    && p.get("software").is_some_and(is_software_12)
                {
                    p.remove("software");
                }
            }
            // 29 → 30: `[input] keys` gives a key an action, not the name
            // of a key it stands for.
            29 => {
                let keys = t.get_mut("input").and_then(|i| i.get_mut("keys")).and_then(|k| k.as_table_mut());
                for (_, v) in keys.into_iter().flatten() {
                    if let Some(k) = v.as_str().filter(|k| V30_KEYS.contains(k)) {
                        *v = toml::Value::String(format!("key:{k}"));
                    }
                }
            }
            // 22 → 23: `[cec] volume_target = "tv"`, the old default,
            // becomes "auto" (the same but for Panasonic TVs).
            22 => {
                if let Some(c) = t.get_mut("cec").and_then(|c| c.as_table_mut())
                    && c.get("volume_target").and_then(|v| v.as_str()) == Some("tv")
                {
                    c.insert("volume_target".into(), toml::Value::String("auto".into()));
                }
            }
            // 18 → 19: [recordings] is switched on by `enabled`, like the
            // other parts; before, by its path.
            18 => {
                let on = v19_recordings_on(t);
                if let Some(r) = t.get_mut("recordings").and_then(|r| r.as_table_mut()) {
                    r.entry("enabled").or_insert(toml::Value::Boolean(on));
                }
            }
            // 19 → 20: online videos in VP9 up to 1080p at 30 fps; HD
            // streams keep the deblocking (profile "software-hd-local").
            19 => {
                if let Some(o) = t.get_mut("online_video").and_then(|o| o.as_table_mut())
                    && o.get("format").and_then(|f| f.as_str()) == Some(ONLINE_VIDEO_FORMAT_19)
                {
                    o.insert("format".into(), toml::Value::String(ONLINE_VIDEO_FORMAT_20.into()));
                }
                if let Some(p) = t.get_mut("mpv").and_then(|m| m.get_mut("profiles")).and_then(|p| p.as_table_mut()) {
                    match v20_software_hd(p) {
                        V20SoftwareHd::Unset => {}
                        V20SoftwareHd::Default => {
                            p.remove("software-hd");
                        }
                        V20SoftwareHd::Own => {
                            p.entry("software-hd-local").or_insert(toml::Value::Array(vec![]));
                        }
                    }
                }
            }
            // 16 → 17: [web] is new (the text gets it with comments).
            16 => {
                if !t.contains_key("web")
                    && let Ok(mut s) = toml::from_str::<toml::Table>(WEB_SECTION)
                    && let Some(v) = s.remove("web")
                {
                    t.insert("web".into(), v);
                }
            }
            // 12 → 13: [music], [video] and [lights] are switched on and
            // off by `enabled`, like the other parts; before, music was
            // always on, videos by a path, lights by a stick or a broker.
            12 => {
                for (sec, on) in [("video", v13_video_on(t)), ("lights", v13_lights_on(t))] {
                    let s = t.entry(sec).or_insert_with(|| toml::Value::Table(toml::Table::new()));
                    if let Some(s) = s.as_table_mut() {
                        s.entry("enabled").or_insert(toml::Value::Boolean(on));
                    }
                }
                let m = t.entry("music").or_insert_with(|| toml::Value::Table(toml::Table::new()));
                if let Some(m) = m.as_table_mut() {
                    m.entry("enabled").or_insert(toml::Value::Boolean(true));
                }
            }
            // 4 → 5: sections named after what they configure.
            4 => {
                for (old, new) in V5_SECTIONS {
                    if let Some(toml::Value::Table(old)) = t.remove(*old) {
                        let dst = t.entry(*new).or_insert_with(|| toml::Value::Table(toml::Table::new()));
                        if let Some(dst) = dst.as_table_mut() {
                            for (k, v) in old {
                                dst.entry(k).or_insert(v);
                            }
                        }
                    }
                }
                for ((sec, key), (new_sec, new_key)) in V5_KEYS {
                    let moved = t.get_mut(*sec).and_then(|c| c.as_table_mut()).and_then(|c| c.remove(*key));
                    if let Some(m) = moved {
                        let dst = t.entry(*new_sec).or_insert_with(|| toml::Value::Table(toml::Table::new()));
                        if let Some(dst) = dst.as_table_mut() {
                            dst.entry(*new_key).or_insert(m);
                        }
                    }
                }
            }
            // 2 → 3: [cec] idle_standby_minutes became [display] idle_off_minutes.
            2 => {
                let moved =
                    t.get_mut("cec").and_then(|c| c.as_table_mut()).and_then(|c| c.remove("idle_standby_minutes"));
                if let Some(m) = moved {
                    let d = t.entry("display").or_insert_with(|| toml::Value::Table(toml::Table::new()));
                    if let Some(d) = d.as_table_mut() {
                        d.entry("idle_off_minutes").or_insert(m);
                    }
                }
            }
            // 30 → 31: [cec] on_tv_standby is called tv_standby, like the
            // rest of what follows the TV.
            30 => {
                if let Some(c) = t.get_mut("cec").and_then(|c| c.as_table_mut())
                    && let Some(m) = c.remove("on_tv_standby")
                {
                    c.entry("tv_standby").or_insert(m);
                }
            }
            _ => unreachable!("no migration from version {v}"),
        }
    }
    t.insert("version".into(), toml::Value::Integer(to as i64));
}

/// The same changes on the file's text, keeping its comments and layout.
fn migrate_text(text: &str, from: u32) -> String {
    migrate_text_to(text, from, CONFIG_VERSION)
}

/// [`migrate_text`] up to version `to`.
fn migrate_text_to(text: &str, from: u32, to: u32) -> String {
    let mut out = text.to_string();
    for v in from..to {
        match v {
            1 => {
                // [live_tv]: a newer file without its version line.
                if !has_section(&out, "live_tv") {
                    add_section(&mut out, "tv", TV_SECTION);
                }
            }
            2 => out = move_idle_minutes(&out),
            3 => out = add_zigbee_keys(&out),
            4 => out = restructure(&out, V5_SECTIONS, V5_KEYS, V5_COMMENTS),
            5 => {
                for (name, text) in [("metadata", METADATA_SECTION), ("recordings", RECORDINGS_SECTION)] {
                    add_section(&mut out, name, text);
                }
            }
            6 => add_section(&mut out, "online_video", ONLINE_VIDEO_SECTION),
            7 => add_section(&mut out, "downloads", DOWNLOADS_SECTION),
            8 => add_section(&mut out, "radio", RADIO_SECTION),
            9 => out = auto_mpv(&out),
            10 => out = add_to_section(&out, "mpv", &mpv_profiles_comment()),
            11 => out = out.replace(MPV_PROFILES_COMMENT_11, &mpv_profiles_comment()),
            13 => out = add_to_section(&out, "mpv", FILE_ARGS_COMMENT),
            14 => out = add_to_section(&out, "mpv", HDR_MODE_COMMENT),
            15 => out = add_to_section(&out, "cec", TV_ON_COMMENT),
            17 => out = add_to_section(&out, "web", WEB_ZOOM_COMMENT),
            20 => out = add_to_section(&out, "live_tv", TELETEXT_COMMENT),
            21 => out = add_to_section(&out, "online_video", COOKIES_COMMENT),
            22 => out = auto_volume_target(&out),
            23 => out = add_to_section(&out, "online_video", MEDIATHEK_COMMENT),
            24 => out = add_to_section(&out, "mpv", AUDIO_DESCRIPTION_COMMENT),
            26 => out = add_tv_on_idle(&out),
            27 => out = add_to_section(&out, "audio", VOLUME_ON_TV_COMMENT),
            25 => add_section(&mut out, "input", INPUT_SECTION_26),
            28 => add_section(&mut out, "info_pages", INFO_PAGES_SECTION),
            29 => out = v30_input_text(&out),
            31 => add_section(&mut out, "photos", PHOTOS_SECTION),
            32 => {
                out = photos_comments_33(&out);
                out = add_to_section(&out, "photos", LIBRARIES_COMMENT);
            }
            33 => {
                out = out.replace(ONLINE_VIDEO_FORMAT_COMMENT_20, ONLINE_VIDEO_FORMAT_COMMENT);
                out = out.replace(
                    &format!("format = \"{ONLINE_VIDEO_FORMAT_20}\""),
                    &format!("format = \"{ONLINE_VIDEO_FORMAT}\""),
                );
                out = out.replace(MPV_PROFILES_COMMENT_20, &mpv_profiles_comment());
                out = v34_profiles_text(&out);
                out = add_to_section(&out, "online_video", MEDIATHEK_SRG_COMMENT);
            }
            30 => {
                out = out.replace("on_tv_standby", "tv_standby");
                for (old, new) in V31_COMMENTS {
                    out = out.replace(old, new);
                }
            }
            18 => {
                // A file without the section keeps recording off (the default).
                if has_section(&out, "recordings") {
                    let on = v19_recordings_on(&toml::from_str(&out).unwrap_or_default());
                    out = out.replace(RECORDINGS_COMMENT_18, RECORDINGS_COMMENT_19);
                    out = add_enabled(&out, "recordings", on, V19_RECORDINGS_COMMENT);
                }
            }
            19 => {
                out = out.replace(ONLINE_VIDEO_FORMAT_COMMENT_19, ONLINE_VIDEO_FORMAT_COMMENT_20);
                out = out.replace(
                    &format!("format = \"{ONLINE_VIDEO_FORMAT_19}\""),
                    &format!("format = \"{ONLINE_VIDEO_FORMAT_20}\""),
                );
                out = out.replace(MPV_PROFILES_COMMENT_12, &mpv_profiles_comment());
                out = v20_profiles_text(&out);
            }
            16 => add_section(&mut out, "web", WEB_SECTION),
            12 => {
                let t: toml::Table = toml::from_str(&out).unwrap_or_default();
                let (video, lights) = (v13_video_on(&t), v13_lights_on(&t));
                out = add_enabled(&out, "music", true, V13_MUSIC_COMMENT);
                out = add_enabled(&out, "video", video, V13_VIDEO_COMMENT);
                out = add_enabled(&out, "lights", lights, V13_LIGHTS_COMMENT);
            }
            _ => unreachable!("no migration from version {v}"),
        }
    }
    set_version_line(&out, to)
}

/// Whether the file has section `name`, in any way TOML allows: `[name]`
/// (with a comment behind it, or quoted), `name.key = …` or `name = {…}`.
fn has_section(text: &str, name: &str) -> bool {
    match toml::from_str::<toml::Table>(text) {
        Ok(t) => t.contains_key(name),
        Err(_) => text.lines().any(|l| header_name(l).as_deref() == Some(name)),
    }
}

/// Add a new section at the end, unless the file has it.
fn add_section(text: &mut String, name: &str, section: &str) {
    if has_section(text, name) {
        return;
    }
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(section);
}

/// 12 → 13: whether a file of version 12 had videos (a path) …
fn v13_video_on(t: &toml::Table) -> bool {
    t.get("video").and_then(|v| v.get("path")).and_then(|p| p.as_str()).is_some_and(|p| !p.trim().is_empty())
}

/// … and lights (a stick or a broker), as `enabled` says from 13 on.
fn v13_lights_on(t: &toml::Table) -> bool {
    let l = t.get("lights");
    let set = |k: &str| l.and_then(|l| l.get(k)).and_then(|v| v.as_str()).is_some_and(|v| !v.trim().is_empty());
    set("zigbee_device") || set("mqtt_host")
}

/// The default `[online_video] format`: of the largest size up to 1080p,
/// VP9 at 30 fps, which the Pi 5 decodes in software and which looks
/// clearly better than YouTube's H.264; else H.264 of that size (60 fps).
pub const ONLINE_VIDEO_FORMAT: &str = "(bestvideo[height>720][height<=1080][fps<=30][vcodec~='^vp0?9']/bestvideo[height>720][height<=1080][vcodec^=avc1]/bestvideo[height>480][height<=1080][fps<=30][vcodec~='^vp0?9']/bestvideo[height>480][height<=1080][vcodec^=avc1]/bestvideo[height<=1080][fps<=30][vcodec~='^vp0?9'])+bestaudio/best[height<=1080]";
/// The default of versions 20 to 33: a video at 60 fps has VP9 at 30 fps
/// only up to 480p, which this took before H.264 in 1080p. 33 → 34
/// replaces it.
const ONLINE_VIDEO_FORMAT_20: &str = "bestvideo[height<=1080][fps<=30][vcodec~='^vp0?9']+bestaudio/bestvideo[height<=1080][vcodec^=avc1]+bestaudio/best[height<=1080]";
/// The default until version 19 (H.264 only); 19 → 20 replaces it.
const ONLINE_VIDEO_FORMAT_19: &str = "bestvideo[height<=1080][vcodec^=avc1]+bestaudio/best[height<=1080]";
const ONLINE_VIDEO_FORMAT_COMMENT_19: &str = "\
# Which format to play (yt-dlp format selection). The Pi 5 decodes only HEVC
# in hardware; H.264 up to 1080p plays well, VP9 and AV1 do not.
";
const ONLINE_VIDEO_FORMAT_COMMENT_20: &str = "\
# Which format to play (yt-dlp format selection). The Pi 5 decodes only HEVC
# in hardware (YouTube has none), the others in software: VP9 up to 1080p at
# 30 fps (looks better than YouTube's H.264), else H.264 up to 1080p.
# AV1 and VP9 at 60 fps are more work.
";
const ONLINE_VIDEO_FORMAT_COMMENT: &str = "\
# Which format to play (yt-dlp format selection). The Pi 5 decodes only HEVC
# in hardware (YouTube has none), the others in software. Of the largest size
# up to 1080p: VP9 at 30 fps (looks better than YouTube's H.264), else H.264
# (videos at 60 fps). AV1 and VP9 at 60 fps are more work.
";

/// `[mpv.profiles] software` as prmpd had it from version 12 to 33: the
/// decoder dropped pictures too when it was late, which mpv's manual
/// advises against.
const SOFTWARE_12: [&str; 2] = ["--vd-lavc-threads=4", "--framedrop=decoder+vo"];

/// 33 → 34 on the text: a `software = …` line of `[mpv.profiles]` that is
/// prmpd's old value removed.
fn v34_profiles_text(text: &str) -> String {
    let t: toml::Table = toml::from_str(text).unwrap_or_default();
    let software = t.get("mpv").and_then(|m| m.get("profiles")).and_then(|p| p.get("software"));
    if !software.is_some_and(is_software_12) {
        return text.to_string();
    }
    let mut section = None;
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        if let Some(h) = header_name(line) {
            section = Some(h);
        }
        let own = line.trim_start().strip_prefix("software").is_some_and(|r| r.trim_start().starts_with('='));
        // (A list over several lines stays, and is then the user's own.)
        if section.as_deref() == Some("mpv.profiles") && own && line.contains(']') {
            continue;
        }
        out.push_str(line);
    }
    out
}

fn is_software_12(v: &toml::Value) -> bool {
    v.as_array().is_some_and(|a| a.iter().map(|x| x.as_str()).eq(SOFTWARE_12.map(Some)))
}

/// 19 → 20: `[mpv.profiles] software-hd` until version 19 (the deblocking
/// skipped for all software-decoded HD, streams too).
const SOFTWARE_HD_19: [&str; 2] = ["--vd-lavc-skiploopfilter=all", "--vd-lavc-fast"];

enum V20SoftwareHd {
    Unset,
    /// Set as prmpd had it: dropped (now split in two).
    Default,
    /// Set otherwise: it stands for all HD as before, so the new
    /// "software-hd-local" adds nothing (`[]`).
    Own,
}

fn v20_software_hd(profiles: &toml::Table) -> V20SoftwareHd {
    match profiles.get("software-hd").and_then(|v| v.as_array()) {
        None => V20SoftwareHd::Unset,
        Some(a) if a.iter().map(|v| v.as_str()).eq(SOFTWARE_HD_19.iter().map(|s| Some(*s))) => V20SoftwareHd::Default,
        Some(_) => V20SoftwareHd::Own,
    }
}

/// 19 → 20 on the text: the `software-hd = …` line of `[mpv.profiles]`
/// removed (prmpd's old value) or followed by `software-hd-local = []`.
fn v20_profiles_text(text: &str) -> String {
    let t: toml::Table = toml::from_str(text).unwrap_or_default();
    let Some(p) = t.get("mpv").and_then(|m| m.get("profiles")).and_then(|p| p.as_table()) else {
        return text.to_string();
    };
    let what = v20_software_hd(p);
    if matches!(what, V20SoftwareHd::Unset)
        || (matches!(what, V20SoftwareHd::Own) && p.contains_key("software-hd-local"))
    {
        return text.to_string();
    }
    let is_key = |l: &str, key: &str| {
        let l = l.trim_start();
        l.strip_prefix(key).is_some_and(|r| r.trim_start().starts_with('='))
    };
    let mut section = None;
    let mut out = Vec::new();
    for line in text.lines() {
        if let Some(h) = header_name(line) {
            section = Some(h);
        }
        if section.as_deref() == Some("mpv.profiles") && is_key(line, "software-hd") {
            match what {
                V20SoftwareHd::Default => continue,
                _ => {
                    out.push(line.to_string());
                    out.push("software-hd-local = []".to_string());
                    continue;
                }
            }
        }
        out.push(line.to_string());
    }
    let mut s = out.join("\n");
    if text.ends_with('\n') {
        s.push('\n');
    }
    s
}

/// 18 → 19: whether a file of version 18 recorded (a path), as `enabled`
/// says from 19 on.
fn v19_recordings_on(t: &toml::Table) -> bool {
    t.get("recordings").and_then(|v| v.get("path")).and_then(|p| p.as_str()).is_some_and(|p| !p.trim().is_empty())
}

/// 18 → 19: the section's comment as version 18 wrote it, and as it reads
/// with `enabled` (the path no longer switches recording on).
const RECORDINGS_COMMENT_18: &str =
    "# Live TV recordings, stored as sent (MPEG-TS, no transcoding). Set a\n# folder to switch recording on.\n";
const RECORDINGS_COMMENT_19: &str = "# Live TV recordings, stored as sent (MPEG-TS, no transcoding).\n";
const V19_RECORDINGS_COMMENT: &str = "# Recording live TV programmes (needs [live_tv] and a path).";

const V13_MUSIC_COMMENT: &str = "# The music library. false: no Music tab, and no path needed.";
const V13_VIDEO_COMMENT: &str = "# The video library (Films tab); needs a path.";
const V13_LIGHTS_COMMENT: &str = "# Zigbee lights (Lights tab); needs zigbee_device or mqtt_host.";

/// 12 → 13: `enabled = <on>` as the first setting of section `name` (the
/// section is added at the end if the file has none). A switch the file
/// has, however it is written, stays as it is.
fn add_enabled(text: &str, name: &str, on: bool, comment: &str) -> String {
    let t: toml::Table = toml::from_str(text).unwrap_or_default();
    if t.get(name).is_some_and(|s| s.get("enabled").is_some()) {
        return text.to_string();
    }
    let lines: Vec<&str> = text.lines().collect();
    let header = lines.iter().position(|l| header_name(l).as_deref() == Some(name));
    if header.is_none() && t.contains_key(name) {
        return add_enabled_inline(text, name, on);
    }
    let block = format!("{comment}\nenabled = {on}");
    let out: Vec<String> = match header {
        Some(h) => {
            // Right under the header: what the section is, then its settings.
            let mut o: Vec<String> = lines[..=h].iter().map(|l| l.to_string()).collect();
            o.extend(block.lines().map(String::from));
            o.extend(lines[h + 1..].iter().map(|l| l.to_string()));
            o
        }
        None => {
            let mut o: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
            if o.last().is_some_and(|l| !l.trim().is_empty()) {
                o.push(String::new());
            }
            o.push(format!("[{name}]"));
            o.extend(block.lines().map(String::from));
            o
        }
    };
    let mut s = out.join("\n");
    if text.ends_with('\n') || header.is_none() {
        s.push('\n');
    }
    s
}

/// [`add_enabled`] for a section without a header of its own:
/// `name.key = …` lines (a line above the first), or `name = {…}`.
fn add_enabled_inline(text: &str, name: &str, on: bool) -> String {
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let first = lines.iter().position(|l| {
        let rest = l.trim_start().strip_prefix(name).map(str::trim_start);
        rest.is_some_and(|r| r.starts_with('.') || r.starts_with('='))
    });
    let Some(i) = first else { return text.to_string() };
    if lines[i].trim_start()[name.len()..].trim_start().starts_with('.') {
        lines.insert(i, format!("{name}.enabled = {on}"));
    } else if let Some((key, table)) = lines[i].split_once('{') {
        let comma = if table.trim_start().starts_with('}') { " " } else { "," };
        lines[i] = format!("{key}{{ enabled = {on}{comma}{table}");
    }
    let mut s = lines.join("\n");
    if text.ends_with('\n') {
        s.push('\n');
    }
    s
}

/// 9 → 10: `program = "/usr/bin/mpv"` in `[mpv]` becomes "auto".
fn auto_mpv(text: &str) -> String {
    let lines: Vec<String> = text.lines().map(String::from).collect();
    let mut out = Vec::with_capacity(lines.len() + 2);
    for (i, l) in lines.iter().enumerate() {
        let is_old = l.split_once('=').is_some_and(|(k, v)| {
            k.trim() == "program" && v.trim().trim_matches('"') == SYSTEM_MPV && v.trim().starts_with('"')
        });
        if is_old && section_of(&lines, i).as_deref() == Some("mpv") {
            out.push(MPV_AUTO_COMMENT.to_string());
            out.push("program = \"auto\"".to_string());
        } else {
            out.push(l.clone());
        }
    }
    let mut s = out.join("\n");
    if text.ends_with('\n') {
        s.push('\n');
    }
    s
}

const MPV_AUTO_COMMENT: &str = "# \"auto\": prmp's mpv for the Raspberry Pi 5 (apk prmp-mpv-rpi, hardware\n# HEVC decoding) if installed, else /usr/bin/mpv.";

/// 13 → 14: `[mpv] file_args`, documented (commented out) after the
/// section's last setting.
pub const FILE_ARGS_COMMENT: &str = "\
# Options only for videos from files: the library's films and disc images,
# and recordings (not live TV, radio or online videos); after the args above.
# E.g. fewer, larger reads from a disk that is heard when it reads:
# file_args = [\"--cache=yes\", \"--demuxer-max-bytes=1GiB\", \"--demuxer-hysteresis-secs=30\", \"--demuxer-max-back-bytes=128MiB\"]
";

/// 14 → 15: `[mpv] hdr_mode`, documented (commented out) after the
/// section's last setting.
pub const HDR_MODE_COMMENT: &str = "\
# HDR videos (UHD Blu-ray, HLG broadcasts): \"convert\" (mpv converts them to
# SDR) or \"passthrough\" (the Raspberry Pi's video plane shows them
# unconverted and the TV is told they are HDR; needs prmp-mpv-rpi and a TV
# that announces that kind of HDR, HDR10 or HLG, else they are converted).
# hdr_mode = \"convert\"
";

/// 17 → 18: `[web] zoom` and `stream_limit`, documented (commented out)
/// after the section's last setting.
pub const WEB_ZOOM_COMMENT: &str = "\
# The pages' size: \"auto\" (by the display's height: 125 % at 1080 lines,
# 250 % at 2160) or a percentage; changed for each site from the app.
# zoom = \"auto\"
# The largest picture of a stream handed to mpv: \"auto\" (up to the TV's
# largest mode, and up to 1920x1080 unless it is HEVC, which the Pi decodes
# in hardware), \"none\" (the best the stream has) or a size, e.g.
# \"1920x1080\" or \"1280x720@50\".
# stream_limit = \"auto\"
";

/// 20 → 21: `[live_tv] teletext`, documented (commented out) after the
/// section's last setting.
pub const TELETEXT_COMMENT: &str = "\
# Teletext for the channel playing, in the app and on the TV: read
# from the channel's stream over a second connection (needs ffmpeg), or from
# the broadcaster's web site where there is one (Das Erste, WDR, NDR, SWR, SR,
# ORF; needs [downloads]). false: none.
# teletext = true
";

/// `[mpv] audio_description`, documented (commented out).
pub const AUDIO_DESCRIPTION_COMMENT: &str = "\
# Where a programme or film also has an audio description (for the blind)
# or another version for accessibility, such as clear speech, it starts
# with the ordinary sound; true starts with the audio description instead.
# The sound can always be changed in the app while it plays.
# audio_description = false
";

/// 23 → 24: `[online_video] mediathek`, documented (commented out).
pub const MEDIATHEK_COMMENT: &str = "\
# Search in the public broadcasters' Mediatheken (ARD, ZDF, arte, 3sat,
# ORF, SRF and more) through MediathekViewWeb's index
# (mediathekviewweb.de); the programmes then play from the broadcasters.
# mediathek = true
";

/// 33 → 34: `[online_video] mediathek_srg`, documented (commented out).
pub const MEDIATHEK_SRG_COMMENT: &str = "\
# That search also asks Swiss television itself (SRG SSR: Play SRF and its
# sisters): srf (German), rts (French), rsi (Italian), rtr (Romansh); []: none.
# The index above has only those of its programmes that play everywhere.
# mediathek_srg = [\"srf\", \"rts\", \"rsi\", \"rtr\"]
";

/// 22 → 23: `[cec] volume_target = "tv"` becomes "auto", with its new
/// comment in place of the old one.
fn auto_volume_target(text: &str) -> String {
    let lines: Vec<String> = text.lines().map(String::from).collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len() + 3);
    for (i, l) in lines.iter().enumerate() {
        let in_cec = section_of(&lines, i).as_deref() == Some("cec");
        if in_cec && l.trim() == VOLUME_TARGET_COMMENT_22 {
            continue;
        }
        let is_tv = l
            .split_once('=')
            .is_some_and(|(k, v)| k.trim() == "volume_target" && v.split('#').next().unwrap_or("").trim() == "\"tv\"");
        if in_cec && is_tv {
            out.push(VOLUME_TARGET_COMMENT.to_string());
            out.push("volume_target = \"auto\"".to_string());
        } else {
            out.push(l.clone());
        }
    }
    let mut s = out.join("\n");
    if text.ends_with('\n') {
        s.push('\n');
    }
    s
}

const VOLUME_TARGET_COMMENT_22: &str = "# \"tv\" or \"audio_system\": where volume keys are sent.";
const VOLUME_TARGET_COMMENT: &str = "\
# Where volume keys are sent: \"tv\", \"audio_system\" (the soundbar or\n\
# receiver), or \"auto\": the TV, but the audio system for a Panasonic TV,\n\
# which takes volume keys from players without acting on them.";

/// 21 → 22: `[online_video] cookies`, documented (commented out).
pub const COOKIES_COMMENT: &str = "\
# A cookie file for yt-dlp, exported from a browser signed in to
# YouTube (Netscape format, e.g. with a cookies.txt extension), for when
# YouTube asks to \"sign in to confirm you're not a bot\". Best from an
# account of its own: YouTube may block accounts it takes for downloaders.
# prmpd hands yt-dlp a copy each time; the file itself is only read.
# cookies = \"/etc/prmp/youtube-cookies.txt\"
";

/// 15 → 16: `[cec] tv_on` and `tv_on_wait_ms`, documented (commented out)
/// after the section's last setting.
pub const TV_ON_COMMENT: &str = "\
# When the TV comes back on after it went off while something was on (live
# TV and radio stop when the TV goes off): \"live_tv\" (live TV on the last
# channel, whatever was on; a film keeps its position), \"resume\" (what was
# on: live TV or radio fresh, never paused; a film or music waits, paused) or
# \"blank\" (a blank screen; a paused film or music stops, keeping its place).
# tv_on = \"live_tv\"
# A TV that comes on without saying which input it shows: wait this long (ms)
# for another device to take the TV before starting; 0 = at once, even if the
# TV then shows another input.
# tv_on_wait_ms = 0
";

/// 26 → 27: `[cec] tv_on_idle`, documented (commented out).
pub const TV_ON_IDLE_COMMENT: &str = "\
# When the TV comes on and nothing was on before: \"blank\" (a black
# screen), \"live_tv\" (live TV on the channel watched last, or the first one
# of the list) or \"radio\" (the station played last, or the first favourite).
# tv_on_idle = \"blank\"
";

/// 32 → 33: prmpd writes to one more folder …
const UPLOADS_COMMENT_32: &str = "\
# The folder in path for new photos the app uploads from a phone: the
# only one prmpd writes to. Nothing in it is changed or removed. \"\":
# phones cannot upload.";
const UPLOADS_COMMENT_33: &str = "\
# The folder in path for new photos the app uploads from a phone. Nothing
# in it is changed or removed. \"\": phones cannot upload.";
const READ_COMMENT_32: &str = "\
# with ffmpeg). They are only read; albums are lists of photos in files
# of their own (docs/PHOTO-ALBUMS.md).";
const READ_COMMENT_33: &str = "\
# with ffmpeg). They are only read, but for the two folders below; albums
# are lists of photos in files of their own (docs/PHOTO-ALBUMS.md).";

fn photos_comments_33(text: &str) -> String {
    text.replace(READ_COMMENT_32, READ_COMMENT_33).replace(UPLOADS_COMMENT_32, UPLOADS_COMMENT_33)
}

/// … `[photos] libraries`, documented (commented out).
pub const LIBRARIES_COMMENT: &str = "\
# The folder in path for the copies of the photo libraries people keep on
# their computers with prmp Photos (docs/DESKTOP.md). What is deleted there
# is kept here for 30 days, in its hidden folder .trash. prmpd writes to
# no other folder in path than these two. \"\": no copies are taken.
# libraries = \"Libraries\"
";

/// 27 → 28: `[audio] volume_on_tv`, documented (commented out).
pub const VOLUME_ON_TV_COMMENT: &str = "\
# Show the volume on the TV when it changes, over videos, live TV
# and web pages; false for a TV that shows it by itself. The app can change
# this too.
# volume_on_tv = true
";

/// 26 → 27: right after `tv_on`, set or commented out as version 16 wrote
/// it, so that the two are read together; else after the section's last
/// setting.
fn add_tv_on_idle(text: &str) -> String {
    if text.contains("tv_on_idle") {
        return text.to_string();
    }
    let is_tv_on = |l: &str| l.trim_start_matches(['#', ' ', '\t']).split('=').next().unwrap_or("").trim() == "tv_on";
    let lines: Vec<&str> = text.lines().collect();
    let Some(at) = lines.iter().position(|l| l.contains('=') && is_tv_on(l)) else {
        return add_to_section(text, "cec", TV_ON_IDLE_COMMENT);
    };
    let mut out: Vec<&str> = lines[..=at].to_vec();
    out.extend(TV_ON_IDLE_COMMENT.lines());
    out.extend(&lines[at + 1..]);
    let mut s = out.join("\n");
    if text.ends_with('\n') {
        s.push('\n');
    }
    s
}

/// The comment on the profiles as version 11 wrote it (11 → 12 replaces
/// it as a whole when unchanged).
const MPV_PROFILES_COMMENT_11: &str = "\
# Options per kind of video, chosen by prmpd (shown in the log and the app):
# \"hevc\" (hardware decoding on the Pi 5), \"software\" (other codecs), \"hdr\"
# (HDR on an SDR TV). A list here replaces prmpd's own; [] switches a profile
# off. The args above apply to every video and win over these.
# [mpv.profiles]
# hevc = [\"--deband=no\", \"--scale=bilinear\", \"--cscale=bilinear\", \"--dscale=bilinear\"]
# software = [\"--vd-lavc-threads=4\", \"--vd-lavc-skiploopfilter=all\", \"--vd-lavc-fast\", \"--framedrop=decoder+vo\"]
# hdr = [\"--tone-mapping=clip\", \"--hdr-compute-peak=no\"]
";

/// The comment on the profiles as versions 12 to 19 wrote it (19 → 20
/// replaces it as a whole when unchanged).
const MPV_PROFILES_COMMENT_12: &str = "\
# Options per kind of video, chosen by prmpd (shown in the log and the app):
# \"hevc\" (hardware decoding on the Pi 5), \"software\" (other codecs),
# \"software-hd\" (in addition for HD and larger), \"hdr\" (HDR on an SDR TV).
# A list here replaces prmpd's own; [] switches a profile off. The args
# above apply to every video and win over these.
# [mpv.profiles]
# hevc = [\"--deband=no\", \"--scale=bilinear\", \"--cscale=bilinear\", \"--dscale=bilinear\"]
# software = [\"--vd-lavc-threads=4\", \"--framedrop=decoder+vo\"]
# software-hd = [\"--vd-lavc-skiploopfilter=all\", \"--vd-lavc-fast\"]
# hdr = [\"--tone-mapping=clip\", \"--hdr-compute-peak=no\"]
";

/// The comment on the profiles as versions 20 to 33 wrote it (33 → 34
/// replaces it as a whole when unchanged).
const MPV_PROFILES_COMMENT_20: &str = "\
# Options per kind of video, chosen by prmpd (shown in the log and the app):
# \"hevc\" (hardware decoding on the Pi 5), \"software\" (other codecs),
# \"software-hd\" (in addition for HD and larger), \"software-hd-local\" (in
# addition for HD files and discs: no deblocking; streams keep it, their
# low bitrates would look blocky), \"hdr\" (HDR on an SDR TV).
# A list here replaces prmpd's own; [] switches a profile off. The args
# above apply to every video and win over these.
# [mpv.profiles]
# hevc = [\"--deband=no\", \"--scale=bilinear\", \"--cscale=bilinear\", \"--dscale=bilinear\"]
# software = [\"--vd-lavc-threads=4\", \"--framedrop=decoder+vo\"]
# software-hd = [\"--vd-lavc-fast\"]
# software-hd-local = [\"--vd-lavc-skiploopfilter=all\"]
# hdr = [\"--tone-mapping=clip\", \"--hdr-compute-peak=no\"]
";

/// 10 → 11 (and 11 → 12, 19 → 20, 33 → 34): the profiles, documented (commented out) in
/// `[mpv]`, from prmpd's own [`crate::video::picture::PROFILES`].
pub fn mpv_profiles_comment() -> String {
    let mut s = String::from(
        "# Options per kind of video, chosen by prmpd (shown in the log and the app):\n\
         # \"hevc\" (hardware decoding on the Pi 5), \"software\" (other codecs),\n\
         # \"software-hd\" (in addition for HD and larger), \"software-hd-local\" (in\n\
         # addition for HD files and discs: no deblocking; streams keep it, their\n\
         # low bitrates would look blocky), \"hdr\" (HDR on an SDR TV).\n\
         # A list here replaces prmpd's own; [] switches a profile off. The args\n\
         # above apply to every video and win over these.\n\
         # [mpv.profiles]\n",
    );
    for (name, args) in crate::video::picture::PROFILES {
        let list: Vec<String> = args.iter().map(|a| format!("\"{a}\"")).collect();
        s += &format!("# {name} = [{}]\n", list.join(", "));
    }
    s
}

/// Lines added to section `name`, after its last setting (if the file
/// has that section).
fn add_to_section(text: &str, name: &str, block: &str) -> String {
    if text.contains(block.lines().next().unwrap_or_default()) {
        return text.to_string();
    }
    let lines: Vec<&str> = text.lines().collect();
    let header = lines.iter().position(|l| header_name(l).as_deref() == Some(name));
    // No such section: nothing to document it in.
    let Some(h) = header else { return text.to_string() };
    let end = lines[h + 1..].iter().position(|l| l.trim_start().starts_with('[')).map_or(lines.len(), |i| h + 1 + i);
    let last = (h..end).rev().find(|&i| {
        let t = lines[i].trim();
        !t.is_empty() && !t.starts_with('#')
    });
    let at = last.unwrap_or(h) + 1;
    let mut out: Vec<String> = lines[..at].iter().map(|l| l.to_string()).collect();
    out.extend(block.lines().map(String::from));
    out.extend(lines[at..].iter().map(|l| l.to_string()));
    let mut s = out.join("\n");
    if text.ends_with('\n') {
        s.push('\n');
    }
    s
}

/// The section (`[name]`) a line index lies in.
fn section_of(lines: &[String], i: usize) -> Option<String> {
    lines[..=i].iter().rev().find_map(|l| header_name(l))
}

/// 2 → 3 on the text: `idle_standby_minutes` leaves `[cec]` (with its
/// comment) and becomes `idle_off_minutes` in `[display]` (added if missing).
fn move_idle_minutes(text: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let is_key = |l: &str, k: &str| {
        let t = l.trim_start();
        t.starts_with(k) && t[k.len()..].trim_start().starts_with('=')
    };
    let Some(i) = (0..lines.len())
        .find(|&i| is_key(&lines[i], "idle_standby_minutes") && section_of(&lines, i).as_deref() == Some("cec"))
    else {
        return text.to_string();
    };
    let value = lines[i].split_once('=').map(|(_, v)| v.trim().to_string()).unwrap_or_default();
    lines.remove(i);
    if i > 0 && lines[i - 1].trim_start().starts_with("# Switch off what prmp switched on") {
        lines.remove(i - 1);
    }
    let comment = "# Minutes without playback before the picture stops and the TV goes to\n# standby (if it shows prmp; 0 = never).";
    let entry = format!("{comment}\nidle_off_minutes = {value}");
    let display = lines.iter().position(|l| header_name(l).as_deref() == Some("display"));
    match display {
        Some(d) => {
            let already = (d + 1..lines.len())
                .take_while(|&j| !lines[j].trim_start().starts_with('['))
                .any(|j| is_key(&lines[j], "idle_off_minutes"));
            if !already {
                let end = (d + 1..lines.len()).find(|&j| lines[j].trim_start().starts_with('[')).unwrap_or(lines.len());
                // After the section's last non-empty line.
                let mut at = end;
                while at > d + 1 && lines[at - 1].trim().is_empty() {
                    at -= 1;
                }
                lines.insert(at, entry);
            }
        }
        None => {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push(format!("[display]\n{entry}"));
        }
    }
    let mut s = lines.join("\n");
    s.push('\n');
    s
}

const ZIGBEE_KEYS: &str = r#"# prmpd's own Zigbee coordinator (no Zigbee2MQTT or MQTT broker needed):
# the USB stick with deCONZ firmware (ConBee II or III). "auto" finds it;
# or a path such as "/dev/ttyUSB0"; "" = none. Use either this or mqtt_host.
zigbee_device = ""
# Channel for the network prmpd forms (11–26; 15, 20 or 25 avoid most Wi-Fi).
zigbee_channel = 15
"#;

/// 3 → 4 on the text: the zigbee_* keys at the top of `[lights]` (added if
/// missing).
fn add_zigbee_keys(text: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    if lines.iter().any(|l| l.trim_start().starts_with("zigbee_device")) {
        return text.to_string();
    }
    let block: Vec<String> = ZIGBEE_KEYS.lines().map(str::to_string).collect();
    match lines.iter().position(|l| header_name(l).as_deref() == Some("lights")) {
        Some(i) => {
            for (k, l) in block.into_iter().enumerate() {
                lines.insert(i + 1 + k, l);
            }
        }
        // `lights.key = …`: no place for them, and none is needed.
        None if has_section(text, "lights") => return text.to_string(),
        None => {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push("[lights]".into());
            lines.extend(block);
        }
    }
    let mut s = lines.join("\n");
    s.push('\n');
    s
}

/// The first setting (`section.key`) that `a` has and `b` has not, or has
/// otherwise; `None` if `b` keeps them all.
fn lost(a: &toml::Table, b: &toml::Table) -> Option<String> {
    a.iter().find_map(|(k, v)| match (v, b.get(k)) {
        (toml::Value::Table(x), Some(toml::Value::Table(y))) => lost(x, y).map(|l| format!("{k}.{l}")),
        (x, Some(y)) if x == y => None,
        _ => Some(k.clone()),
    })
}

/// 4 → 5: renamed sections (merged where two become one).
const V5_SECTIONS: &[(&str, &str)] =
    &[("library", "music"), ("output", "audio"), ("playback", "audio"), ("tv", "live_tv")];
/// 4 → 5: keys that moved or were renamed: (section, key) → (section, key).
type KeyMove = ((&'static str, &'static str), (&'static str, &'static str));
const V5_KEYS: &[KeyMove] = &[
    (("video", "mpv"), ("mpv", "program")),
    (("video", "mpv_args"), ("mpv", "args")),
    (("video", "audio_passthrough"), ("mpv", "audio_passthrough")),
    (("video", "audio_languages"), ("mpv", "audio_languages")),
    (("video", "subtitle_languages"), ("mpv", "subtitle_languages")),
    (("lights", "base_topic"), ("lights", "mqtt_base_topic")),
    (("lights", "username"), ("lights", "mqtt_username")),
    (("lights", "password_file"), ("lights", "mqtt_password_file")),
];
/// 4 → 5: the example's comments that named old sections or commands.
const V5_COMMENTS: &[(&str, &str)] = &[
    ("played by mpv with the [video] settings", "played by mpv with the [mpv] settings"),
    ("`prmpctl tv import FILE`", "`prmpctl live-tv import FILE`"),
];
/// 30 → 31: prmpctl's commands for these settings.
const V31_COMMENTS: &[(&str, &str)] = &[
    ("`prmpctl video mode`", "`prmpctl settings video_mode`"),
    ("`prmpctl video subtitles`", "`prmpctl settings subtitles`"),
];
/// Comment heading a section the migration creates.
fn new_section_comment(name: &str) -> Option<&'static str> {
    match name {
        "mpv" => Some("# mpv, which plays videos and live TV."),
        _ => None,
    }
}

/// The key a line sets, also in a commented-out example (`# key = ...`):
/// (byte offset of the key, key, commented).
fn line_key(line: &str) -> Option<(usize, &str, bool)> {
    let lead = line.len() - line.trim_start().len();
    let mut rest = &line[lead..];
    let mut at = lead;
    let commented = rest.starts_with('#');
    if commented {
        let after = rest[1..].trim_start();
        at += rest.len() - after.len();
        rest = after;
    }
    let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(rest.len());
    if end == 0 || !rest[end..].trim_start().starts_with('=') {
        return None;
    }
    Some((at, &rest[..end], commented))
}

/// The section a line starts (`[name]`; its parts may be quoted, and a
/// comment may follow).
fn header_name(line: &str) -> Option<String> {
    let t = line.trim();
    if !t.starts_with('[') || t.starts_with("[[") {
        return None;
    }
    let end = t.find(']')?;
    let parts = t[1..end].split('.').map(|p| p.trim().trim_matches(['"', '\'']));
    Some(parts.collect::<Vec<_>>().join("."))
}

/// Rename sections and move keys on the file's text: a moved key takes the
/// comment lines right above it along; sections that become one are merged;
/// a section that is new is put after the one its first key came from.
fn restructure(text: &str, sections: &[(&str, &str)], keys: &[KeyMove], comments: &[(&str, &str)]) -> String {
    struct Sec {
        name: String,
        header: String,
        body: Vec<String>,
    }
    let mut pre = Vec::new();
    let mut secs: Vec<Sec> = Vec::new();
    for l in text.lines() {
        let l = comments.iter().fold(l.to_string(), |l, (a, b)| l.replace(a, b));
        match header_name(&l) {
            Some(name) => {
                let new = sections.iter().find(|(o, _)| *o == name).map(|(_, n)| n.to_string());
                let header = match &new {
                    Some(n) => match l.trim_start().split_once(']') {
                        Some((_, rest)) => format!("[{n}]{rest}"),
                        None => format!("[{n}]"),
                    },
                    None => l.clone(),
                };
                secs.push(Sec { name: new.unwrap_or(name), header, body: Vec::new() });
            }
            None => match secs.last_mut() {
                Some(s) => s.body.push(l),
                None => pre.push(l),
            },
        }
    }
    // Moves: keys renamed in place, or taken out for another section.
    let mut moved: Vec<(usize, String, Vec<String>)> = Vec::new(); // (from section, to, lines)
    let rename =
        |line: &str, at: usize, old: &str, new: &str| format!("{}{new}{}", &line[..at], &line[at + old.len()..]);
    for (si, sec) in secs.iter_mut().enumerate() {
        let mut take = vec![false; sec.body.len()];
        let mut items: Vec<(String, Vec<usize>)> = Vec::new();
        for i in 0..sec.body.len() {
            let Some((at, key, _)) = line_key(&sec.body[i]) else { continue };
            // Keys are looked up under the section's old name too.
            let olds: Vec<&str> =
                sections.iter().filter(|(_, n)| *n == sec.name).map(|(o, _)| *o).chain([sec.name.as_str()]).collect();
            let Some(((_, old_key), (to_sec, to_key))) = keys.iter().find(|((s, k), _)| *k == key && olds.contains(s))
            else {
                continue;
            };
            let line = rename(&sec.body[i], at, old_key, to_key);
            if *to_sec == sec.name {
                sec.body[i] = line;
                continue;
            }
            sec.body[i] = line;
            let mut first = i;
            while first > 0
                && !take[first - 1]
                && sec.body[first - 1].trim_start().starts_with('#')
                && line_key(&sec.body[first - 1]).is_none()
            {
                first -= 1;
            }
            for t in &mut take[first..=i] {
                *t = true;
            }
            items.push((to_sec.to_string(), (first..=i).collect()));
        }
        for (to, idx) in items {
            moved.push((si, to, idx.iter().map(|&i| sec.body[i].clone()).collect()));
        }
        let mut i = 0;
        sec.body.retain(|_| {
            i += 1;
            !take[i - 1]
        });
    }
    for (from, to, lines) in moved {
        match secs.iter().position(|s| s.name == to) {
            Some(d) => {
                let body = &mut secs[d].body;
                let mut at = body.len();
                while at > 0 && body[at - 1].trim().is_empty() {
                    at -= 1;
                }
                body.splice(at..at, lines);
            }
            None => {
                let mut body: Vec<String> = new_section_comment(&to).map(str::to_string).into_iter().collect();
                body.extend(lines);
                body.push(String::new());
                // Right after the source section (which ends in a blank line).
                if secs[from].body.last().is_none_or(|l| !l.trim().is_empty()) {
                    secs[from].body.push(String::new());
                }
                secs.insert(from + 1, Sec { header: format!("[{to}]"), name: to, body });
            }
        }
    }
    // Merge sections that now have the same name into the first.
    let mut out: Vec<Sec> = Vec::new();
    for sec in secs {
        match out.iter_mut().find(|s| s.name == sec.name) {
            Some(first) => {
                let blank = first.body.last().is_some_and(|l| l.trim().is_empty());
                while first.body.last().is_some_and(|l| l.trim().is_empty()) {
                    first.body.pop();
                }
                first.body.extend(sec.body.into_iter().skip_while(|l| l.trim().is_empty()));
                if blank && first.body.last().is_some_and(|l| !l.trim().is_empty()) {
                    first.body.push(String::new());
                }
            }
            None => out.push(sec),
        }
    }
    let mut lines = pre;
    for sec in out {
        lines.push(sec.header);
        lines.extend(sec.body);
    }
    let mut s = lines.join("\n");
    s.push('\n');
    s
}

/// Set the top-level `version = N` line, or add it before the first table
/// (after the leading comments).
fn set_version_line(text: &str, v: u32) -> String {
    let line = format!("version = {v}");
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let first_table = lines.iter().position(|l| l.trim_start().starts_with('[')).unwrap_or(lines.len());
    if let Some(i) = lines[..first_table].iter().position(|l| {
        let t = l.trim_start();
        t.starts_with("version") && t["version".len()..].trim_start().starts_with('=')
    }) {
        lines[i] = line;
    } else {
        let at = lines[..first_table].iter().position(|l| !l.trim_start().starts_with('#')).unwrap_or(first_table);
        lines.insert(at, String::new());
        lines.insert(at + 1, "# Format of this file; prmpd updates older files (prmpd --migrate-config).".into());
        lines.insert(at + 2, line);
    }
    let mut s = lines.join("\n");
    s.push('\n');
    s
}

/// What [`Config::migrate_file`] did.
#[derive(Debug)]
pub struct Migrated {
    /// The version the file had.
    pub from: u32,
    /// The file as it was.
    pub backup: PathBuf,
    /// Set if an older copy had taken the file's place: what to say.
    pub put_back: Option<String>,
    /// Every part with a switch, in the file's new form.
    pub parts: Vec<Part>,
}

/// A part of prmp that `enabled` in its section switches on or off.
#[derive(Debug, PartialEq, Eq)]
pub struct Part {
    pub name: String,
    pub on: bool,
    /// The older file had no such switch: added by the migration.
    pub added: bool,
}

/// The switches of the migrated file `new`, compared with the file as it was.
fn parts(old: &toml::Table, new: &toml::Table) -> Vec<Part> {
    let switch = |t: &toml::Table, n: &str| t.get(n).and_then(|s| s.get("enabled")).and_then(|e| e.as_bool());
    new.keys()
        .filter_map(|n| {
            let on = switch(new, n)?;
            // Its name before version 5.
            let olds = V5_SECTIONS.iter().filter(|(_, new)| new == n).map(|(o, _)| *o);
            let had = olds.chain([n.as_str()]).any(|o| switch(old, o).is_some());
            Some(Part { name: n.clone(), on, added: !had })
        })
        .collect()
}

/// Where the old file `path` of version `from` is kept: `<file>.v<N>`, with
/// `.1`, `.2`, ... added while another file has that name. An older copy put
/// back in place and migrated again must not cost the first backup.
fn backup_path(path: &Path, from: u32, text: &str) -> PathBuf {
    let name = |n: u32| match n {
        0 => path.with_extension(format!("toml.v{from}")),
        n => path.with_extension(format!("toml.v{from}.{n}")),
    };
    let free = |p: &PathBuf| !p.exists() || std::fs::read_to_string(p).is_ok_and(|t| t == text);
    (0..).map(name).find(free).expect("no end of names")
}

/// The backup of the newest format beside the file `path`, if that is newer
/// than `from`, the file's own version: the file has been further already,
/// and an older copy has taken its place. A link's backups are beside the
/// link, so they stay when the file it leads to is reset.
fn newer_backup(path: &Path, from: u32) -> Option<PathBuf> {
    let prefix = format!("{}.v", path.file_name()?.to_str()?);
    let version =
        |p: &Path| -> Option<u32> { p.file_name()?.to_str()?.strip_prefix(&prefix)?.split('.').next()?.parse().ok() };
    let written = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    path.parent()?
        .read_dir()
        .ok()?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| version(p).is_some_and(|v| v > from))
        .max_by_key(|p| (version(p), written(p)))
}

/// What to say about it, in the log and by `--migrate-config`.
fn put_back(path: &Path, from: u32, newer: &Path) -> String {
    let (path, newer) = (path.display(), newer.display());
    format!(
        "{path} has format version {from}, but {newer} is newer: an older copy has taken the file's place, and what \
         was changed since is missing. To go back to the newer one: cp {newer} {path}, then prmpd --migrate-config"
    )
}

impl Config {
    /// Every part with a switch (`enabled`) and whether it is on, from the
    /// file or by default.
    pub fn switches(&self) -> std::collections::BTreeMap<&'static str, bool> {
        [
            ("music", self.music.enabled),
            ("video", self.video.enabled),
            ("live_tv", self.live_tv.enabled),
            ("recordings", self.recordings.enabled),
            ("online_video", self.online_video.enabled),
            ("radio", self.radio.enabled),
            ("web", self.web.enabled),
            ("downloads", self.downloads.enabled),
            ("info_pages", self.info_pages.enabled),
            ("photos", self.photos.enabled),
            ("lights", self.lights.enabled),
            ("cec", self.cec.enabled),
            ("input", self.input.enabled),
        ]
        .into()
    }

    /// For prmpd started by a user: state, cache and admin socket left at
    /// the system service's defaults move to the user's directories.
    pub fn use_user_dirs(&mut self) {
        let Some(u) = crate::places::user_dirs() else { return };
        let (state, network) = (StateConfig::default(), NetworkConfig::default());
        if self.state.dir == state.dir {
            self.state.dir = u.state;
        }
        if self.state.cache_dir == state.cache_dir {
            self.state.cache_dir = u.cache;
        }
        if self.network.admin_socket == network.admin_socket {
            self.network.admin_socket = u.admin_socket;
        }
    }

    pub fn load(path: &Path) -> anyhow::Result<Self> {
        if !path.exists() {
            tracing::warn!("{} not found, using defaults", path.display());
            return Ok(Config { version: CONFIG_VERSION, ..Config::default() });
        }
        let text = std::fs::read_to_string(path).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
        let (cfg, from) = Config::parse(&text).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
        if from < CONFIG_VERSION {
            tracing::warn!(
                "{} has format version {from}; read as version {CONFIG_VERSION}. Update the file with: prmpd --migrate-config",
                path.display()
            );
            if let Some(newer) = newer_backup(path, from) {
                tracing::warn!("{}", put_back(path, from, &newer));
            }
        }
        Ok(cfg)
    }

    /// Parse (and migrate) a configuration; returns it and the version the
    /// text had.
    pub fn parse(text: &str) -> anyhow::Result<(Self, u32)> {
        let mut t: toml::Table = toml::from_str(text)?;
        let from = file_version(&t)?;
        migrate_table(&mut t, from);
        let cfg: Config = toml::Value::Table(t).try_into()?;
        cfg.validate()?;
        Ok((cfg, from))
    }

    /// Rewrite an older file in the current format (the old one is kept as
    /// `<file>.v<N>`, see [`backup_path`]). Returns what it did, or `None` if the file was
    /// current already. A part's switch in the file (`enabled`) is never
    /// changed; one the file lacks is added as the older version meant it.
    pub fn migrate_file(path: &Path) -> anyhow::Result<Option<Migrated>> {
        let text = std::fs::read_to_string(path).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
        let (_, from) = Config::parse(&text).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
        if from == CONFIG_VERSION {
            return Ok(None);
        }
        let new = migrate_text(&text, from);
        // The rewritten file must say the same as the migrated old one.
        let (_, check) = Config::parse(&new).map_err(|e| anyhow::anyhow!("migrated file does not parse: {e}"))?;
        anyhow::ensure!(check == CONFIG_VERSION, "migrated file has version {check}");
        let mut old: toml::Table = toml::from_str(&text)?;
        migrate_table(&mut old, from);
        let rewritten: toml::Table = toml::from_str(&new)?;
        // Every setting of the old file is kept (the rewrite may add defaults).
        if let Some(key) = lost(&old, &rewritten) {
            anyhow::bail!("cannot rewrite {key} the way it is written in the file; please update the file by hand");
        }
        let put_back = newer_backup(path, from).map(|newer| put_back(path, from, &newer));
        // First, whether it can be written: else a backup would be left
        // that looks like an update.
        let failed = |p: &Path, e| anyhow::anyhow!("cannot write {}: {e}; nothing was changed", p.display());
        std::fs::OpenOptions::new().write(true).open(path).map_err(|e| failed(path, e))?;
        let backup = backup_path(path, from, &text);
        std::fs::copy(path, &backup).map_err(|e| failed(&backup, e))?;
        // Writing the existing file keeps its owner and mode, and a link.
        std::fs::write(path, new)
            .map_err(|e| anyhow::anyhow!("writing {}: {e}; the old file is {}", path.display(), backup.display()))?;
        let before: toml::Table = toml::from_str(&text)?;
        Ok(Some(Migrated { from, backup, put_back, parts: parts(&before, &rewritten) }))
    }

    pub fn validate(&self) -> anyhow::Result<()> {
        for (name, s, range) in
            [("number_wait", self.input.number_wait, NUMBER_WAIT), ("long_press", self.input.long_press, LONG_PRESS)]
        {
            anyhow::ensure!(
                range.contains(&s),
                "[input] {name} must be from {} to {} (seconds)",
                range.start(),
                range.end()
            );
        }
        anyhow::ensure!(
            matches!(self.audio.layout.as_str(), "stereo" | "5.1"),
            "[audio] layout must be \"stereo\" or \"5.1\""
        );
        anyhow::ensure!(
            prmp_audio::UpmixParams::preset(&self.audio.upmix).is_some(),
            "[audio] upmix must be one of {}",
            prmp_audio::UpmixParams::PRESETS.join(", ")
        );
        anyhow::ensure!(
            matches!(self.audio.volume.as_str(), "auto" | "cec" | "software" | "none"),
            "[audio] volume must be auto, cec, software or none"
        );
        if self.audible.activation_bytes_file.is_none() && !self.audible.activation_bytes.trim().is_empty() {
            self.audible.load()?;
        }
        anyhow::ensure!(
            matches!(self.audio.replaygain.as_str(), "auto" | "album" | "track" | "off"),
            "[audio] replaygain must be auto, album, track or off"
        );
        for n in &self.network.extra_allowed {
            crate::netfilter::Cidr::parse(n).ok_or_else(|| anyhow::anyhow!("[network] extra_allowed: bad CIDR {n}"))?;
        }
        anyhow::ensure!(!self.network.listen.is_empty(), "[network] listen must not be empty");
        anyhow::ensure!(
            self.mpv
                .audio_passthrough
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .all(|c| matches!(c, "ac3" | "eac3" | "dts" | "dts-hd" | "truehd")),
            "[mpv] audio_passthrough: a list of ac3, eac3, dts, dts-hd, truehd"
        );
        anyhow::ensure!(
            !self.music.enabled || !self.music.path.as_os_str().is_empty(),
            "[music] enabled = true needs a path"
        );
        anyhow::ensure!(
            !self.video.enabled || !self.video.path.as_os_str().is_empty(),
            "[video] enabled = true needs a path"
        );
        anyhow::ensure!(
            !self.recordings.enabled || self.recordings.path.is_some(),
            "[recordings] enabled = true needs a path"
        );
        anyhow::ensure!(
            !self.photos.enabled || !self.photos.path.as_os_str().is_empty(),
            "[photos] enabled = true needs a path"
        );
        anyhow::ensure!(
            self.online_video.mediathek_srg.iter().all(|u| crate::srg::UNITS.contains(&u.as_str())),
            "[online_video] mediathek_srg: a list of {}",
            crate::srg::UNITS.join(", ")
        );
        // Not up out of the library, and not where a scan would not find it.
        anyhow::ensure!(
            [self.photos.uploads_in_library(), self.photos.libraries_in_library()]
                .iter()
                .flatten()
                .all(|u| u.split('/').all(|p| !p.starts_with('.'))),
            "[photos] uploads and libraries must be folders in path, not hidden, such as \"Uploads\""
        );
        if let (Some(u), Some(l)) = (self.photos.uploads_in_library(), self.photos.libraries_in_library()) {
            let inside = |a: &str, b: &str| std::path::Path::new(a).starts_with(b);
            anyhow::ensure!(
                !inside(&u, &l) && !inside(&l, &u),
                "[photos] uploads and libraries must be two folders, neither of them within the other"
            );
        }
        anyhow::ensure!(
            !self.lights.enabled || self.lights.builtin() || self.lights.mqtt(),
            "[lights] enabled = true needs zigbee_device (prmpd's own Zigbee) or mqtt_host (Zigbee2MQTT)"
        );
        anyhow::ensure!(
            !(self.lights.builtin() && self.lights.mqtt()),
            "[lights]: set either zigbee_device (prmpd's own Zigbee) or mqtt_host (Zigbee2MQTT), not both"
        );
        anyhow::ensure!((11..=26).contains(&self.lights.zigbee_channel), "[lights] zigbee_channel must be 11 to 26");
        anyhow::ensure!(
            !self.lights.mqtt()
                || (self.lights.mqtt_port > 0 && !self.lights.mqtt_base_topic.trim_matches('/').is_empty()),
            "[lights] mqtt_port and mqtt_base_topic must be set"
        );
        anyhow::ensure!(
            !self.lights.mqtt_base_topic.contains(['+', '#']),
            "[lights] mqtt_base_topic must not contain MQTT wildcards"
        );
        for (name, ports) in [
            ("live_tv", &self.live_tv.tcp_ports),
            ("radio", &self.radio.tcp_ports),
            ("online_video", &self.online_video.tcp_ports),
            ("web", &self.web.tcp_ports),
            ("downloads", &self.downloads.tcp_ports),
        ] {
            anyhow::ensure!(!ports.contains(&0), "[{name}] tcp_ports: 1 to 65535");
        }
        let d = self.radio.directory.trim();
        anyhow::ensure!(
            d == "auto"
                || (!d.is_empty()
                    && d.len() <= 253
                    && d.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
                    && !d.starts_with(['-', '.'])),
            "[radio] directory must be \"auto\" or a host name"
        );
        let o = &self.online_video;
        if o.enabled {
            // The path goes into mpv's --script-opts, a comma-separated list.
            anyhow::ensure!(
                !o.yt_dlp.trim().is_empty() && !o.yt_dlp.contains([',', '=']) && !o.yt_dlp.starts_with('-'),
                "[online_video] yt_dlp must be a program name or path (without commas)"
            );
            anyhow::ensure!(
                !o.format.trim().is_empty() && !o.format.chars().any(char::is_whitespace),
                "[online_video] format must be a yt-dlp format selection without spaces"
            );
            anyhow::ensure!((1..=50).contains(&o.search_results), "[online_video] search_results must be 1 to 50");
            anyhow::ensure!(
                o.cookies.trim().is_empty() || Path::new(o.cookies.trim()).is_absolute(),
                "[online_video] cookies must be an absolute path (or \"\" for none)"
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_config_parses() {
        let text = include_str!("../../../deploy/prmp.toml.example");
        let (cfg, from) = Config::parse(text).unwrap();
        assert_eq!(from, CONFIG_VERSION, "the example is in the current format");
        assert_eq!(cfg.cec.volume_target, VolumeTarget::Auto);
    }

    #[test]
    fn migration() {
        // A version-1 file (no version key, no [tv]): read as current.
        let old = "# my player\n# comments stay\n\n[library]\npath = \"/m\" # here too\n";
        let (cfg, from) = Config::parse(old).unwrap();
        assert_eq!((from, cfg.version), (1, CONFIG_VERSION));
        assert!(!cfg.live_tv.enabled);
        // Rewritten: comments kept, version added after the leading ones, [tv] appended (later [live_tv]).
        let new = migrate_text(old, 1);
        assert!(new.starts_with("# my player\n# comments stay\n\n# Format of this file"));
        assert!(
            new.contains(&format!("version = {CONFIG_VERSION}\n"))
                && new.contains("path = \"/m\" # here too")
                && new.contains("[live_tv]")
                && new.contains("[music]")
        );
        let (cfg2, v) = Config::parse(&new).unwrap();
        assert_eq!((v, cfg2.music.path.clone()), (CONFIG_VERSION, cfg.music.path));
        assert_eq!(migrate_text(&new, CONFIG_VERSION), new, "a current file stays as it is");
        // On disk, with a backup.
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("prmp.toml");
        std::fs::write(&f, old).unwrap();
        assert_eq!(Config::migrate_file(&f).unwrap().map(|m| m.from), Some(1));
        assert_eq!(std::fs::read_to_string(dir.path().join("prmp.toml.v1")).unwrap(), old);
        assert!(Config::migrate_file(&f).unwrap().is_none());
        // Newer or broken versions are refused.
        assert!(Config::parse("version = 99").is_err());
        assert!(Config::parse("version = \"x\"").is_err());
    }

    /// `enabled = false` in the file stays, from every version and however
    /// it is written; so does `true`.
    #[test]
    fn migration_keeps_every_switch() {
        let parts = [
            ("music", "path = \"/m\""),
            ("video", "path = \"/v\""),
            ("lights", "zigbee_device = \"auto\""),
            ("live_tv", "tcp_ports = [554]"),
            ("recordings", "path = \"/r\""),
            ("radio", "directory = \"auto\""),
            ("downloads", "tcp_ports = [443]"),
            ("online_video", "search_results = 5"),
            ("web", "tcp_ports = [443]"),
            ("input", "devices = []"),
            ("cec", "osd_name = \"tv\""),
            ("photos", "path = \"/p\""),
        ];
        type Style = fn(&str, &str, bool) -> String;
        let styles: [(&str, Style); 8] = [
            ("first", |n, k, on| format!("[{n}]\nenabled = {on}\n{k}\n\n")),
            ("last", |n, k, on| format!("[{n}]\n{k}\n# enabled = {}\nenabled = {on}\n\n", !on)),
            ("comments", |n, k, on| format!("[{n}] # {n}\n{k} # {n}\nenabled={on} # {n}\n")),
            ("spaces", |n, k, on| format!("  [ {n} ]\n\tenabled   =  {on}\n  {k}\n")),
            ("quoted", |n, k, on| format!("[\"{n}\"]\n\"enabled\" = {on}\n{k}\n")),
            ("crlf", |n, k, on| format!("[{n}]\r\n{k}\r\nenabled = {on}\r\n")),
            ("dotted", |n, k, on| format!("{n}.{k}\n{n}.enabled = {on}\n")),
            ("inline", |n, k, on| format!("{n} = {{ {k}, enabled = {on} }}\n")),
        ];
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("prmp.toml");
        for version in 1..CONFIG_VERSION {
            for (style, write) in styles {
                for on in [false, true] {
                    // No version line is version 1.
                    let head = if version == 1 { String::new() } else { format!("version = {version}\n") };
                    let old = head + &parts.iter().map(|(n, k)| write(n, k, on)).collect::<String>();
                    std::fs::write(&f, &old).unwrap();
                    let what = format!("version {version}, {style}, {on}");
                    let m = Config::migrate_file(&f).unwrap_or_else(|e| panic!("{what}: {e}\n{old}")).unwrap();
                    let new: toml::Table = toml::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
                    for (n, _) in parts {
                        assert_eq!(new[n]["enabled"].as_bool(), Some(on), "{what}: [{n}]");
                    }
                    // [info_pages] has no other key, so it cannot be in the
                    // old file here; before version 29 it is new and on.
                    let (new, old): (Vec<_>, Vec<_>) = m.parts.iter().partition(|p| p.name == "info_pages");
                    let is_new: Vec<_> = new.iter().map(|p| (p.on, p.added)).collect();
                    assert_eq!(is_new, if version < 29 { vec![(true, true)] } else { vec![] }, "{what}");
                    assert_eq!(old.len(), parts.len(), "{what}");
                    assert!(old.iter().all(|p| p.on == on && !p.added), "{what}: {old:?}");
                }
            }
        }
    }

    /// What the older version switched on without `enabled` is on, and the
    /// report says that the switch is new.
    #[test]
    fn migration_reports_new_switches() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("prmp.toml");
        for lights in [
            "[lights]\nzigbee_device = \"auto\"",
            "lights.zigbee_device = \"auto\"",
            "lights = { zigbee_device = \"auto\" }",
        ] {
            std::fs::write(&f, format!("version = 12\nradio.enabled = false\n{lights}\n")).unwrap();
            let m = Config::migrate_file(&f).unwrap().unwrap();
            let part = |n: &str| m.parts.iter().find(|p| p.name == n).map(|p| (p.on, p.added));
            assert_eq!((part("lights"), part("radio")), (Some((true, true)), Some((false, false))), "{lights}");
            assert_eq!((part("video"), part("input")), (Some((false, true)), Some((true, true))), "{lights}");
        }
        // The section's name before version 5.
        std::fs::write(&f, "version = 4\n[tv] # mine\nenabled = false\n").unwrap();
        let m = Config::migrate_file(&f).unwrap().unwrap();
        assert!(m.parts.contains(&Part { name: "live_tv".into(), on: false, added: false }), "{:?}", m.parts);
        assert!(std::fs::read_to_string(&f).unwrap().contains("[live_tv] # mine\nenabled = false\n"));
    }

    /// An older copy put back and migrated again: both backups stay.
    #[test]
    fn migration_keeps_every_backup() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("prmp.toml");
        let texts = ["version = 28\n[web]\nenabled = false\n", "version = 28\n[web]\nenabled = true\n"];
        let migrate = |text: &str| {
            std::fs::write(&f, text).unwrap();
            let backup = Config::migrate_file(&f).unwrap().unwrap().backup;
            assert_eq!(std::fs::read_to_string(&backup).unwrap(), text);
            backup.file_name().unwrap().to_str().unwrap().to_string()
        };
        assert_eq!(migrate(texts[0]), "prmp.toml.v28");
        assert_eq!(migrate(texts[1]), "prmp.toml.v28.1");
        // The same file again needs no new backup.
        assert_eq!((migrate(texts[1]), migrate(texts[0])), ("prmp.toml.v28.1".into(), "prmp.toml.v28".into()));
    }

    /// The file is a link, and what it leads to is reset to an older copy
    /// (a checkout, a sync): the backups beside the link show it.
    #[test]
    fn an_older_copy_put_back_is_noticed() {
        let dir = tempfile::tempdir().unwrap();
        let (f, target) = (dir.path().join("prmp.toml"), dir.path().join("elsewhere.toml"));
        std::os::unix::fs::symlink(&target, &f).unwrap();
        let old = "version = 22\n[music]\npath = \"/m\"\n";
        std::fs::write(&target, old).unwrap();
        assert_eq!(Config::migrate_file(&f).unwrap().unwrap().put_back, None);
        assert!(
            f.is_symlink()
                && std::fs::read_to_string(&target).unwrap().contains(&format!("version = {CONFIG_VERSION}"))
        );
        std::fs::write(&target, "version = 27\n[music]\nenabled = false\n").unwrap();
        assert_eq!(Config::migrate_file(&f).unwrap().unwrap().put_back, None, "only older backups");
        std::fs::write(&target, old).unwrap();
        assert_eq!(newer_backup(&f, 22), Some(dir.path().join("prmp.toml.v27")));
        let note = Config::migrate_file(&f).unwrap().unwrap().put_back.unwrap();
        assert!(note.contains("format version 22, but") && note.contains("prmp.toml.v27 is newer"), "{note}");
        // Going back to the newest backup is no reason to say so.
        std::fs::copy(dir.path().join("prmp.toml.v27"), &f).unwrap();
        assert_eq!(Config::migrate_file(&f).unwrap().unwrap().put_back, None);
        // Other names do not count.
        std::fs::write(dir.path().join("prmp.toml.vx"), "").unwrap();
        std::fs::write(dir.path().join("prmp.toml.apk-new"), "").unwrap();
        assert_eq!(newer_backup(&f, 27), None);
    }

    /// Every section with `enabled` is among the switches.
    #[test]
    fn switches_are_complete() {
        let example: toml::Table = toml::from_str(include_str!("../../../deploy/prmp.toml.example")).unwrap();
        let sections: Vec<&str> =
            example.iter().filter(|(_, s)| s.get("enabled").is_some()).map(|(n, _)| n.as_str()).collect();
        let switches = Config::default().switches();
        assert_eq!(sections.iter().filter(|n| !switches.contains_key(*n)).count(), 0, "{sections:?}");
        assert_eq!(sections.len(), switches.len(), "{sections:?}");
        for (n, on) in
            Config::parse("version = 29\n[web]\nenabled = true\n[radio]\nenabled = false\n").unwrap().0.switches()
        {
            assert_eq!(on, ["music", "downloads", "info_pages", "cec", "input", "web"].contains(&n), "{n}");
        }
    }

    #[test]
    fn audible_key() {
        let cfg: Config = toml::from_str("[audible]\nactivation_bytes = \"1CEB00DA\"").unwrap();
        cfg.validate().unwrap();
        assert_eq!(cfg.audible.load().unwrap(), Some([0x1c, 0xeb, 0x00, 0xda]));
        let bad: Config = toml::from_str("[audible]\nactivation_bytes = \"xyz\"").unwrap();
        assert!(bad.validate().is_err());
        assert_eq!(Config::default().audible.load().unwrap(), None);
    }

    #[test]
    fn migration_2_to_3_moves_idle_minutes() {
        let old = "version = 2\n\n[cec]\n# Switch off what prmp switched on after this many idle minutes (0 = never).\nidle_standby_minutes = 25\npower_on_delay_ms = 1\n\n[display]\nblack_screen = false\n\n[state]\ndir = \"/x\"\n";
        let (cfg, from) = Config::parse(old).unwrap();
        assert_eq!((from, cfg.display.idle_off_minutes, cfg.display.black_screen), (2, 25, false));
        let new = migrate_text(old, 2);
        assert!(!new.contains("idle_standby_minutes") && !new.contains("Switch off what prmp"), "{new}");
        assert!(new.contains("black_screen = false\n# Minutes without playback"), "{new}");
        let (cfg2, v) = Config::parse(&new).unwrap();
        assert_eq!((v, cfg2.display.idle_off_minutes, cfg2.cec.power_on_delay_ms), (CONFIG_VERSION, 25, 1));
        // Without a [display] section, one is added.
        let new = migrate_text("version = 2\n[cec]\nidle_standby_minutes = 0\n", 2);
        assert_eq!(Config::parse(&new).unwrap().0.display.idle_off_minutes, 0);
        // Not set: the default.
        assert_eq!(Config::parse("version = 2\n").unwrap().0.display.idle_off_minutes, 10);
    }

    #[test]
    fn migration_9_to_10_makes_the_system_mpv_auto() {
        let old =
            "version = 9\n[mpv]\n# mine\nprogram = \"/usr/bin/mpv\"\nargs = []\n[video]\nprogram = \"/usr/bin/mpv\"\n";
        let new = migrate_text_to(old, 9, 12);
        let new = new.replace(&mpv_profiles_comment(), "");
        assert_eq!(
            new,
            format!(
                "version = 12\n[mpv]\n# mine\n{MPV_AUTO_COMMENT}\nprogram = \"auto\"\nargs = []\n[video]\nprogram = \"/usr/bin/mpv\"\n"
            )
        );
        let mut t: toml::Table = toml::from_str(old).unwrap();
        migrate_table_to(&mut t, 9, 12);
        assert_eq!(t, toml::from_str::<toml::Table>(&new).unwrap());
        // Another mpv stays.
        let other = "version = 9\n[mpv]\nprogram = \"/opt/mpv\"\n";
        assert_eq!(Config::parse(other).unwrap().0.mpv.program, PathBuf::from("/opt/mpv"));
        assert_eq!(
            migrate_text_to(other, 9, 12),
            format!("version = 12\n[mpv]\nprogram = \"/opt/mpv\"\n{}", mpv_profiles_comment())
        );
        // Not set: the default, "auto".
        assert_eq!(Config::parse("version = 9\n").unwrap().0.mpv.program, PathBuf::from("auto"));
    }

    #[test]
    fn migration_10_to_11_documents_the_profiles() {
        let old =
            "version = 10\n[mpv]\nprogram = \"auto\"\nargs = [\"--deinterlace=auto\"]\n\n# The picture.\n[display]\n";
        let new = migrate_text_to(old, 10, 12);
        let block = mpv_profiles_comment();
        assert_eq!(
            new,
            format!(
                "version = 12\n[mpv]\nprogram = \"auto\"\nargs = [\"--deinterlace=auto\"]\n{block}\n# The picture.\n[display]\n"
            )
        );
        assert_eq!(migrate_text_to(&new, 12, 12), new);
        assert!(block.contains("# hdr = [\"--tone-mapping=clip\", \"--hdr-compute-peak=no\"]\n"), "{block}");
        // Without [mpv]: nothing to add to.
        assert_eq!(migrate_text_to("version = 10\n", 10, 12), "version = 12\n");
        // Profiles set: read.
        let cfg =
            Config::parse("version = 13\n[mpv]\n[mpv.profiles]\nhdr = [\"--tone-mapping=mobius\"]\nsoftware = []\n")
                .unwrap()
                .0;
        assert_eq!(cfg.mpv.profiles["hdr"], ["--tone-mapping=mobius"]);
        assert!(cfg.mpv.profiles["software"].is_empty());
        // The example shows them as prmpd has them.
        assert!(include_str!("../../../deploy/prmp.toml.example").contains(&block));
    }

    #[test]
    fn migration_11_to_12_updates_the_profiles_comment() {
        let old = format!("version = 11\n[mpv]\nargs = []\n{MPV_PROFILES_COMMENT_11}\n[display]\n");
        let new = migrate_text_to(&old, 11, 12);
        assert_eq!(new, format!("version = 12\n[mpv]\nargs = []\n{}\n[display]\n", mpv_profiles_comment()));
        assert!(new.contains("# software-hd = ["));
        // Edited by hand: left alone.
        let edited = old.replace("# hdr = [", "hdr = [");
        assert_eq!(migrate_text_to(&edited, 11, 12), edited.replace("version = 11", "version = 12"));
    }

    #[test]
    fn migration_19_to_20_online_format_and_deblocking() {
        // The old defaults, as version 19 wrote them: replaced.
        let old = format!(
            "version = 19\n[mpv]\nargs = []\n{MPV_PROFILES_COMMENT_12}\n[online_video]\n{ONLINE_VIDEO_FORMAT_COMMENT_19}format = \"{ONLINE_VIDEO_FORMAT_19}\"\n"
        );
        let new = migrate_text_to(&old, 19, 20);
        assert_eq!(
            new,
            format!(
                "version = 20\n[mpv]\nargs = []\n{}\n[online_video]\n{ONLINE_VIDEO_FORMAT_COMMENT_20}format = \"{ONLINE_VIDEO_FORMAT_20}\"\n",
                mpv_profiles_comment()
            )
        );
        assert!(new.contains("# software-hd-local = [\"--vd-lavc-skiploopfilter=all\"]"));
        let (cfg, v) = Config::parse(&new).unwrap();
        assert_eq!((v, cfg.online_video.format.as_str()), (20, ONLINE_VIDEO_FORMAT));
        let mut t: toml::Table = toml::from_str(&old).unwrap();
        migrate_table_to(&mut t, 19, 20);
        assert_eq!(t, toml::from_str::<toml::Table>(&new).unwrap());
        // An own format stays.
        let own = "version = 19\n[online_video]\nformat = \"best\"\n";
        assert_eq!(migrate_text_to(own, 19, 20), own.replace("19", "20"));
        // software-hd as prmpd had it: dropped (now the two profiles).
        let set = "version = 19\n[mpv.profiles]\nhdr = []\nsoftware-hd = [\"--vd-lavc-skiploopfilter=all\", \"--vd-lavc-fast\"]\n\n[display]\n";
        let new = migrate_text_to(set, 19, 20);
        assert_eq!(new, "version = 20\n[mpv.profiles]\nhdr = []\n\n[display]\n");
        let mut t: toml::Table = toml::from_str(set).unwrap();
        migrate_table_to(&mut t, 19, 20);
        assert_eq!(t, toml::from_str::<toml::Table>(&new).unwrap());
        // An own software-hd still covers all HD.
        let own = "version = 19\n[mpv.profiles]\nsoftware-hd = [\"--vd-lavc-fast\"]\n";
        let new = migrate_text_to(own, 19, 20);
        assert_eq!(new, "version = 20\n[mpv.profiles]\nsoftware-hd = [\"--vd-lavc-fast\"]\nsoftware-hd-local = []\n");
        let mut t: toml::Table = toml::from_str(own).unwrap();
        migrate_table_to(&mut t, 19, 20);
        assert_eq!(t, toml::from_str::<toml::Table>(&new).unwrap());
        assert_eq!(migrate_text_to(&new, 19, 20), new);
    }

    #[test]
    fn migration_33_to_34_format_by_size_and_no_decoder_drops() {
        // As versions 20 to 33 wrote it: replaced.
        let old = format!(
            "version = 33\n[mpv]\nargs = []\n{MPV_PROFILES_COMMENT_20}\n[online_video]\n{ONLINE_VIDEO_FORMAT_COMMENT_20}format = \"{ONLINE_VIDEO_FORMAT_20}\"\n"
        );
        let new = migrate_text_to(&old, 33, 34);
        assert_eq!(
            new,
            format!(
                "version = 34\n[mpv]\nargs = []\n{}\n[online_video]\n{ONLINE_VIDEO_FORMAT_COMMENT}format = \"{ONLINE_VIDEO_FORMAT}\"\n{MEDIATHEK_SRG_COMMENT}",
                mpv_profiles_comment()
            )
        );
        assert_eq!(migrate_text_to(&new, 33, 34), new);
        let cfg = Config::parse(&new).unwrap().0;
        assert_eq!(cfg.online_video.mediathek_srg, crate::srg::UNITS);
        let mut t: toml::Table = toml::from_str(&old).unwrap();
        migrate_table_to(&mut t, 33, 34);
        assert_eq!(t, toml::from_str::<toml::Table>(&new).unwrap());
        let example = include_str!("../../../deploy/prmp.toml.example");
        assert!(example.contains(MEDIATHEK_SRG_COMMENT) && example.contains(ONLINE_VIDEO_FORMAT_COMMENT));
        // The profile as prmpd had it goes, an own one stays; so does an
        // own format.
        for (set, want) in [
            (
                "version = 33\n[mpv.profiles]\nsoftware = [\"--vd-lavc-threads=4\", \"--framedrop=decoder+vo\"]\nsoftware-hd = []\n",
                "version = 34\n[mpv.profiles]\nsoftware-hd = []\n",
            ),
            (
                "version = 33\n[mpv.profiles]\nsoftware = [\"--vd-lavc-threads=4\", \"--vd-lavc-fast\", \"--framedrop=decoder+vo\"]\n",
                "version = 34\n[mpv.profiles]\nsoftware = [\"--vd-lavc-threads=4\", \"--vd-lavc-fast\", \"--framedrop=decoder+vo\"]\n",
            ),
            ("version = 33\nonline_video.format = \"best\"\n", "version = 34\nonline_video.format = \"best\"\n"),
        ] {
            assert_eq!(migrate_text_to(set, 33, 34), want);
            let mut t: toml::Table = toml::from_str(set).unwrap();
            migrate_table_to(&mut t, 33, 34);
            assert_eq!(t, toml::from_str::<toml::Table>(want).unwrap());
        }
        // Only known units.
        let units = |u: &str| {
            Config::parse(&format!("version = 34\n[online_video]\nmediathek_srg = {u}\n"))
                .and_then(|(c, _)| c.validate().map(|_| c.online_video.mediathek_srg))
        };
        assert_eq!(units("[\"srf\"]").unwrap(), ["srf"]);
        assert!(units("[]").unwrap().is_empty());
        assert!(units("[\"orf\"]").is_err());
    }

    #[test]
    fn migration_17_to_18_documents_zoom() {
        let old = "version = 17\n[web]\nenabled = true\n\n[cec]\n";
        let new = migrate_text_to(old, 17, 18);
        assert_eq!(new, format!("version = 18\n[web]\nenabled = true\n{WEB_ZOOM_COMMENT}\n[cec]\n"));
        assert_eq!(migrate_text_to(&new, 17, 18), new);
        let cfg = Config::parse(&new).unwrap().0;
        assert_eq!((cfg.web.zoom, cfg.web.stream_limit), (PageZoom::Auto, StreamLimit::Auto));
        assert!(include_str!("../../../deploy/prmp.toml.example").contains(WEB_ZOOM_COMMENT));
    }

    #[test]
    fn migration_30_to_31_renames_tv_standby() {
        for (old, new) in [
            (
                "version = 30\n# with `prmpctl video mode`.\n[cec]\n# mine: on_tv_standby\n  on_tv_standby = \"rewake\" # x\ntv_on = \"resume\"\n",
                "version = 31\n# with `prmpctl settings video_mode`.\n[cec]\n# mine: tv_standby\n  tv_standby = \"rewake\" # x\ntv_on = \"resume\"\n",
            ),
            ("version = 30\ncec.on_tv_standby = \"rewake\"\n", "version = 31\ncec.tv_standby = \"rewake\"\n"),
            ("version = 30\n[cec]\n#on_tv_standby = \"stop\"\n", "version = 31\n[cec]\n#tv_standby = \"stop\"\n"),
        ] {
            assert_eq!(migrate_text_to(old, 30, 31), new);
            let mut table: toml::Table = toml::from_str(old).unwrap();
            migrate_table_to(&mut table, 30, 31);
            assert_eq!(toml::from_str::<toml::Table>(new).unwrap(), table);
            let cfg = Config::parse(old).unwrap().0;
            let want = if old.contains('#') && old.contains("stop") { TvStandby::Pause } else { TvStandby::Rewake };
            assert_eq!(cfg.cec.tv_standby, want);
        }
    }

    /// `""` is the same as leaving the line out.
    #[test]
    fn empty_is_not_set() {
        let text = "[recordings]\npath = \"\"\n[metadata]\npath = \" \"\n[lights]\nmqtt_password_file = \"\"\n\
                    [audible]\nactivation_bytes_file = \"\"\n[display]\nconnector = \"\"\n";
        let c = Config::parse(&format!("version = {CONFIG_VERSION}\n{text}")).unwrap().0;
        assert_eq!((c.recordings.path, c.metadata.path, c.display.connector), (None, None, None));
        assert_eq!((c.lights.mqtt_password_file, c.audible.activation_bytes_file), (None, None));
    }

    /// A port of 0 is refused wherever ports are given.
    #[test]
    fn ports_from_one() {
        for part in ["live_tv", "radio", "online_video", "web", "downloads"] {
            let e =
                Config::parse(&format!("version = {CONFIG_VERSION}\n[{part}]\ntcp_ports = [443, 0]\n")).unwrap_err();
            assert!(e.to_string().contains(&format!("[{part}] tcp_ports")), "{e}");
        }
    }

    #[test]
    fn migration_29_to_30_gives_keys_actions() {
        // The section as it was: the new comments.
        let old = format!("version = 29\n[audio]\n{INPUT_SECTION_26}\n[web]\nenabled = true\n");
        let new = migrate_text_to(&old, 29, 30);
        assert_eq!(new, format!("version = 30\n[audio]\n{INPUT_SECTION}\n[web]\nenabled = true\n"));
        assert!(include_str!("../../../deploy/prmp.toml.example").contains(INPUT_SECTION.trim_start()));
        // Keys in each way they can be written; other sections stay.
        for keys in [
            "[input]\nkeys = { KEY_PROG1 = \"app1\", \"217\"=\"mute\" } # mine\ndevices = [\"home\"]\n",
            "[input]\n# mine\n\n[input.keys]\nKEY_PROG1 = 'app1' # \"=\"\n217 = \"mute\"\n[web]\nenabled = true\n",
            "input.keys.KEY_PROG1 = \"app1\"\ninput.keys.217 = \"mute\"\n",
        ] {
            let old = format!("version = 29\n{keys}");
            let new = migrate_text_to(&old, 29, 30);
            let mut table: toml::Table = toml::from_str(&old).unwrap();
            migrate_table_to(&mut table, 29, 30);
            assert_eq!(toml::from_str::<toml::Table>(&new).unwrap(), table, "{new}");
            let cfg = Config::parse(&new).unwrap().0;
            assert_eq!(cfg.input.keys["KEY_PROG1"], "key:app1");
            assert_eq!(cfg.input.keys["217"], "key:mute");
            assert_eq!((cfg.input.number_wait, cfg.input.long_press), (2.0, 0.6));
        }
        // The waiting times: whole numbers too, within their ranges.
        let input = |s: &str| {
            Config::parse(&format!("version = 30\n[input]\n{s}\n")).and_then(|(c, _)| c.validate().map(|_| c))
        };
        assert_eq!(input("number_wait = 3").unwrap().input.number_wait, 3.0);
        assert!(input("number_wait = 0").is_err() && input("long_press = 5.0").is_err());
    }

    #[test]
    fn migration_31_to_32_adds_photos() {
        let old = "version = 31\n[downloads]\nenabled = true\n";
        let new = migrate_text_to(old, 31, 32);
        assert_eq!(new, format!("version = 32\n[downloads]\nenabled = true\n{PHOTOS_SECTION}"));
        assert_eq!(migrate_text_to(&new, 31, 32), new);
        let (cfg, _) = Config::parse(&new).unwrap();
        assert!(!cfg.photos.enabled && cfg.photos.albums.is_none());
        assert_eq!(cfg.photo_albums_dir(), cfg.metadata_dir().join("albums"));
        assert_eq!(cfg.photos.uploads_in_library().as_deref(), Some("Uploads"));

        let photos = |s: &str| {
            Config::parse(&format!("version = 32\n[photos]\n{s}\n")).and_then(|(c, _)| c.validate().map(|_| c.photos))
        };
        assert!(photos("enabled = true").is_err());
        let on = photos("enabled = true\npath = \"/p\"\nuploads = \"/New/Phone/\"").unwrap();
        assert_eq!(on.uploads_in_library().as_deref(), Some("New/Phone"));
        assert_eq!(photos("uploads = \" \"").unwrap().uploads_in_library(), None);
        assert!(photos("uploads = \"../x\"").is_err() && photos("uploads = \".new\"").is_err());
    }

    #[test]
    fn migration_32_to_33_adds_the_libraries() {
        let old = format!("version = 32\n{PHOTOS_SECTION}\n[downloads]\nenabled = true\n");
        let new = migrate_text_to(&old, 32, 33);
        let section = photos_comments_33(PHOTOS_SECTION) + LIBRARIES_COMMENT;
        assert!(section.contains(READ_COMMENT_33) && section.contains(UPLOADS_COMMENT_33));
        assert_eq!(new, format!("version = 33\n{section}\n[downloads]\nenabled = true\n"));
        assert_eq!(migrate_text_to(&new, 32, 33), new);
        let example = include_str!("../../../deploy/prmp.toml.example");
        assert!(example.contains(&section.trim_start().replace("# libraries =", "libraries =")));
        assert_eq!(Config::parse(&new).unwrap().0.photos.libraries_in_library().as_deref(), Some("Libraries"));
        // Without the section, nothing is said about it.
        assert_eq!(migrate_text_to("version = 32\n", 32, 33), "version = 33\n");

        let photos = |s: &str| {
            Config::parse(&format!("version = 33\n[photos]\npath = \"/p\"\n{s}\n"))
                .and_then(|(c, _)| c.validate().map(|_| c.photos))
        };
        let written = |s: &str| photos(s).unwrap().written();
        assert_eq!(written(""), [PathBuf::from("/p/Uploads"), "/p/Libraries".into()]);
        assert_eq!(written("libraries = \"\""), [PathBuf::from("/p/Uploads")]);
        for bad in ["libraries = \".x\"", "libraries = \"Uploads\"", "libraries = \"Uploads/of people\""] {
            assert!(photos(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn migration_28_to_29_adds_info_pages() {
        let old = "version = 28\n[downloads]\nenabled = true\n";
        let new = migrate_text_to(old, 28, 29);
        assert_eq!(new, format!("version = 29\n[downloads]\nenabled = true\n{INFO_PAGES_SECTION}"));
        let off = new
            .replace("[info_pages]", "[info_pages] #")
            .replace("there, nothing else. Needs [downloads].\nenabled = true", "x\nenabled = false");
        assert!(!Config::parse(&off).unwrap().0.info_pages.enabled);
        assert_eq!(migrate_text_to(&off, 28, 29), off);
        assert!(include_str!("../../../deploy/prmp.toml.example").contains(INFO_PAGES_SECTION.trim_start()));
    }

    #[test]
    fn migration_27_to_28_documents_volume_on_tv() {
        let old = "version = 27\n[audio]\nvolume = \"auto\"\n\n[mpv]\nprogram = \"auto\"\n";
        let new = migrate_text_to(old, 27, 28);
        assert_eq!(
            new,
            format!("version = 28\n[audio]\nvolume = \"auto\"\n{VOLUME_ON_TV_COMMENT}\n[mpv]\nprogram = \"auto\"\n")
        );
        assert_eq!(migrate_text_to(&new, 27, 28), new);
        assert!(Config::parse(&new).unwrap().0.audio.volume_on_tv);
        let off = new.replace("# volume_on_tv = true", "volume_on_tv = false");
        assert!(!Config::parse(&off).unwrap().0.audio.volume_on_tv);
        assert!(include_str!("../../../deploy/prmp.toml.example").contains(VOLUME_ON_TV_COMMENT));
    }

    #[test]
    fn migration_26_to_27_documents_tv_on_idle() {
        // As version 16 left it: right after the commented tv_on.
        let old = format!("version = 26\n[cec]\nenabled = true\n{TV_ON_COMMENT}\n[lights]\n");
        let new = migrate_text_to(&old, 26, 27);
        assert!(new.contains(&format!("# tv_on = \"live_tv\"\n{TV_ON_IDLE_COMMENT}# A TV that comes on")), "{new}");
        assert_eq!(migrate_text_to(&new, 26, 27), new);
        assert_eq!(Config::parse(&old).unwrap().0.cec.tv_on_idle, TvOnIdle::Blank);
        let set = new.replace("# tv_on_idle = \"blank\"", "tv_on_idle = \"live_tv\"");
        assert_eq!(Config::parse(&set).unwrap().0.cec.tv_on_idle, TvOnIdle::LiveTv);
        // tv_on set, or not mentioned at all.
        let new = migrate_text_to("version = 26\n[cec]\ntv_on = \"resume\"\ntv_on_wait_ms = 5\n", 26, 27);
        assert_eq!(new, format!("version = 27\n[cec]\ntv_on = \"resume\"\n{TV_ON_IDLE_COMMENT}tv_on_wait_ms = 5\n"));
        let new = migrate_text_to("version = 26\n[cec]\nenabled = true\n", 26, 27);
        assert_eq!(new, format!("version = 27\n[cec]\nenabled = true\n{TV_ON_IDLE_COMMENT}"));
        assert!(include_str!("../../../deploy/prmp.toml.example").contains(TV_ON_IDLE_COMMENT));
    }

    #[test]
    fn migration_25_to_26_adds_input() {
        let old = "version = 25\n[audio]\ndevice = \"x\"\n";
        let new = migrate_text_to(old, 25, 26);
        assert_eq!(new, format!("version = 26\n[audio]\ndevice = \"x\"\n{INPUT_SECTION_26}"));
        assert_eq!(migrate_text_to(&new, 25, 26), new);
        let (cfg, _) = Config::parse(&new).unwrap();
        assert!(cfg.input.enabled && cfg.input.devices.is_empty() && cfg.input.keys.is_empty());
        let set = new.replace("# keys = {", "keys = {").replace("devices = []", "devices = [\"Remote\"]");
        let (cfg, _) = Config::parse(&set).unwrap();
        assert_eq!(cfg.input.devices, ["Remote"]);
        assert_eq!(cfg.input.keys.get("KEY_PROG1").map(String::as_str), Some("key:app1"));
        assert_eq!(cfg.input.keys.get("217").map(String::as_str), Some("key:app2"));
        assert!(include_str!("../../../deploy/prmp.toml.example").contains(INPUT_SECTION.trim_start()));
    }

    #[test]
    fn migration_24_to_25_documents_audio_description() {
        let old = "version = 24\n[mpv]\naudio_languages = \"de\"\n\n[audio]\n";
        let new = migrate_text_to(old, 24, 25);
        assert_eq!(
            new,
            format!("version = 25\n[mpv]\naudio_languages = \"de\"\n{AUDIO_DESCRIPTION_COMMENT}\n[audio]\n")
        );
        assert_eq!(migrate_text_to(&new, 24, 25), new);
        assert!(!Config::parse(old).unwrap().0.mpv.audio_description);
        let on = new.replace("# audio_description = false", "audio_description = true");
        assert!(Config::parse(&on).unwrap().0.mpv.audio_description);
        assert!(include_str!("../../../deploy/prmp.toml.example").contains(AUDIO_DESCRIPTION_COMMENT));
    }

    #[test]
    fn migration_23_to_24_documents_mediathek() {
        let old = "version = 23\n[online_video]\nenabled = true\n\n[audio]\n";
        let new = migrate_text_to(old, 23, 24);
        assert_eq!(new, format!("version = 24\n[online_video]\nenabled = true\n{MEDIATHEK_COMMENT}\n[audio]\n"));
        assert_eq!(migrate_text_to(&new, 23, 24), new);
        assert!(Config::parse(old).unwrap().0.online_video.mediathek);
        let off = new.replace("# mediathek = true", "mediathek = false");
        assert!(!Config::parse(&off).unwrap().0.online_video.mediathek);
        assert!(include_str!("../../../deploy/prmp.toml.example").contains(MEDIATHEK_COMMENT));
    }

    #[test]
    fn migration_22_to_23_volume_target_auto() {
        let old = format!(
            "version = 22\n[cec]\nenabled = true\n{VOLUME_TARGET_COMMENT_22}\nvolume_target = \"tv\"\n\n[audio]\n"
        );
        let new = migrate_text_to(&old, 22, 23);
        assert_eq!(
            new,
            format!(
                "version = 23\n[cec]\nenabled = true\n{VOLUME_TARGET_COMMENT}\nvolume_target = \"auto\"\n\n[audio]\n"
            )
        );
        assert_eq!(migrate_text_to(&new, 22, 23), new);
        assert_eq!(Config::parse(&old).unwrap().0.cec.volume_target, VolumeTarget::Auto);
        assert_eq!(Config::parse(&new).unwrap().0.cec.volume_target, VolumeTarget::Auto);
        // A chosen soundbar stays.
        let bar = old.replace("\"tv\"", "\"audio_system\"");
        assert!(migrate_text_to(&bar, 22, 23).contains("volume_target = \"audio_system\""));
        assert_eq!(Config::parse(&bar).unwrap().0.cec.volume_target, VolumeTarget::AudioSystem);
        assert!(include_str!("../../../deploy/prmp.toml.example").contains(VOLUME_TARGET_COMMENT));
    }

    #[test]
    fn migration_21_to_22_documents_cookies() {
        let old = "version = 21\n[online_video]\nenabled = true\nsearch_results = 20\n\n[audio]\n";
        let new = migrate_text_to(old, 21, 22);
        assert_eq!(
            new,
            format!("version = 22\n[online_video]\nenabled = true\nsearch_results = 20\n{COOKIES_COMMENT}\n[audio]\n")
        );
        assert_eq!(migrate_text_to(&new, 21, 22), new);
        assert_eq!(Config::parse(old).unwrap().0.online_video.cookies, "");
        let set = new.replace("# cookies = ", "cookies = ");
        let cfg = Config::parse(&set).unwrap().0;
        assert_eq!(cfg.online_video.cookies, "/etc/prmp/youtube-cookies.txt");
        assert!(cfg.validate().is_ok());
        let rel = Config {
            online_video: OnlineVideoConfig { enabled: true, cookies: "c.txt".into(), ..cfg.online_video.clone() },
            ..cfg
        };
        assert!(rel.validate().is_err());
        assert!(include_str!("../../../deploy/prmp.toml.example").contains(COOKIES_COMMENT));
    }

    #[test]
    fn migration_20_to_21_documents_teletext() {
        let old = "version = 20\n[live_tv]\nenabled = true\ntcp_ports = [554]\n\n[cec]\n";
        let new = migrate_text_to(old, 20, 21);
        assert_eq!(
            new,
            format!("version = 21\n[live_tv]\nenabled = true\ntcp_ports = [554]\n{TELETEXT_COMMENT}\n[cec]\n")
        );
        assert_eq!(migrate_text_to(&new, 20, 21), new);
        assert!(Config::parse(old).unwrap().0.live_tv.teletext);
        let off = new.replace("# teletext = true", "teletext = false");
        assert!(!Config::parse(&off).unwrap().0.live_tv.teletext);
        assert!(include_str!("../../../deploy/prmp.toml.example").contains(TELETEXT_COMMENT));
    }

    #[test]
    fn migration_18_to_19_switches_recordings_by_enabled() {
        // A path set: recording stays on, with the switch; the old comment
        // no longer says the path switches it on.
        let old = "version = 18\n[live_tv]\nenabled = true\n\n[recordings]\n# Live TV recordings, stored as sent (MPEG-TS, no transcoding). Set a\n# folder to switch recording on.\npath = \"/r\"\nmax_gb = 300\n";
        let new = migrate_text_to(old, 18, 19);
        assert_eq!(
            new,
            format!(
                "version = 19\n[live_tv]\nenabled = true\n\n[recordings]\n{V19_RECORDINGS_COMMENT}\nenabled = true\n# Live TV recordings, stored as sent (MPEG-TS, no transcoding).\npath = \"/r\"\nmax_gb = 300\n"
            )
        );
        assert_eq!(migrate_text_to(&new, 18, 19), new);
        let cfg = Config::parse(old).unwrap().0;
        assert_eq!(cfg.recordings.dir(), Some(&PathBuf::from("/r")));
        assert_eq!(Config::parse(&new).unwrap().0.recordings.dir(), Some(&PathBuf::from("/r")));
        // No path: off; no section: none added.
        let off = migrate_text_to("version = 18\n[recordings]\n#path = \"/r\"\n", 18, 19);
        assert!(
            off.contains(
                "[recordings]\n# Recording live TV programmes (needs [live_tv] and a path).\nenabled = false\n#path"
            ),
            "{off}"
        );
        assert_eq!(migrate_text_to("version = 18\n", 18, 19), "version = 19\n");
        assert!(Config::parse("version = 18\n").unwrap().0.recordings.dir().is_none());
        // Switched on without a path: refused.
        let bad: Config = toml::from_str("[recordings]\nenabled = true").unwrap();
        assert!(bad.validate().is_err());
    }

    #[test]
    fn web_zoom_and_stream_limit() {
        let web = |t: &str| Config::parse(&format!("version = 18\n[web]\n{t}\n")).map(|c| c.0.web);
        assert_eq!(web("zoom = 150").unwrap().zoom, PageZoom::Percent(150));
        assert_eq!(web("zoom = \"175%\"").unwrap().zoom, PageZoom::Percent(175));
        assert!(web("zoom = 1000").is_err() && web("zoom = \"big\"").is_err());
        assert_eq!(PageZoom::Auto.percent(1080), 125);
        assert_eq!(PageZoom::Auto.percent(2160), 250);
        assert_eq!(PageZoom::Auto.percent(720), 100);
        assert_eq!(PageZoom::Auto.percent(1440), 175);
        let limit = web("stream_limit = \"1280x720@30\"").unwrap().stream_limit;
        assert_eq!(limit, StreamLimit::Max { width: 1280, height: 720, fps: Some(30.0) });
        assert!(limit.allows(1280, 720, Some(29.97), false, None) && !limit.allows(1280, 720, Some(50.0), false, None));
        assert!(!limit.allows(1920, 1080, None, true, None));
        assert!(web("stream_limit = \"big\"").is_err());
        let auto = StreamLimit::Auto;
        assert!(auto.allows(1920, 1080, Some(60.0), false, None) && !auto.allows(3840, 2160, Some(50.0), false, None));
        assert!(
            auto.allows(3840, 2160, Some(50.0), true, None) && StreamLimit::None.allows(7680, 4320, None, false, None)
        );
        // "auto": not larger than the TV shows.
        let hd = Some((1920, 1080));
        assert!(!auto.allows(3840, 2160, Some(50.0), true, hd) && auto.allows(1920, 1080, Some(50.0), true, hd));
        assert!(!auto.allows(1920, 1080, None, false, Some((1280, 720))));
        assert!(StreamLimit::None.allows(3840, 2160, None, false, hd));
    }

    #[test]
    fn migration_16_to_17_adds_web() {
        let old = "version = 16\n[cec]\nenabled = true\n";
        let new = migrate_text_to(old, 16, 17);
        assert_eq!(new, format!("version = 17\n[cec]\nenabled = true\n{WEB_SECTION}"));
        let cfg = Config::parse(&new).unwrap().0;
        assert!(!cfg.web.enabled);
        assert_eq!((cfg.web.mode.as_str(), cfg.web.tcp_ports.clone()), ("1920x1080@50", vec![80, 443]));
        assert_eq!(migrate_text_to(&new, 16, 17), new);
        assert!(!Config::parse(old).unwrap().0.web.enabled);
        assert!(include_str!("../../../deploy/prmp.toml.example").contains("[web]"));
    }

    #[test]
    fn migration_15_to_16_documents_tv_on() {
        let old = "version = 15\n[cec]\nenabled = true\n\n[lights]\n";
        let new = migrate_text_to(old, 15, 16);
        assert_eq!(new, format!("version = 16\n[cec]\nenabled = true\n{TV_ON_COMMENT}\n[lights]\n"));
        let cfg = Config::parse(old).unwrap().0;
        assert_eq!((cfg.cec.tv_on, cfg.cec.tv_on_wait_ms), (TvOn::LiveTv, 0));
        let set = new
            .replace("# tv_on = \"live_tv\"", "tv_on = \"resume\"")
            .replace("# tv_on_wait_ms = 0", "tv_on_wait_ms = 3000");
        let cfg = Config::parse(&set).unwrap().0;
        assert_eq!((cfg.cec.tv_on, cfg.cec.tv_on_wait_ms), (TvOn::Resume, 3000));
        assert_eq!(migrate_text_to(&new, 15, 16), new);
        assert!(include_str!("../../../deploy/prmp.toml.example").contains(TV_ON_COMMENT.lines().next().unwrap()));
    }

    #[test]
    fn migration_14_to_15_documents_hdr_mode() {
        let old = "version = 14\n[mpv]\nargs = [\"--vo=gpu\"]\n\n[display]\n";
        let new = migrate_text_to(old, 14, 15);
        assert_eq!(new, format!("version = 15\n[mpv]\nargs = [\"--vo=gpu\"]\n{HDR_MODE_COMMENT}\n[display]\n"));
        assert_eq!(Config::parse(old).unwrap().0.mpv.hdr_mode, HdrMode::Convert);
        let set = new.replace("# hdr_mode = \"convert\"", "hdr_mode = \"passthrough\"");
        assert_eq!(Config::parse(&set).unwrap().0.mpv.hdr_mode, HdrMode::Passthrough);
        assert!(Config::parse(&set.replace("passthrough", "tv")).is_err(), "unknown values are refused");
        assert_eq!(migrate_text_to(&new, 14, 15), new);
        assert!(include_str!("../../../deploy/prmp.toml.example").contains(HDR_MODE_COMMENT.lines().next().unwrap()));
    }

    #[test]
    fn migration_13_to_14_documents_file_args() {
        let old = "version = 13\n[mpv]\nargs = [\"--vo=gpu\"]\n# a note\n\n[display]\n";
        let new = migrate_text_to(old, 13, 14);
        assert_eq!(
            new,
            format!("version = 14\n[mpv]\nargs = [\"--vo=gpu\"]\n{FILE_ARGS_COMMENT}# a note\n\n[display]\n")
        );
        // Read as before (none), and once set, as set.
        let (cfg, from) = Config::parse(old).unwrap();
        assert_eq!(from, 13);
        assert!(cfg.mpv.file_args.is_empty());
        let set = new.replace("# file_args = [", "file_args = [");
        let cfg = Config::parse(&set).unwrap().0;
        assert_eq!(cfg.mpv.file_args[0], "--cache=yes");
        assert_eq!(cfg.mpv.file_args.len(), 4);
        // Twice: added once.
        assert_eq!(migrate_text_to(&new, 13, 14), new);
        // The example shows it.
        assert!(include_str!("../../../deploy/prmp.toml.example").contains(FILE_ARGS_COMMENT.lines().next().unwrap()));
    }

    #[test]
    fn migration_12_to_13_adds_the_switches() {
        let photos = photos_comments_33(PHOTOS_SECTION) + LIBRARIES_COMMENT;
        // Videos and lights were on by having a path / a device.
        let old = "version = 12\n\n[music]\n# mine\npath = \"/m\"\n\n[video]\npath = \"/v\"\n\n[lights]\nzigbee_device = \"auto\"\n";
        let new = migrate_text(old, 12);
        assert_eq!(
            new,
            format!(
                "version = {CONFIG_VERSION}\n\n[music]\n{V13_MUSIC_COMMENT}\nenabled = true\n# mine\npath = \"/m\"\n\n[video]\n{V13_VIDEO_COMMENT}\nenabled = true\npath = \"/v\"\n\n[lights]\n{V13_LIGHTS_COMMENT}\nenabled = true\nzigbee_device = \"auto\"\n{WEB_SECTION}{WEB_ZOOM_COMMENT}{INPUT_SECTION}{INFO_PAGES_SECTION}{photos}"
            )
        );
        let mut t: toml::Table = toml::from_str(old).unwrap();
        migrate_table(&mut t, 12);
        assert_eq!(t, toml::from_str::<toml::Table>(&new).unwrap());
        let (cfg, v) = Config::parse(&new).unwrap();
        assert_eq!(v, CONFIG_VERSION);
        assert!(cfg.music.enabled && cfg.video.enabled && cfg.lights.enabled && cfg.lights.builtin());
        cfg.validate().unwrap();
        assert_eq!(migrate_text(&new, CONFIG_VERSION), new);
        // Empty path, no Zigbee, sections missing: off, sections added at the end.
        let old = "version = 12\n[video]\npath = \"\"\n";
        let new = migrate_text(old, 12);
        assert_eq!(
            new,
            format!(
                "version = {CONFIG_VERSION}\n[video]\n{V13_VIDEO_COMMENT}\nenabled = false\npath = \"\"\n\n[music]\n{V13_MUSIC_COMMENT}\nenabled = true\n\n[lights]\n{V13_LIGHTS_COMMENT}\nenabled = false\n{WEB_SECTION}{WEB_ZOOM_COMMENT}{INPUT_SECTION}{INFO_PAGES_SECTION}{photos}"
            )
        );
        let mut t: toml::Table = toml::from_str(old).unwrap();
        migrate_table(&mut t, 12);
        assert_eq!(t, toml::from_str::<toml::Table>(&new).unwrap());
        let cfg = Config::parse(&new).unwrap().0;
        assert!(cfg.music.enabled && !cfg.video.enabled && !cfg.lights.enabled);
        // A switch written by hand before the update is kept.
        let own = "version = 12\n[music]\nenabled = false\n";
        let new = migrate_text(own, 12);
        assert!(
            new.starts_with(&format!("version = {CONFIG_VERSION}\n[music]\nenabled = false\n\n[video]\n"))
                && !new.contains(V13_MUSIC_COMMENT),
            "{new}"
        );
        assert!(!Config::parse(&new).unwrap().0.music.enabled);
        // Only radio and TV: no paths needed.
        let cfg: Config = toml::from_str("[music]\nenabled = false\npath = \"\"\n[live_tv]\nenabled = true\n").unwrap();
        cfg.validate().unwrap();
        // A part switched on needs its settings.
        for bad in ["[music]\npath = \"\"", "[video]\nenabled = true", "[lights]\nenabled = true"] {
            let cfg: Config = toml::from_str(bad).unwrap();
            assert!(cfg.validate().is_err(), "{bad}");
        }
    }

    #[test]
    fn auto_mpv_prefers_the_raspberry_pi_build() {
        let tmp = tempfile::tempdir().unwrap();
        let rpi = tmp.path().join("mpv");
        assert_eq!(MpvConfig::auto_program(&rpi), PathBuf::from(SYSTEM_MPV));
        std::fs::write(&rpi, "").unwrap();
        assert_eq!(MpvConfig::auto_program(&rpi), rpi);
        let mut m = MpvConfig { program: "/opt/mpv".into(), ..MpvConfig::default() };
        m.resolve_program();
        assert_eq!(m.program, PathBuf::from("/opt/mpv"));
    }

    #[test]
    fn migration_4_to_5_renames_sections() {
        // The version-4 example, with some values changed, as a user's file.
        let old = include_str!("testdata/prmp.v4.toml")
            .replace("path = \"/srv/music\"", "path = \"/m\"")
            .replace("replaygain = \"auto\"", "replaygain = \"track\"")
            .replace("mpv_args = [\"--vo=gpu\"", "mpv_args = [\"--vo=x\"")
            .replace("audio_languages = \"\"", "audio_languages = \"de\"")
            .replace("# password_file", "password_file")
            .replace("base_topic = \"zigbee2mqtt\"", "base_topic = \"z\"")
            .replace("[tv]\n# Live TV (IPTV), played by mpv with the [video] settings. Channels come\n# from an M3U playlist (e.g. your provider's), imported with\n# `prmpctl tv import FILE` or from the app.\nenabled = false", "[tv]\n# Live TV (IPTV), played by mpv with the [video] settings. Channels come\n# from an M3U playlist (e.g. your provider's), imported with\n# `prmpctl tv import FILE` or from the app.\nenabled = true");
        let (cfg, from) = Config::parse(&old).unwrap();
        assert_eq!(from, 4);
        let check = |cfg: &Config| {
            assert_eq!(cfg.music.path, PathBuf::from("/m"));
            assert_eq!(cfg.audio.replaygain, "track");
            assert_eq!(cfg.audio.device, "hdmi:CARD=vc4hdmi0,DEV=0");
            assert_eq!(cfg.mpv.args[0], "--vo=x");
            assert_eq!(cfg.mpv.program, PathBuf::from("auto"));
            assert_eq!(cfg.mpv.audio_languages, "de");
            assert_eq!(cfg.lights.mqtt_base_topic, "z");
            assert_eq!(cfg.lights.mqtt_password_file, Some(PathBuf::from("/etc/prmp/mqtt-password")));
            assert!(cfg.live_tv.enabled);
        };
        check(&cfg);
        let new = migrate_text(&old, 4);
        let (cfg2, v) = Config::parse(&new).unwrap();
        assert_eq!(v, CONFIG_VERSION);
        check(&cfg2);
        let mut t: toml::Table = toml::from_str(&old).unwrap();
        migrate_table(&mut t, 4);
        assert_eq!(t, toml::from_str::<toml::Table>(&new).unwrap());
        // Layout: one section each, comments moved with their keys.
        for h in ["[music]", "[audio]", "[mpv]", "[live_tv]"] {
            assert_eq!(new.matches(&format!("\n{h}\n")).count(), 1, "{h}: {new}");
        }
        for h in ["[library]", "[output]", "[playback]", "[tv]"] {
            assert!(!new.contains(&format!("{h}\n")), "{h}: {new}");
        }
        assert!(new.contains("[mpv]\n# mpv, which plays videos and live TV.\n# \"auto\": prmp's mpv for the Raspberry Pi 5 (apk prmp-mpv-rpi, hardware\n# HEVC decoding) if installed, else /usr/bin/mpv.\nprogram = \"auto\"\n# Full screen on the HDMI output without a desktop.\nargs = [\"--vo=x\""), "{new}");
        assert!(
            new.contains("volume = \"auto\"\n\n# Loudness normalisation")
                || new.contains("volume = \"auto\"\n# Loudness normalisation"),
            "{new}"
        );
        assert!(new.contains("mqtt_base_topic = \"z\"\nmqtt_username = \"\"\nmqtt_password_file = "), "{new}");
        assert!(new.contains("with the [mpv] settings") && new.contains("`prmpctl live-tv import FILE`"), "{new}");
        assert_eq!(migrate_text(&new, CONFIG_VERSION), new);
        // A minimal file.
        let new =
            migrate_text_to("version = 4\n[video]\npath = \"/v\"\nmpv = \"/opt/mpv\"\n[tv]\nenabled = true\n", 4, 13);
        assert!(
            new.starts_with(&format!(
                "version = 13\n[video]\n{V13_VIDEO_COMMENT}\nenabled = true\npath = \"/v\"\n\n[mpv]\n# mpv, which plays videos and live TV.\nprogram = \"/opt/mpv\"\n{}\n[live_tv]\nenabled = true\n\n[metadata]\n",
                mpv_profiles_comment()
            )),
            "{new}"
        );
    }

    #[test]
    fn migration_3_to_4_adds_zigbee() {
        let old = "version = 3\n\n[lights]\nmqtt_host = \"127.0.0.1\"\n";
        let new = migrate_text(old, 3);
        assert!(
            new.contains(&format!("[lights]\n{V13_LIGHTS_COMMENT}\nenabled = true\n# prmpd's own Zigbee")),
            "{new}"
        );
        assert!(new.contains("zigbee_device = \"\"\n"), "{new}");
        let (cfg, v) = Config::parse(&new).unwrap();
        assert_eq!(
            (v, cfg.lights.mqtt(), cfg.lights.builtin(), cfg.lights.zigbee_channel),
            (CONFIG_VERSION, true, false, 15)
        );
        cfg.validate().unwrap();
        let new = migrate_text("version = 3\n[state]\ndir = \"/x\"\n", 3);
        assert!(new.contains("[lights]\n# Zigbee lights (Lights tab); needs zigbee_device or mqtt_host.\nenabled = false\n# prmpd's own Zigbee coordinator (no Zigbee2MQTT or MQTT broker needed):\n# the USB stick with deCONZ firmware (ConBee II or III). \"auto\" finds it;\n# or a path such as \"/dev/ttyUSB0\"; \"\" = none. Use either this or mqtt_host.\nzigbee_device = \"\"\n# Channel for the network prmpd forms (11–26; 15, 20 or 25 avoid most Wi-Fi).\nzigbee_channel = 15\n"), "{new}");
        assert!(new.contains("\n[metadata]\n") && new.contains("\n[recordings]\n"), "{new}");
        assert_eq!(migrate_text(&new, CONFIG_VERSION), new);
        let both: Config =
            toml::from_str("[lights]\nenabled = true\nzigbee_device = \"auto\"\nmqtt_host = \"x\"").unwrap();
        assert!(both.validate().is_err());
    }

    #[test]
    fn migration_7_to_8_adds_downloads() {
        let old = "# mine\nversion = 7\n\n[online_video]\nenabled = true\n";
        let (cfg, from) = Config::parse(old).unwrap();
        assert_eq!(from, 7);
        assert!(cfg.downloads.enabled && cfg.online_video.enabled);
        let new = migrate_text(old, 7);
        assert!(
            new.starts_with(&format!("# mine\nversion = {CONFIG_VERSION}\n\n[online_video]\nenabled = true\n")),
            "{new}"
        );
        assert!(new.contains("\n[downloads]\n# Downloads the player makes itself"), "{new}");
        let (cfg2, v) = Config::parse(&new).unwrap();
        assert_eq!(
            (v, cfg2.downloads.enabled, cfg2.downloads.tcp_ports.clone()),
            (CONFIG_VERSION, true, vec![443, 80])
        );
        let mut t: toml::Table = toml::from_str(old).unwrap();
        migrate_table(&mut t, 7);
        assert_eq!(t, toml::from_str::<toml::Table>(&new).unwrap());
        assert_eq!(migrate_text(&new, CONFIG_VERSION), new);
        // Switched off by hand before: kept.
        let own = "version = 7\n[downloads]\nenabled = false\n";
        let new = migrate_text(own, 7);
        assert_eq!(new.matches("\n[downloads]\n").count(), 1, "{new}");
        assert!(!Config::parse(&new).unwrap().0.downloads.enabled);
    }

    #[test]
    fn migration_8_to_9_adds_radio() {
        let old = "# mine\nversion = 8\n\n[downloads]\nenabled = false\n";
        let (cfg, from) = Config::parse(old).unwrap();
        assert_eq!(from, 8);
        assert!(cfg.radio.enabled && !cfg.downloads.enabled);
        let new = migrate_text(old, 8);
        assert!(
            new.starts_with(&format!("# mine\nversion = {CONFIG_VERSION}\n\n[downloads]\nenabled = false\n")),
            "{new}"
        );
        assert!(new.contains("\n[radio]\n# Internet radio") && new.contains("\ndirectory = \"auto\"\n"), "{new}");
        let (cfg2, v) = Config::parse(&new).unwrap();
        assert_eq!(v, CONFIG_VERSION);
        assert!(cfg2.radio.enabled);
        assert_eq!(cfg2.radio.tcp_ports, vec![80, 443, 8000, 8080, 8443, 8888, 9000]);
        assert_eq!(cfg2.radio.directory, "auto");
        let mut t: toml::Table = toml::from_str(old).unwrap();
        migrate_table(&mut t, 8);
        assert_eq!(t, toml::from_str::<toml::Table>(&new).unwrap());
        assert_eq!(migrate_text(&new, CONFIG_VERSION), new);
        // A section already there (written by hand) is kept.
        let own = "version = 8\n[radio]\nenabled = false\ntcp_ports = [8000]\n";
        let new = migrate_text(own, 8);
        assert_eq!(new.matches("[radio]").count(), 1, "{new}");
        let cfg3 = Config::parse(&new).unwrap().0;
        assert!(!cfg3.radio.enabled);
        assert_eq!(cfg3.radio.tcp_ports, vec![8000]);
        // From the oldest version, on disk, with a backup.
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("prmp.toml");
        std::fs::write(&f, "[library]\npath = \"/m\"\n").unwrap();
        assert_eq!(Config::migrate_file(&f).unwrap().map(|m| m.from), Some(1));
        let text = std::fs::read_to_string(&f).unwrap();
        assert!(text.contains("\n[radio]\n") && text.contains("\n[downloads]\n"), "{text}");
        assert!(Config::parse(&text).unwrap().0.radio.enabled);
        // Checked.
        for bad in ["[radio]\ntcp_ports = [0]", "[radio]\ndirectory = \"x y\"", "[radio]\ndirectory = \"\""] {
            let c: Config = toml::from_str(bad).unwrap();
            assert!(c.validate().is_err(), "{bad}");
        }
        let c: Config = toml::from_str("[radio]\ndirectory = \"de1.api.radio-browser.info\"").unwrap();
        c.validate().unwrap();
    }

    #[test]
    fn migration_6_to_7_adds_online_video() {
        let old = "# mine\nversion = 6\n\n[live_tv]\nenabled = true\ntcp_ports = [8080]\n";
        let (cfg, from) = Config::parse(old).unwrap();
        assert_eq!(from, 6);
        assert!(!cfg.online_video.enabled && cfg.live_tv.enabled);
        assert_eq!(cfg.online_video.tcp_ports, vec![443, 80]);
        let new = migrate_text(old, 6);
        assert!(
            new.starts_with(&format!(
                "# mine\nversion = {CONFIG_VERSION}\n\n[live_tv]\nenabled = true\ntcp_ports = [8080]\n"
            )),
            "{new}"
        );
        assert!(
            new.contains("\n[online_video]\n# Online videos") && new.contains("\nenabled = false\n# The yt-dlp"),
            "{new}"
        );
        let (cfg2, v) = Config::parse(&new).unwrap();
        assert_eq!(
            (v, cfg2.online_video.yt_dlp.as_str(), cfg2.online_video.search_results),
            (CONFIG_VERSION, "yt-dlp", 20)
        );
        assert_eq!(cfg2.online_video.format, OnlineVideoConfig::default().format);
        // Table and text migration agree.
        let mut t: toml::Table = toml::from_str(old).unwrap();
        migrate_table(&mut t, 6);
        assert_eq!(t, toml::from_str::<toml::Table>(&new).unwrap());
        assert_eq!(migrate_text(&new, CONFIG_VERSION), new);
        // A section already there (written by hand) is kept.
        let own = "version = 6\n[online_video]\nenabled = true\n";
        let new = migrate_text(own, 6);
        assert_eq!(new.matches("[online_video]").count(), 1, "{new}");
        assert!(Config::parse(&new).unwrap().0.online_video.enabled);
        // On disk.
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("prmp.toml");
        std::fs::write(&f, old).unwrap();
        assert_eq!(Config::migrate_file(&f).unwrap().map(|m| m.from), Some(6));
        assert!(std::fs::read_to_string(&f).unwrap().contains("[online_video]"));
        // Checked when enabled.
        let bad: Config = toml::from_str("[online_video]\nenabled = true\nyt_dlp = \"a,b\"").unwrap();
        assert!(bad.validate().is_err());
        let bad: Config = toml::from_str("[online_video]\nenabled = true\nformat = \"best video\"").unwrap();
        assert!(bad.validate().is_err());
    }

    #[test]
    fn unknown_keys_are_rejected() {
        assert!(Config::parse("[network]\nport = 1").is_err());
    }
}
