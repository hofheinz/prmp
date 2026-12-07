//! Video playback in the player: the hand-over between the music engine
//! and mpv (display, audio device, power) and the routing of the transport
//! commands while a video plays.

use super::*;
use crate::video::mpv::{Mpv, MpvError, mpv_volume};
use crate::video::{Active, Videos};
use std::sync::atomic::Ordering;

/// Resume positions closer than this to the start are not kept.
const MIN_RESUME_MS: u64 = 30_000;
/// Stopped in the last 5 % (credits): watched.
const WATCHED_FRACTION: f64 = 0.95;
const SEEK_STEP_MS: i64 = 10_000;

impl Player {
    pub fn videos(&self) -> Option<&Arc<Videos>> {
        self.videos.as_ref()
    }

    pub fn video_active(&self) -> bool {
        self.active_video().is_some()
    }

    pub(super) fn active_video(&self) -> Option<Active> {
        self.videos.as_ref().and_then(|v| v.active())
    }

    /// mpv volume for software volume; CEC leaves mpv at full scale.
    fn mpv_volume(&self) -> Option<(f64, bool)> {
        if self.volume_kind != VolumeKind::Software {
            return None;
        }
        let st = self.state.lock().unwrap();
        Some((mpv_volume(volume_gain(st.volume.unwrap_or(50), false)), st.muted))
    }

    pub(super) async fn video_apply_volume(&self) {
        if let (Some(a), Some((v, mute))) = (self.active_video(), self.mpv_volume()) {
            let _ = a.mpv.set("volume", json!(v)).await;
            let _ = a.mpv.set("mute", json!(mute)).await;
        }
    }

    /// Play video `id`, from where it was left (`resume`) or from the
    /// start; `title` picks a disc title (default: the longest).
    pub async fn video_play(
        self: &Arc<Self>,
        id: i64,
        resume: bool,
        title: Option<i64>,
        force: bool,
    ) -> Result<(), PlayerError> {
        let videos =
            self.videos.clone().ok_or_else(|| PlayerError::BadRequest("no video library configured".into()))?;
        let _op = self.op.lock().await;
        let video =
            videos.lib.get(id).map_err(|e| PlayerError::Video(e.to_string()))?.ok_or(PlayerError::NoSuchItem)?;
        // Another video: end it without giving the display back.
        self.video_end(&videos).await;
        if self.state.lock().unwrap().status == Status::Playing {
            self.halt(Status::Paused);
            self.save();
        }
        let power = self.power.clone();
        tokio::task::spawn_blocking(move || power.prepare_blocking(force))
            .await
            .map_err(|e| PlayerError::BadRequest(e.to_string()))??;
        let (start, title) = match (resume, video.resume_ms) {
            (true, Some(ms)) if title.is_none() || title == video.resume_title => {
                (ms.max(0) as u64, video.resume_title)
            }
            _ => (0, title),
        };
        self.display.release();
        if let Some(l) = &self.lights {
            l.suspend(true);
        }
        let mut target = videos.target(&video, title);
        let mut switched = false;
        let mut started = Mpv::start(&videos.spec(target.clone(), start, self.mpv_volume())).await;
        // A disc image of the other kind than detected: try that.
        if let (Err(MpvError::Exited(_)), Some(other)) = (&started, target.other_disc()) {
            tracing::info!("{}: not playable as {target:?}; trying the other disc format", video.path);
            started = Mpv::start(&videos.spec(other.clone(), start, self.mpv_volume())).await;
            target = other;
            switched = true;
        }
        let mpv = match started {
            Ok(m) => m,
            Err(e) => {
                self.display.acquire();
                self.lights_resume();
                return Err(PlayerError::Video(format!("{}: {e}", video.title)));
            }
        };
        let active = Active { video, mpv, target, stopping: Arc::default() };
        *videos.active.lock().unwrap() = Some(active.clone());
        self.power.playback_started();
        tokio::spawn(self.clone().video_watch(videos, active, start, switched));
        self.emit_status();
        Ok(())
    }

