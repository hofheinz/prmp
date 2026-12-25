//! The TV remote's keys (by CEC), as the user assigns them (0.7.3): the
//! arrow keys, the center key, the volume keys and (0.8.16) the colour keys
//! can do what a button of the app's Now playing screen does; unassigned keys do what they always
//! did (see [`Player::on_bus_event`]). Also the picture settings of the
//! video playing (deinterlacing, aspect, zoom, quality).

use super::*;

/// Keys that can be assigned, by name, with their CEC codes.
pub const KEYS: &[(&str, u8)] = &[
    ("up", key::UP),
    ("down", key::DOWN),
    ("left", key::LEFT),
    ("right", key::RIGHT),
    ("select", key::SELECT),
    ("back", key::EXIT),
    ("volume_up", key::VOLUME_UP),
    ("volume_down", key::VOLUME_DOWN),
    ("mute", key::MUTE),
    ("red", key::F2_RED),
    ("green", key::F3_GREEN),
    ("yellow", key::F4_YELLOW),
    ("blue", key::F1_BLUE),
    // Keys of a remote control of the player's own (0.8.27, see
    // `crate::input`); a TV keeps them for itself.
    ("power", crate::input::POWER_TOGGLE),
    ("home", key::ROOT_MENU),
    ("settings", crate::input::SETUP_MENU),
    ("info", key::DISPLAY_INFORMATION),
    ("subtitles", crate::input::SUBTITLES),
    ("app1", crate::input::APP_KEYS[0]),
    ("app2", crate::input::APP_KEYS[1]),
    ("app3", crate::input::APP_KEYS[2]),
    ("app4", crate::input::APP_KEYS[3]),
];

/// What a key can do.
pub const ACTIONS: &[&str] = &[
    "none",
    "play_pause",
    "stop",
    "next",
    "previous",
    "seek_back",
    "seek_forward",
    "seek_back_minute",
    "seek_forward_minute",
    "volume_up",
    "volume_down",
    "mute",
    "channel_up",
    "channel_down",
    "channel_previous",
    "guide",
    "teletext",
    "picture",
    "subtitles",
    "audio_track",
    "deinterlace",
    "aspect",
    "zoom",
    "quality",
    "info",
    "tv_power",
    "osd",
    "shuffle",
    "repeat",
    // The information pages (0.8.40).
    "info_page",
    "info_page_2",
    "info_page_3",
    "info_page_4",
];

/// Log a key that does nothing here (0.8.26), at info the first time
/// each, so the log shows which keys a TV passes on (`from` none) or a
/// remote control of the player's own sends (`from` its name): `vendor`
/// for a key in the TV maker's own code.
pub fn unused_key(code: &[u8], vendor: bool, from: Option<&str>) {
    static SEEN: std::sync::Mutex<std::collections::BTreeSet<(bool, Vec<u8>)>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    let hex = code.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ");
    let what = match (vendor, code) {
        (true, _) => format!("a key in the TV maker's own code ({hex})"),
        (false, [k]) => match key_name(*k) {
            Some(name) => format!("the key {name} (0x{hex})"),
            None => format!("the key 0x{hex}"),
        },
        (false, _) => format!("the key {hex}"),
    };
    let line = match from {
        None => format!("CEC: the TV passed on {what}; it does nothing here"),
        Some(name) => format!("remote control \"{name}\": {what} does nothing here"),
    };
    if SEEN.lock().unwrap().insert((vendor, code.to_vec())) {
        tracing::info!("{line}");
    } else {
        tracing::debug!("{line}");
    }
}

/// The code of a key that can be assigned, by its name.
pub fn key_code(name: &str) -> Option<u8> {
    KEYS.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
}

/// The name of a key that can be assigned.
pub fn key_name(code: u8) -> Option<&'static str> {
    KEYS.iter().find(|(_, c)| *c == code).map(|(n, _)| *n)
}

