//! Configuration file (`/etc/prmp/prmp.toml`). Every setting has a default.
//!
//! The file carries a format `version` (none: version 1). An older file is
//! read by migrating it step by step to [`CONFIG_VERSION`];
//! `prmpd --migrate-config` also rewrites it (keeping a backup), which the
//! package does on upgrade.

use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

/// The configuration format this prmpd reads natively.
pub const CONFIG_VERSION: u32 = 4;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Config {
    /// Format version of the file (set by [`Config::parse`]).
    pub version: u32,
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
    pub tv: TvConfig,
}

/// Live TV (IPTV): channels from an M3U playlist, played by mpv.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct TvConfig {
    pub enabled: bool,
    /// TCP ports mpv may connect to for http(s)/rtsp channels; the sandbox
    /// blocks all others. Multicast channels (udp://, rtp://) need none.
    pub tcp_ports: Vec<u16>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct LightsConfig {
    /// The Zigbee stick (deCONZ firmware: ConBee II/III) that prmpd drives
    /// itself: "auto" finds it under /dev/serial/by-id, or a device path;
    /// empty: none.
    pub zigbee_device: String,
    /// Channel for the network prmpd forms (11–26; 15, 20 or 25 keep clear
    /// of most Wi-Fi). Only used when the network is first formed.
    pub zigbee_channel: u8,
    /// Log every frame to and from the stick (debug level).
    pub zigbee_log_frames: bool,
    /// Instead: the MQTT broker that Zigbee2MQTT uses; empty: none.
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
            zigbee_device: String::new(),
            zigbee_channel: 15,
            zigbee_log_frames: false,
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
        self.builtin() || self.mqtt()
    }

    /// prmpd's own coordinator.
    pub fn builtin(&self) -> bool {
        !self.zigbee_device.trim().is_empty()
    }

    /// Zigbee2MQTT over MQTT.
    pub fn mqtt(&self) -> bool {
        !self.mqtt_host.trim().is_empty()
    }

    /// The stick's device: the configured path, or for "auto" the one
    /// found (resolved, so the sandbox can allow it).
    pub fn zigbee_path(&self) -> Option<PathBuf> {
        match self.zigbee_device.trim() {
            "" => None,
            "auto" => prmp_zigbee::serial::find(),
            p => Some(std::fs::canonicalize(p).unwrap_or_else(|_| PathBuf::from(p))),
        }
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
    /// After this many minutes without playback, stop the HDMI picture and
    /// put the TV in standby (if prmp is what it shows). 0 = never.
    pub idle_off_minutes: u64,
}

impl Default for DisplayConfig {
    fn default() -> Self {
        DisplayConfig { black_screen: true, connector: None, idle_off_minutes: 10 }
    }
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

/// The `[tv]` section as `--migrate-config` adds it (version 2).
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
    for v in from..CONFIG_VERSION {
        match v {
            // 1 → 2: the [tv] section is new; nothing renamed.
            1 => {}
            // 3 → 4: [lights] zigbee_* are new; nothing renamed.
            3 => {}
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
            _ => unreachable!("no migration from version {v}"),
        }
    }
    t.insert("version".into(), toml::Value::Integer(CONFIG_VERSION as i64));
}

/// The same changes on the file's text, keeping its comments and layout.
fn migrate_text(text: &str, from: u32) -> String {
    let mut out = text.to_string();
    for v in from..CONFIG_VERSION {
        match v {
            1 => {
                if !out.lines().any(|l| l.trim_start().starts_with("[tv]")) {
                    if !out.ends_with('\n') {
                        out.push('\n');
                    }
                    out.push_str(TV_SECTION);
                }
            }
            2 => out = move_idle_minutes(&out),
            3 => out = add_zigbee_keys(&out),
            _ => unreachable!("no migration from version {v}"),
        }
    }
    set_version_line(&out, CONFIG_VERSION)
}

/// The section (`[name]`) a line index lies in.
fn section_of(lines: &[String], i: usize) -> Option<String> {
    lines[..=i].iter().rev().find_map(|l| {
        let t = l.trim();
        (t.starts_with('[') && !t.starts_with("[["))
            .then(|| t.trim_matches(|c| c == '[' || c == ']').trim().to_string())
    })
}

/// 2 → 3 on the text: `idle_standby_minutes` leaves [cec] (with its comment)
/// and becomes `idle_off_minutes` in [display] (added if missing).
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
    let display = lines.iter().position(|l| l.trim() == "[display]");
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

