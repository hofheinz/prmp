//! Live TV in the player: a channel plays in mpv like a video (display,
//! audio device, power and lights are handed over the same way); next and
//! previous, CH+/CH−, the arrow keys and the number keys switch channels.

use super::*;
use crate::screen_guide::Lang;
use crate::tv::Channel;
use crate::video::{Active, Video};
use std::pin::Pin;
use std::sync::atomic::Ordering;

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

/// The channel's banner waits this long for the picture, then it shows on
/// the black screen (0.8.35; before, it came after 10 s).
const BANNER_AFTER: Duration = Duration::from_millis(1500);
/// No picture this long after switching: tell the user.
const NO_SIGNAL: Duration = Duration::from_secs(10);
/// No picture this long after switching: open the channel again. ffmpeg
/// gives up on an RTSP stream that sends nothing after 10 s by itself.
const NO_START: Duration = Duration::from_secs(15);
/// Standing still this long though not paused: open the channel again.
const STILL: Duration = Duration::from_secs(8);
/// Before each time a channel is opened again by itself, wait this many
/// seconds; after the last one it is left alone.
const AGAIN_S: [u64; 5] = [0, 2, 5, 15, 30];
/// Played this long, a channel counts as working: all tries are there
/// again.
const WORKS: Duration = Duration::from_secs(60);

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

    /// Play a TV channel. Steps up or down that come while another channel
    /// is still being switched to are gone in one (0.8.43).
    pub async fn tv_play(self: &Arc<Self>, pick: Pick, force: bool) -> Result<(), PlayerError> {
        if let Pick::Step(d) = pick {
            self.tv_steps.fetch_add(d, Ordering::SeqCst);
        }
        let _op = self.op.lock().await;
        let pick = match pick {
            Pick::Step(_) => match self.tv_steps.swap(0, Ordering::SeqCst) {
                0 => return Ok(()), // gone with the one before, or back again
                n => Pick::Step(n),
            },
            p => p,
        };
        self.tv_play_locked(pick, force).await
    }

    /// Channel up (1) or down (-1), from the one on or about to start;
    /// without one, the channel watched last.
    pub(super) async fn tv_step(self: &Arc<Self>, step: i32) -> Result<(), PlayerError> {
        let on = self.tv_starting() || self.active_video().is_some_and(|a| a.channel.is_some());
        self.tv_play(if on { Pick::Step(step) } else { Pick::Last }, true).await
    }

    /// A channel is about to start.
    pub(super) fn tv_starting(&self) -> bool {
        self.starting.lock().unwrap().as_ref().is_some_and(|s| s["kind"] == "channel")
    }

    /// Whether live TV needs the box its channels come from: one of them
    /// plays or is about to.
    fn tv_uses_box(&self) -> bool {
        self.channels().is_ok_and(|ch| ch.tuner.wanted())
            || self.active_video().and_then(|a| a.channel).is_some_and(|c| crate::dvb_guide::from_box(&c.url))
    }

    /// What keeps the guide from reading the cable signal.
    pub fn guide_busy(self: &Arc<Self>) -> crate::dvb_guide::Busy {
        let p = self.clone();
        let rec = self.videos.as_ref().and_then(|v| v.recorder.clone());
        crate::dvb_guide::busy(rec, move || p.tv_uses_box())
    }

    /// Like [`Player::tv_play`], with `op` held.
    pub(super) async fn tv_play_locked(self: &Arc<Self>, pick: Pick, force: bool) -> Result<(), PlayerError> {
        self.tv_tries.store(0, Ordering::SeqCst);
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
        // The guide leaves the box, while the channel before ends.
        let tuner = videos.channels.as_ref().map(|c| c.tuner.clone()).unwrap_or_default();
        let _opening = tuner.opening(&channel.url);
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
        if tuner.wanted() {
            tuner.left().await;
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
        // On the TV: the channel and what runs on it.
        tokio::spawn(self.clone().tv_banner_at_start(active.clone(), note, begun));
        tokio::spawn(self.clone().tv_keep_going(active.clone(), begun));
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

    /// The banner of a channel just opened: with the picture, or on the
    /// black screen if that takes a while.
    async fn tv_banner_at_start(self: Arc<Self>, a: Active, note: Option<&'static str>, begun: Instant) {
        let Some(ch) = self.videos.as_ref().and_then(|v| v.channels.clone()) else { return };
        let Some(c) = a.channel.as_ref() else { return };
        let lang = self.guide_lang();
        // Until the picture comes, or the channel is opened again.
        const LONG_MS: u64 = 60_000;
        let mut started = a.mpv.wait_for(BANNER_AFTER, |s| s.started).await;
        for (note, wait) in [(note, NO_SIGNAL - BANNER_AFTER), (Some(lang.words().no_signal), Duration::from_secs(60))]
        {
            if started || a.mpv.has_exited() {
                break;
            }
            tv_banner(&ch, &a.mpv, c, lang, note, LONG_MS).await;
            started = a.mpv.wait_for(wait, |s| s.started).await;
        }
        if started {
            // How long the switch took (0.8.22): the source's share (the
            // tuner, the stream) is most of it.
            tracing::info!("TV: \"{}\" on screen after {:.1} s", c.name, begun.elapsed().as_secs_f64());
            tv_banner(&ch, &a.mpv, c, lang, note, BANNER_MS).await;
        }
    }

    /// Whether `a` is what plays (or is to play), and nobody ended it.
    fn still_current(&self, a: &Active) -> bool {
        !a.stopping.load(Ordering::SeqCst) && self.active_video().is_some_and(|x| Arc::ptr_eq(&x.mpv, &a.mpv))
    }

    /// Watch a channel while it plays: one that does not start (nothing
    /// reaches the player, no free tuner) or stands still (the source
    /// stopped, an output is stuck) is opened again, which is what helps
    /// when done by hand (0.8.35). mpv itself waits for ever. One whose mpv
    /// ends by itself: [`Player::video_watch`].
    async fn tv_keep_going(self: Arc<Self>, a: Active, begun: Instant) {
        let Some(c) = a.channel.as_ref() else { return };
        let name = &c.name;
        let mut still = Still::default();
        let (mut told, mut started) = (false, None);
        // Keys that had come when it began to stand still.
        let mut keys = 0;
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            if a.mpv.has_exited() || !self.still_current(&a) {
                return;
            }
            let st = a.mpv.state();
            if !st.started {
                if !told && begun.elapsed() >= NO_SIGNAL {
                    told = true;
                    tracing::warn!("TV: no picture from \"{name}\"");
                    self.emit(json!({"type": "error", "code": "tv_no_signal", "channel": name, "message": format!("{name}: no signal")}));
                }
                if begun.elapsed() < NO_START {
                    continue;
                }
            } else {
                if started.get_or_insert_with(Instant::now).elapsed() >= WORKS && !still.any() {
                    self.tv_tries.store(0, Ordering::SeqCst);
                }
                let seen = self.keys_seen.load(Ordering::Relaxed);
                if !still.any() {
                    keys = seen;
                }
                if still.check(st.position_ms, st.mpv_paused || st.hold, Instant::now()) < STILL {
                    continue;
                }
                let why = a.mpv.standstill().await;
                let guide = self.channels().is_ok_and(|ch| ch.tuner.read_now());
                let guide = if guide { "; the TV guide is reading the cable signal" } else { "" };
                // Whether a remote control gets through (0.8.43).
                let keys = match seen - keys {
                    0 => String::new(),
                    1 => "; 1 key from a remote control meanwhile".into(),
                    n => format!("; {n} keys from a remote control meanwhile"),
                };
                tracing::warn!("TV: \"{name}\" stands still for {} s: {why}{guide}{keys}", STILL.as_secs());
            }
            self.tv_again(&a).await;
            return;
        }
    }

    /// Open the channel `a` again, after a wait that grows with each try.
    /// False: not done (someone chose or stopped something meanwhile, the
    /// TV is off, or it was tried often enough).
    ///
    /// Boxed: opening a channel starts what calls this.
    pub(super) fn tv_again<'a>(self: &'a Arc<Self>, a: &'a Active) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>> {
        Box::pin(async move {
            let Some(c) = a.channel.clone() else { return false };
            let n = self.tv_tries.fetch_add(1, Ordering::SeqCst);
            let Some(&wait) = AGAIN_S.get(n) else {
                tracing::warn!("TV: \"{}\": opened again {} times, now left alone", c.name, AGAIN_S.len());
                return false;
            };
            tokio::time::sleep(Duration::from_secs(wait)).await;
            let _op = self.op.lock().await;
            if !self.still_current(a) || self.power.tv_off() {
                return false;
            }
            tracing::info!("TV: opening \"{}\" again ({} of {})", c.name, n + 1, AGAIN_S.len());
            let note = a.mpv.state().started.then(|| self.guide_lang().words().after_standstill);
            match self.tv_open_locked(c, false, note, false).await {
                Ok(()) => true,
                // Ended with the attempt, which said so.
                Err(e) => {
                    tracing::warn!("TV: {e}");
                    true
                }
            }
        })
    }

    /// The channel playing and what runs on it, on the TV again (the
    /// remote's info key).
    pub(super) async fn tv_banner_again(&self) -> bool {
        let Some(a) = self.active_video() else { return false };
        let (Some(c), Ok(ch)) = (a.channel.as_ref(), self.channels()) else { return false };
        tv_banner(ch, &a.mpv, c, self.guide_lang(), None, BANNER_MS).await;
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
    ms: u64,
) {
    let at = crate::tv_guide::now();
    let upcoming = ch.guide.get().upcoming(c.id, at, 2);
    let card = banner_card(c, &upcoming, at, lang, note, &crate::screen_guide::local_hm);
    mpv.show_card(&card, ms).await;
}

