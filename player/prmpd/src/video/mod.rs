//! Videos (M10): a separate library of disc images and video files, played
//! by mpv, which prmpd starts and controls.
//!
//! [`Videos`] is everything mpv plays: the video library ([`library`],
//! indexed in `state_dir/videos.db`, details and posters in the metadata
//! folder), live TV ([`crate::tv`]), recordings ([`crate::recordings`]),
//! online videos ([`crate::online`]) and streams of web pages. One mpv
//! runs at a time ([`mpv::Mpv`], control socket `state_dir/mpv.sock`);
//! [`picture`] chooses the display mode and mpv profiles for each video
//! and remembers what each stream turned out to be
//! (`cache_dir/mpv/streams.json`). The player ([`crate::player`]) decides
//! what plays; this module carries it out.

pub mod bluray;
pub mod card;
pub mod dvd;
pub mod library;
pub mod lookup;
pub mod metafile;
pub mod mpv;
pub mod picture;
pub mod series;
pub mod smooth;
pub mod view;
pub mod wake;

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

/// What mpv plays, and the one mpv running ([`Videos::active`]).
pub struct Videos {
    pub lib: Arc<VideoLibrary>,
    /// A video folder is configured (otherwise mpv serves only TV).
    pub has_library: bool,
    /// Live TV channels, when TV is enabled.
    pub channels: Option<Arc<crate::tv::Channels>>,
    /// Live TV recordings (when `[recordings] enabled`, with a path).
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
    /// The "fetch all missing details" job.
    pub fill: Arc<crate::job::Job>,
    /// The picture is switched off (sound only). Each mpv run plays one
    /// file, so what follows (the next episode, video of a list, channel)
    /// starts without picture too, until it is switched on again or the
    /// video ends.
    pub(crate) picture_off: std::sync::atomic::AtomicBool,
    /// The player's setting, for each mpv run.
    pub(crate) subtitles: Mutex<SubtitleMode>,
    /// The display mode setting: "auto" or a fixed mode (`WxH@R`).
    pub(crate) video_mode: Mutex<String>,
    /// When black bars are removed by themselves.
    pub(crate) black_bars: Mutex<view::BlackBars>,
    /// The HDMI connector configured (`[display] connector`).
    connector: Option<String>,
    /// Pictures of files probed (by path and modification time).
    sources: Mutex<std::collections::HashMap<PathBuf, (std::time::SystemTime, picture::Source)>>,
    /// Pictures of streams, as they were the last time.
    pub streams: Arc<picture::StreamFormats>,
    /// mpv has prmp's `--drm-video-colorspace` (HDR passthrough).
    video_colorspace: std::sync::OnceLock<bool>,
}

/// The video mpv is playing.
#[derive(Clone)]
pub struct Active {
    pub video: Video,
    pub mpv: Arc<Mpv>,
    pub target: Target,
    /// Episodes still to play after this one (titles of the same disc).
    pub next: Vec<i64>,
    /// Episode numbers of the disc's titles, and their seasons (if not
    /// the disc's).
    pub episodes: Arc<Vec<(i64, i32, Option<i32>)>>,
    /// Ended by us (stop, another video, music); not a natural end.
    pub stopping: Arc<std::sync::atomic::AtomicBool>,
    /// A channel we ended to open it again (it stood still).
    pub again: Arc<std::sync::atomic::AtomicBool>,
    /// The TV channel, when live TV plays.
    pub channel: Option<crate::tv::Channel>,
    /// The channel watched before it.
    pub previous_channel: Option<crate::tv::Channel>,
    /// The recording, when one plays.
    pub recording: Option<i64>,
    /// The online video and the list it is part of, when one plays.
    pub online: Option<crate::player::online_ctl::OnlineNow>,
    /// The web page whose stream mpv plays.
    pub web: Option<crate::web::Bookmark>,
    /// A Blu-ray whose playlists are known: they are its titles (mpv's
    /// own list, from libbluray, may miss some and counts differently).
    pub playlists: Arc<Vec<mpv::DiscTitle>>,
}

