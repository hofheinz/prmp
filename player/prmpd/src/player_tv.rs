//! Live TV in the player: a channel plays in mpv like a video (display,
//! audio device, power and lights are handed over the same way); next and
//! previous, CH+/CH−, the arrow keys and the number keys switch channels.

use super::*;
use crate::screen_guide::Lang;
use crate::tv::Channel;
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
    /// The channel watched before the one playing (0.8.33); while none
    /// plays, as `Last`.
    Previous,
}

/// No picture this long after switching: tell the user.
const NO_SIGNAL: Duration = Duration::from_secs(10);

/// Digits typed on the remote switch after this pause.
pub const NUMBER_PAUSE: Duration = Duration::from_millis(1500);

/// Continued this many seconds or more behind live (after a pause), a
/// channel says so on the TV, and choosing it again starts it from live.
/// Less is about the delay of a web stream (HLS) anyway.
pub const BEHIND_LIVE: f64 = 30.0;

impl Player {
    pub(super) fn channels(&self) -> Result<&Arc<crate::tv::Channels>, PlayerError> {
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
        let playing = self.active_video().and_then(|a| a.channel.map(|c| c.id));
        let current = playing.or_else(|| ch.last());
        let found = match pick {
            Pick::Id(id) => ch.get(id).map_err(err)?,
            Pick::Number(n) => ch.by_number(n).map_err(err)?,
            Pick::Step(d) => ch.step(current, d).map_err(err)?,
            Pick::Previous if playing.is_some() => {
                let c = ch.previous().map(|id| ch.get(id)).transpose().map_err(err)?.flatten();
                return c.ok_or_else(|| PlayerError::BadRequest("no channel was watched before this one".into()));
            }
            Pick::Last | Pick::Previous => match current.map(|id| ch.get(id)).transpose().map_err(err)?.flatten() {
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
        // The channel playing, chosen again: live (0.7.19). Nothing to do
        // if it plays live already; paused, or continued behind live (Play
        // after Pause), it starts again from live.
        if let Some(a) = self.active_video()
            && a.channel.as_ref().is_some_and(|c| c.id == channel.id)
            && !a.mpv.has_exited()
        {
            let paused = a.mpv.paused_now().await.map_err(|e| PlayerError::Video(e.to_string()))?;
            if !paused && a.mpv.time_paused().as_secs_f64() < BEHIND_LIVE {
                return Ok(());
            }
            tracing::info!("TV: \"{}\" chosen again: from live", channel.name);
        }
        self.tv_open_locked(channel, force, None, matches!(pick, Pick::Step(_))).await
    }

    /// Start `channel` (anew, if it already plays), with `op` held. `note`:
    /// a last line for the banner (why it started again); `stepped`: chosen
    /// by channel up or down.
    pub(super) async fn tv_open_locked(
        self: &Arc<Self>,
        channel: Channel,
        force: bool,
        note: Option<&'static str>,
        stepped: bool,
    ) -> Result<(), PlayerError> {
        let videos = self.videos.clone().ok_or(PlayerError::NoSuchItem)?;
        let begun = std::time::Instant::now();
        let starting = self.starting("channel", json!(channel.id), &channel.name);
        if !self.on_screen() {
            starting.phase("tv");
            self.prepare_tv(force).await?;
        }
        // Another video or channel: end it, and show black until the next
        // one has the display.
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
        let target = crate::video::Target::Stream(channel.url.clone());
        let mut plan = videos.plan(&target).await;
        self.hand_over(&videos, &target, &mut plan).await;
        if let Some(l) = &self.lights {
            l.suspend(true);
        }
        let mpv = match videos.start_with(plan, target.clone(), 0, self.mpv_volume()).await {
            Ok(m) => m,
            Err(e) => {
                self.display.acquire();
                self.after_video();
                self.power.playback_idle();
                self.emit_status();
                return Err(PlayerError::Video(format!("{}: {e}", channel.name)));
            }
        };
        if let Some(ch) = &videos.channels {
            ch.switched(channel.id, stepped);
        }
        tracing::info!("TV: channel {} \"{}\"", channel.number, channel.name);
        let previous = videos.channels.as_ref().and_then(|ch| ch.get(ch.previous()?).ok().flatten());
        let active = Active {
            video: Video::for_stream(&channel.name, &channel.url),
            mpv,
            target,
            next: Vec::new(),
            episodes: Arc::default(),
            stopping: Arc::default(),
            channel: Some(channel),
            previous_channel: previous,
            recording: None,
            playlists: Arc::default(),
            online: None,
            web: None,
        };
        active.label_mpv(self.guide_lang());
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
        // On the TV: the channel and what runs on it, once the picture is up.
        if let Some(ch) = videos.channels.clone() {
            let (mpv, c, lang) = (active.mpv.clone(), active.channel.clone().unwrap(), self.guide_lang());
            tokio::spawn(async move {
                let mut changes = mpv.changes();
                let _ = tokio::time::timeout(Duration::from_secs(10), async {
                    while !mpv.state().started && changes.changed().await.is_ok() {}
                })
                .await;
                // How long the switch took (0.8.22): the source's share
                // (the tuner, the stream) is most of it.
                if mpv.state().started {
                    tracing::info!("TV: \"{}\" on screen after {:.1} s", c.name, begun.elapsed().as_secs_f64());
                }
                tv_banner(&ch, &mpv, &c, lang, note).await;
            });
        }
        tokio::spawn(self.clone().video_watch(videos, active, 0, true));
        self.emit_status();
        Ok(())
    }

    /// Play recording `id`, from where it was left (`resume`) or from the
    /// start. One still being recorded plays as far as written.
    pub async fn recording_play(self: &Arc<Self>, id: i64, resume: bool, force: bool) -> Result<(), PlayerError> {
        let videos = self.videos.clone().ok_or(PlayerError::NoSuchItem)?;
        let rec = videos.recorder.clone().ok_or_else(|| PlayerError::BadRequest("recording is off".into()))?;
        let _op = self.op.lock().await;
        let r = rec.get(id).map_err(|e| PlayerError::Video(e.to_string()))?.ok_or(PlayerError::NoSuchItem)?;
        let path = rec.path(&r).filter(|p| p.is_file()).ok_or(PlayerError::NoSuchItem)?;
        let start = if resume { r.resume_ms.unwrap_or(0).max(0) as u64 } else { 0 };
        let starting = self.starting("recording", json!(id), &r.title);
        if !self.on_screen() {
            starting.phase("tv");
            self.prepare_tv(force).await?;
        }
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
        let target = crate::video::Target::File(path.clone());
        let mut plan = videos.plan(&target).await;
        self.hand_over(&videos, &target, &mut plan).await;
        if let Some(l) = &self.lights {
            l.suspend(true);
        }
        let title = format!("{} – {}", r.channel, r.title);
        let mpv = match videos.start_with(plan, target.clone(), start, self.mpv_volume()).await {
            Ok(m) => m,
            Err(e) => {
                self.display.acquire();
                self.after_video();
                self.power.playback_idle();
                self.emit_status();
                return Err(PlayerError::Video(format!("{title}: {e}")));
            }
        };
        tracing::info!("playing the recording \"{title}\"");
        let active = Active {
            video: Video::for_stream(&title, &path.to_string_lossy()),
            mpv,
            target,
            next: Vec::new(),
            episodes: Arc::default(),
            stopping: Arc::default(),
            channel: None,
            previous_channel: None,
            recording: Some(id),
            playlists: Arc::default(),
            online: None,
            web: None,
        };
        active.label_mpv(self.guide_lang());
        *videos.active.lock().unwrap() = Some(active.clone());
        self.power.playback_started();
        tokio::spawn(self.clone().video_watch(videos, active, start, true));
        self.emit_status();
        Ok(())
    }

    /// The channel playing and what runs on it, on the TV again (the
    /// remote's info key).
    pub(super) async fn tv_banner_again(&self) -> bool {
        let Some(a) = self.active_video() else { return false };
        let (Some(c), Ok(ch)) = (a.channel.as_ref(), self.channels()) else { return false };
        tv_banner(ch, &a.mpv, c, self.guide_lang(), None).await;
        true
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

/// Show the channel and its programme on the TV for a few seconds, as a
/// card (0.7.22). `note`: a last line (why the channel started again).
async fn tv_banner(
    ch: &crate::tv::Channels,
    mpv: &crate::video::mpv::Mpv,
    c: &Channel,
    lang: Lang,
    note: Option<&str>,
) {
    let at = crate::tv_guide::now();
    let upcoming = ch.guide.get().upcoming(c.id, at, 2);
    let card = banner_card(c, &upcoming, at, lang, note, &crate::screen_guide::local_hm);
    mpv.show_card(&card, 5000).await;
}

/// The channel's card: its number, its name, what runs (with a bar from
/// its start to its end and the minutes left) and what comes next.
fn banner_card(
    c: &Channel,
    upcoming: &[crate::tv_guide::Programme],
    at: i64,
    lang: Lang,
    note: Option<&str>,
    hm: &dyn Fn(i64) -> String,
) -> crate::video::card::Card {
    use crate::video::card::{Card, Progress};
    let w = lang.words();
    let now = upcoming.iter().find(|p| p.start <= at);
    let next = upcoming.iter().find(|p| p.start > at);
    let mut card = Card {
        badge: (c.number > 0).then(|| c.number.to_string()),
        title: c.name.clone(),
        note: note.map(str::to_string),
        ..Default::default()
    };
    if let Some(p) = now {
        let left = ((p.stop - at).max(0) + 59) / 60;
        card.detail = Some(format!("{}  ·  {left} {}", p.title, lang.min_left()));
        let len = (p.stop - p.start).max(1);
        card.progress =
            Some(Progress { done: (at - p.start) as f64 / len as f64, left: hm(p.start), right: hm(p.stop) });
    }
    if let Some(p) = next {
        card.more = Some(format!("{}  {}  {}", w.next, hm(p.start), p.title));
    }
    card
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tv_guide::Programme;

    fn prog(start: i64, stop: i64, title: &str) -> Programme {
        serde_json::from_value(serde_json::json!({"start": start, "stop": stop, "title": title})).unwrap()
    }

    #[test]
    fn banner() {
        let c = Channel {
            id: 3,
            number: 12,
            name: "SRF 1".into(),
            url: "rtsp://x".into(),
            logo: None,
            group: None,
            epg_id: None,
            hidden: false,
        };
        let hm = |t: i64| format!("{:02}:{:02}", t / 3600, t / 60 % 60);
        let list = [prog(72_000, 75_600, "Film"), prog(75_600, 77_400, "News")];
        let card = banner_card(&c, &list, 72_900, Lang::En, Some("Live (paused too long)"), &hm);
        assert_eq!(card.badge.as_deref(), Some("12"));
        assert_eq!(card.title, "SRF 1");
        assert_eq!(card.detail.as_deref(), Some("Film  ·  45 min left"));
        let p = card.progress.unwrap();
        assert!((p.done - 0.25).abs() < 1e-9 && p.left == "20:00" && p.right == "21:00");
        assert_eq!(card.more.as_deref(), Some("Next  21:00  News"));
        assert_eq!(card.note.as_deref(), Some("Live (paused too long)"));
        // No guide: the channel alone.
        let bare = banner_card(&c, &[], 72_900, Lang::De, None, &hm);
        assert!(bare.detail.is_none() && bare.progress.is_none() && bare.more.is_none());
    }
}
