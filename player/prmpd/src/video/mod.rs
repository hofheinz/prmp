//! Videos (M10): a separate library of disc images and video files, played
//! by mpv, which prmpd starts and controls.

pub mod bluray;
pub mod dvd;
pub mod library;
pub mod lookup;
pub mod metafile;
pub mod mpv;
pub mod series;

pub use library::{Kind, Video, VideoLibrary};
pub use mpv::{Mpv, Target};

use crate::config::Config;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Subtitles at the start of a video (player setting `subtitles`, shared
/// by all apps): none, only forced ones (the parts in another language),
/// or on. The configured languages (`[mpv] subtitle_languages`) pick the
/// track; the app's subtitle menu changes it while a video plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubtitleMode {
    Off,
    #[default]
    Forced,
    On,
}

pub struct Videos {
    pub lib: Arc<VideoLibrary>,
    /// A video folder is configured (otherwise mpv serves only TV).
    pub has_library: bool,
    /// Live TV channels, when TV is enabled.
    pub channels: Option<Arc<crate::tv::Channels>>,
    /// Live TV recordings (when `[recordings] path` is set).
    pub recorder: Option<Arc<crate::recordings::Recorder>>,
    /// Online videos (when `[online_video] enabled`).
    pub online: Option<Arc<crate::online::Online>>,
    mpv: crate::config::MpvConfig,
    audio_device: String,
    socket: PathBuf,
    cache_dir: PathBuf,
    pub(crate) active: Mutex<Option<Active>>,
    pub(crate) scanning: std::sync::atomic::AtomicBool,
    /// One title probe at a time.
    probing: tokio::sync::Mutex<()>,
    /// The "fetch all missing details" job (0.6.14).
    pub fill: Arc<lookup::Fill>,
    /// The picture is switched off (sound only). Each mpv run plays one
    /// file, so what follows (the next episode, video of a list, channel)
    /// starts without picture too, until it is switched on again or the
    /// video ends.
    pub(crate) picture_off: std::sync::atomic::AtomicBool,
    /// The player's setting, for each mpv run.
    pub(crate) subtitles: Mutex<SubtitleMode>,
}

/// The video mpv is playing.
#[derive(Clone)]
pub struct Active {
    pub video: Video,
    pub mpv: Arc<Mpv>,
    pub target: Target,
    /// Episodes still to play after this one (titles of the same disc).
    pub next: Vec<i64>,
    /// Episode numbers of the disc's titles.
    pub episodes: Arc<Vec<(i64, i32)>>,
    /// Ended by us (stop, another video, music); not a natural end.
    pub stopping: Arc<std::sync::atomic::AtomicBool>,
    /// The TV channel, when live TV plays.
    pub channel: Option<crate::tv::Channel>,
    /// The recording, when one plays.
    pub recording: Option<i64>,
    /// The online video and the list it is part of, when one plays.
    pub online: Option<crate::player::online_ctl::OnlineNow>,
    /// A Blu-ray whose playlists are known: they are its titles (mpv's
    /// own list, from libbluray, may miss some and counts differently).
    pub playlists: Arc<Vec<mpv::DiscTitle>>,
}

impl Active {
    /// The title playing, as the library counts titles.
    pub fn playing_title(&self, st: &mpv::State) -> Option<i64> {
        match &self.target {
            // mpv chose: the playlist as long as its title.
            Target::Bluray(_, None) if !self.playlists.is_empty() => {
                let len = st
                    .disc_title
                    .and_then(|i| st.disc_titles.iter().find(|t| t.id == i)?.length_ms)
                    .or(st.duration_ms)?;
                let mut m = self.playlists.iter().filter(|t| t.length_ms.is_some_and(|l| l.abs_diff(len) <= 1000));
                match (m.next(), m.next()) {
                    (Some(t), None) => Some(t.id),
                    _ => None,
                }
            }
            t => t.title().or(st.disc_title),
        }
    }
}

