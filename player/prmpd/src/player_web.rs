//! Web pages in the player (§8.13zd): the browser takes the display and the
//! sound like a video does (music pauses, a video or the radio ends), and
//! ends when something else plays. A page opens for browsing: the user
//! signs in and chooses (on the phone, from the page's picture), while
//! previews play as they like. Once the user says "watch" (or at once, for
//! a bookmark with `start = auto`), prmpd takes over: it shows the main
//! video full screen, or, for a bookmark that says so, hands the page's
//! stream to mpv.
//!
//! Contracts: one page at a time ([`Player::web_session`]); opening one
//! holds the player's `op` lock like any start. While it is open the
//! status has `mode: "web"` and a `web` object ([`Player::web_status`]).
//! A watcher task looks at the page every [`WATCH_EVERY`] and ends with the
//! session. Input from the app ([`WebInput`], from `POST /web/input` and
//! the `/web/pad` WebSocket) does not take the `op` lock: it goes straight
//! to the browser.

use super::*;
use crate::video::{Active, Target, Video};
use crate::web::{Bookmark, Browser, Fullscreen, PageState, PlayIn, Start, Web};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// How often the page is looked at.
const WATCH_EVERY: Duration = Duration::from_millis(1000);
/// Tries to show a playing video full screen, and the pause between them.
const FULLSCREEN_TRIES: u32 = 3;
const FULLSCREEN_AGAIN: Duration = Duration::from_secs(4);
/// A page handed to mpv: how long to wait for its stream.
const STREAM_WAIT: Duration = Duration::from_secs(120);

/// What to open.
#[derive(Debug, Clone)]
pub enum WebPick {
    /// A bookmark by ID.
    Bookmark(i64),
    /// An address (not a bookmark).
    Url(String),
    /// The page open now, else the bookmark opened last, else the first.
    Last,
}

#[derive(Debug, Default)]
struct Watch {
    page: PageState,
    fullscreen_tries: u32,
    fullscreen_at: Option<Instant>,
    /// The page address the tries count for.
    fullscreen_url: String,
    /// The user left full screen (or it is off): no more tries on this page.
    fullscreen_off: bool,
    /// The volume was set for the media of the page.
    volume_set: bool,
}

/// A page on the TV: from opening it until something else plays or it is
/// stopped.
pub struct WebSession {
    /// The bookmark opened (or whose address was given), if any.
    pub bookmark: Option<Bookmark>,
    /// The address opened (the page may have moved on since).
    pub url: String,
    /// The running browser.
    pub browser: Arc<Browser>,
    watch: Mutex<Watch>,
    /// prmpd has taken the page over (full screen, or the stream to mpv);
    /// until then the user browses.
    watching: AtomicBool,
    stop: AtomicBool,
    id: u64,
}

impl WebSession {
    fn handoff(&self) -> bool {
        self.bookmark.as_ref().is_some_and(|b| b.play == PlayIn::Mpv)
    }

    /// Back to browsing (only where the user takes over: an `auto` page
    /// keeps being watched).
    fn browse(&self) {
        if self.bookmark.as_ref().is_none_or(|b| b.start == Start::Confirm) {
            self.watching.store(false, Ordering::SeqCst);
        }
    }

    fn fullscreen_mode(&self) -> Fullscreen {
        self.bookmark.as_ref().and_then(|b| Fullscreen::parse(&b.fullscreen).ok()).unwrap_or(Fullscreen::Auto)
    }

    fn name(&self) -> String {
        self.bookmark.as_ref().map(|b| b.name.clone()).unwrap_or_else(|| crate::web::short_url(&self.url).to_string())
    }

    /// What the page showed when last looked at.
    pub fn page(&self) -> PageState {
        self.watch.lock().unwrap().page.clone()
    }
}