/// Whether key `code` (assigned to `action`, if to any) waits while
/// something starts, as its meaning depends on what is on. Volume and stop
/// need not, nor do steps while a `channel` starts: they go on from it.
pub fn waits_for_start(code: u8, action: Option<&str>, channel: bool) -> bool {
    match action {
        Some("volume_up" | "volume_down" | "mute" | "stop") => false,
        Some("channel_up" | "channel_down") => !channel,
        Some(_) => true,
        None => match code {
            key::VOLUME_UP | key::VOLUME_DOWN | key::MUTE | key::STOP | key::STOP_FUNCTION => false,
            key::CHANNEL_UP | key::CHANNEL_DOWN | key::UP | key::DOWN => !channel,
            _ => true,
        },
    }
}

/// Check assignments (key → action; "default" for the key's own).
pub fn check_keys(m: &std::collections::BTreeMap<String, String>) -> Result<(), PlayerError> {
    for (k, a) in m {
        if !KEYS.iter().any(|(n, _)| n == k) {
            return Err(PlayerError::BadRequest(format!(
                "no remote key {k} (keys: {})",
                KEYS.iter().map(|k| k.0).collect::<Vec<_>>().join(", ")
            )));
        }
        if a != "default" && !ACTIONS.contains(&a.as_str()) {
            return Err(PlayerError::BadRequest(format!("no action {a} (default or one of {})", ACTIONS.join(", "))));
        }
    }
    Ok(())
}

impl Player {
    /// The remote's keys reach the player (`[cec] remote_keys`).
    /// Audio description preferred (`[mpv] audio_description`).
    pub fn cfg_audio_description(&self) -> bool {
        self.cfg.mpv.audio_description
    }

    pub fn cfg_remote_input(&self) -> bool {
        self.cfg.input.enabled
    }

    /// Remote keys reach the player: the TV's (`[cec] remote_keys`) or a
    /// remote control's of its own (`[input]`).
    pub fn cfg_remote_keys(&self) -> bool {
        (self.cfg.cec.enabled && self.cfg.cec.remote_keys) || self.cfg.input.enabled
    }

    /// The music library is on (`[music] enabled`).
    pub fn music_enabled(&self) -> bool {
        self.cfg.music.enabled
    }

    /// The action assigned to remote key `code`, if any.
    pub(super) fn remote_action(&self, code: u8) -> Option<String> {
        let name = key_name(code)?;
        self.state.lock().unwrap().remote_keys.get(name).cloned()
    }

    /// Jump `ms` forward (negative: back) in the video, else in the music
    /// (the radio has nowhere to jump).
    async fn remote_seek(self: &Arc<Self>, video: Option<&crate::video::Active>, ms: i64) -> Result<(), PlayerError> {
        if let Some(a) = video {
            self.video_skip(a, ms).await;
            return Ok(());
        }
        let st = self.state.lock().unwrap().clone();
        if st.current.is_none() || self.radio_session().is_some() {
            return Ok(());
        }
        let now = match (st.status, self.engine.position()) {
            (Status::Playing, Some((_, ms))) => ms,
            _ => st.position_ms,
        };
        self.seek(now.saturating_add_signed(ms)).await
    }