impl Videos {
    pub fn new(cfg: &Config, meta: Arc<crate::metadata::MetaStore>) -> anyhow::Result<Self> {
        let guide_dir = meta.tv_dir();
        let lib = VideoLibrary::open(&cfg.video.path, &cfg.state.dir, meta)?;
        let channels = if cfg.live_tv.enabled {
            Some(Arc::new(crate::tv::Channels::open(&cfg.state.dir, &guide_dir)?))
        } else {
            None
        };
        let recorder = match &channels {
            Some(ch) => {
                crate::recordings::Recorder::open(&cfg.recordings, &cfg.state.dir, ch.clone(), cfg.mpv.program.clone())?
            }
            None => None,
        };
        let online = match cfg.online_video.enabled {
            true => match crate::online::Online::open(&cfg.online_video, &cfg.state.dir, &cfg.state.cache_dir) {
                Ok(o) => Some(Arc::new(o)),
                Err(e) => {
                    tracing::warn!("online videos unavailable: {e}");
                    None
                }
            },
            false => None,
        };
        let cache_dir = cfg.state.cache_dir.join("mpv");
        std::fs::create_dir_all(&cache_dir)?;
        Ok(Videos {
            recorder,
            online,
            lib: Arc::new(lib),
            has_library: cfg.video.enabled(),
            channels,
            mpv: cfg.mpv.clone(),
            audio_device: cfg.audio.device.clone(),
            socket: cfg.state.dir.join("mpv.sock"),
            cache_dir,
            active: Mutex::new(None),
            scanning: Default::default(),
            probing: Default::default(),
            fill: Default::default(),
            picture_off: Default::default(),
            subtitles: Default::default(),
        })
    }

    pub fn target(&self, v: &Video, title: Option<i64>) -> Target {
        let path = self.lib.absolute(v);
        match v.kind {
            Kind::Bluray => match title {
                Some(n) if self.lib.disc_titles(v).is_some_and(|t| t.0 == library::TitleSource::Playlists) => {
                    Target::BlurayPlaylist(path, n)
                }
                _ => Target::Bluray(path, title),
            },
            Kind::Dvd => Target::Dvd(path, title),
            Kind::File => Target::File(path),
        }
    }

    /// The mpv command line for `target`.
    pub fn spec(&self, target: Target, start_ms: u64, volume: Option<(f64, bool)>) -> mpv::Spec {
        let mut args = self.mpv.args.clone();
        let has = |a: &[String], p: &str| a.iter().any(|x| x.starts_with(p));
        if !has(&args, "--ao") && !has(&args, "--audio-device") && !self.audio_device.is_empty() {
            args.push(format!("--audio-device=alsa/{}", self.audio_device));
        }
        // A larger ALSA buffer than mpv's 0.2 s: underruns restart the HDMI
        // audio stream, which the Pi's vc4-hdmi handles badly.
        if !has(&args, "--audio-buffer") {
            args.push("--audio-buffer=0.5".into());
        }
        let sink = if has(&args, "--audio-spdif") { None } else { prmp_audio::hdmi::hdmi_sink(&self.audio_device) };
        let passthrough = passthrough_for(&self.mpv.audio_passthrough, sink.as_ref());
        if !passthrough.is_empty() {
            args.push(format!("--audio-spdif={passthrough}"));
        }
        if !self.mpv.audio_languages.trim().is_empty() {
            args.push(format!("--alang={}", self.mpv.audio_languages.replace(' ', "")));
        }
        let slang: Vec<String> =
            self.mpv.subtitle_languages.split(',').map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
        if !slang.is_empty() {
            args.push(format!("--slang={}", slang.join(",")));
        }
        // Subtitles at the start, unless `mpv.args` chooses itself.
        let mut forced_subs = None;
        if !has(&args, "--sid") && !has(&args, "--subs-fallback") {
            match *self.subtitles.lock().unwrap() {
                SubtitleMode::Off => args.push("--sid=no".into()),
                // prmpd picks the forced track (see mpv::forced_sub): mpv's
                // own options for this differ between versions.
                SubtitleMode::Forced => {
                    args.push("--sid=no".into());
                    forced_subs = Some(slang);
                }
                // Full subtitles in the preferred languages, else any
                // (default-flagged first); also in the language of the sound.
                // (mpv would otherwise prefer a forced track in the sound's
                // language: `--subs-fallback-forced`, 0.37 and later.)
                SubtitleMode::On => args.extend(
                    ["--subs-fallback=yes", "--subs-fallback-forced=no", "--subs-with-matching-audio=yes"]
                        .map(String::from),
                ),
            }
        }
        // Sound only: mpv keeps its (black) window (`--force-window`), and
        // shows no subtitles on it.
        if self.picture_off.load(std::sync::atomic::Ordering::SeqCst) {
            args.push("--vid=no".into());
            args.push("--sub-visibility=no".into());
        }
        // A DVD title plays on into the next one (dvdnav): stop at its end.
        if let Target::Dvd(iso, Some(n)) = &target {
            let len = dvd::read_titles(iso).and_then(|t| t.into_iter().find(|t| t.id == *n)?.length_ms);
            if let Some(ms) = len {
                args.push(format!("--end={:.3}", ms as f64 / 1000.0));
            }
        }
        let cache = self.cache_dir.display().to_string();
        let mut env: Vec<(String, String)> = Vec::new();
        // A web page: mpv's yt-dlp hook finds the streams.
        if let (Target::Online(_), Some(o)) = (&target, &self.online) {
            args.extend(o.mpv_args());
            env.push(("TMPDIR".into(), cache.clone()));
        }
        env.extend([
            ("HOME".into(), cache.clone()),
            ("XDG_CACHE_HOME".into(), cache.clone()),
            ("XDG_CONFIG_HOME".into(), cache.clone()),
            ("XDG_DATA_HOME".into(), cache),
        ]);
        mpv::Spec {
            program: self.mpv.program.clone(),
            args,
            socket: self.socket.clone(),
            target,
            start_ms,
            volume,
            // Caches (shaders, libbluray, yt-dlp) go where the sandbox
            // allows writes; AACS keys are read from /etc/xdg/aacs.
            env,
            window: true,
            forced_subs,
        }
    }