/// How long the banner stays over a picture.
const BANNER_MS: u64 = 5000;

/// How long playback has stood still, from the positions seen.
#[derive(Debug, Default)]
struct Still {
    at: Option<u64>,
    since: Option<Instant>,
}

impl Still {
    /// The position now: how long it has been the same. Paused does not
    /// count.
    fn check(&mut self, position: Option<u64>, paused: bool, now: Instant) -> Duration {
        if paused || position != self.at {
            (self.at, self.since) = (position, None);
            return Duration::ZERO;
        }
        now.saturating_duration_since(*self.since.get_or_insert(now))
    }

    fn any(&self) -> bool {
        self.since.is_some()
    }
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
    fn standing_still() {
        let t = Instant::now();
        let s = |n: u64| Duration::from_secs(n);
        let mut st = Still::default();
        assert_eq!(st.check(Some(1000), false, t), s(0));
        assert_eq!(st.check(Some(2000), false, t + s(1)), s(0), "it goes on");
        assert_eq!(st.check(Some(2000), false, t + s(2)), s(0));
        assert_eq!(st.check(Some(2000), false, t + s(9)), s(7));
        assert!(st.any());
        // Paused, however long: not a standstill; after it, counted anew.
        assert_eq!(st.check(Some(2000), true, t + s(600)), s(0));
        assert_eq!(st.check(Some(2000), false, t + s(601)), s(0));
        assert_eq!(st.check(Some(2000), false, t + s(604)), s(3));
        assert_eq!(st.check(Some(500), false, t + s(605)), s(0), "also backwards (new timestamps)");
        assert!(!st.any());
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
