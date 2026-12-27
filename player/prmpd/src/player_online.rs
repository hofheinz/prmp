//! Online videos in the player (§8.13e): a video from the web plays in
//! mpv like a film (display, audio device, power and lights are handed
//! over the same way). A list of them (a playlist of ours, an online
//! playlist, search results) can be stepped through with next and
//! previous; a playlist also plays one video after the other, unless
//! autoplay is off (0.8.18; before, any list did, search results too).

use super::*;
use crate::net::short_url;
use crate::online::{Item, Online};
use crate::video::{Active, Target, Video, Videos};

/// Videos of a list that may fail one after the other before it stops.
const MAX_SKIPS: usize = 5;
/// Previous further into a video than this: back to its start.
const BACK_TO_START_MS: u64 = 5_000;

/// What plays: a list of videos and the position in it.
#[derive(Debug, Clone)]
pub struct OnlineNow {
    pub items: Arc<Vec<Item>>,
    pub index: usize,
    /// The list's name (one of our playlists, or online).
    pub name: Option<String>,
    /// Our playlist, when one of them plays.
    pub playlist: Option<i64>,
    /// A playlist (ours or an online one), not search results, favourites
    /// or the history: the next video follows by itself (with autoplay).
    pub is_playlist: bool,
}

impl OnlineNow {
    /// One video.
    pub fn single(item: Item) -> Self {
        OnlineNow { items: Arc::new(vec![item]), index: 0, name: None, playlist: None, is_playlist: false }
    }

    pub fn item(&self) -> &Item {
        &self.items[self.index]
    }

    /// The same list at another position.
    pub fn at(&self, index: usize) -> Option<OnlineNow> {
        (index < self.items.len()).then(|| OnlineNow { index, ..self.clone() })
    }

    /// Whether the video is live, as yt-dlp said just now; what the list
    /// says may be old (a favourite from when it was live, 0.8.38).
    fn now_live(mut self, live: Option<bool>) -> OnlineNow {
        if let Some(live) = live.filter(|l| *l != self.item().live) {
            let index = self.index;
            Arc::make_mut(&mut self.items)[index].live = live;
        }
        self
    }

    /// The `online` part of the video status.
    fn status(&self) -> Value {
        let i = self.item();
        json!({
            "url": i.url,
            "channel": i.channel,
            "thumbnail": i.thumbnail,
            "live": i.live,
            "index": self.index,
            "count": self.items.len(),
            "list": self.name,
            "playlist": self.playlist,
            "is_playlist": self.is_playlist,
        })
    }
}

impl Player {
    /// Whether a playlist goes on to its next video by itself.
    pub fn online_autoplay(&self) -> bool {
        self.state.lock().unwrap().online_autoplay.unwrap_or(true)
    }

    pub fn online(&self) -> Option<Arc<Online>> {
        self.videos.as_ref().and_then(|v| v.online.clone())
    }

    /// Play the video at `now.index` of a list, from where it was left
    /// (`resume`) or from the start.
    pub async fn online_play(self: &Arc<Self>, now: OnlineNow, resume: bool, force: bool) -> Result<(), PlayerError> {
        let _op = self.op.lock().await;
        self.online_play_locked(now, resume, force).await
    }

