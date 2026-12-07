//! Live TV in the player: a channel plays in mpv like a video (display,
//! audio device, power and lights are handed over the same way); next and
//! previous, CH+/CH−, the arrow keys and the number keys switch channels.

use super::*;
use crate::tv::Channel;
use crate::video::mpv::Mpv;
use crate::video::{Active, Video};

/// Which channel to play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Id(i64),
    /// As numbered in the list (hidden channels skipped).
    Number(u32),
    /// Up or down from the current (or last) channel.
    Step(i32),
    /// The channel watched last (or the first).
    Last,
}

/// No picture this long after switching: tell the user.
const NO_SIGNAL: Duration = Duration::from_secs(10);

/// Digits typed on the remote switch after this pause.
pub const NUMBER_PAUSE: Duration = Duration::from_millis(1500);

impl Player {
    fn channels(&self) -> Result<&Arc<crate::tv::Channels>, PlayerError> {
        self.videos
            .as_ref()
            .and_then(|v| v.channels.as_ref())
            .ok_or_else(|| PlayerError::BadRequest("live TV is not enabled".into()))
    }

    pub fn tv_enabled(&self) -> bool {
        self.channels().is_ok()
    }

    fn pick(&self, pick: Pick) -> Result<Channel, PlayerError> {
        let ch = self.channels()?;
        let err = |e: anyhow::Error| PlayerError::Video(e.to_string());
        let current = self.active_video().and_then(|a| a.channel.map(|c| c.id)).or_else(|| ch.last());
        let found = match pick {
            Pick::Id(id) => ch.get(id).map_err(err)?,
            Pick::Number(n) => ch.by_number(n).map_err(err)?,
            Pick::Step(d) => ch.step(current, d).map_err(err)?,
            Pick::Last => match current.map(|id| ch.get(id)).transpose().map_err(err)?.flatten() {
                Some(c) => Some(c),
                None => ch.step(None, 1).map_err(err)?,
            },
        };
        found.ok_or(PlayerError::NoSuchItem)
    }

    /// Play a TV channel.
    pub async fn tv_play(self: &Arc<Self>, pick: Pick, force: bool) -> Result<(), PlayerError> {
        let _op = self.op.lock().await;
        self.tv_play_locked(pick, force).await
    }

    /// Like [`Player::tv_play`], with `op` held.
    pub(super) async fn tv_play_locked(self: &Arc<Self>, pick: Pick, force: bool) -> Result<(), PlayerError> {
        let channel = self.pick(pick)?;
        let videos = self.videos.clone().ok_or(PlayerError::NoSuchItem)?;
        // The same channel again: nothing to do.
        if let Some(a) = self.active_video() {
            if a.channel.as_ref().is_some_and(|c| c.id == channel.id) && !a.mpv.has_exited() {
                if a.mpv.state().paused {
                    self.video_resume(&a, force).await?;
                }
                return Ok(());
            }
        }
        // Another video or channel: end it without giving the display back.
        let switching = self.video_end(&videos).await;
        if self.state.lock().unwrap().status == Status::Playing {
            self.halt(Status::Paused);
            self.save();
        }
        if !switching {
            let power = self.power.clone();
            tokio::task::spawn_blocking(move || power.prepare_blocking(force))
                .await
                .map_err(|e| PlayerError::BadRequest(e.to_string()))??;
        }
        self.display.release();
        if let Some(l) = &self.lights {
            l.suspend(true);
        }
        let target = crate::video::Target::Stream(channel.url.clone());
        let mpv = match Mpv::start(&videos.spec(target.clone(), 0, self.mpv_volume())).await {
            Ok(m) => m,
            Err(e) => {
                self.display.acquire();
                self.lights_resume();
                self.power.playback_idle();
                self.emit_status();
                return Err(PlayerError::Video(format!("{}: {e}", channel.name)));
            }
        };
        if let Some(ch) = &videos.channels {
            ch.set_last(channel.id);
        }
        tracing::info!("TV: channel {} \"{}\"", channel.number, channel.name);
        let active = Active {
            video: Video::for_stream(&channel.name, &channel.url),
            mpv,
            target,
            next: Vec::new(),
            episodes: Arc::default(),
            stopping: Arc::default(),
            channel: Some(channel),
        };
        *videos.active.lock().unwrap() = Some(active.clone());
        self.power.playback_started();
        // A channel that sends nothing (multicast not reaching the player,
        // a dead stream) keeps mpv waiting: say so, stay on the channel.
        {
            let (p, mpv, name) = (self.clone(), active.mpv.clone(), active.video.title.clone());
            tokio::spawn(async move {
                tokio::time::sleep(NO_SIGNAL).await;
                let current = p.active_video().is_some_and(|a| Arc::ptr_eq(&a.mpv, &mpv));
                if current && !mpv.state().started && !mpv.has_exited() {
                    tracing::warn!("TV: no picture from \"{name}\"");
                    p.emit(json!({"type": "error", "code": "tv_no_signal", "channel": name, "message": format!("{name}: no signal")}));
                }
            });
        }
        tokio::spawn(self.clone().video_watch(videos, active, 0, true));
        self.emit_status();
        Ok(())
    }

    /// A digit from the remote: collect the number, switch after a pause.
    pub(super) fn tv_digit(self: &Arc<Self>, d: u8) {
        let seq = {
            let mut n = self.tv_number.lock().unwrap();
            n.0 = (n.0 * 10 + d as u32) % 10_000;
            n.1 += 1;
            n.1
        };
        let p = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(NUMBER_PAUSE).await;
            let number = {
                let mut n = p.tv_number.lock().unwrap();
                if n.1 != seq {
                    return; // another digit came
                }
                std::mem::take(&mut n.0)
            };
            if let Err(e) = p.tv_play(Pick::Number(number), true).await {
                tracing::debug!("channel {number}: {e}");
            }
        });
    }
}
