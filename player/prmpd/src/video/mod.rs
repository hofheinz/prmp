//! Videos (M10): a separate library of disc images and video files, played
//! by mpv, which prmpd starts and controls.

pub mod library;
pub mod mpv;

pub use library::{Kind, Video, VideoLibrary};
pub use mpv::{Mpv, Target};

use crate::config::Config;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub struct Videos {
    pub lib: Arc<VideoLibrary>,
    cfg: crate::config::VideoConfig,
    audio_device: String,
    socket: PathBuf,
    cache_dir: PathBuf,
    pub(crate) active: Mutex<Option<Active>>,
    pub(crate) scanning: std::sync::atomic::AtomicBool,
}

/// The video mpv is playing.
#[derive(Clone)]
pub struct Active {
    pub video: Video,
    pub mpv: Arc<Mpv>,
    pub target: Target,
    /// Ended by us (stop, another video, music); not a natural end.
    pub stopping: Arc<std::sync::atomic::AtomicBool>,
}

impl Videos {
    pub fn new(cfg: &Config) -> anyhow::Result<Self> {
        let lib = VideoLibrary::open(&cfg.video.path, &cfg.state.dir)?;
        let cache_dir = cfg.state.cache_dir.join("mpv");
        std::fs::create_dir_all(&cache_dir)?;
        Ok(Videos {
            lib: Arc::new(lib),
            cfg: cfg.video.clone(),
            audio_device: cfg.output.device.clone(),
            socket: cfg.state.dir.join("mpv.sock"),
            cache_dir,
            active: Mutex::new(None),
            scanning: Default::default(),
        })
    }

    pub fn target(&self, v: &Video, title: Option<i64>) -> Target {
        let path = self.lib.absolute(v);
        match v.kind {
            Kind::Bluray => Target::Bluray(path, title),
            Kind::Dvd => Target::Dvd(path, title),
            Kind::File => Target::File(path),
        }
    }

    /// The mpv command line for `target`.
    pub fn spec(&self, target: Target, start_ms: u64, volume: Option<(f64, bool)>) -> mpv::Spec {
        let mut args = self.cfg.mpv_args.clone();
        let has = |a: &[String], p: &str| a.iter().any(|x| x.starts_with(p));
        if !has(&args, "--ao") && !has(&args, "--audio-device") && !self.audio_device.is_empty() {
            args.push(format!("--audio-device=alsa/{}", self.audio_device));
        }
        if !self.cfg.audio_passthrough.trim().is_empty() {
            args.push(format!("--audio-spdif={}", self.cfg.audio_passthrough.replace(' ', "")));
        }
        if !self.cfg.audio_languages.trim().is_empty() {
            args.push(format!("--alang={}", self.cfg.audio_languages.replace(' ', "")));
        }
        if !self.cfg.subtitle_languages.trim().is_empty() {
            args.push(format!("--slang={}", self.cfg.subtitle_languages.replace(' ', "")));
        }
        let cache = self.cache_dir.display().to_string();
        mpv::Spec {
            program: self.cfg.mpv.clone(),
            args,
            socket: self.socket.clone(),
            target,
            start_ms,
            volume,
            // Caches (shaders, libbluray) go where the sandbox allows writes;
            // AACS keys are read from /etc/xdg/aacs.
            env: vec![
                ("HOME".into(), cache.clone()),
                ("XDG_CACHE_HOME".into(), cache.clone()),
                ("XDG_CONFIG_HOME".into(), cache.clone()),
                ("XDG_DATA_HOME".into(), cache),
            ],
        }
    }

    pub fn active(&self) -> Option<Active> {
        self.active.lock().unwrap().clone()
    }
}

/// Rescan the video folder and tell the clients.
pub async fn rescan(player: &Arc<crate::player::Player>, videos: &Arc<Videos>) {
    use std::sync::atomic::Ordering;
    if videos.scanning.swap(true, Ordering::SeqCst) {
        return;
    }
    let lib = videos.lib.clone();
    let r = tokio::task::spawn_blocking(move || lib.scan()).await;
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