    pub fn active(&self) -> Option<Active> {
        self.active.lock().unwrap().clone()
    }

    /// The titles of a disc, with their roles and state. Blu-ray titles
    /// are read from the playlists on the image; if that fails, by letting
    /// mpv open the disc without showing it.
    pub async fn titles(self: &Arc<Self>, v: &Video) -> anyhow::Result<library::Titles> {
        let (lib, video) = (self.lib.clone(), v.clone());
        let t = tokio::task::spawn_blocking(move || lib.titles(&video)).await??;
        if t.known || v.kind != Kind::Bluray {
            return Ok(t);
        }
        if let Some(found) = self.probe_bluray(v).await {
            self.lib.store_titles(v, library::TitleSource::Mpv, &found);
            let (lib, video) = (self.lib.clone(), v.clone());
            return tokio::task::spawn_blocking(move || lib.titles(&video)).await?;
        }
        Ok(t)
    }

    async fn probe_bluray(&self, v: &Video) -> Option<Vec<dvd::Title>> {
        let _one = self.probing.lock().await;
        // The disc that is playing: mpv already knows.
        if let Some(a) = self.active().filter(|a| a.video.id == v.id) {
            let st = a.mpv.state();
            if !st.disc_titles.is_empty() {
                return Some(to_titles(&st.disc_titles));
            }
        }
        let mut spec = self.spec(Target::Bluray(self.lib.absolute(v), None), 0, None);
        spec.args = vec!["--vo=null".into(), "--ao=null".into(), "--pause".into()];
        spec.forced_subs = None;
        spec.socket = self.socket.with_file_name("mpv-probe.sock");
        let mpv = Mpv::start(&spec).await.ok()?;
        let mut ch = mpv.changes();
        let found = tokio::time::timeout(std::time::Duration::from_secs(20), async {
            loop {
                let st = mpv.state();
                if !st.disc_titles.is_empty() {
                    return Some(to_titles(&st.disc_titles));
                }
                if st.end.is_some() || ch.changed().await.is_err() {
                    return None;
                }
            }
        })
        .await
        .ok()
        .flatten();
        mpv.quit().await;
        let _ = tokio::time::timeout(std::time::Duration::from_secs(5), mpv.wait()).await;
        found
    }
}