/// 3 → 4 on the text: the zigbee_* keys at the top of [lights] (added if
/// missing).
fn add_zigbee_keys(text: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    if lines.iter().any(|l| l.trim_start().starts_with("zigbee_device")) {
        return text.to_string();
    }
    let block: Vec<String> = ZIGBEE_KEYS.lines().map(str::to_string).collect();
    match lines.iter().position(|l| l.trim() == "[lights]") {
        Some(i) => {
            for (k, l) in block.into_iter().enumerate() {
                lines.insert(i + 1 + k, l);
            }
        }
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

impl Config {
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        if !path.exists() {
            tracing::warn!("{} not found, using defaults", path.display());
            return Ok(Config { version: CONFIG_VERSION, ..Config::default() });
        }
        let text = std::fs::read_to_string(path)?;
        let (cfg, from) = Config::parse(&text).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
        if from < CONFIG_VERSION {
            tracing::warn!(
                "{} has format version {from}; read as version {CONFIG_VERSION}. Update the file with: prmpd --migrate-config",
                path.display()
            );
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
    /// `<file>.v<N>`). Returns the version it had, or `None` if it was
    /// current already.
    pub fn migrate_file(path: &Path) -> anyhow::Result<Option<u32>> {
        let text = std::fs::read_to_string(path)?;
        let (_, from) = Config::parse(&text).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
        if from == CONFIG_VERSION {
            return Ok(None);
        }
        let new = migrate_text(&text, from);
        // The rewritten file must say the same as the migrated old one.
        let (_, check) = Config::parse(&new).map_err(|e| anyhow::anyhow!("migrated file does not parse: {e}"))?;
        anyhow::ensure!(check == CONFIG_VERSION, "migrated file has version {check}");
        let backup = path.with_extension(format!("toml.v{from}"));
        std::fs::copy(path, &backup)?;
        // Writing the existing file keeps its owner and mode.
        std::fs::write(path, new)?;
        Ok(Some(from))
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
            !(self.lights.builtin() && self.lights.mqtt()),
            "lights: set either zigbee_device (prmpd's own Zigbee) or mqtt_host (Zigbee2MQTT), not both"
        );
        anyhow::ensure!((11..=26).contains(&self.lights.zigbee_channel), "lights.zigbee_channel must be 11 to 26");
        anyhow::ensure!(
            !self.lights.mqtt() || (self.lights.mqtt_port > 0 && !self.lights.base_topic.trim_matches('/').is_empty()),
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
        let (cfg, from) = Config::parse(text).unwrap();
        assert_eq!(from, CONFIG_VERSION, "the example is in the current format");
        assert_eq!(cfg.cec.volume_target, VolumeTarget::Tv);
    }

    #[test]
    fn migration() {
        // A version-1 file (no version key, no [tv]): read as current.
        let old = "# my player\n# comments stay\n\n[library]\npath = \"/m\" # here too\n";
        let (cfg, from) = Config::parse(old).unwrap();
        assert_eq!((from, cfg.version), (1, CONFIG_VERSION));
        assert!(!cfg.tv.enabled);
        // Rewritten: comments kept, version added after the leading ones, [tv] appended.
        let new = migrate_text(old, 1);
        assert!(new.starts_with("# my player\n# comments stay\n\n# Format of this file"));
        assert!(
            new.contains(&format!("version = {CONFIG_VERSION}\n"))
                && new.contains("path = \"/m\" # here too")
                && new.contains("[tv]")
        );
        let (cfg2, v) = Config::parse(&new).unwrap();
        assert_eq!((v, cfg2.library.path.clone()), (CONFIG_VERSION, cfg.library.path));
        assert_eq!(migrate_text(&new, CONFIG_VERSION), new, "a current file stays as it is");
        // On disk, with a backup.
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("prmp.toml");
        std::fs::write(&f, old).unwrap();
        assert_eq!(Config::migrate_file(&f).unwrap(), Some(1));
        assert_eq!(std::fs::read_to_string(dir.path().join("prmp.toml.v1")).unwrap(), old);
        assert_eq!(Config::migrate_file(&f).unwrap(), None);
        // Newer or broken versions are refused.
        assert!(Config::parse("version = 99").is_err());
        assert!(Config::parse("version = \"x\"").is_err());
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
    fn migration_3_to_4_adds_zigbee() {
        let old = "version = 3\n\n[lights]\nmqtt_host = \"127.0.0.1\"\n";
        let new = migrate_text(old, 3);
        assert!(new.contains("[lights]\n# prmpd's own Zigbee") && new.contains("zigbee_device = \"\"\n"), "{new}");
        let (cfg, v) = Config::parse(&new).unwrap();
        assert_eq!(
            (v, cfg.lights.mqtt(), cfg.lights.builtin(), cfg.lights.zigbee_channel),
            (CONFIG_VERSION, true, false, 15)
        );
        cfg.validate().unwrap();
        let new = migrate_text("version = 3\n[state]\ndir = \"/x\"\n", 3);
        assert!(new.ends_with("[lights]\n# prmpd's own Zigbee coordinator (no Zigbee2MQTT or MQTT broker needed):\n# the USB stick with deCONZ firmware (ConBee II or III). \"auto\" finds it;\n# or a path such as \"/dev/ttyUSB0\"; \"\" = none. Use either this or mqtt_host.\nzigbee_device = \"\"\n# Channel for the network prmpd forms (11–26; 15, 20 or 25 avoid most Wi-Fi).\nzigbee_channel = 15\n"), "{new}");
        assert_eq!(migrate_text(&new, CONFIG_VERSION), new);
        let both: Config = toml::from_str("[lights]\nzigbee_device = \"auto\"\nmqtt_host = \"x\"").unwrap();
        assert!(both.validate().is_err());
    }

    #[test]
    fn unknown_keys_are_rejected() {
        assert!(Config::parse("[network]\nport = 1").is_err());
    }
}
