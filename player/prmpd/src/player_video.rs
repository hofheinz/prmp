//! Video playback in the player: the hand-over between the music engine
//! and mpv (display, audio device, power) and the routing of the transport
//! commands while a video plays.

use super::remote_ctl::no_video;
use super::*;
use crate::video::library::StoppedAt;
use crate::video::mpv::{MpvError, mpv_volume};
use crate::video::{Active, Videos};
use std::sync::atomic::Ordering;

/// Resume positions closer than this to the start are not kept.
pub(super) const MIN_RESUME_MS: u64 = 30_000;
/// How long mpv may take to start playing before we give up.
const START_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);
const SEEK_STEP_MS: i64 = 10_000;

/// Chapter keys within this pause count as one jump.
const CHAPTER_PAUSE: std::time::Duration = std::time::Duration::from_millis(350);

/// Back from further into a chapter than this: to its start (as mpv does).
const CHAPTER_BACK_MS: u64 = 5_000;

/// What is known of why an online video did not play, besides mpv's own
/// words: what yt-dlp said, or that the site refused a video whose own
/// address this is (a broadcaster's, [`crate::reach`]).
pub(super) fn online_why(a: &Active, fin: &crate::video::mpv::State) -> Option<OnlineError> {
    let refused = || {
        let url = &a.online.as_ref()?.item().url;
        (fin.forbidden() && crate::online::is_media(url)).then_some(OnlineError::NotHere)
    };
    fin.ytdl_error.clone().or_else(refused)
}

/// What to change of the video on the TV.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VideoChange {
    audio: Option<TrackPick>,
    sub: Option<TrackPick>,
    /// From 0, as mpv counts them.
    chapter: Option<i64>,
    /// A title of a disc.
    title: Option<i64>,
    /// `false`: picture off, sound only; `true`: picture on again.
    picture: Option<bool>,
    /// Picture settings: a value (see [`crate::video::view`]) or "cycle".
    deinterlace: Option<String>,
    aspect: Option<String>,
    zoom: Option<String>,
    quality: Option<String>,
    /// Sound later (positive) or earlier than the picture.
    audio_delay_ms: Option<i64>,
    /// mpv's statistics on the TV.
    statistics: Option<bool>,
}

/// An audio or subtitle track: its number, none, or mpv's own choice.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(untagged, expecting = "expected a track's number, \"off\" or \"auto\"")]
enum TrackPick {
    Id(std::num::NonZeroU32),
    Word(TrackWord),
}

#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum TrackWord {
    Off,
    Auto,
}

impl TrackPick {
    /// As mpv's `aid` and `sid` take it.
    fn property(self) -> Value {
        match self {
            TrackPick::Id(n) => json!(n),
            TrackPick::Word(TrackWord::Off) => json!("no"),
            TrackPick::Word(TrackWord::Auto) => json!("auto"),
        }
    }