impl Active {
    /// `video` in `mpv`, with nothing else known of it.
    pub fn new(video: Video, mpv: Arc<Mpv>, target: Target) -> Active {
        Active {
            video,
            mpv,
            target,
            next: Vec::new(),
            episodes: Arc::default(),
            stopping: Arc::default(),
            again: Arc::default(),
            channel: None,
            previous_channel: None,
            recording: None,
            online: None,
            web: None,
            playlists: Arc::default(),
        }
    }

    /// What plays, as the cards on the TV name it: a channel with its
    /// number, an online video by its title, else the video's title.
    pub fn label(&self) -> String {
        if let Some(c) = &self.channel {
            return if c.number > 0 { format!("{}  {}", c.number, c.name) } else { c.name.clone() };
        }
        if let Some(i) = self.online.as_ref().and_then(|o| o.items.get(o.index)).filter(|i| !i.title.is_empty()) {
            return i.title.clone();
        }
        self.video.title.clone()
    }

    /// What plays, as `starting` in the status names it: its kind and ID.
    pub fn what(&self) -> (&'static str, serde_json::Value) {
        if let Some(c) = &self.channel {
            ("channel", serde_json::json!(c.id))
        } else if let Some(o) = &self.online {
            ("online", serde_json::json!(o.item().url))
        } else if let Some(w) = &self.web {
            ("web", serde_json::json!(w.id))
        } else if let Some(id) = self.recording {
            ("recording", serde_json::json!(id))
        } else {
            ("video", serde_json::json!(self.video.id))
        }
    }

