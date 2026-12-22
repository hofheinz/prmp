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
    ("volume_up", key::VOLUME_UP),
    ("volume_down", key::VOLUME_DOWN),
    ("mute", key::MUTE),
    ("red", key::F2_RED),
    ("green", key::F3_GREEN),
    ("yellow", key::F4_YELLOW),
    ("blue", key::F1_BLUE),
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
    "osd",
    "shuffle",
    "repeat",
];

/// Log a key from the TV that does nothing here (0.8.26), at info the
/// first time each, so the log shows which keys a TV passes on: `vendor`
/// for a key in the TV maker's own code.
pub fn unused_key(code: &[u8], vendor: bool) {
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
    if SEEN.lock().unwrap().insert((vendor, code.to_vec())) {
        tracing::info!("CEC: the TV passed on {what}; it does nothing here");
    } else {
        tracing::debug!("CEC: the TV passed on {what}; it does nothing here");
    }
}

/// The name of a key that can be assigned.
pub fn key_name(code: u8) -> Option<&'static str> {
    KEYS.iter().find(|(_, c)| *c == code).map(|(n, _)| *n)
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
    pub fn cfg_remote_keys(&self) -> bool {
        self.cfg.cec.enabled && self.cfg.cec.remote_keys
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
                    let tv_on = video.as_ref().is_some_and(|a| a.channel.is_some());
                    self.tv_play(if tv_on { tv_ctl::Pick::Step(step) } else { tv_ctl::Pick::Last }, true).await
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
            a => Err(PlayerError::BadRequest(format!("no action {a}"))),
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
    fn key_assignments_are_checked() {
        let m = |k: &str, a: &str| std::collections::BTreeMap::from([(k.to_string(), a.to_string())]);
        assert!(check_keys(&m("up", "zoom")).is_ok());
        assert!(check_keys(&m("select", "default")).is_ok());
        assert!(check_keys(&m("red", "teletext")).is_ok());
        assert!(check_keys(&m("purple", "zoom")).is_err());
        assert!(check_keys(&m("up", "launch")).is_err());
        assert_eq!(key_name(key::VOLUME_UP), Some("volume_up"));
        assert_eq!(key_name(key::PLAY), None);
    }
}