    fn id(self) -> Option<i64> {
        match self {
            TrackPick::Id(n) => Some(n.get().into()),
            TrackPick::Word(_) => None,
        }
    }
}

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

    /// mpv volume: the player's own volume (software volume, or with CEC
    /// the level on top, full scale unless changed).
    pub(super) fn mpv_volume(&self) -> Option<(f64, bool)> {
        let st = self.state.lock().unwrap();
        let (level, muted) = st.player_volume(self.volume_kind());
        Some((mpv_volume(volume_gain(level, false)), muted))
    }

    pub(super) async fn video_apply_volume(&self) {
        if let (Some(a), Some((v, mute))) = (self.active_video(), self.mpv_volume()) {
            let _ = a.mpv.set("volume", json!(v)).await;
            let _ = a.mpv.set("mute", json!(mute)).await;
        }
    }

    /// Play video `id`, from where it was left (`resume`) or from the
    /// start; `title` picks a disc title (default: the main title the user
    /// chose, else the player's (libbluray's, libdvdnav's) choice, or on a
    /// disc of a series the first episode not yet watched). After an
    /// episode the next one on the disc follows.
    pub async fn video_play(
        self: &Arc<Self>,
        id: i64,
        resume: bool,
        title: Option<i64>,
        force: bool,
    ) -> Result<(), PlayerError> {
        let videos = self.videos.clone().ok_or(Off(Part::Videos))?;
        let Some(_op) = self.turn(self.wish()).await else { return Ok(()) };
        let video =
            videos.lib.get(id).map_err(|e| PlayerError::Video(e.to_string()))?.ok_or(PlayerError::NoSuchItem)?;
        let starting = self.starting("video", json!(id), &video.title);
        // A series disc: its episodes (probed if need be). A film disc: the
        // titles as far as known, for a main title the user chose.
        let titles = if video.series {
            videos.titles(&video).await.ok()
        } else if video.kind != crate::video::Kind::File {
            let (lib, v) = (videos.lib.clone(), video.clone());
            tokio::task::spawn_blocking(move || lib.titles(&v)).await.ok().and_then(|r| r.ok())
        } else {
            None
        };
        let (start, title, next) = choose_start(&video, titles.as_ref(), resume, title);
        if !self.take_over(&starting, force).await? {
            return Ok(());
        }
        let target = videos.target(&video, title);
        let plan = videos.plan(&target).await;
        let (mpv, played) = self.play_in_mpv(&videos, target.clone(), start, plan, &video.title).await?;
        let playlists = match &titles {
            Some(t) if t.playlists => {
                t.titles.iter().map(|x| crate::video::mpv::DiscTitle { id: x.id, length_ms: x.length_ms }).collect()
            }
            _ => Vec::new(),
        };
        let episodes = titles
            .map(|t| t.titles.iter().filter_map(|x| Some((x.id, x.episode?, x.season))).collect())
            .unwrap_or_default();
        let other_tried = played != target;
        let active = Active {
            next,
            episodes: Arc::new(episodes),
            playlists: Arc::new(playlists),
            ..Active::new(video, mpv, played)
        };
        self.now_in_mpv(videos, active, start, other_tried);
        Ok(())
    }

    /// Follow one mpv run: forward its changes as status events; at the
    /// end keep the resume position and give the display back.
    pub(super) async fn video_watch(
        self: Arc<Self>,
        videos: Arc<Videos>,
        mut a: Active,
        start: u64,
        mut tried_other: bool,
    ) {
        // Videos of an online list that failed in a row.
        let mut skips = 0;
        // Started again after mpv quit at once, or the site refused it (once
        // until something plays).
        let mut retried = false;
        loop {
            // No picture or sound for a minute (no display, no sound
            // device, a stream that never comes): end it with an error
            // rather than loading for ever.
            let mpv = a.mpv.clone();
            let silent = move || {
                let silent = !mpv.state().started;
                if silent {
                    tracing::warn!(
                        "mpv has not started playing after {} s; giving up (see the mpv: lines above; \
                         running as a user, check the groups video, render and audio)",
                        START_TIMEOUT.as_secs()
                    );
                }
                silent
            };
            let mut fin = self
                .attend(&a.mpv, START_TIMEOUT, silent, "playback did not start (no picture or sound output?)")
                .await;
            // Someone ended it, now or while what follows is prepared.
            let stopped = |a: &Active| a.stopping.load(Ordering::SeqCst);
            let named = |a: &Active| {
                let (kind, id) = a.what();
                self.starting_next(kind, id, &a.label())
            };
            retried &= !fin.started;
            // mpv quit before it opened anything, without a reason of its
            // own: its video (or audio) output did not start, say because
            // the display was still busy after the one before. Once more.
            let at_once = fin.error.is_none() && fin.end.as_deref().is_none_or(|e| e == "error");
            // The site refused an online video: once more, with new addresses.
            let refused = a.online.is_some() && fin.refused() && online_why(&a, &fin) != Some(OnlineError::NotHere);
            if !fin.started && !stopped(&a) && !fin.gave_up && a.channel.is_none() && !retried && (at_once || refused) {
                retried = true;
                tracing::info!(
                    "{}: {}; trying once more",
                    a.video.path,
                    fin.failure().unwrap_or_else(|| "mpv quit at once".into())
                );
                match self.follow_on(&videos, &a, &named(&a), a.target.clone(), start, |n| n).await {
                    Some(Ok(next)) => {
                        a = next;
                        continue;
                    }
                    Some(Err(MpvError::Refused(e))) => fin.ytdl_error = Some(e),
                    _ => {}
                }
            }
            // An online video ended (or could not be played): the next of its list.
            if !stopped(&a)
                && a.online.is_some()
                && let Some(next) = self.online_next(&videos, &a, &fin, &mut skips).await
            {
                a = next;
                continue;
            }
            // An episode ended: the next one on the disc.
            if fin.started && !stopped(&a) && fin.end.as_deref() == Some("eof") && !a.next.is_empty() {
                self.video_record(&videos, &a, &fin);
                self.position_event(&a);
                let (target, rest) = (a.target.with_title(a.next[0]), a.next[1..].to_vec());
                let next = |n| Active { next: rest, ..n };
                match self.follow_on(&videos, &a, &named(&a), target, 0, next).await {
                    Some(Ok(next)) => {
                        a = next;
                        tried_other = true;
                        continue;
                    }
                    Some(Err(e)) => self.video_error(&a.label(), &e.to_string()),
                    None => {}
                }
            }
            // An image of the other kind of disc than we guessed: try that.
            if !fin.started
                && !stopped(&a)
                && !fin.gave_up
                && !tried_other
                && fin.end.as_deref() != Some("quit")
                && let Some(other) = a.target.other_disc()
            {
                tried_other = true;
                tracing::info!("{}: not playable as {:?}; trying the other disc format", a.video.path, a.target);
                if let Some(Ok(next)) = self.follow_on(&videos, &a, &named(&a), other, start, |n| n).await {
                    a = next;
                    continue;
                }
            }
            // A channel has no end: it is opened again.
            if !stopped(&a)
                && let Some(next) = self.tv_next(&videos, &a, &fin).await
            {
                a = next;
                continue;
            }
            // Ended by someone: `video_end` does the rest.
            if !stopped(&a) {
                self.video_finished(&videos, &a, &fin);
            }
            break;
        }
    }

    /// Keep where one mpv run stopped: per title, and for the disc.
    fn video_record(&self, videos: &Videos, a: &Active, fin: &crate::video::mpv::State) {
        if a.channel.is_some() {
            return;
        }
        if let Some(o) = &a.online {
            if let Some(online) = &videos.online {
                self.online_record(online, o.item(), fin);
            }
            return;
        }
        if let Some(id) = a.recording {
            if let (Some(rec), true) = (&videos.recorder, fin.started) {
                let pos = fin.position_ms.unwrap_or(0);
                rec.set_resume(id, (!fin.watched(None) && pos >= MIN_RESUME_MS).then_some(pos as i64));
            }
            return;
        }
        let lib = &videos.lib;
        let v = &a.video;
        if v.kind == crate::video::Kind::Bluray && !fin.disc_titles.is_empty() {
            lib.store_seen_titles(v, &crate::video::to_titles(&fin.disc_titles));
        }
        if !fin.started {
            return;
        }
        let pos = fin.position_ms.unwrap_or(0);
        let watched = fin.watched(None);
        // mpv does not always report the title of a DVD; we chose it.
        let title = a.playing_title(fin).filter(|_| v.kind != crate::video::Kind::File);
        let r = (|| -> anyhow::Result<()> {
            if let Some(t) = title {
                if watched {
                    lib.set_title_resume(v, t, None)?;
                } else if pos >= MIN_RESUME_MS {
                    lib.set_title_resume(v, t, Some(pos as i64))?;
                }
            }
            if watched && v.series {
                // The disc is watched when all its episodes are.
                let all = lib.titles(v)?.episodes().iter().all(|e| e.watched);
                if all { lib.set_resume(v, None) } else { lib.clear_resume(v) }
            } else if watched {
                lib.set_resume(v, None)
            } else if pos >= MIN_RESUME_MS {
                let length_ms = fin.duration_ms.filter(|d| *d > 0).map(|d| d as i64);
                lib.set_resume(v, Some(StoppedAt { ms: pos as i64, title, length_ms }))
            } else {
                Ok(())
            }
        })();
        if let Err(e) = r {
            tracing::warn!("cannot save the video position: {e}");
        }
    }

    /// Tell the apps that `name` could not be played: nobody waits for an
    /// answer that could say so.
    pub(super) fn video_error(&self, name: &str, why: &str) {
        self.emit(json!({"type": "error", "code": "video_error", "message": format!("{name}: {why}")}));
    }

    /// The same for an online video, with a code of its own where the app
    /// has better words.
    pub(super) fn online_error(&self, name: &str, why: &OnlineError) {
        let own = why.for_all() || *why == OnlineError::NotHere;
        let code = if own { why.code() } else { "video_error" };
        self.emit(json!({"type": "error", "code": code, "message": format!("{name}: {why}")}));
    }

    fn video_finished(&self, videos: &Videos, a: &Active, fin: &crate::video::mpv::State) {
        // The guide or teletext drawn into it is gone, too.
        self.layer();
        self.video_record(videos, a, fin);
        self.position_event(a);
        if !fin.started && !a.stopping.load(Ordering::SeqCst) {
            let msg = fin.not_played();
            tracing::warn!("{}: {msg}", a.video.path);
            match online_why(a, fin) {
                Some(e) => self.online_error(&a.video.title, &e),
                None => self.video_error(&a.video.title, &msg),
            }
        }
        // Still the current video (it ended by itself): back to music mode.
        let mut cur = videos.active.lock().unwrap();
        if cur.as_ref().is_some_and(|c| Arc::ptr_eq(&c.mpv, &a.mpv)) {
            *cur = None;
            drop(cur);
            tracing::info!("\"{}\" is over ({})", a.label(), fin.how_it_ended());
            self.back_to_music();
        }
    }

    /// Say where a stored video's new position is to be read again
    /// (an online video's is told as it is saved).
    fn position_event(&self, a: &Active) {
        if a.recording.is_some() {
            self.emit(json!({"type": "recordings"}));
        } else if a.channel.is_none() && a.online.is_none() && a.web.is_none() {
            self.emit(json!({"type": "videos", "changed": a.video.id}));
        }
    }

    /// End the current video (if any) and wait for mpv to exit. The display
    /// stays released.
    pub(super) async fn video_end(&self, videos: &Videos) -> bool {
        let Some(a) = videos.active.lock().unwrap().take() else {
            // No video: the next one starts with its picture.
            videos.picture_off.store(false, Ordering::SeqCst);
            return false;
        };
        a.stopping.store(true, Ordering::SeqCst);
        a.mpv.quit().await;
        let fin = a.mpv.wait().await;
        self.video_finished(videos, &a, &fin);
        true
    }

    /// Stop the video and return to the black screen. Called with `op` held.
    pub(super) async fn video_stop_locked(&self) {
        if let Some(v) = self.videos.clone()
            && self.video_end(&v).await
        {
            self.back_to_music();
        }
    }

    /// At shutdown: end mpv and keep the position.
    pub async fn video_shutdown(&self) {
        if let Some(v) = self.videos.clone() {
            self.video_end(&v).await;
        }
    }

    /// Pause (`true`) or continue: the state wanted, so a repeated press
    /// or a command crossing a status event changes nothing. Returns once
    /// mpv reports the new state (see [`crate::video::Mpv::set_paused`]).
    pub(super) async fn video_pause(&self, a: &Active, pause: bool) -> Result<(), PlayerError> {
        let changed = a.mpv.set_paused(pause).await.map_err(|e| PlayerError::Video(e.to_string()))?;
        if changed {
            tracing::debug!("video: {}", if pause { "paused" } else { "continued" });
            self.emit_status();
        }
        if pause {
            self.power.playback_idle()
        } else {
            self.power.playback_started()
        }
        Ok(())
    }

    /// Continue a paused video: the TV is asked (and woken, or taken over
    /// with `force`) only if it is paused, not on every press of Play. A
    /// live channel continues where it paused, from what mpv kept of it
    /// meanwhile, and says on the TV how far behind live; it starts again
    /// from live if mpv could not keep all of it (paused longer than its
    /// memory holds) or the TV was off meanwhile.
    pub(super) async fn video_resume(self: &Arc<Self>, a: &Active, force: bool) -> Result<(), PlayerError> {
        if !a.mpv.paused_now().await.map_err(|e| PlayerError::Video(e.to_string()))? {
            return Ok(());
        }
        if let Some(c) = a.channel.clone() {
            if self.power.tv_off() {
                return self.tv_open_locked(c, force, None, false).await;
            }
            let paused = a.mpv.time_paused().as_secs_f64();
            match a.mpv.live_buffer().await {
                Some(b) => {
                    tracing::info!(
                        "TV: \"{}\" continues {paused:.0} s behind live (mpv holds {:.0} s, {} of {} MiB)",
                        c.name,
                        b.ahead,
                        b.bytes >> 20,
                        b.max.map_or("?".into(), |m| (m >> 20).to_string())
                    );
                }
                None => {
                    tracing::info!("TV: \"{}\" paused longer than mpv keeps it ({paused:.0} s): from live", c.name);
                    return self.tv_open_locked(c, force, Some(self.lang().live_again()), false).await;
                }
            }
        }
        // A live online video likewise: anew if mpv did not keep all of it.
        if let Some(o) = a.online.clone().filter(|o| o.item().live)
            && a.mpv.live_buffer().await.is_none()
        {
            tracing::info!("online: \"{}\" paused longer than mpv keeps it: from live", o.item().title);
            return self.online_play_locked(o, false, force).await;
        }
        self.prepare_tv(force).await?;
        // The card on the TV says how far behind live (`Mpv::show_progress`).
        self.video_pause(a, false).await?;
        Ok(())
    }

    pub(super) async fn video_seek(&self, a: &Active, position_ms: u64) -> Result<(), PlayerError> {
        let mut changes = a.mpv.changes();
        changes.mark_unchanged();
        a.mpv
            .seek_shown(&[json!(position_ms as f64 / 1000.0), json!("absolute")])
            .await
            .map_err(|e| PlayerError::Video(e.to_string()))?;
        a.mpv.reopen_audio_soon();
        // mpv answers before it moves: wait (briefly) for the jump, so the
        // status returned shows the new position.
        let near = |st: &crate::video::mpv::State| st.position_ms.is_some_and(|p| p.abs_diff(position_ms) < 1_500);
        let _ = tokio::time::timeout(Duration::from_secs(1), async {
            while !near(&a.mpv.state()) && changes.changed().await.is_ok() {}
        })
        .await;
        Ok(())
    }

    /// Next/previous chapter; without chapters, ±10 s. Presses in quick
    /// succession are added up and make one jump: a burst of chapter
    /// changes on a disc can upset the audio (seen with Blu-rays).
    pub(super) async fn video_step(self: &Arc<Self>, a: &Active, forward: bool) -> Result<(), PlayerError> {
        let st = a.mpv.state();
        if st.chapters.len() > 1 {
            let seq = {
                let mut c = self.chapter_steps.lock().unwrap();
                if c.1 == 0 {
                    // A new burst: count from the current chapter; back from
                    // well into a chapter goes to its start first.
                    let cur = st.chapter.unwrap_or(0);
                    let start = usize::try_from(cur).ok().and_then(|i| st.chapters.get(i)).map(|ch| ch.start_ms);
                    let into = start.zip(st.position_ms).map(|(s, p)| p.saturating_sub(s)).unwrap_or(0);
                    c.0 = if !forward && into > CHAPTER_BACK_MS { cur + 1 } else { cur };
                }
                c.1 += if forward { 1 } else { -1 };
                c.2 += 1;
                c.2
            };
            let (p, a) = (self.clone(), a.clone());
            tokio::spawn(async move {
                tokio::time::sleep(CHAPTER_PAUSE).await;
                let target = {
                    let mut c = p.chapter_steps.lock().unwrap();
                    if c.2 != seq {
                        return; // another press came
                    }
                    let t = c.0 + std::mem::take(&mut c.1);
                    t.clamp(0, a.mpv.state().chapters.len() as i64 - 1)
                };
                if !p.active_video().is_some_and(|x| Arc::ptr_eq(&x.mpv, &a.mpv)) {
                    return; // the video ended meanwhile
                }
                tracing::debug!("chapter {target}");
                if let Err(e) = p.video_select(None, None, Some(target), None).await {
                    tracing::warn!("chapter {target}: {e}");
                }
                p.emit_status();
            });
            return Ok(());
        }
        // No chapters: ±10 s.
        self.video_skip(a, if forward { SEEK_STEP_MS } else { -SEEK_STEP_MS }).await
    }

    /// Jump `ms` forward (negative: back), shown on the TV.
    pub(super) async fn video_skip(&self, a: &Active, ms: i64) -> Result<(), PlayerError> {
        let to = [json!(ms as f64 / 1000.0), json!("relative")];
        a.mpv.seek_shown(&to).await.map_err(|e| PlayerError::Video(e.to_string()))?;
        a.mpv.reopen_audio_soon();
        Ok(())
    }

    /// Change the video on the TV; what is `None` stays as it is.
    pub async fn video_change(self: &Arc<Self>, c: VideoChange) -> Result<(), PlayerError> {
        // Also with nothing to change: whether a video plays.
        self.active_video().ok_or_else(no_video)?;
        if c.audio.is_some() || c.sub.is_some() || c.chapter.is_some() || c.title.is_some() {
            self.video_select(c.audio, c.sub, c.chapter, c.title).await?;
        }
        if let Some(on) = c.picture {
            self.video_picture(on).await?;
        }
        let view = [("deinterlace", c.deinterlace), ("aspect", c.aspect), ("zoom", c.zoom), ("quality", c.quality)];
        for (what, value) in view {
            if let Some(v) = value {
                self.video_view(what, &v).await?;
            }
        }
        if let Some(ms) = c.audio_delay_ms {
            self.video_audio_delay(ms).await?;
        }
        if let Some(on) = c.statistics {
            self.video_statistics(on).await?;
        }
        Ok(())
    }

    /// Choose audio and subtitle tracks, a chapter, or a disc title.
    async fn video_select(
        self: &Arc<Self>,
        audio: Option<TrackPick>,
        sub: Option<TrackPick>,
        chapter: Option<i64>,
        title: Option<i64>,
    ) -> Result<(), PlayerError> {
        let a = self.active_video().ok_or_else(no_video)?;
        let err = |e: crate::video::mpv::MpvError| PlayerError::Video(e.to_string());
        if let Some(t) = audio {
            a.mpv.choosing_audio();
            a.mpv.set("aid", t.property()).await.map_err(err)?;
            // Only forced subtitles: those for the new language.
            if sub.is_none() {
                a.mpv.choose_forced_subs(t.id()).await;
            }
        }
        if let Some(t) = sub {
            a.mpv.set("sid", t.property()).await.map_err(err)?;
        }
        if let Some(c) = chapter {
            match a.mpv.set("chapter", json!(c)).await {
                Ok(()) => a.mpv.show_progress().await,
                Err(e) => {
                    // Some sources (DVDs with some mpv versions) refuse to set
                    // the chapter; its start is known, so seek there.
                    let start =
                        usize::try_from(c).ok().and_then(|i| a.mpv.state().chapters.get(i).map(|ch| ch.start_ms));
                    match start {
                        Some(ms) => self.video_seek(&a, ms).await?,
                        None => return Err(err(e)),
                    }
                }
            }
        }
        if let Some(t) = title {
            if !a.playlists.is_empty() {
                // A Blu-ray playlist: mpv opens the disc again with it.
                return self.video_play(a.video.id, true, Some(t), false).await;
            }
            a.mpv.set("disc-title", json!(t.to_string())).await.map_err(err)?;
        }
        if audio.is_some() || chapter.is_some() || title.is_some() {
            a.mpv.reopen_audio_soon();
        }
        Ok(())
    }

    /// Switch the picture off (`on` false: mpv shows black, the sound plays
    /// on) or on again. It stays off for what follows in this video session
    /// (next episode, next video of a list, another channel) until switched
    /// on or the video ends ([`Player::after_video`]).
    pub async fn video_picture(&self, on: bool) -> Result<(), PlayerError> {
        let videos = self.videos.as_ref().ok_or_else(no_video)?;
        let a = self.active_video().ok_or_else(no_video)?;
        if !on {
            // Without sound mpv would stand still with nothing to play.
            let st = a.mpv.state();
            if st.started && !st.tracks.iter().any(|t| t.kind == "audio") {
                return Err(PlayerError::BadRequest("this video has no sound".into()));
            }
        }
        // First the flag, so that a run starting meanwhile takes it.
        videos.picture_off.store(!on, Ordering::SeqCst);
        // On again: back to where it plays (not live TV, which shows the
        // picture from its next key frame within a second or two).
        let seek = a.channel.is_none() && a.mpv.state().duration_ms.is_some();
        let r = a.mpv.set_picture(on, seek).await;
        if self.active_video().is_none() {
            // The video ended meanwhile: the next one starts with picture.
            videos.picture_off.store(false, Ordering::SeqCst);
        }
        r.map_err(|e| PlayerError::Video(e.to_string()))?;
        tracing::info!("video: picture {}", if on { "on" } else { "off (sound only)" });
        self.emit_status();
        Ok(())
    }

    /// The `video` part of the status.
    pub(super) fn video_status(&self) -> Option<Value> {
        let a = self.active_video()?;
        let st = a.mpv.state();
        let v = &a.video;
        let playing_episode = a.playing_title(&st).and_then(|t| a.episodes.iter().find(|e| e.0 == t).copied());
        Some(json!({
            "id": v.id,
            "title": v.title,
            "season": v.season,
            "disc": v.disc,
            "playing_title": a.playing_title(&st),
            "episode": playing_episode.map(|e| e.1),
            // The episode's season: of another season than the disc's, or
            // on a disc of several seasons.
            "episode_season": playing_episode.and_then(|e| e.2).or(v.season),
            "last_season": v.last_season,
            "episodes_left": a.next.len(),
            "year": v.year,
            "kind": v.kind,
            "has_poster": v.has_poster,
            "state": if !st.started { "loading" } else if st.paused { "paused" } else if st.idle { "buffering" } else { "playing" },
            // For so long the site still makes it wait.
            "wait_ms": st.waits().map(|w| w.as_millis() as u64),
            "position_ms": st.position_now(),
            // A live stream has none; mpv's is how much it has read.
            "duration_ms": st.duration_ms.filter(|_| !a.online.as_ref().is_some_and(|o| o.item().live)),
            "tracks": st.tracks,
            "chapters": st.chapters,
            "chapter": st.chapter,
            "disc_title": if a.playlists.is_empty() { st.disc_title } else { a.playing_title(&st) },
            "disc_titles": if a.playlists.is_empty() { &st.disc_titles } else { a.playlists.as_ref() },
            "playlists": !a.playlists.is_empty(),
            "channel": a.channel,
            // The channel "previous" goes back to.
            "previous_channel": a.previous_channel.as_ref().map(|c| json!({"id": c.id, "number": c.number, "name": c.name})),
            "online": Self::online_status(&a),
            "recording": a.recording,
            "picture": !self.videos.as_ref().is_some_and(|v| v.picture_off.load(Ordering::SeqCst)),
            "decoder": decoder_status(&st.decoder),
            // The display mode and mpv profiles it is shown with.
            "output": a.mpv.picture(),
            // Deinterlacing, aspect, zoom, quality, black bars.
            "view": a.mpv.view(),
        }))
    }
}