/// What prmpd reads from a disc image, for `prmpd --disc-titles`.
pub fn describe_disc(path: &std::path::Path) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let min = |ms: Option<u64>| ms.map(|ms| format!("{}:{:02}", ms / 60_000, ms / 1000 % 60)).unwrap_or("?".into());
    let lists = std::fs::File::open(path).ok().and_then(|f| bluray::playlists(&mut std::io::BufReader::new(f)));
    if let Some(lists) = lists {
        let offered = bluray::titles_of(&lists);
        let roles = series::classify_titles(&offered, true, false, None);
        let _ = writeln!(out, "Blu-ray: {} playlists, {} offered as titles", lists.len(), offered.len());
        for p in &lists {
            let role = offered.iter().position(|t| t.id == p.number as i64).map(|i| format!("{:?}", roles[i]));
            let _ = writeln!(
                out,
                "  {:05}.mpls {:>7}  {:>2} chapters  {:>2} clips  {}",
                p.number,
                min(Some(p.length_ms())),
                p.chapters,
                p.clips.len(),
                role.as_deref().unwrap_or("(left out)")
            );
        }
    } else if let Some(t) = dvd::read_titles(path) {
        let _ = writeln!(out, "DVD: {} titles", t.len());
        let roles = series::classify_titles(&t, true, true, None);
        for (t, role) in t.iter().zip(roles) {
            let _ = writeln!(
                out,
                "  title {:>2} {:>7}  {:>2} chapters  {:>2} cells  {role:?}",
                t.id,
                min(t.length_ms),
                t.chapters,
                t.segments.len()
            );
        }
    } else {
        let _ = writeln!(out, "{}: no Blu-ray playlists or DVD titles found", path.display());
    }
    out
}

/// Titles as mpv reports them (it does not count chapters per title).
pub fn to_titles(t: &[mpv::DiscTitle]) -> Vec<dvd::Title> {
    t.iter().map(|t| dvd::Title { id: t.id, length_ms: t.length_ms, chapters: 0, segments: Vec::new() }).collect()
}

/// Rescan the video folder and tell the clients.
/// Scan the video library; `reread`: read every `.nfo` again (a rescan the
/// user asked for), not only changed ones.
pub async fn rescan(player: &Arc<crate::player::Player>, videos: &Arc<Videos>, reread: bool) {
    use std::sync::atomic::Ordering;
    if videos.scanning.swap(true, Ordering::SeqCst) {
        return;
    }
    let lib = videos.lib.clone();
    let r = tokio::task::spawn_blocking(move || {
        if reread {
            lib.reread_nfo()?;
        }
        let stats = lib.scan()?;
        // The titles of all series discs, for numbering their episodes
        // over the discs of a season.
        match lib.read_series_titles() {
            Ok(0) => {}
            Ok(n) => tracing::info!("video scan: titles of {n} series discs read"),
            Err(e) => tracing::warn!("video scan: reading the titles of series discs: {e}"),
        }
        anyhow::Ok(stats)
    })
    .await;
    videos.scanning.store(false, Ordering::SeqCst);
    match r {
        Ok(Ok(s)) => {
            tracing::info!(
                "video scan: {} added, {} updated, {} removed, {} in total",
                s.added,
                s.updated,
                s.removed,
                s.total
            );
            player.emit(
                serde_json::json!({"type": "videos", "added": s.added, "updated": s.updated, "removed": s.removed}),
            );
        }
        Ok(Err(e)) => tracing::warn!("video scan failed: {e}"),
        Err(e) => tracing::warn!("video scan failed: {e}"),
    }
}

/// The formats of `configured` (mpv `--audio-spdif`) that the device on
/// the HDMI output decodes. Sent there undecoded, any other plays as
/// silence (e.g. DTS on most TVs and many soundbars); mpv decodes those
/// itself. Without an ELD (not HDMI, nothing connected), all configured.
pub fn passthrough_for(configured: &str, sink: Option<&prmp_audio::hdmi::HdmiSink>) -> String {
    let all: Vec<&str> = configured.split(',').map(str::trim).filter(|c| !c.is_empty()).collect();
    let Some(sink) = sink else { return all.join(",") };
    let (keep, drop): (Vec<&str>, Vec<&str>) = all.iter().partition(|c| sink.decodes(c));
    if !drop.is_empty() {
        tracing::info!(
            "HDMI device {:?} decodes {}: mpv decodes {} itself",
            sink.name,
            sink.describe(),
            drop.join(", ")
        );
    }
    keep.join(",")
}