/// Whether a remote key (by CEC code) is for the web page shown (see
/// [`Player::web_remote`]).
pub fn web_takes(code: u8) -> bool {
    use prmp_cec::key;
    matches!(
        code,
        key::UP | key::DOWN | key::LEFT | key::RIGHT | key::SELECT | key::CHANNEL_UP | key::CHANNEL_DOWN | key::NUMBER_0
            ..=key::NUMBER_9
                | key::EXIT
                | key::BACKWARD
                | key::PLAY
                | key::PLAY_FUNCTION
                | key::PAUSE
                | key::PAUSE_PLAY_FUNCTION
                | key::STOP
                | key::STOP_FUNCTION
    )
}

impl Player {
    /// Web pages, when `[web] enabled` (and the store could be opened).
    pub fn web(&self) -> Option<&Arc<Web>> {
        self.web.as_ref()
    }

    /// The page open on the TV, if any.
    pub fn web_session(&self) -> Option<Arc<WebSession>> {
        self.web_now.lock().unwrap().clone()
    }

    fn web_store(&self) -> Result<&Arc<Web>, PlayerError> {
        self.web.as_ref().ok_or_else(|| PlayerError::BadRequest("web pages are not enabled".into()))
    }

    fn web_pick(&self, pick: WebPick) -> Result<(Option<Bookmark>, String), PlayerError> {
        let web = self.web_store()?;
        match pick {
            WebPick::Bookmark(id) => {
                let b = web.store.get(id).ok_or(PlayerError::NoSuchItem)?;
                Ok((Some(b.clone()), b.url))
            }
            WebPick::Url(url) => {
                let url = url.trim().to_string();
                if !crate::web::valid_url(&url) {
                    return Err(PlayerError::BadRequest("an http(s) address is needed".into()));
                }
                Ok((web.store.list().into_iter().find(|b| b.url == url), url))
            }
            WebPick::Last => match self.web_session() {
                Some(s) => Ok((s.bookmark.clone(), s.url.clone())),
                None => {
                    let b = web
                        .store
                        .last()
                        .or_else(|| web.store.list().into_iter().next())
                        .ok_or(PlayerError::NoSuchItem)?;
                    Ok((Some(b.clone()), b.url))
                }
            },
        }
    }

    /// Open a page on the TV.
    pub async fn web_play(self: &Arc<Self>, pick: WebPick, force: bool) -> Result<(), PlayerError> {
        let _op = self.op.lock().await;
        self.web_play_locked(pick, force).await
    }