/// How the picture is decoded (absent without a picture, or until known).
fn decoder_status(d: &crate::video::mpv::Decoder) -> Option<Value> {
    d.codec.as_ref()?;
    d.width?;
    Some(json!({
        "hwdec": d.hwdec.as_deref().unwrap_or("no"),
        "codec": d.codec,
        "width": d.width,
        "height": d.height,
        "pixfmt": d.pixfmt,
        "fps": d.fps.map(|f| (f * 1000.0).round() / 1000.0),
        "dropped": d.dropped.unwrap_or(0),
        "decoder_dropped": d.decoder_dropped.unwrap_or(0),
        "delayed": d.delayed.unwrap_or(0),
        "hdr": d.hdr(),
    }))
}

/// Where to start: (position, title, episodes to follow).
fn choose_start(
    v: &crate::video::Video,
    titles: Option<&crate::video::library::Titles>,
    resume: bool,
    title: Option<i64>,
) -> (u64, Option<i64>, Vec<i64>) {
    let episodes: Vec<&crate::video::library::TitleInfo> = titles.map(|t| t.episodes()).unwrap_or_default();
    let title_resume = |t: i64| {
        titles.and_then(|ts| ts.titles.iter().find(|x| x.id == t)).and_then(|x| x.resume_ms).unwrap_or(0).max(0) as u64
    };
    let (start, title) = match (title, resume, v.resume_ms) {
        // The title (or the disc) where playback stopped.
        (t, true, Some(ms)) if t.is_none() || t == v.resume_title => (ms.max(0) as u64, v.resume_title),
        (Some(t), true, _) => (title_resume(t), Some(t)),
        (Some(t), false, _) => (0, Some(t)),
        // A series disc: the first episode not yet watched.
        (None, _, _) if !episodes.is_empty() => {
            let e = if resume { episodes.iter().find(|e| !e.watched).unwrap_or(&episodes[0]) } else { &episodes[0] };
            (if resume { title_resume(e.id) } else { 0 }, Some(e.id))
        }
        // A film disc whose main title the user chose.
        (None, _, _) => (0, titles.filter(|t| t.main_title_set).and_then(|t| t.main_title)),
    };
    let next = match episodes.iter().position(|e| Some(e.id) == title) {
        Some(i) => episodes[i + 1..].iter().map(|e| e.id).collect(),
        None => Vec::new(),
    };
    (start, title, next)
}