    /// Like [`Player::online_play`], with `op` held.
    pub(super) async fn online_play_locked(
        self: &Arc<Self>,
        now: OnlineNow,
        resume: bool,
        force: bool,
    ) -> Result<(), PlayerError> {
        let videos =
            self.videos.clone().ok_or_else(|| PlayerError::BadRequest("online videos are not enabled".into()))?;
        let online =
            videos.online.clone().ok_or_else(|| PlayerError::BadRequest("online videos are not enabled".into()))?;
        if now.index >= now.items.len() {
            return Err(PlayerError::NoSuchItem);
        }
        let item = now.item().clone();
        let start = if resume && !item.live { online.store.resume(&item.url).ok().flatten().unwrap_or(0) } else { 0 };
        let starting = self.starting("online", json!(item.url), &item.title);
        if !self.on_screen() {
            starting.phase("tv");
            self.prepare_tv(force).await?;
        }
        // Another video: end it, and show black until this one has the display.
        if self.video_end(&videos).await {
            self.display_back().await;
        }
        // The radio ends (sound and picture come from mpv now).
        self.web_yield().await;
        self.radio_yield().await;
        if self.state.lock().unwrap().status == Status::Playing {
            self.halt(Status::Paused);
            self.save();
        }
        starting.phase("opening");
        let target = Target::Online(item.url.clone());
        if item.live {
            videos.streams.forget(&item.url);
        }
        let mut plan = videos.plan(&target).await;
        self.hand_over(&videos, &target, &mut plan).await;
        if let Some(l) = &self.lights {
            l.suspend(true);
        }
        let mpv = match videos.start_with(plan, target.clone(), start, self.mpv_volume()).await {
            Ok(m) => m,
            Err(e) => {
                self.display.acquire();
                self.after_video();
                self.power.playback_idle();
                self.emit_status();
                return Err(PlayerError::Video(format!("{}: {e}", item.title)));
            }
        };
        tracing::info!("online: \"{}\" ({})", item.title, short_url(&item.url));
        let now = now.now_live(mpv.live());
        let item = now.item().clone();
        let active = Active {
            video: Video::for_stream(&item.title, &item.url),
            mpv,
            target,
            next: Vec::new(),
            episodes: Arc::default(),
            stopping: Arc::default(),
            channel: None,
            previous_channel: None,
            recording: None,
            playlists: Arc::default(),
            online: Some(now),
            web: None,
        };
        active.label_mpv(self.guide_lang());
        *videos.active.lock().unwrap() = Some(active.clone());
        self.power.playback_started();
        self.online_played(&online, &item);
        tokio::spawn(self.clone().video_watch(videos, active, start, true));
        self.emit_status();
        Ok(())
    }

    /// Next or previous video of the list (called with `op` held).
    /// Previous well into a video, or on the first one, goes to its start.
    pub(super) async fn online_step_locked(self: &Arc<Self>, a: &Active, forward: bool) -> Result<(), PlayerError> {
        let Some(o) = &a.online else { return Ok(()) };
        if !forward && (o.index == 0 || a.mpv.state().position_ms.unwrap_or(0) > BACK_TO_START_MS) {
            return self.video_seek(a, 0).await;
        }
        let index = if forward { o.index + 1 } else { o.index - 1 };
        match o.at(index) {
            Some(n) => self.online_play_locked(n, true, true).await,
            None => Ok(()),
        }
    }

    /// A video started: first in the history.
    fn online_played(&self, online: &Online, item: &Item) {
        if let Err(e) = online.store.add_history(item) {
            tracing::warn!("online: history: {e}");
        }
        self.emit(json!({"type": "online", "what": "history"}));
    }

    /// Keep where a long video stopped; forget it when watched.
    pub(super) fn online_record(&self, online: &Online, item: &Item, fin: &crate::video::mpv::State) {
        if item.live || !fin.started {
            return;
        }
        let pos = fin.position_ms.unwrap_or(0);
        let duration = fin.duration_ms.or(item.duration_ms).unwrap_or(0);
        let watched = fin.end.as_deref() == Some("eof")
            || (duration > 0 && pos as f64 >= duration as f64 * super::video_ctl::WATCHED_FRACTION);
        let keep =
            !watched && duration >= crate::online::RESUME_MIN_DURATION_MS && pos >= super::video_ctl::MIN_RESUME_MS;
        if let Err(e) = online.store.set_resume(&item.url, keep.then_some(pos)) {
            tracing::warn!("online: resume position: {e}");
        }
        self.emit(json!({"type": "online", "what": "history"}));
    }