    /// Tell mpv what plays, for its cards on the TV.
    pub fn label_mpv(&self, lang: crate::words::Lang) {
        let live = self.channel.is_some() || self.online.as_ref().is_some_and(|o| o.item().live);
        self.mpv.set_label(self.label(), live, lang);
    }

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
        for name in cfg.mpv.profiles.keys() {
            if !picture::PROFILES.iter().any(|(n, _)| n == name) {
                tracing::warn!(
                    "[mpv.profiles] {name}: no such profile (there are {})",
                    picture::PROFILES.iter().map(|p| p.0).collect::<Vec<_>>().join(", ")
                );
            }
        }
        let cache_dir = cfg.state.cache_dir.join("mpv");
        std::fs::create_dir_all(&cache_dir)?;
        Ok(Videos {
            recorder,
            online,
            lib: Arc::new(lib),
            has_library: cfg.video.enabled,
            channels,
            mpv: cfg.mpv.clone(),
            audio_device: cfg.audio.device.clone(),
            socket: cfg.state.dir.join("mpv.sock"),
            active: Mutex::new(None),
            scanning: Default::default(),
            probing: Default::default(),
            fill: Arc::new(crate::job::Job::new("video_lookup")),
            picture_off: Default::default(),
            subtitles: Default::default(),
            video_mode: Mutex::new(picture::AUTO.into()),
            black_bars: Default::default(),
            connector: cfg.display.connector.clone(),
            sources: Default::default(),
            streams: Arc::new(picture::StreamFormats::open(cache_dir.join("streams.json"))),
            video_colorspace: Default::default(),
            cache_dir,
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
        let dvd = matches!(target, Target::Dvd(..));
        let mut args = self.mpv.args.clone();
        // Videos from files: `file_args` too, e.g. a larger cache for a
        // disk that is heard reading.
        if matches!(target, Target::File(..) | Target::Dvd(..) | Target::Bluray(..) | Target::BlurayPlaylist(..)) {
            args.extend(self.mpv.file_args.iter().cloned());
        }
        let has = |a: &[String], p: &str| a.iter().any(|x| x.starts_with(p));
        if !has(&args, "--ao") && !has(&args, "--audio-device") && !self.audio_device.is_empty() {
            args.push(format!("--audio-device=alsa/{}", self.audio_device));
        }
        // A larger ALSA buffer than mpv's 0.2 s: underruns restart the HDMI
        // audio stream, which the Pi's vc4-hdmi handles badly.
        if !has(&args, "--audio-buffer") {
            args.push("--audio-buffer=0.5".into());
        }
        // Only online videos go through yt-dlp (their own options turn it
        // on): a TV channel or a file that fails would otherwise be handed
        // to it as a web page, which only delays the error.
        if !matches!(target, Target::Online(..)) && !has(&args, "--ytdl") {
            args.push("--ytdl=no".into());
        }
        // Live TV: mpv reads on while paused, into memory, so that Play
        // continues where it paused, and the source keeps sending (an RTSP
        // server, such as a FRITZ!Box, ends the session about a minute
        // after the last read; mpv's cache is off for RTSP by default).
        if matches!(target, Target::Stream(..)) {
            keep_live(&mut args);
            // A stream that lists a part which never sends (a DVB data
            // service, an empty subtitle stream, as FRITZ!Box channels do)
            // kept FFmpeg analysing for its full 5 s (7 s over HTTP) before
            // mpv opened it; 1 s finds the picture and sound (the first
            // picture after about 1.6 s instead of 5.7 s).
            if !has(&args, "--demuxer-lavf-analyzeduration") {
                args.push("--demuxer-lavf-analyzeduration=1".into());
            }
        }
        // A broadcast comes no faster than it plays, so nothing is held in
        // reserve at first, and mpv would stop at the first gap to collect
        // a second of it: the picture stood still for a second shortly
        // after the channel had come. Without that it plays through gaps
        // shorter than its sound buffer, and stands still during a longer
        // one for no longer than it has to.
        if matches!(&target, Target::Stream(u) if comes_in_real_time(u)) && !has(&args, "--cache-pause") {
            args.push(NO_CACHE_PAUSE.into());
        }
        // An online video whose data came too slowly stops; mpv would go on
        // with a second of it in reserve, and stop again at once. Better one
        // longer stop than many short ones.
        if matches!(target, Target::Online(..)) && !has(&args, "--cache-pause-wait") {
            args.push("--cache-pause-wait=4".into());
        }
        let sink = if has(&args, "--audio-spdif") { None } else { prmp_audio::hdmi::hdmi_sink(&self.audio_device) };
        let passthrough = passthrough_for(&self.mpv.audio_passthrough, &self.audio_device, sink.as_ref());
        if !passthrough.is_empty() {
            args.push(format!("--audio-spdif={passthrough}"));
        }
        if !self.mpv.audio_languages.trim().is_empty() {
            args.push(format!("--alang={}", self.mpv.audio_languages.replace(' ', "")));
        }
        // The ordinary sound rather than an audio description, or the other
        // way round, unless `mpv.args` chooses a track itself.
        let alang: Vec<String> =
            self.mpv.audio_languages.split(',').map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
        let accessible_audio = (!has(&args, "--aid")).then_some((self.mpv.audio_description, alang));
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
                // language: `--subs-fallback-forced`.)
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
        if let (Target::Online(url), Some(o)) = (&target, &self.online) {
            args.extend(o.mpv_args(url));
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
            accessible_audio,
            picture: None,
            black_bars: match *self.black_bars.lock().unwrap() {
                view::BlackBars::Never => false,
                view::BlackBars::Always => true,
                view::BlackBars::Dvd => dvd,
            },
        }
    }

    /// Start mpv for `target`, planned beforehand ([`Videos::plan`]) while
    /// the black screen still hides the console.
    pub async fn start_with(
        &self,
        plan: picture::Plan,
        target: Target,
        start_ms: u64,
        volume: Option<(f64, bool)>,
    ) -> Result<Arc<Mpv>, mpv::MpvError> {
        let url = match &target {
            Target::Stream(u) | Target::Online(u) if !plan.once => Some(u.clone()),
            _ => None,
        };
        let switched = plan.switched;
        let spec = |target: Target, plan: picture::Plan| {
            let mut spec = self.spec(target, start_ms, volume);
            // A live online video is kept while paused, as live TV is.
            if plan.live == Some(true) {
                keep_live(&mut spec.args);
            }
            spec.picture = Some(plan);
            spec
        };
        let first = spec(target.clone(), plan.clone());
        let mpv = match Mpv::start(&first).await {
            // mpv quit at once: once more. Right after a mode change the TV
            // may not have been ready after all; otherwise the display or
            // sound device may still have been busy after the mpv before. A
            // file it cannot open fails twice.
            Err(mpv::MpvError::Exited(e)) => {
                if switched {
                    tracing::info!("mpv failed right after the display mode change ({e}); trying again");
                } else {
                    tracing::info!("mpv quit at once ({e}); trying again");
                }
                tokio::time::sleep(std::time::Duration::from_secs(if switched { 2 } else { 1 })).await;
                Mpv::start(&spec(target, plan)).await?
            }
            r => r?,
        };
        // A stream: what it shows, for the display mode (and HDR) next
        // time; HDR is known once the first picture is decoded.
        if let Some(url) = url {
            let (m, streams) = (mpv.clone(), self.streams.clone());
            tokio::spawn(async move {
                if m.wait_for(std::time::Duration::from_secs(60), |s| s.video_track.is_some() || s.end.is_some()).await
                    && let Some(mut s) = m.state().video_track
                {
                    let decoded = |s: &mpv::State| s.decoder.gamma.is_some() || s.end.is_some();
                    if m.wait_for(std::time::Duration::from_secs(20), decoded).await {
                        let d = m.state().decoder;
                        s.hdr = d.hdr();
                        s.hlg = d.hlg();
                    }
                    tokio::task::spawn_blocking(move || streams.set(&url, s));
                }
            });
        }
        Ok(mpv)
    }

    /// Wait for the TV after a display mode change: its HDMI link and with
    /// it the audio it announces (ELD) go away for a moment, and mpv
    /// started meanwhile may find no sound device or the wrong formats.
    /// `had_sink`: the ELD was readable before the change.
    pub async fn settle(&self, had_sink: bool) {
        use std::time::{Duration, Instant};
        tokio::time::sleep(Duration::from_millis(1500)).await;
        if !had_sink {
            tokio::time::sleep(Duration::from_millis(1000)).await;
            return;
        }
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(4) {
            let device = self.audio_device.clone();
            let sink = tokio::task::spawn_blocking(move || prmp_audio::hdmi::hdmi_sink(&device)).await.ok().flatten();
            if sink.is_some() {
                tracing::debug!("TV settled after the mode change");
                return;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        tracing::info!("the TV announces no audio after the mode change; starting anyway");
    }

    /// The HDMI audio sink is readable (as for [`Videos::settle`]).
    pub async fn has_sink(&self) -> bool {
        let device = self.audio_device.clone();
        tokio::task::spawn_blocking(move || prmp_audio::hdmi::hdmi_sink(&device).is_some()).await.unwrap_or(false)
    }

    /// The display mode and profiles for `target`.
    pub async fn plan(&self, target: &Target) -> picture::Plan {
        self.plan_for(target, None).await
    }

    /// Whether mpv decodes `codec` in hardware, as far as known before it
    /// plays: HEVC with prmp's mpv for the Raspberry Pi.
    pub fn decodes_in_hardware(&self, codec: Option<&str>) -> bool {
        codec == Some("hevc") && self.mpv.program.as_path() == std::path::Path::new(crate::config::RPI_MPV)
    }

    /// As [`Videos::plan`], with what the picture is when it is known
    /// otherwise (a web page's stream, from its manifest).
    pub async fn plan_for(&self, target: &Target, known: Option<picture::Source>) -> picture::Plan {
        let user = self.mpv.args.clone();
        let has = |p: &str| user.iter().any(|a| a.starts_with(p));
        let setting = self.video_mode.lock().unwrap().clone();
        let (mut looked_up, mut refused, mut cookies) = (None, None, None);
        let mut source = match known {
            Some(s) => Some(s),
            None => self.source(target).await,
        };
        // An online video not played before: yt-dlp tells its picture (its
        // rate above all) before mpv starts. With a cookie file always, as
        // prmpd sees when it is needed and whether it still counts, and
        // mpv's hook does not. A video file's own address: yt-dlp would
        // know no more.
        if let (Target::Online(url), Some(o)) = (target, &self.online)
            && !crate::online::is_media(url)
            && (source.is_none() || o.ytdlp.can_sign_in())
        {
            match o.look_up(url).await {
                Ok(l) => {
                    // As mpv measured it, if it is still the same.
                    source = source.filter(|s| s.is_like(&l.picture)).or_else(|| Some(l.picture.clone()));
                    looked_up = Some(l);
                }
                Err(e) if e.for_all() => refused = Some(e),
                Err(e) => tracing::info!("online: no answer from yt-dlp before the start ({e}); mpv asks itself"),
            }
            cookies = o.mpv_cookies(looked_up.as_ref());
        }
        let mut plan = picture::Plan {
            configured: self.mpv.profiles.clone(),
            user: user.clone(),
            stream: matches!(target, Target::Stream(_) | Target::Online(_)),
            ytdl_cookies: cookies,
            refused,
            ..Default::default()
        };
        if let Some(l) = looked_up {
            plan.live = Some(l.live);
            plan.once = l.broadcast;
            plan.ytdl_format = l.format;
            plan.ytdl_info = Some(l.info);
        }
        plan.picture.setting = setting.clone();
        let output = self.output().await;
        if let Some(out) = &output {
            // The output mpv shows the picture on (without it, the first one
            // connected: perhaps not the TV, with two connected).
            if !has("--drm-device") && !has("--drm-connector") {
                plan.mode_args.push(format!("--drm-device={}", out.card.display()));
                plan.mode_args.push(format!("--drm-connector={}", out.connector));
            }
            // The display mode, unless `[mpv] args` set one.
            if !has("--drm-mode") {
                let mode = if setting == picture::AUTO {
                    // A source not known yet (a stream's first play) is
                    // planned as HD at an unknown rate, rather than left to
                    // mpv (the TV's preferred mode, often 4K).
                    let hd = picture::Source { width: 1920, height: 1080, ..Default::default() };
                    picture::choose_mode(&out.modes, source.as_ref().unwrap_or(&hd))
                } else {
                    let m = picture::find_mode(&out.modes, &setting);
                    if m.is_none() {
                        tracing::warn!("display mode {setting} is not one the TV offers; using its preferred mode");
                    }
                    m
                };
                if let Some(m) = mode {
                    plan.mode_args.push(format!("--drm-mode={}", m.name()));
                    plan.picture.mode = Some(m.name());
                }
            }
        }
        // HDR to the TV unconverted, where all of it allows.
        if source.as_ref().is_some_and(|s| s.hdr == Some(true))
            && self.mpv.hdr_mode == crate::config::HdrMode::Passthrough
        {
            let tv = output.as_ref().map(|o| o.hdr).unwrap_or_default();
            let hlg = source.as_ref().is_some_and(|s| s.hlg);
            match picture::passthrough(tv, hlg, self.has_video_colorspace().await) {
                Ok(()) => {
                    plan.passthrough = true;
                    plan.hdr_args = picture::passthrough_args(hlg);
                }
                Err(why) => tracing::warn!("HDR video converted to SDR: {why} ({})", self.mpv.program.display()),
            }
        }
        // The profiles the kind of video calls for, as far as known now.
        if let Some(s) = &source {
            let facts = picture::Facts {
                codec: s.codec.clone(),
                hardware: s.codec.as_deref().map(|c| self.decodes_in_hardware(Some(c))),
                hdr: s.hdr,
                height: Some(s.height),
                hdr_output: picture::hdr_output(&user) || plan.passthrough,
                stream: plan.stream,
            };
            let profiles = picture::profiles_for(&facts);
            plan.profile_args = picture::profile_args(&profiles, &self.mpv.profiles, &user);
            plan.picture.profiles = profiles.iter().map(|p| p.to_string()).collect();
            if plan.passthrough {
                plan.picture.profiles.push(picture::PASSTHROUGH.into());
            }
        }
        tracing::info!(
            "video source {}: display {}, profiles {}",
            source.as_ref().map(|s| s.describe()).unwrap_or_else(|| "not known yet".into()),
            plan.picture.mode.as_deref().unwrap_or("unchanged"),
            if plan.picture.profiles.is_empty() { "none".into() } else { plan.picture.profiles.join("+") }
        );
        plan.picture.source = source;
        plan
    }

    /// Whether the mpv in use has prmp's `--drm-video-colorspace`; asked once.
    async fn has_video_colorspace(&self) -> bool {
        if let Some(v) = self.video_colorspace.get() {
            return *v;
        }
        let program = self.mpv.program.clone();
        let has = tokio::task::spawn_blocking(move || {
            std::process::Command::new(program)
                .args(["--no-config", "--list-options"])
                .output()
                .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("--drm-video-colorspace"))
        })
        .await
        .unwrap_or(false);
        *self.video_colorspace.get_or_init(|| has)
    }

    /// The HDMI output (as the black screen uses it) and its modes.
    pub async fn output(&self) -> Option<prmp_display::Output> {
        let connector = self.connector.clone();
        tokio::task::spawn_blocking(move || prmp_display::output(connector.as_deref()))
            .await
            .ok()
            .and_then(|r| r.map_err(|e| tracing::debug!("display modes: {e}")).ok())
    }

    /// What the picture of `target` is, before mpv shows it: from the
    /// disc's own description, for a file by letting mpv decode its first
    /// picture, for live TV as it was the last time.
    async fn source(&self, target: &Target) -> Option<picture::Source> {
        let t = target.clone();
        match target {
            Target::Bluray(..) | Target::BlurayPlaylist(..) | Target::Dvd(..) => {
                tokio::task::spawn_blocking(move || match t {
                    Target::Bluray(p, _) => bluray::source(&p, None),
                    Target::BlurayPlaylist(p, n) => bluray::source(&p, u32::try_from(n).ok()),
                    Target::Dvd(p, n) => dvd::read_source(&p, n),
                    _ => None,
                })
                .await
                .ok()
                .flatten()
            }
            Target::File(p) => self.probe_file(p).await,
            Target::Stream(url) | Target::Online(url) => self.streams.get(url),
        }
    }

    async fn probe_file(&self, path: &std::path::Path) -> Option<picture::Source> {
        let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
        if let Some((t, s)) = self.sources.lock().unwrap().get(path)
            && *t == modified
        {
            return Some(s.clone());
        }
        let _one = self.probing.lock().await;
        let mpv = self.probe(Target::File(path.to_path_buf()), &["--aid=no", "--sid=no"]).await?;
        // The track list comes at once (a file without a picture: none of
        // its tracks is video); `started` alone may come before it.
        let known = |s: &mpv::State| s.video_track.is_some() || s.end.is_some() || (s.started && !s.tracks.is_empty());
        mpv.wait_for(std::time::Duration::from_secs(10), known).await;
        let mut found = mpv.state().video_track;
        // HDR: known once the first frame is decoded (mpv decodes it while
        // paused); the track list does not say.
        if found.is_some() {
            let decoded = |s: &mpv::State| s.decoder.gamma.is_some() || s.end.is_some();
            mpv.wait_for(std::time::Duration::from_secs(5), decoded).await;
            if let Some(f) = found.as_mut() {
                let d = mpv.state().decoder;
                f.hdr = d.hdr();
                f.hlg = d.hlg();
            }
        }
        mpv.quit().await;
        let _ = tokio::time::timeout(std::time::Duration::from_secs(5), mpv.wait()).await;
        if let Some(s) = &found {
            let mut cache = self.sources.lock().unwrap();
            if cache.len() > 200 {
                cache.clear();
            }
            cache.insert(path.to_path_buf(), (modified, s.clone()));
        }
        found
    }

    /// mpv with `target` opened, but neither shown nor heard, to ask it
    /// about it.
    async fn probe(&self, target: Target, args: &[&str]) -> Option<Arc<Mpv>> {
        let mut spec = self.spec(target, 0, None);
        spec.args = ["--vo=null", "--ao=null", "--pause"].iter().chain(args).map(|s| s.to_string()).collect();
        spec.forced_subs = None;
        spec.accessible_audio = None;
        spec.window = false;
        spec.socket = self.socket.with_file_name("mpv-probe.sock");
        Mpv::start(&spec).await.ok()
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
        let mpv = self.probe(Target::Bluray(self.lib.absolute(v), None), &[]).await?;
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

/// Scan the video library and tell the apps; `reread`: read every `.nfo`
/// again (a rescan the user asked for), not only changed ones.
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

/// The machine's memory in KiB (`MemTotal` of /proc/meminfo).
fn mem_total_kib() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = text.lines().find(|l| l.starts_with("MemTotal:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

/// mpv's option not to stop and collect data when they run out
/// ([`comes_in_real_time`]).
pub const NO_CACHE_PAUSE: &str = "--cache-pause=no";

/// Whether a stream's address is of a kind sent as it is broadcast (a TV
/// tuner's RTSP, multicast), not in pieces fetched ahead (web streams).
fn comes_in_real_time(url: &str) -> bool {
    let scheme = url.split("://").next().unwrap_or("").to_ascii_lowercase();
    matches!(scheme.as_str(), "rtsp" | "rtp" | "udp")
}

/// mpv options for a live stream: it reads on while paused, into memory
/// ([`live_buffer_mib`]), unless `[mpv] args` say otherwise.
fn keep_live(args: &mut Vec<String>) {
    if !args.iter().any(|a| a.starts_with("--cache=")) {
        args.push("--cache=yes".into());
    }
    if !args.iter().any(|a| a.starts_with("--demuxer-max-bytes")) {
        args.push(format!("--demuxer-max-bytes={}MiB", live_buffer_mib(mem_total_kib())));
    }
}

/// Memory for a paused live channel, in MiB: a quarter of the machine's,
/// from 64 MiB to 2 GiB; 256 MiB if unknown. A Pi with 4 GB keeps about 10
/// minutes of an HD channel at 13 Mbit/s, 30 or more of a 720p web stream;
/// mpv takes it only while paused.
pub fn live_buffer_mib(mem_total_kib: Option<u64>) -> u64 {
    mem_total_kib.map_or(256, |k| (k / 1024 / 4).clamp(64, 2048))
}

/// The formats of `configured` (mpv `--audio-spdif`) that the device on the
/// HDMI output decodes. Sent there undecoded, any other plays as silence
/// (e.g. DTS on most TVs and many soundbars); mpv decodes those itself.
/// Without an ELD (the TV just woken, or not saying): AC-3 only, which
/// every HDMI TV and soundbar decodes. `device` neither HDMI nor S/PDIF (a
/// USB DAC, analogue out): none, it would play the bitstream as noise.
pub fn passthrough_for(configured: &str, device: &str, sink: Option<&prmp_audio::hdmi::HdmiSink>) -> String {
    let all: Vec<&str> = configured.split(',').map(str::trim).filter(|c| !c.is_empty()).collect();
    let d = device.to_ascii_lowercase();
    if !d.is_empty() && !["hdmi", "iec958", "spdif", "default"].iter().any(|k| d.contains(k)) {
        return String::new();
    }
    let Some(sink) = sink else {
        return all.iter().filter(|c| c.eq_ignore_ascii_case("ac3")).copied().collect::<Vec<_>>().join(",");
    };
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
        let hdmi = "hdmi:CARD=vc4hdmi0,DEV=0";
        assert_eq!(super::passthrough_for("ac3,eac3,dts", hdmi, Some(&tv)), "ac3,eac3");
        // No ELD: AC-3 only (every HDMI device decodes it).
        assert_eq!(super::passthrough_for("ac3, eac3, dts", hdmi, None), "ac3");
        assert_eq!(super::passthrough_for("eac3,dts", hdmi, None), "");
        // Not HDMI: nothing undecoded.
        assert_eq!(super::passthrough_for("ac3,eac3", "hw:CARD=Device,DEV=0", None), "");
        assert_eq!(super::passthrough_for("ac3", "iec958:CARD=Device", None), "ac3");
        assert_eq!(super::passthrough_for("dts", hdmi, Some(&tv)), "");
        assert_eq!(super::passthrough_for("", hdmi, Some(&tv)), "");
        let avr = HdmiSink { name: "AVR".into(), formats: vec![(1, 8), (2, 6), (7, 6), (11, 8), (12, 8)] };
        assert_eq!(super::passthrough_for("ac3,eac3,dts,dts-hd,truehd", hdmi, Some(&avr)), "ac3,dts,dts-hd,truehd");
    }

    #[test]
    fn live_buffer_follows_the_memory() {
        assert_eq!(super::live_buffer_mib(Some(2 * 1024 * 1024)), 512);
        assert_eq!(super::live_buffer_mib(Some(4_000_000)), 976);
        assert_eq!(super::live_buffer_mib(Some(16 * 1024 * 1024)), 2048);
        assert_eq!(super::live_buffer_mib(Some(100_000)), 64);
        assert_eq!(super::live_buffer_mib(None), 256);
        assert!(super::mem_total_kib().is_some_and(|k| k > 0));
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
        let live = v.spec(Target::Stream("udp://@239.0.0.1:5000".into()), 0, None).args;
        assert!(live.contains(&"--vid=no".to_string()));
        // Live TV reads on while paused; files keep mpv's default.
        assert!(live.contains(&"--cache=yes".to_string()), "{live:?}");
        assert!(live.iter().any(|a| a.starts_with("--demuxer-max-bytes=")), "{live:?}");
        assert!(!v.spec(target.clone(), 0, None).args.iter().any(|a| a.starts_with("--cache=")));
        // Streams open after a short analysis; files as mpv does.
        assert!(live.contains(&"--demuxer-lavf-analyzeduration=1".to_string()), "{live:?}");
        // Only what is broadcast plays through short gaps.
        let gaps = |u: &str| v.spec(Target::Stream(u.into()), 0, None).args.contains(&NO_CACHE_PAUSE.to_string());
        assert!(gaps("rtsp://box/?freq=330") && gaps("UDP://@239.1.1.1:1234") && !gaps("https://tv.example/a.m3u8"));
        assert!(!v.spec(target.clone(), 0, None).args.iter().any(|a| a.starts_with("--demuxer-lavf-analyzeduration")));
        // No subtitles drawn on the black window.
        assert!(v.spec(target.clone(), 0, None).args.contains(&"--sub-visibility=no".to_string()));
    }

    #[test]
    fn file_args_only_for_files() {
        let d = tempfile::tempdir().unwrap();
        let mut cfg = Config::default();
        cfg.state.dir = d.path().join("state");
        cfg.state.cache_dir = d.path().join("cache");
        cfg.video.path = d.path().join("videos");
        for p in [&cfg.state.dir, &cfg.state.cache_dir, &cfg.video.path] {
            std::fs::create_dir_all(p).unwrap();
        }
        cfg.mpv.file_args = vec!["--cache=yes".into(), "--demuxer-max-bytes=1GiB".into()];
        let meta = Arc::new(crate::metadata::MetaStore::open(&d.path().join("metadata")).unwrap());
        let v = Videos::new(&cfg, meta).unwrap();
        let iso = cfg.video.path.join("a.iso");
        for t in [
            Target::File(cfg.video.path.join("a.mkv")),
            Target::Dvd(iso.clone(), None),
            Target::Bluray(iso.clone(), Some(1)),
            Target::BlurayPlaylist(iso, 800),
        ] {
            let args = v.spec(t, 0, None).args;
            assert!(args.contains(&"--demuxer-max-bytes=1GiB".to_string()), "{args:?}");
        }
        // Live TV keeps its own buffer; online videos get none of them.
        let live = v.spec(Target::Stream("udp://@239.0.0.1:5000".into()), 0, None).args;
        assert!(!live.contains(&"--demuxer-max-bytes=1GiB".to_string()), "{live:?}");
        assert!(live.iter().any(|a| a.starts_with("--demuxer-max-bytes=") && a.ends_with("MiB")), "{live:?}");
        let online = v.spec(Target::Online("https://example.org/v".into()), 0, None).args;
        assert!(
            !online.iter().any(|a| a.starts_with("--cache=") || a.starts_with("--demuxer-max-bytes")),
            "{online:?}"
        );
        // Online videos collect more before they go on after a stop, unless
        // the configuration says how much.
        let waits = |v: &Videos, t: Target| {
            v.spec(t, 0, None).args.iter().filter(|a| a.starts_with("--cache-pause-wait")).cloned().collect::<Vec<_>>()
        };
        assert_eq!(waits(&v, Target::Online("https://example.org/v".into())), ["--cache-pause-wait=4"]);
        assert!(waits(&v, Target::Stream("https://example.org/a.m3u8".into())).is_empty());
        cfg.mpv.args.push("--cache-pause-wait=10".into());
        let meta = Arc::new(crate::metadata::MetaStore::open(&d.path().join("metadata")).unwrap());
        let v = Videos::new(&cfg, meta).unwrap();
        assert_eq!(waits(&v, Target::Online("https://example.org/v".into())), ["--cache-pause-wait=10"]);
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