#[cfg(test)]
mod tests {
    use super::choose_start;
    use crate::video::library::{TitleInfo, Titles};
    use crate::video::series::Role;
    use crate::video::{Kind, Video};

    fn disc(resume: Option<(i64, i64)>) -> Video {
        Video {
            id: 1,
            path: "s2d3.iso".into(),
            kind: Kind::Dvd,
            title: "Show".into(),
            original_title: None,
            year: None,
            plot: None,
            imdb: None,
            size: 0,
            added: 0,
            resume_ms: resume.map(|r| r.0),
            resume_title: resume.map(|r| r.1),
            resume_length_ms: None,
            watched: false,
            has_poster: false,
            has_details: false,
            series: true,
            season: Some(2),
            last_season: None,
            disc: Some(3),
            nfo: None,
            nfo_problem: None,
            state_key: String::new(),
        }
    }

    fn titles(watched: &[bool]) -> Titles {
        let mut titles = vec![TitleInfo {
            id: 0,
            length_ms: Some(1),
            chapters: 1,
            role: Role::PlayAll,
            episode: None,
            season: None,
            last_episode: None,
            name: None,
            resume_ms: None,
            watched: false,
        }];
        for (i, w) in watched.iter().enumerate() {
            titles.push(TitleInfo {
                id: i as i64 + 1,
                length_ms: Some(1),
                chapters: 1,
                role: Role::Episode,
                episode: Some(i as i32 + 9),
                season: None,
                last_episode: None,
                name: None,
                resume_ms: (i == 2).then_some(5_000),
                watched: *w,
            });
        }
        Titles {
            known: true,
            titles,
            first_episode: Some(9),
            first_episode_from: None,
            episode_basis: Vec::new(),
            main_title: None,
            main_title_set: false,
            main_ambiguous: false,
            playlists: false,
            episodes_set: false,
            episode_length: None,
            season_count: None,
            series_order: None,
        }
    }

