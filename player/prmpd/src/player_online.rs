//! Online videos in the player (DESIGN.md §8.12): a video from the web plays in
//! mpv like a film (display, audio device, power and lights are handed over the
//! same way). A list of them (a playlist of ours, an online playlist, search
//! results) can be stepped through with next and previous; a playlist also
//! plays one video after the other, unless autoplay is off.

use super::start_ctl::{Starting, Wish};
use super::*;
use crate::net::short_url;
use crate::online::{Item, Online};
use crate::video::mpv::MpvError;
use crate::video::picture::Plan;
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

    /// The same list `by` videos on (or back), at most to its end.
    fn moved(&self, by: i32) -> OnlineNow {
        let index = (self.index as i64 + i64::from(by)).clamp(0, self.items.len() as i64 - 1);
        OnlineNow { index: index as usize, ..self.clone() }
    }

    /// Whether the video is live, as yt-dlp said just now; what the list
    /// says may be old (a favourite from when it was live).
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

/// Steps through a list while one of its videos is looked up, counted by
/// [`Player::online_step_on`] until this is dropped.
struct Steps<'a>(&'a tokio::sync::watch::Sender<Option<i32>>);

impl<'a> Steps<'a> {
    fn on(count: &'a tokio::sync::watch::Sender<Option<i32>>, now: &OnlineNow) -> Self {
        count.send_replace((now.items.len() > 1).then_some(0));
        Steps(count)
    }

    /// The steps since the last time.
    fn take(&self) -> i32 {
        let mut n = 0;
        self.0.send_modify(|s| n = s.as_mut().map(std::mem::take).unwrap_or(0));
        n
    }
}

impl Drop for Steps<'_> {
    fn drop(&mut self) {
        self.0.send_replace(None);
    }
}

impl Player {
    /// Whether a playlist goes on to its next video by itself.
    pub fn online_autoplay(&self) -> bool {
        self.state.lock().unwrap().online_autoplay.unwrap_or(true)
    }

    pub fn online(&self) -> Result<Arc<Online>, Off> {
        self.videos.as_ref().and_then(|v| v.online.clone()).ok_or(Off(Part::Online))
    }

    /// Play the video at `now.index` of a list, from where it was left
    /// (`resume`) or from the start. Asked for again while it is being
    /// started: nothing to do.
    pub async fn online_play(self: &Arc<Self>, now: OnlineNow, resume: bool, force: bool) -> Result<(), PlayerError> {
        if now.items.get(now.index).is_some_and(|i| self.online_starting(&i.url)) {
            return Ok(());
        }
        let Some(_op) = self.turn(self.wish()).await else { return Ok(()) };
        self.online_play_locked(now, resume, force).await
    }

    /// The video at `url` is being started and does not play yet.
    fn online_starting(&self, url: &str) -> bool {
        if let Some(s) = self.starting.lock().unwrap().as_ref() {
            return s["kind"] == "online" && s["id"] == url;
        }
        self.active_video().is_some_and(|a| {
            a.online.as_ref().is_some_and(|o| o.item().url == url) && !a.mpv.state().started && !a.mpv.has_exited()
        })
    }

    /// "Next" (1) or "previous" (-1) while a video of a list is looked up:
    /// the look-up goes on with the video that far from it. False: none is.
    pub(super) fn online_step_on(&self, by: i32) -> bool {
        self.online_steps.send_if_modified(|s| s.as_mut().map(|n| *n += by).is_some())
    }

    /// `now` looked up and planned; `steps` meanwhile lead to another video
    /// of its list. `None`: a newer wish came.
    async fn online_plan(
        &self,
        videos: &Videos,
        starting: &mut Starting<'_>,
        steps: Steps<'_>,
        mut wish: Wish,
        mut now: OnlineNow,
    ) -> Option<(OnlineNow, Plan)> {
        let mut asked = steps.0.subscribe();
        loop {
            self.start_on_black().await;
            let item = now.item();
            if item.live {
                videos.streams.forget(&item.url);
            }
            let target = Target::Online(item.url.clone());
            let plan = videos.plan(&target);
            tokio::pin!(plan);
            // Where the steps lead: at the end of the list, nowhere else.
            let next = loop {
                tokio::select! {
                    biased;
                    () = wish.passes() => return None,
                    _ = asked.wait_for(|s| s.is_some_and(|n| n != 0)) => {}
                    plan = &mut plan => return Some((now, plan)),
                }
                let next = now.moved(steps.take());
                if next.index != now.index {
                    break next;
                }
            };
            now = next;
            starting.instead(json!(now.item().url), &now.item().title);
        }
    }