    /// Do what a key is assigned to.
    pub async fn remote_do(self: &Arc<Self>, action: &str) -> Result<(), PlayerError> {
        let video = self.active_video();
        let no_video = || PlayerError::BadRequest("no video is playing".into());
        match action {
            "none" => Ok(()),
            "play_pause" => self.toggle(true).await,
            "stop" => {
                self.stop().await;
                Ok(())
            }
            "next" => self.next().await,
            "previous" => self.previous().await,
            "seek_back" | "seek_forward" | "seek_back_minute" | "seek_forward_minute" => {
                let step: i64 = if action.ends_with("_minute") { 60_000 } else { 10_000 };
                let ms = if action.starts_with("seek_forward") { step } else { -step };
                self.remote_seek(video.as_ref(), ms).await
            }
            "volume_up" => self.volume("up", None).await,
            "volume_down" => self.volume("down", None).await,
            "mute" => self.volume("mute", None).await,
            "channel_up" | "channel_down" => {
                let step = if action == "channel_up" { 1 } else { -1 };
                if video.is_none() && self.radio_session().is_some() {
                    self.radio_play(radio_ctl::RadioPick::Step(step), true).await
                } else if self.tv_enabled() {
                    self.tv_step(step).await
                } else {
                    Ok(())
                }
            }
            "guide" => self.screen_guide_toggle().await,
            "teletext" => self.teletext_toggle().await,
            "picture" => {
                let off = self.videos.as_ref().is_some_and(|v| v.picture_off.load(std::sync::atomic::Ordering::SeqCst));
                self.video_picture(off).await
            }
            "subtitles" | "audio_track" => {
                let a = video.ok_or_else(no_video)?;
                let what = if action == "subtitles" { "sub" } else { "audio" };
                a.mpv.command(json!(["no-osd", "cycle", what])).await.map_err(|e| PlayerError::Video(e.to_string()))?;
                a.mpv.show_track(what).await;
                if what == "audio" {
                    a.mpv.reopen_audio_soon();
                }
                Ok(())
            }
            "deinterlace" | "aspect" | "zoom" | "quality" => self.video_view(action, "cycle").await,
            "info" => {
                let a = video.ok_or_else(no_video)?;
                a.mpv.toggle_info().await.map_err(|e| PlayerError::Video(e.to_string()))?;
                self.emit_status();
                Ok(())
            }
            "channel_previous" => self.tv_play(tv_ctl::Pick::Previous, true).await,
            "tv_power" => self.tv_power(None).await,
            "osd" => {
                let a = video.ok_or_else(no_video)?;
                a.mpv.show_progress().await;
                Ok(())
            }
            "shuffle" => {
                let on = !self.state.lock().unwrap().shuffle;
                self.set_options(Options { shuffle: Some(on), ..Default::default() }).await
            }
            "repeat" => {
                let next = match self.state.lock().unwrap().repeat {
                    Repeat::Off => Repeat::All,
                    Repeat::All => Repeat::One,
                    Repeat::One => Repeat::Off,
                };
                self.set_options(Options { repeat: Some(next), ..Default::default() }).await
            }
            a => match info_ctl::action_page(a) {
                Some(n) => self.info_toggle(n).await,
                None => Err(PlayerError::BadRequest(format!("no action {a}"))),
            },
        }
    }

    /// Switch the TV on (`Some(true)`), to standby (`Some(false)`) or the
    /// other way round (`None`) by HDMI-CEC (0.8.27, a remote control's
    /// power key; since 0.8.33 also the app's button). On: the TV shows
    /// the player, and what `[cec] tv_on` or `tv_on_idle` says starts, as
    /// when it is switched on with its own remote; with nothing on, also if
    /// the TV was on already (0.8.39). To standby: as when the
    /// TV goes off by itself, what plays pauses or stops
    /// (`[cec] on_tv_standby`), but the TV is not woken again.
    pub async fn tv_power(self: &Arc<Self>, on: Option<bool>) -> Result<(), PlayerError> {
        let Some(cec) = self.power.cec().cloned() else {
            return Err(PlayerError::BadRequest("no HDMI-CEC: the TV cannot be switched".into()));
        };
        let c = cec.clone();
        let state =
            tokio::task::spawn_blocking(move || c.tv_power()).await.map_err(|e| PlayerError::Video(e.to_string()))?;
        // Going off as we told it: it may still say it is on.
        let going_off = self.tv.lock().unwrap().sent_off.map(|t| t.elapsed()).filter(|t| *t < tvpower_ctl::GOING_OFF);
        let is_on = going_off.is_none() && state.as_ref().is_ok_and(|s| s.is_on());
        if on.unwrap_or(!is_on) {
            if is_on && cec.state().we_are_active() && self.what_is_on().is_some() {
                return Ok(());
            }
            let wait = going_off.map_or(std::time::Duration::ZERO, |t| tvpower_ctl::GOING_OFF - t);
            return self.tv_switch_on(!is_on, wait).await;
        }
        // Off already: nothing to do. A TV that does not say gets the
        // standby anyway.
        if matches!(&state, Ok(s) if !s.is_on()) || matches!(state, Err(prmp_cec::Error::NotConnected)) {
            tracing::info!("the TV is off already");
            self.emit_status(); // the apps may not know yet
            return Ok(());
        }
        tracing::info!("switching the TV to standby, as asked");
        // As after a key of its remote: `rewake` does not undo it.
        self.tv.lock().unwrap().last_key = Some(Instant::now());
        let c = cec.clone();
        let r = tokio::task::spawn_blocking(move || c.standby(LA_TV)).await;
        match r {
            Ok(Ok(())) => {
                // The apps show it at once, not when the TV says so.
                cec.assume_tv(prmp_cec::PowerStatus::ToStandby);
                self.tv.lock().unwrap().sent_off = Some(Instant::now());
                self.power.tv_went_off();
                self.on_tv_off(tvpower_ctl::Away::Standby(None)).await;
                self.emit_status();
                Ok(())
            }
            Ok(Err(e)) => Err(PlayerError::Video(format!("CEC: the TV did not take the standby: {e}"))),
            Err(e) => Err(PlayerError::Video(e.to_string())),
        }
    }