    pub(super) async fn web_play_locked(self: &Arc<Self>, pick: WebPick, force: bool) -> Result<(), PlayerError> {
        let (bookmark, url) = self.web_pick(pick)?;
        let web = self.web_store()?.clone();
        // The same page (of the same bookmark) again: nothing to do.
        if let Some(s) = self.web_session() {
            let same = s.bookmark.as_ref().map(|b| b.id) == bookmark.as_ref().map(|b| b.id);
            if same && s.url == url && !s.browser.has_exited() {
                return Ok(());
            }
        }
        let handoff = bookmark.as_ref().is_some_and(|b| b.play == PlayIn::Mpv);
        if handoff && self.videos.is_none() {
            return Err(PlayerError::BadRequest("handing a stream to mpv needs videos (mpv) enabled".into()));
        }
        let name = bookmark.as_ref().map(|b| b.name.clone()).unwrap_or_else(|| crate::web::short_url(&url).to_string());
        let starting = self.starting("web", json!(bookmark.as_ref().map(|b| b.id)), &name);
        if !self.on_screen() {
            starting.phase("tv");
            self.prepare_tv(force).await?;
        }
        // What plays ends: a video, another page, the radio; music pauses.
        if let Some(v) = self.videos.clone()
            && self.video_end(&v).await
        {
            self.display_back().await;
            self.emit(json!({"type": "videos"}));
        }
        if self.web_end().await {
            self.display_back().await;
        }
        self.radio_yield().await;
        if self.state.lock().unwrap().status == Status::Playing {
            self.halt(Status::Paused);
            self.save();
        }
        starting.phase("opening");
        self.display.release();
        if let Some(l) = &self.lights {
            l.suspend(true);
        }
        let browser = match web.launch(&url).await {
            Ok(b) => Arc::new(b),
            Err(e) => {
                self.display.acquire();
                self.after_video();
                self.power.playback_idle();
                self.emit_status();
                return Err(PlayerError::Web(format!("{name}: {e}")));
            }
        };
        if let Some(b) = &bookmark {
            web.store.set_last(b.id);
        }
        tracing::info!("web: \"{name}\" ({})", crate::web::short_url(&url));
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let auto = bookmark.as_ref().is_some_and(|b| b.start == Start::Auto);
        let session = Arc::new(WebSession {
            bookmark,
            url,
            browser: browser.clone(),
            watch: Mutex::default(),
            watching: AtomicBool::new(auto),
            stop: AtomicBool::new(false),
            id: NEXT.fetch_add(1, Ordering::Relaxed),
        });
        *self.web_now.lock().unwrap() = Some(session.clone());
        self.power.playback_started();
        tokio::spawn(browser.clone().follow());
        tokio::spawn(self.clone().web_watch(session.clone()));
        // The browser ends by itself (it crashed, or the page closed it).
        {
            let (p, s) = (self.clone(), session.clone());
            tokio::spawn(async move {
                s.browser.wait().await;
                if s.stop.load(Ordering::SeqCst) {
                    return;
                }
                let _op = p.op.lock().await;
                let current = p.web_session().is_some_and(|c| c.id == s.id);
                if current {
                    tracing::warn!("web: the browser ended by itself (see state_dir/web/browser.log)");
                    p.web_now.lock().unwrap().take();
                    p.display.acquire();
                    p.after_video();
                    p.power.playback_idle();
                    p.emit(json!({"type": "error", "code": "web_ended", "message": format!("{}: the browser ended", s.name())}));
                    p.emit_status();
                }
            });
        }
        self.emit_status();
        Ok(())
    }

    /// Watch the page while the session lasts: its state for the status,
    /// the volume, and once taken over, full screen for a playing video or
    /// (`start = auto` pages handed to mpv) the stream for mpv.
    async fn web_watch(self: Arc<Self>, s: Arc<WebSession>) {
        let handoff = s.handoff();
        let mut waiting_since: Option<Instant> = None;
        let mut last_status: Option<(PageState, bool)> = None;
        while !s.stop.load(Ordering::SeqCst) && !s.browser.has_exited() {
            tokio::time::sleep(WATCH_EVERY).await;
            if s.stop.load(Ordering::SeqCst) {
                break;
            }
            let watching = s.watching.load(Ordering::SeqCst);
            if handoff && watching {
                if s.browser.has_stream()
                    && let Some(stream) = s.browser.stream().await
                {
                    let p = self.clone();
                    let s = s.clone();
                    tokio::spawn(async move { p.web_to_mpv(s, stream).await });
                    return;
                }
                let since = *waiting_since.get_or_insert_with(Instant::now);
                if since.elapsed() > STREAM_WAIT {
                    tracing::info!("web: no stream found on the page; choose the video in the app and watch it");
                    s.browse();
                    waiting_since = None;
                }
            }
            let Some(page) = s.browser.state().await else { continue };
            let (try_fullscreen, set_volume) = {
                let mut w = s.watch.lock().unwrap();
                if w.fullscreen_url != page.url {
                    *w = Watch { fullscreen_url: page.url.clone(), page: w.page.clone(), ..Watch::default() };
                }
                // Full screen once the video plays; left (by the user, or
                // the page): done, back to browsing.
                if w.page.fullscreen && !page.fullscreen && w.fullscreen_tries > 0 {
                    w.fullscreen_off = true;
                    s.browse();
                }
                w.page = page.clone();
                let due = w.fullscreen_at.is_none_or(|t| t.elapsed() >= FULLSCREEN_AGAIN);
                let try_fs = !handoff
                    && s.watching.load(Ordering::SeqCst)
                    && page.playing
                    && !page.fullscreen
                    && !w.fullscreen_off
                    && w.fullscreen_tries < FULLSCREEN_TRIES
                    && due;
                if try_fs {
                    w.fullscreen_tries += 1;
                    w.fullscreen_at = Some(Instant::now());
                }
                let vol = page.media && !w.volume_set;
                w.volume_set |= page.media;
                (try_fs, vol)
            };
            if set_volume {
                self.web_apply_volume().await;
            }
            if try_fullscreen {
                let how = s.fullscreen_mode();
                if how != Fullscreen::Off {
                    match s.browser.fullscreen(&how).await {
                        Ok(done) => tracing::info!("web: full screen ({done})"),
                        Err(e) => tracing::debug!("web: full screen: {e}"),
                    }
                }
            }
            let now = (page, s.watching.load(Ordering::SeqCst));
            if last_status.as_ref() != Some(&now) {
                last_status = Some(now);
                self.emit_status();
            }
        }
    }