#[cfg(test)]
mod tests {
    #[test]
    fn passthrough_follows_the_hdmi_device() {
        use prmp_audio::hdmi::HdmiSink;
        let tv = HdmiSink { name: "TV".into(), formats: vec![(1, 2), (2, 6), (10, 8)] };
        assert_eq!(super::passthrough_for("ac3,eac3,dts", Some(&tv)), "ac3,eac3");
        assert_eq!(super::passthrough_for("ac3, eac3, dts", None), "ac3,eac3,dts");
        assert_eq!(super::passthrough_for("dts", Some(&tv)), "");
        assert_eq!(super::passthrough_for("", Some(&tv)), "");
        let avr = HdmiSink { name: "AVR".into(), formats: vec![(1, 8), (2, 6), (7, 6), (11, 8), (12, 8)] };
        assert_eq!(super::passthrough_for("ac3,eac3,dts,dts-hd,truehd", Some(&avr)), "ac3,dts,dts-hd,truehd");
    }

    use super::*;
    use std::sync::atomic::Ordering;

    #[test]
    fn picture_off_carries_over_to_the_next_run() {
        let d = tempfile::tempdir().unwrap();
        let mut cfg = Config::default();
        cfg.state.dir = d.path().join("state");
        cfg.state.cache_dir = d.path().join("cache");
        cfg.video.path = d.path().join("videos");
        for p in [&cfg.state.dir, &cfg.state.cache_dir, &cfg.video.path] {
            std::fs::create_dir_all(p).unwrap();
        }
        let meta = Arc::new(crate::metadata::MetaStore::open(&d.path().join("metadata")).unwrap());
        let v = Videos::new(&cfg, meta).unwrap();
        let target = Target::File(cfg.video.path.join("a.mkv"));
        assert!(!v.spec(target.clone(), 0, None).args.iter().any(|a| a.starts_with("--vid")));
        v.picture_off.store(true, Ordering::SeqCst);
        assert!(v.spec(target.clone(), 0, None).args.contains(&"--vid=no".to_string()));
        assert!(v.spec(Target::Stream("udp://@239.0.0.1:5000".into()), 0, None).args.contains(&"--vid=no".to_string()));
        // No subtitles drawn on the black window.
        assert!(v.spec(target.clone(), 0, None).args.contains(&"--sub-visibility=no".to_string()));
    }

    #[test]
    fn subtitles_at_the_start() {
        let d = tempfile::tempdir().unwrap();
        let mut cfg = Config::default();
        cfg.state.dir = d.path().join("state");
        cfg.state.cache_dir = d.path().join("cache");
        cfg.video.path = d.path().join("videos");
        cfg.mpv.subtitle_languages = "de, en".into();
        for p in [&cfg.state.dir, &cfg.state.cache_dir, &cfg.video.path] {
            std::fs::create_dir_all(p).unwrap();
        }
        let meta = Arc::new(crate::metadata::MetaStore::open(&d.path().join("metadata")).unwrap());
        let v = Videos::new(&cfg, meta).unwrap();
        let target = Target::File(cfg.video.path.join("a.mkv"));
        let spec = |v: &Videos| v.spec(target.clone(), 0, None);
        // The default: only forced subtitles, chosen by prmpd.
        let s = spec(&v);
        assert!(s.args.contains(&"--slang=de,en".to_string()) && s.args.contains(&"--sid=no".to_string()));
        assert_eq!(s.forced_subs, Some(vec!["de".to_string(), "en".to_string()]));
        *v.subtitles.lock().unwrap() = SubtitleMode::Off;
        let s = spec(&v);
        assert!(s.args.contains(&"--sid=no".to_string()) && s.forced_subs.is_none());
        *v.subtitles.lock().unwrap() = SubtitleMode::On;
        let s = spec(&v);
        assert!(!s.args.iter().any(|a| a.starts_with("--sid")) && s.forced_subs.is_none());
        assert!(s.args.contains(&"--subs-fallback=yes".to_string()));
        // mpv.args choosing itself wins.
        let mut v = v;
        v.mpv.args.push("--sid=1".into());
        *v.subtitles.lock().unwrap() = SubtitleMode::Forced;
        let s = spec(&v);
        assert!(!s.args.contains(&"--sid=no".to_string()) && s.forced_subs.is_none());
    }
}