    /// Change a picture setting of the video playing (see
    /// [`crate::video::view`]).
    pub async fn video_view(&self, what: &str, value: &str) -> Result<(), PlayerError> {
        let a = self.active_video().ok_or_else(|| PlayerError::BadRequest("no video is playing".into()))?;
        let r = a.mpv.set_view(what, value).await;
        self.emit_status();
        let v = r.map_err(|e| match e {
            crate::video::mpv::MpvError::Command(m) => PlayerError::BadRequest(m),
            e => PlayerError::Video(e.to_string()),
        })?;
        tracing::info!("video: {what} {v}");
        Ok(())
    }

    /// Sound later (positive) or earlier than the picture, in ms.
    pub async fn video_audio_delay(&self, ms: i64) -> Result<(), PlayerError> {
        let a = self.active_video().ok_or_else(|| PlayerError::BadRequest("no video is playing".into()))?;
        let r = a.mpv.set_audio_delay(ms).await;
        self.emit_status();
        r.map_err(|e| PlayerError::Video(e.to_string()))
    }

    /// mpv's statistics on the TV, on or off.
    pub async fn video_info(&self, on: bool) -> Result<(), PlayerError> {
        let a = self.active_video().ok_or_else(|| PlayerError::BadRequest("no video is playing".into()))?;
        if a.mpv.view().info != on {
            a.mpv.toggle_info().await.map_err(|e| PlayerError::Video(e.to_string()))?;
        }
        self.emit_status();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_wait_for_a_start_unless_they_mean_the_same() {
        // OK is the guide with a channel on, but Play with nothing on.
        assert!(waits_for_start(key::SELECT, None, true));
        assert!(waits_for_start(key::EXIT, None, true));
        assert!(!waits_for_start(key::VOLUME_UP, None, true));
        assert!(!waits_for_start(key::STOP, None, false));
        // Steps go on from the channel about to start, but not from a film.
        assert!(!waits_for_start(key::CHANNEL_UP, None, true));
        assert!(waits_for_start(key::UP, None, false));
        // What the user assigned counts.
        assert!(waits_for_start(key::UP, Some("guide"), true));
        assert!(!waits_for_start(key::SELECT, Some("channel_down"), true));
        assert!(!waits_for_start(key::SELECT, Some("mute"), false));
    }

    #[test]
    fn key_assignments_are_checked() {
        let m = |k: &str, a: &str| std::collections::BTreeMap::from([(k.to_string(), a.to_string())]);
        assert!(check_keys(&m("up", "zoom")).is_ok());
        assert!(check_keys(&m("select", "default")).is_ok());
        assert!(check_keys(&m("red", "teletext")).is_ok());
        assert!(check_keys(&m("purple", "zoom")).is_err());
        assert!(check_keys(&m("up", "launch")).is_err());
        assert_eq!(key_name(key::VOLUME_UP), Some("volume_up"));
        assert_eq!(key_name(key::PLAY), None);
        assert!(check_keys(&m("app1", "tv_power")).is_ok());
        assert_eq!(key_code("subtitles"), Some(crate::input::SUBTITLES));
        // Every name and code once.
        let names: std::collections::BTreeSet<_> = KEYS.iter().map(|k| k.0).collect();
        let codes: std::collections::BTreeSet<_> = KEYS.iter().map(|k| k.1).collect();
        assert_eq!((names.len(), codes.len()), (KEYS.len(), KEYS.len()));
    }
}