    /// The page found its stream: mpv plays it (with the page's cookies),
    /// the browser ends.
    async fn web_to_mpv(self: Arc<Self>, s: Arc<WebSession>, stream: crate::web::Stream) {
        let _op = self.op.lock().await;
        if !self.web_session().is_some_and(|c| c.id == s.id) {
            return;
        }
        let Some(videos) = self.videos.clone() else { return };
        tracing::info!("web: handing the stream to mpv: {}", crate::web::short_url(&stream.url));
        self.web_end().await;
        self.display_back().await;
        let target = Target::Stream(stream.url.clone());
        // What the stream shows, from its manifest: the display mode and
        // picture settings as for a film (rather than the TV's own mode,
        // where the Pi would scale every frame up).
        let variants = {
            let st = stream.clone();
            let read = tokio::task::spawn_blocking(move || crate::web::stream_variants(&st));
            tokio::time::timeout(crate::web::MANIFEST_TIMEOUT + Duration::from_secs(1), read)
                .await
                .ok()
                .and_then(|r| r.ok())
                .unwrap_or_default()
        };
        // Within [web] stream_limit: by default, up to the TV's largest
        // mode (0.8.6), and what the Pi decodes in software (all but HEVC)
        // up to 1080p.
        let limit = self.web.as_ref().map(|w| w.cfg.stream_limit).unwrap_or_default();
        let display = videos.output().await.and_then(|o| crate::video::picture::largest_mode(&o.modes));
        let chosen = crate::web::pick_variant(&variants, |s| {
            limit.allows(s.width, s.height, s.fps, videos.decodes_in_hardware(s.codec.as_deref()), display)
        });
        let mut more_args = Vec::new();
        let source = chosen.map(|(v, limited)| {
            if limited {
                tracing::info!(
                    "web: the stream shows {} (a larger picture left out: stream_limit)",
                    v.source.describe()
                );
                if v.bandwidth > 0 {
                    // mpv takes the variant with the highest bandwidth up to this.
                    more_args.push(format!("--hls-bitrate={}", v.bandwidth));
                }
            } else {
                tracing::info!("web: the stream shows {}", v.source.describe());
            }
            v.source
        });
        let mut plan = videos.plan_for(&target, source).await;
        plan.once = true;
        plan.hdr_args.extend(more_args);
        match self.web.as_ref().map(|w| w.stream_args(&stream)) {
            Some(Ok(args)) => plan.hdr_args.extend(args),
            Some(Err(e)) => tracing::warn!("web: the stream's cookies could not be handed to mpv: {e}"),
            None => {}
        }
        self.hand_over(&videos, &target, &mut plan).await;
        if let Some(l) = &self.lights {
            l.suspend(true);
        }
        let name = s.name();
        let mpv = match videos.start_with(plan, target.clone(), 0, self.mpv_volume()).await {
            Ok(m) => m,
            Err(e) => {
                self.display.acquire();
                self.after_video();
                self.power.playback_idle();
                self.emit(json!({"type": "error", "code": "video_error", "message": format!("{name}: {e}")}));
                self.emit_status();
                return;
            }
        };
        let active = Active {
            video: Video::for_stream(&name, crate::web::short_url(&stream.url)),
            mpv,
            target,
            next: Vec::new(),
            episodes: Arc::default(),
            stopping: Arc::default(),
            channel: None,
            previous_channel: None,
            recording: None,
            playlists: Arc::default(),
            online: None,
            web: s.bookmark.clone().or_else(|| {
                Some(Bookmark {
                    id: 0,
                    name: name.clone(),
                    url: s.url.clone(),
                    fullscreen: "auto".into(),
                    play: PlayIn::Mpv,
                    start: Start::Confirm,
                })
            }),
        };
        active.label_mpv(self.guide_lang());
        *videos.active.lock().unwrap() = Some(active.clone());
        self.power.playback_started();
        tokio::spawn(self.clone().video_watch(videos, active, 0, true));
        self.emit_status();
    }