    #[test]
    fn where_to_start() {
        let t = titles(&[true, false, false]);
        // Continue: the first episode not watched, then the rest.
        assert_eq!(choose_start(&disc(None), Some(&t), true, None), (0, Some(2), vec![3]));
        // From the start: the first episode.
        assert_eq!(choose_start(&disc(None), Some(&t), false, None), (0, Some(1), vec![2, 3]));
        // Where the disc stopped.
        assert_eq!(choose_start(&disc(Some((70_000, 3))), Some(&t), true, None), (70_000, Some(3), vec![]));
        // A chosen episode, with its own resume position.
        assert_eq!(choose_start(&disc(None), Some(&t), true, Some(3)), (5_000, Some(3), vec![]));
        assert_eq!(choose_start(&disc(None), Some(&t), false, Some(1)), (0, Some(1), vec![2, 3]));
        // The play-all title: nothing follows.
        assert_eq!(choose_start(&disc(None), Some(&t), false, Some(0)), (0, Some(0), vec![]));
        // All watched: from the first again.
        let all = titles(&[true, true, true]);
        assert_eq!(choose_start(&disc(None), Some(&all), true, None).1, Some(1));
        // A film: mpv's choice.
        assert_eq!(choose_start(&disc(None), None, true, None), (0, None, vec![]));
    }
}