    /// Like [`Player::online_play`], with `op` held.
    pub(super) async fn online_play_locked(
        self: &Arc<Self>,
        now: OnlineNow,
        resume: bool,
        force: bool,
    ) -> Result<(), PlayerError> {
        let online = self.online()?;
        let videos = self.videos.clone().ok_or(Off(Part::Online))?;
        if now.index >= now.items.len() {
            return Err(PlayerError::NoSuchItem);
        }
        let mut starting = self.starting("online", json!(now.item().url), &now.item().title);
        let (steps, wish) = (Steps::on(&self.online_steps, &now), self.last_wish());
        if !self.take_over(&starting, force).await? {
            return Ok(());
        }
        let Some((now, plan)) = self.online_plan(&videos, &mut starting, steps, wish, now).await else {
            self.give_up(&starting);
            return Ok(());
        };
        let item = now.item().clone();
        let start = if resume && !item.live { online.store.resume(&item.url).ok().flatten().unwrap_or(0) } else { 0 };
        let target = Target::Online(item.url.clone());
        let (mpv, target) = self.play_in_mpv(&videos, target, start, plan, &item.title).await?;
        tracing::info!("online: \"{}\" ({})", item.title, short_url(&item.url));
        let now = now.now_live(mpv.live());
        let item = now.item().clone();
        let active =
            Active { online: Some(now), ..Active::new(Video::for_stream(&item.title, &item.url), mpv, target) };
        self.now_in_mpv(videos, active, start, true);
        self.online_played(&online, &item);
        Ok(())
    }

    /// Next or previous video of the list (called with `op` held).
    /// Previous well into a video, or on the first one, goes to its start.
    pub(super) async fn online_step_locked(self: &Arc<Self>, a: &Active, forward: bool) -> Result<(), PlayerError> {
        let Some(o) = &a.online else { return Ok(()) };
        // The next one is being prepared already: on from that.
        let coming = {
            let starting = self.starting.lock().unwrap();
            let is = |i: &Item| starting.as_ref().is_some_and(|s| s["kind"] == "online" && s["id"] == i.url);
            o.items[o.index + 1..].iter().position(is).map(|n| o.index + 1 + n)
        };
        let from = coming.unwrap_or(o.index);
        let far = coming.is_none() && a.mpv.state().position_ms.unwrap_or(0) > BACK_TO_START_MS;
        if !forward && (from == 0 || far) {
            return self.video_seek(a, 0).await;
        }
        let index = if forward { from + 1 } else { from - 1 };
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
        let keep = !fin.watched(item.duration_ms)
            && duration >= crate::online::RESUME_MIN_DURATION_MS
            && pos >= super::video_ctl::MIN_RESUME_MS;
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
        let mut next = o.at(o.index + 1)?;
        let ended = fin.started && fin.end.as_deref() == Some("eof");
        let failed = !fin.started && !fin.gave_up && fin.end.as_deref() != Some("quit");
        // YouTube's bot check fails every next video alike, and each try
        // makes it stricter: stop at the first.
        let all_fail = fin.ytdl_error.as_ref().is_some_and(OnlineError::for_all);
        if !(ended || (failed && !all_fail && *skips < MAX_SKIPS)) {
            return None;
        }
        if failed {
            *skips += 1;
            let msg = fin.not_played();
            tracing::warn!("online: {}: {msg}; next video", short_url(&o.item().url));
            match super::video_ctl::online_why(a, fin) {
                Some(e) => self.online_error(&a.video.title, &e),
                None => self.video_error(&a.video.title, &msg),
            }
        } else {
            *skips = 0;
        }
        self.online_record(&online, o.item(), fin);
        loop {
            let item = next.item().clone();
            let start = if item.live { 0 } else { online.store.resume(&item.url).ok().flatten().unwrap_or(0) };
            if item.live {
                videos.streams.forget(&item.url);
            }
            let run = |a: Active| {
                let now = next.clone().now_live(a.mpv.live());
                let item = now.item();
                Active { video: Video::for_stream(&item.title, &item.url), online: Some(now), ..a }
            };
            let starting = self.starting_next("online", json!(item.url), &item.title);
            match self.follow_on(videos, a, &starting, Target::Online(item.url.clone()), start, run).await? {
                Ok(run) => {
                    tracing::info!("online: next \"{}\" ({})", item.title, short_url(&item.url));
                    self.online_played(&online, run.online.as_ref().map_or(&item, |o| o.item()));
                    return Some(run);
                }
                Err(MpvError::Refused(e)) => {
                    self.online_error(&item.title, &e);
                    return None;
                }
                Err(e) => {
                    self.video_error(&item.title, &e.to_string());
                    *skips += 1;
                    if *skips > MAX_SKIPS {
                        return None;
                    }
                    next = next.at(next.index + 1)?;
                }
            }
        }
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

    /// Only playlists follow on by themselves: a single video and a list of
    /// search results are not playlists; the flag stays with the list as it
    /// is stepped through, and the status says it.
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
        // Several steps in one, at most to the end of the list.
        assert_eq!(
            [list.moved(1).index, list.moved(5).index, second.moved(-5).index, second.moved(0).index],
            [1, 1, 0, 1]
        );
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