    /// End the page (if one is open) and close the browser. The display
    /// stays released. Called with `op` held.
    pub(super) async fn web_end(&self) -> bool {
        let Some(s) = self.web_now.lock().unwrap().take() else { return false };
        s.stop.store(true, Ordering::SeqCst);
        s.browser.close().await;
        tracing::info!("web: \"{}\" closed", s.name());
        true
    }

    /// Something else is about to play: the page ends, black until the
    /// next has the display. Called with `op` held.
    pub(super) async fn web_yield(&self) {
        if self.web_end().await {
            self.display_back().await;
            self.after_video();
        }
    }

    /// Stop: the page ends, the display is black. Called with `op` held.
    pub(super) async fn web_stop_locked(&self) {
        if self.web_end().await {
            self.display.acquire();
            self.after_video();
            self.power.playback_idle();
            self.emit_status();
        }
    }

    /// At shutdown.
    pub async fn web_shutdown(&self) {
        self.web_end().await;
    }

    /// Play, pause or toggle the page's video (`cmd`).
    pub(super) async fn web_media(&self, s: &WebSession, cmd: &str) {
        match s.browser.media(cmd).await {
            Ok(true) => {
                if let Some(page) = s.browser.state().await {
                    s.watch.lock().unwrap().page = page;
                }
                if cmd == "play" || cmd == "toggle" {
                    self.power.playback_started();
                }
                self.emit_status();
            }
            Ok(false) => tracing::debug!("web: no video on the page to {cmd}"),
            Err(e) => tracing::debug!("web: {cmd}: {e}"),
        }
    }

    /// The player's volume for the page's videos (they cannot be louder
    /// than full).
    pub(super) async fn web_apply_volume(&self) {
        let Some(s) = self.web_session() else { return };
        let (level, muted) = self.state.lock().unwrap().player_volume(self.volume_kind());
        s.browser.volume(volume_gain(level, false) as f64, muted).await;
    }

    /// Take the page over: the user has chosen the video. It plays and
    /// goes full screen, or its stream goes to mpv (the stream of the video
    /// started last, not those of earlier previews).
    pub async fn web_take_over(self: &Arc<Self>) -> Result<(), PlayerError> {
        let s = self.web_session().ok_or(PlayerError::NoSuchItem)?;
        if s.handoff() {
            let stream =
                s.browser.stream().await.ok_or_else(|| {
                    PlayerError::BadRequest("no stream on the page yet: start the video first".into())
                })?;
            s.watching.store(true, Ordering::SeqCst);
            self.clone().web_to_mpv(s, stream).await;
            return Ok(());
        }
        match s.browser.media("play").await {
            Ok(true) => {}
            Ok(false) => return Err(PlayerError::BadRequest("no video on the page yet".into())),
            Err(e) => return Err(PlayerError::Web(e.to_string())),
        }
        s.browser.hide_pointer().await;
        s.watching.store(true, Ordering::SeqCst);
        self.power.playback_started();
        let how = s.fullscreen_mode();
        {
            // Counts as the first try: more follow while it is not full
            // screen yet (the video may take a moment to start).
            let mut w = s.watch.lock().unwrap();
            w.fullscreen_off = false;
            w.fullscreen_tries = 1;
            w.fullscreen_at = Some(Instant::now());
        }
        if how != Fullscreen::Off {
            match s.browser.fullscreen(&how).await {
                Ok(done) => tracing::info!("web: watching, full screen ({done})"),
                Err(e) => tracing::debug!("web: full screen: {e}"),
            }
        }
        if let Some(page) = s.browser.state().await {
            s.watch.lock().unwrap().page = page;
        }
        self.emit_status();
        Ok(())
    }