    /// Follow one mpv run: forward its changes as status events; at the
    /// end keep the resume position and give the display back.
    async fn video_watch(self: Arc<Self>, videos: Arc<Videos>, mut a: Active, start: u64, mut tried_other: bool) {
        loop {
            let fwd = {
                let p = self.clone();
                let mut ch = a.mpv.changes();
                tokio::spawn(async move {
                    while ch.changed().await.is_ok() {
                        p.emit_status();
                        // At most ten status events a second.
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                })
            };
            let fin = a.mpv.wait().await;
            fwd.abort();
            let stopping = a.stopping.load(Ordering::SeqCst);
            // An image of the other kind of disc than we guessed: try that.
            if !fin.started && !stopping && !tried_other && fin.end.as_deref() != Some("quit") {
                if let Some(other) = a.target.other_disc() {
                    tried_other = true;
                    tracing::info!("{}: not playable as {:?}; trying the other disc format", a.video.path, a.target);
                    if let Ok(m) = Mpv::start(&videos.spec(other.clone(), start, self.mpv_volume())).await {
                        let next = Active { mpv: m, target: other, ..a.clone() };
                        let mut cur = videos.active.lock().unwrap();
                        if cur.as_ref().is_some_and(|c| Arc::ptr_eq(&c.mpv, &a.mpv)) {
                            *cur = Some(next.clone());
                            drop(cur);
                            a = next;
                            continue;
                        }
                    }
                }
            }
            self.video_finished(&videos, &a, &fin);
            break;
        }
    }

    fn video_finished(&self, videos: &Videos, a: &Active, fin: &crate::video::mpv::State) {
        if fin.started {
            let pos = fin.position_ms.unwrap_or(0);
            let watched = fin.end.as_deref() == Some("eof")
                || fin.duration_ms.is_some_and(|d| d > 0 && pos as f64 >= d as f64 * WATCHED_FRACTION);
            let r = if watched {
                videos.lib.set_resume(&a.video, None)
            } else if pos >= MIN_RESUME_MS {
                videos.lib.set_resume(
                    &a.video,
                    Some((pos as i64, fin.disc_title.filter(|_| a.video.kind != crate::video::Kind::File))),
                )
            } else {
                Ok(())
            };
            if let Err(e) = r {
                tracing::warn!("cannot save the video position: {e}");
            }
        } else if !a.stopping.load(Ordering::SeqCst) {
            let msg = fin.error.clone().unwrap_or_else(|| "mpv could not play it".into());
            tracing::warn!("{}: {msg}", a.video.path);
            self.emit(json!({"type": "error", "code": "video_error", "message": format!("{}: {msg}", a.video.title)}));
        }
        // Still the current video (it ended by itself): back to music mode.
        let mut cur = videos.active.lock().unwrap();
        if cur.as_ref().is_some_and(|c| Arc::ptr_eq(&c.mpv, &a.mpv)) {
            *cur = None;
            drop(cur);
            self.display.acquire();
            self.lights_resume();
            self.power.playback_idle();
            self.emit(json!({"type": "videos", "changed": a.video.id}));
            self.emit_status();
        }
    }

    /// End the current video (if any) and wait for mpv to exit. The display
    /// stays released.
    async fn video_end(&self, videos: &Videos) -> bool {
        let Some(a) = videos.active.lock().unwrap().take() else { return false };
        a.stopping.store(true, Ordering::SeqCst);
        a.mpv.quit().await;
        let fin = a.mpv.wait().await;
        self.video_finished(videos, &a, &fin);
        true
    }

    /// Stop the video and return to the black screen. Called with `op` held.
    pub(super) async fn video_stop_locked(&self) {
        if let Some(v) = self.videos.clone() {
            if self.video_end(&v).await {
                self.display.acquire();
                self.lights_resume();
                self.power.playback_idle();
                self.emit(json!({"type": "videos"}));
                self.emit_status();
            }
        }
    }

    /// At shutdown: end mpv and keep the position.
    pub async fn video_shutdown(&self) {
        if let Some(v) = self.videos.clone() {
            self.video_end(&v).await;
        }
    }

    pub(super) async fn video_pause(&self, a: &Active, pause: bool) -> Result<(), PlayerError> {
        a.mpv.set("pause", json!(pause)).await.map_err(|e| PlayerError::Video(e.to_string()))?;
        if pause {
            self.power.playback_idle()
        } else {
            self.power.playback_started()
        }
        Ok(())
    }

    pub(super) async fn video_resume(&self, a: &Active, force: bool) -> Result<(), PlayerError> {
        let power = self.power.clone();
        tokio::task::spawn_blocking(move || power.prepare_blocking(force))
            .await
            .map_err(|e| PlayerError::BadRequest(e.to_string()))??;
        self.video_pause(a, false).await
    }

    pub(super) async fn video_seek(&self, a: &Active, position_ms: u64) -> Result<(), PlayerError> {
        a.mpv
            .command(json!(["seek", position_ms as f64 / 1000.0, "absolute"]))
            .await
            .map(|_| ())
            .map_err(|e| PlayerError::Video(e.to_string()))
    }

    /// Next/previous chapter; without chapters, ±10 s.
    pub(super) async fn video_step(&self, a: &Active, forward: bool) -> Result<(), PlayerError> {
        let st = a.mpv.state();
        let r = if st.chapters.len() > 1 {
            a.mpv.command(json!(["add", "chapter", if forward { 1 } else { -1 }])).await
        } else {
            a.mpv
                .command(json!([
                    "seek",
                    if forward { SEEK_STEP_MS } else { -SEEK_STEP_MS } as f64 / 1000.0,
                    "relative"
                ]))
                .await
        };
        r.map(|_| ()).map_err(|e| PlayerError::Video(e.to_string()))
    }

    /// Relative seek by remote keys (left/right).
    pub(super) async fn video_nudge(&self, a: &Active, forward: bool) {
        let s = if forward { SEEK_STEP_MS } else { -SEEK_STEP_MS } as f64 / 1000.0;
        let _ = a.mpv.command(json!(["seek", s, "relative"])).await;
    }

    /// Choose audio and subtitle tracks (`"no"` turns subtitles off, `"auto"`
    /// restores mpv's choice), a chapter, or a disc title.
    pub async fn video_select(
        &self,
        audio: Option<Value>,
        sub: Option<Value>,
        chapter: Option<i64>,
        title: Option<i64>,
    ) -> Result<(), PlayerError> {
        let a = self.active_video().ok_or_else(|| PlayerError::BadRequest("no video is playing".into()))?;
        let track = |v: &Value| -> Result<Value, PlayerError> {
            match v {
                Value::Number(n) if n.as_i64().is_some_and(|n| n > 0) => Ok(v.clone()),
                Value::String(s) if s == "no" || s == "auto" => Ok(v.clone()),
                _ => Err(PlayerError::BadRequest("a track id, \"no\" or \"auto\"".into())),
            }
        };
        let err = |e: crate::video::mpv::MpvError| PlayerError::Video(e.to_string());
        if let Some(v) = &audio {
            a.mpv.set("aid", track(v)?).await.map_err(err)?;
        }
        if let Some(v) = &sub {
            a.mpv.set("sid", track(v)?).await.map_err(err)?;
        }
        if let Some(c) = chapter {
            a.mpv.set("chapter", json!(c)).await.map_err(err)?;
        }
        if let Some(t) = title {
            a.mpv.set("disc-title", json!(t.to_string())).await.map_err(err)?;
        }
        Ok(())
    }

    /// The `video` part of the status.
    pub(super) fn video_status(&self) -> Option<Value> {
        let a = self.active_video()?;
        let st = a.mpv.state();
        let v = &a.video;
        Some(json!({
            "id": v.id,
            "title": v.title,
            "year": v.year,
            "kind": v.kind,
            "has_poster": v.has_poster,
            "state": if !st.started { "loading" } else if st.paused { "paused" } else { "playing" },
            "position_ms": st.position_now(),
            "duration_ms": st.duration_ms,
            "tracks": st.tracks,
            "chapters": st.chapters,
            "chapter": st.chapter,
            "disc_title": st.disc_title,
            "disc_titles": st.disc_titles,
        }))
    }
}

impl Player {
    /// Music again after a video: the lights may follow it.
    fn lights_resume(&self) {
        if let Some(l) = &self.lights {
            l.suspend(false);
        }
    }
}