    /// After one mpv run of a playlist ended by itself (`eof`) or failed:
    /// the next video of the list, if there is one and autoplay is on.
    /// Returns the new run.
    pub(super) async fn online_next(
        self: &Arc<Self>,
        videos: &Arc<Videos>,
        a: &Active,
        fin: &crate::video::mpv::State,
        skips: &mut usize,
    ) -> Option<Active> {
        let o = a.online.as_ref()?;
        if !o.is_playlist || !self.online_autoplay() {
            return None;
        }
        let online = videos.online.clone()?;
        let next = o.at(o.index + 1)?;
        let ended = fin.started && fin.end.as_deref() == Some("eof");
        let failed = !fin.started && !fin.gave_up && fin.end.as_deref() != Some("quit");
        // YouTube's bot check fails every next video alike, and each try
        // makes it stricter: stop at the first (0.8.17).
        let bot_check = fin.ytdl_error.as_deref().is_some_and(crate::online::is_bot_check);
        if !(ended || (failed && !bot_check && *skips < MAX_SKIPS)) {
            return None;
        }
        if failed {
            *skips += 1;
            let msg = fin.not_played();
            tracing::warn!("online: {}: {msg}; next video", short_url(&o.item().url));
            self.emit(json!({"type": "error", "code": "video_error", "message": format!("{}: {msg}", a.video.title)}));
        } else {
            *skips = 0;
        }
        self.online_record(&online, o.item(), fin);
        let item = next.item().clone();
        let start = if item.live { 0 } else { online.store.resume(&item.url).ok().flatten().unwrap_or(0) };
        let target = Target::Online(item.url.clone());
        if item.live {
            videos.streams.forget(&item.url);
        }
        let m = self.start_following(videos, &target, start).await.ok()?;
        let next = next.now_live(m.live());
        let item = next.item().clone();
        let run = Active {
            video: Video::for_stream(&item.title, &item.url),
            mpv: m,
            target,
            online: Some(next),
            ..a.clone()
        };
        let current = {
            let mut cur = videos.active.lock().unwrap();
            let current = cur.as_ref().is_some_and(|c| Arc::ptr_eq(&c.mpv, &a.mpv));
            if current {
                run.label_mpv(self.guide_lang());
                *cur = Some(run.clone());
            }
            current
        };
        if !current {
            // Something else was started meanwhile.
            run.mpv.quit().await;
            return None;
        }
        tracing::info!("online: next \"{}\" ({})", item.title, short_url(&item.url));
        self.online_played(&online, &item);
        self.emit_status();
        Some(run)
    }

    /// The `online` part of the video status.
    pub(super) fn online_status(a: &Active) -> Option<Value> {
        a.online.as_ref().map(OnlineNow::status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(n: u32) -> Item {
        Item { url: format!("https://example.org/v/{n}"), title: format!("Video {n}"), ..Default::default() }
    }

    /// Only playlists follow on by themselves (0.8.18): a single video and
    /// a list of search results are not playlists; the flag stays with the
    /// list as it is stepped through, and the status says it.
    #[test]
    fn playlists_and_other_lists() {
        assert!(!OnlineNow::single(item(1)).is_playlist);
        let list = OnlineNow {
            items: Arc::new(vec![item(1), item(2)]),
            index: 0,
            name: Some("Mine".into()),
            playlist: Some(3),
            is_playlist: true,
        };
        let second = list.at(1).unwrap();
        assert!(second.is_playlist);
        assert_eq!(second.status()["is_playlist"], true);
        assert_eq!(second.status()["index"], 1);
        assert!(list.at(2).is_none());
        // What yt-dlp says now counts, for this video only.
        let live = list.clone().now_live(Some(true));
        assert!(live.item().live && !live.items[1].live && !list.item().live);
        assert!(live.clone().now_live(None).item().live && !live.now_live(Some(false)).item().live);
        // A state from before 0.8.18 has no setting: autoplay on.
        let mut old = serde_json::to_value(PState::default()).unwrap();
        old.as_object_mut().unwrap().remove("online_autoplay");
        let st: PState = serde_json::from_value(old).unwrap();
        assert_eq!(st.online_autoplay, None);
    }
}