    /// Show the page's video full screen (`on`) or leave full screen.
    pub async fn web_fullscreen(&self, on: bool) -> Result<String, PlayerError> {
        let s = self.web_session().ok_or(PlayerError::NoSuchItem)?;
        if on {
            let how = match s.fullscreen_mode() {
                Fullscreen::Off => Fullscreen::Auto,
                f => f,
            };
            s.watch.lock().unwrap().fullscreen_off = false;
            s.browser.fullscreen(&how).await.map_err(|e| PlayerError::Web(e.to_string()))
        } else {
            s.watch.lock().unwrap().fullscreen_off = true;
            s.browse();
            s.browser.exit_fullscreen().await;
            self.emit_status();
            Ok("off".into())
        }
    }

    /// A remote key while a page is shown: arrows, OK and back move
    /// through the page; play, pause and stop act on its video.
    pub(super) async fn web_remote(self: &Arc<Self>, s: &WebSession, k: u8) {
        use prmp_cec::key;
        let press = |name: &'static str| async move {
            if let Err(e) = s.browser.key(name).await {
                tracing::debug!("web: key {name}: {e}");
            }
        };
        match k {
            key::UP => press("ArrowUp").await,
            key::DOWN => press("ArrowDown").await,
            key::LEFT => press("ArrowLeft").await,
            key::RIGHT => press("ArrowRight").await,
            key::SELECT => press("Enter").await,
            key::CHANNEL_UP => press("PageUp").await,
            key::CHANNEL_DOWN => press("PageDown").await,
            key::NUMBER_0..=key::NUMBER_9 => {
                let d = ((k - key::NUMBER_0) + b'0') as char;
                let _ = s.browser.key(&d.to_string()).await;
            }
            key::EXIT | key::BACKWARD => {
                // Full screen first, then back in the page.
                if s.page().fullscreen {
                    let _ = self.web_fullscreen(false).await;
                } else if let Err(e) = s.browser.back().await {
                    tracing::debug!("web: back: {e}");
                }
            }
            // ▶ while browsing: watch the chosen video.
            key::PLAY | key::PLAY_FUNCTION if !s.watching.load(Ordering::SeqCst) => {
                if let Err(e) = self.web_take_over().await {
                    tracing::info!("web: watch: {e}");
                }
            }
            key::PLAY | key::PLAY_FUNCTION => self.web_media(s, "play").await,
            key::PAUSE | key::PAUSE_PLAY_FUNCTION => self.web_media(s, "toggle").await,
            key::STOP | key::STOP_FUNCTION => self.stop("the Stop key").await,
            _ => {}
        }
    }

    /// The `web` part of the status.
    pub(super) fn web_status(&self) -> Option<Value> {
        let s = self.web_session()?;
        let page = s.page();
        Some(json!({
            "bookmark": s.bookmark.as_ref().map(|b| b.id),
            "name": s.name(),
            "url": crate::web::short_url(&s.url),
            "title": page.title,
            "page": crate::web::short_url(&page.url),
            "address": page.url,
            "back": page.back,
            "forward": page.forward,
            "media": page.media,
            "playing": page.playing,
            "paused": page.paused,
            "fullscreen": page.fullscreen,
            "watching": s.watching.load(Ordering::SeqCst),
            "handoff": s.handoff(),
        }))
    }

    /// Input from the app (touchpad, keys, text): send it and answer the
    /// kind of text field the focus is in then ("text", "password"; after
    /// a click, a release, a key or text, [`FOCUS_SETTLE`] later), so the
    /// app can open its keyboard, and the page's zoom in percent (after a
    /// zoom). Without a page: [`PlayerError::NoSuchItem`]; a browser
    /// error: [`PlayerError::Web`].
    pub async fn web_input(&self, input: WebInput) -> Result<(Option<String>, Option<u32>), PlayerError> {
        let focus = input.may_focus();
        let zoom = self.web_send(input).await?;
        if !focus {
            return Ok((None, zoom));
        }
        // The page moves the focus in its click handler.
        tokio::time::sleep(FOCUS_SETTLE).await;
        Ok((self.web_field().await, zoom))
    }

    /// Send one input to the page; a zoom answers the page's zoom (percent).
    pub async fn web_send(&self, input: WebInput) -> Result<Option<u32>, PlayerError> {
        let s = self.web_session().ok_or(PlayerError::NoSuchItem)?;
        let b = &s.browser;
        let r = match input {
            WebInput::Move { dx, dy } => b.pointer_move(dx, dy).await,
            WebInput::Click => b.click().await,
            WebInput::Button(down) => b.pointer_button(down).await,
            WebInput::Text(t) => b.text(&t).await,
            WebInput::Key(k) => b.key(&k).await,
            WebInput::Scroll { dx, dy } => {
                b.scroll(dx, dy);
                Ok(())
            }
            WebInput::Navigate(url) => {
                if !crate::web::valid_url(&url) {
                    return Err(PlayerError::BadRequest("an http(s) address is needed".into()));
                }
                b.navigate(&url).await
            }
            WebInput::Back => b.back().await,
            WebInput::Forward => b.forward().await,
            WebInput::Reload => b.reload().await,
            WebInput::Zoom(step) => {
                let z = b.zoom(step).await.map_err(|e| PlayerError::Web(e.to_string()))?;
                return Ok(Some(z));
            }
        };
        r.map(|_| None).map_err(|e| PlayerError::Web(e.to_string()))
    }

    /// The kind of text field the page's focus is in ("text", "password").
    pub async fn web_field(&self) -> Option<String> {
        self.web_session()?.browser.field().await
    }
}

