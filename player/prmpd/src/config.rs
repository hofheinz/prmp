//! Configuration file (`/etc/prmp/prmp.toml`). Every setting has a default.

use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Config {
    pub library: LibraryConfig,
    pub network: NetworkConfig,
    pub output: OutputConfig,
    pub cec: CecConfig,
    pub playback: PlaybackConfig,
    pub display: DisplayConfig,
    pub state: StateConfig,
    pub security: SecurityConfig,
    pub audible: AudibleConfig,
    pub video: VideoConfig,
    pub lights: LightsConfig,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct LightsConfig {
    /// MQTT broker that Zigbee2MQTT uses; empty: no lights.
    pub mqtt_host: String,
    pub mqtt_port: u16,
    /// Zigbee2MQTT's base topic.
    pub base_topic: String,
    pub username: String,
    /// File holding the MQTT password (keep it mode 0600).
    pub password_file: Option<PathBuf>,
}

impl Default for LightsConfig {
    fn default() -> Self {
        LightsConfig {
            mqtt_host: String::new(),
            mqtt_port: 1883,
            base_topic: "zigbee2mqtt".into(),
            username: String::new(),
            password_file: None,
        }
    }
}

impl LightsConfig {
    pub fn enabled(&self) -> bool {
        !self.mqtt_host.trim().is_empty()
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct VideoConfig {
    /// Root folder of the video library (disc images and video files);
    /// empty: no videos.
    pub path: PathBuf,
    /// Rescan at start-up.
    pub scan_on_start: bool,
    /// The mpv program.
    pub mpv: PathBuf,
    /// Output and decoding options for mpv (default: full-screen on the
    /// DRM output without a desktop, hardware decoding where safe).
    pub mpv_args: Vec<String>,
    /// Audio formats passed through to the soundbar undecoded
    /// (mpv `--audio-spdif`), e.g. "ac3,eac3,dts,truehd,dts-hd"; "" = decode all.
    pub audio_passthrough: String,
    /// Preferred audio and subtitle languages (mpv `--alang`/`--slang`),
    /// e.g. "de,en".
    pub audio_languages: String,
    pub subtitle_languages: String,
}

impl Default for VideoConfig {
    fn default() -> Self {
        VideoConfig {
            path: PathBuf::new(),
            scan_on_start: true,
            mpv: "/usr/bin/mpv".into(),
            mpv_args: vec!["--vo=gpu".into(), "--gpu-context=drm".into(), "--hwdec=auto-safe".into()],
            audio_passthrough: "ac3,eac3,dts".into(),
            audio_languages: String::new(),
            subtitle_languages: String::new(),
        }
    }
}

impl VideoConfig {
    pub fn enabled(&self) -> bool {
        !self.path.as_os_str().is_empty()
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct LibraryConfig {
    /// Root folder of the music library.
    pub path: PathBuf,
    /// Rescan at start-up.
    pub scan_on_start: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct NetworkConfig {
    /// Address(es) to listen on. `[::]` accepts IPv4 and IPv6.
    pub listen: Vec<SocketAddr>,
    /// Interface whose directly connected subnets may connect ("*" = all
    /// non-loopback interfaces).
    pub interface: String,
    /// Additional client networks in CIDR notation, e.g. "10.8.0.0/24" (VPN).
    pub extra_allowed: Vec<String>,
    /// Unix socket for `prmpctl`.
    pub admin_socket: PathBuf,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct OutputConfig {
    /// ALSA device. vc4-hdmi needs the `hdmi:` device (IEC958 conversion).
    pub device: String,
    /// "stereo" or "5.1".
    pub layout: String,
    /// Upmix preset for the 5.1 layout (see `deploy/prmp.toml.example`).
    pub upmix: String,
    /// Volume control: "auto" (HDMI-CEC if available, else software),
    /// "cec", "software" (in the player, for DACs without a remote) or "none".
    pub volume: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct AudibleConfig {
    /// Activation bytes for playing your own Audible `.aax` files: 8 hex digits.
    pub activation_bytes: String,
    /// Or a file holding them (read once at start-up; keep it mode 0600).
    pub activation_bytes_file: Option<PathBuf>,
}

impl AudibleConfig {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VolumeTarget {
    Tv,
    AudioSystem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnTvStandby {
    Pause,
    Stop,
    Rewake,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct CecConfig {
    pub enabled: bool,
    pub device: PathBuf,
    pub osd_name: String,
    /// Where volume keys go (the M0 test found the TV the more reliable).
    pub volume_target: VolumeTarget,
    /// Switch off what we switched on after this many idle minutes (0 = never).
    pub idle_standby_minutes: u64,
    /// Wait this long after the TV reports "on" before starting audio, so the
    /// eARC link to the soundbar is up and the first second is not lost.
    pub power_on_delay_ms: u64,
    pub on_tv_standby: OnTvStandby,
    /// With `rewake`, a standby counts as automatic (and is undone) only if
    /// the TV has been on this long without a remote key seen by us; an
    /// earlier standby is taken as the user's and pauses.
    pub rewake_min_on_minutes: u64,
    /// Pause when the TV switches to another input during playback.
    pub pause_on_source_change: bool,
    /// Accept play/pause/stop/skip keys from the TV remote.
    pub remote_keys: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct PlaybackConfig {
    /// "auto" (album gain, track gain in shuffle), "album", "track", "off".
    pub replaygain: String,
    /// Loudness target in LUFS for R128 normalisation.
    pub target_lufs: f32,
    /// Extra gain (dB) for files without loudness tags.
    pub untagged_gain_db: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct DisplayConfig {
    /// Hold a black picture on the HDMI output.
    pub black_screen: bool,
    /// Connector name such as "HDMI-A-1" (default: first connected HDMI).
    pub connector: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct StateConfig {
    /// Persistent state (devices, queue, settings, TLS key).
    pub dir: PathBuf,
    /// Rebuildable data (library index, thumbnails).
    pub cache_dir: PathBuf,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SecurityConfig {
    /// Restrict the daemon's own file and network access with Landlock.
    pub sandbox: bool,
    /// Minutes a pairing code stays valid.
    pub pairing_minutes: u64,
}

impl Default for LibraryConfig {
    fn default() -> Self {
        LibraryConfig { path: "/srv/music".into(), scan_on_start: true }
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

impl Default for OutputConfig {
    fn default() -> Self {
        OutputConfig {
            device: "hdmi:CARD=vc4hdmi0,DEV=0".into(),
            layout: "stereo".into(),
            upmix: "natural".into(),
            volume: "auto".into(),
        }
    }
}

impl Default for CecConfig {
    fn default() -> Self {
        CecConfig {
            enabled: true,
            device: "/dev/cec0".into(),
            osd_name: "prmp".into(),
            volume_target: VolumeTarget::Tv,
            idle_standby_minutes: 10,
            power_on_delay_ms: 3000,
            on_tv_standby: OnTvStandby::Pause,
            rewake_min_on_minutes: 200,
            pause_on_source_change: true,
            remote_keys: true,
        }
    }
}

impl Default for PlaybackConfig {
    fn default() -> Self {
        PlaybackConfig { replaygain: "auto".into(), target_lufs: -18.0, untagged_gain_db: 0.0 }
    }
}

impl Default for DisplayConfig {
    fn default() -> Self {
        DisplayConfig { black_screen: true, connector: None }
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

impl Config {
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        if !path.exists() {
            tracing::warn!("{} not found, using defaults", path.display());
            return Ok(Config::default());
        }
        let text = std::fs::read_to_string(path)?;
        let cfg: Config = toml::from_str(&text).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn validate(&self) -> anyhow::Result<()> {
        anyhow::ensure!(
            matches!(self.output.layout.as_str(), "stereo" | "5.1"),
            "output.layout must be \"stereo\" or \"5.1\""
        );
        anyhow::ensure!(
            prmp_audio::UpmixParams::preset(&self.output.upmix).is_some(),
            "output.upmix must be one of {}",
            prmp_audio::UpmixParams::PRESETS.join(", ")
        );
        anyhow::ensure!(
            matches!(self.output.volume.as_str(), "auto" | "cec" | "software" | "none"),
            "output.volume must be auto, cec, software or none"
        );
        if self.audible.activation_bytes_file.is_none() && !self.audible.activation_bytes.trim().is_empty() {
            self.audible.load()?;
        }
        anyhow::ensure!(
            matches!(self.playback.replaygain.as_str(), "auto" | "album" | "track" | "off"),
            "playback.replaygain must be auto, album, track or off"
        );
        for n in &self.network.extra_allowed {
            crate::netfilter::Cidr::parse(n).ok_or_else(|| anyhow::anyhow!("network.extra_allowed: bad CIDR {n}"))?;
        }
        anyhow::ensure!(!self.network.listen.is_empty(), "network.listen must not be empty");
        anyhow::ensure!(
            self.video
                .audio_passthrough
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .all(|c| matches!(c, "ac3" | "eac3" | "dts" | "dts-hd" | "truehd")),
            "video.audio_passthrough: a list of ac3, eac3, dts, dts-hd, truehd"
        );
        anyhow::ensure!(
            !self.lights.enabled()
                || (self.lights.mqtt_port > 0 && !self.lights.base_topic.trim_matches('/').is_empty()),
            "lights: mqtt_port and base_topic must be set"
        );
        anyhow::ensure!(
            !self.lights.base_topic.contains(['+', '#']),
            "lights.base_topic must not contain MQTT wildcards"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_config_parses() {
        let text = include_str!("../../../deploy/prmp.toml.example");
        let cfg: Config = toml::from_str(text).unwrap();
        cfg.validate().unwrap();
        assert_eq!(cfg.cec.volume_target, VolumeTarget::Tv);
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
    fn unknown_keys_are_rejected() {
        assert!(toml::from_str::<Config>("[network]\nport = 1").is_err());
    }
}