/// How long a page takes to move its focus after a click (its handlers).
pub const FOCUS_SETTLE: Duration = Duration::from_millis(150);

impl WebInput {
    /// Whether it may move the page's focus into a text field (or out).
    pub fn may_focus(&self) -> bool {
        matches!(self, WebInput::Click | WebInput::Button(false) | WebInput::Key(_) | WebInput::Text(_))
    }

    /// The same input with `next` added, when both are moves or both
    /// scrolling (inputs that pile up are sent as one).
    pub fn merge(&mut self, next: &WebInput) -> bool {
        match (self, next) {
            (WebInput::Move { dx, dy }, WebInput::Move { dx: x, dy: y })
            | (WebInput::Scroll { dx, dy }, WebInput::Scroll { dx: x, dy: y }) => {
                *dx += x;
                *dy += y;
                true
            }
            _ => false,
        }
    }
}

/// What the app sends to the page.
#[derive(Debug, Clone)]
pub enum WebInput {
    /// Move the pointer, by widths of the page.
    Move { dx: f64, dy: f64 },
    /// A left click where the pointer is.
    Click,
    /// Press (true) or release the left button: a drag.
    Button(bool),
    /// Type this text where the focus is.
    Text(String),
    /// Press one key: `Enter`, `Backspace`, `Tab`, `Escape`, `Space`, the
    /// arrows (`ArrowUp` …), `PageUp`, `PageDown`, `Home`, `End`, or one
    /// printable character (see [`crate::web::key_info`]).
    Key(String),
    /// Scroll by pixels where the pointer is.
    Scroll { dx: f64, dy: f64 },
    /// Open this http(s) address in the page.
    Navigate(String),
    /// The browser's back (never to the empty start page).
    Back,
    /// The browser's forward.
    Forward,
    /// Load the page again.
    Reload,
    /// Zoom the page (or only tell its zoom).
    Zoom(crate::web::ZoomStep),
}
