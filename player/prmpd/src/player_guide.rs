//! The programme guide on the TV screen (see [`crate::screen_guide`]):
//! opened with the remote's OK key while a channel plays (or its guide
//! key, or a key assigned to it), drawn by prmpd into the mpv showing the
//! channel. While it is open the arrow, OK and Back keys are the guide's;
//! Info and the yellow key open the highlighted programme's details, green
//! shows the evening, blue one channel's programmes, then the illustrated
//! guide ([`super::guide_page_ctl`]), red or the Record key records the
//! highlighted programme (0.8.53), and fast forward and rewind go by a day;
//! any other key closes it and does what it always does. It closes by itself after [`IDLE`], [`PLANNING`] or [`READING`].

use super::*;
use crate::screen_guide::{Key, Lang, Outcome, Row, Screen, View, When};
use crate::video::mpv::Mpv;

/// The id of mpv's on-screen overlay the guide is drawn into.
const OVERLAY: u64 = 47;

/// The guide closes this long after the last key.
pub const IDLE: Duration = Duration::from_secs(30);
/// The same while it shows another time or one channel's programmes: more
/// to look through (0.8.36).
pub const PLANNING: Duration = Duration::from_secs(60);
/// The same while a programme's details are shown: they take a while to read.
pub const READING: Duration = Duration::from_secs(180);

/// The guide on the screen: what it shows, and the mpv it is drawn into.
pub struct Open {
    screen: Screen,
    mpv: Arc<Mpv>,
    /// Counts keys, for closing after [`IDLE`].
    seq: u64,
}

/// What the guides do with a remote key (by CEC code), if anything;
/// `records`: the player does.
pub fn guide_key(code: u8, records: bool) -> Option<GuideKey> {
    Some(match code {
        key::UP => GuideKey::Key(Key::Up),
        key::DOWN => GuideKey::Key(Key::Down),
        key::CHANNEL_UP => GuideKey::Key(Key::PageUp),
        key::CHANNEL_DOWN => GuideKey::Key(Key::PageDown),
        key::LEFT => GuideKey::Key(Key::Left),
        key::RIGHT => GuideKey::Key(Key::Right),
        key::SELECT => GuideKey::Key(Key::Ok),
        key::EXIT | key::AN_RETURN => GuideKey::Key(Key::Back),
        // Not every TV passes Info on; most pass the colour keys.
        key::DISPLAY_INFORMATION | key::F4_YELLOW => GuideKey::Key(Key::Info),
        key::F3_GREEN => GuideKey::Key(Key::Evening),
        key::F1_BLUE => GuideKey::Key(Key::Channel),
        key::F2_RED | crate::keys::RECORD if records => GuideKey::Key(Key::Record),
        key::REWIND | key::BACKWARD => GuideKey::Key(Key::DayBack),
        key::FAST_FORWARD | key::FORWARD => GuideKey::Key(Key::DayForward),
        key::ELECTRONIC_PROGRAM_GUIDE | key::AN_CHANNELS_LIST => GuideKey::Toggle,
        _ => return None,
    })
}

/// A key while the guide is open: one of its own, or the one that opened it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuideKey {
    Key(Key),
    Toggle,
}

impl Player {
    /// The words of the guide: German if the preferred languages say so.
    pub(super) fn guide_lang(&self) -> Lang {
        Lang::from_languages(&self.cfg.mpv.audio_languages, &self.cfg.mpv.subtitle_languages)
    }

    /// The visible channels, and the guide.
    pub(super) fn guide_rows(&self) -> Result<(Vec<Row>, Arc<crate::tv_guide::Guide>), PlayerError> {
        let ch = self.channels()?;
        let list = ch.list().map_err(|e| PlayerError::Video(e.to_string()))?;
        let rows = list.into_iter().filter(|c| !c.hidden).map(|c| Row { id: c.id, number: c.number, name: c.name });
        Ok((rows.collect(), ch.guide.get()))
    }

    /// The channel playing and its mpv, if live TV is on the screen.
    pub(super) fn guide_target(&self) -> Option<(i64, Arc<Mpv>)> {
        let a = self.active_video()?;
        let id = a.channel.as_ref()?.id;
        (!a.mpv.has_exited()).then_some((id, a.mpv))
    }

    /// Whether the guide is open on the channel playing. A guide whose
    /// channel ended (stopped, another video) is forgotten here.
    pub fn screen_guide_open(&self) -> bool {
        let mut g = self.screen_guide.lock().unwrap();
        let live = match (g.as_ref(), self.guide_target()) {
            (Some(o), Some((_, mpv))) => Arc::ptr_eq(&o.mpv, &mpv),
            _ => false,
        };
        if !live && g.take().is_some() {
            self.guide_menu(false);
        }
        live
    }

    /// Tell the TV (CEC) that a menu is shown, so it passes the keys on.
    pub(super) fn guide_menu(&self, on: bool) {
        if let Some(cec) = self.power.cec()
            && let Err(e) = cec.set_menu(on)
        {
            tracing::debug!("CEC menu status: {e}");
        }
    }

    /// Draw the guide as it is now (after refreshing its contents).
    async fn guide_draw(self: &Arc<Self>) {
        let (rows, guide) = self.guide_rows().unwrap_or_default();
        let playing = self.guide_target().map(|t| t.0);
        let planned = self.guide_planned();
        let lang = self.guide_lang();
        let drawn = {
            let mut g = self.screen_guide.lock().unwrap();
            g.as_mut().map(|o| {
                let now = crate::tv_guide::now();
                o.screen.refresh(rows, guide, playing, now);
                o.screen.planned = planned;
                let ass = o.screen.render(now, lang);
                let idle = if o.screen.details.is_some() {
                    READING
                } else if (o.screen.view, o.screen.when) == (View::Channels, When::Now) {
                    IDLE
                } else {
                    PLANNING
                };
                (o.mpv.clone(), ass, o.seq, idle)
            })
        };
        let Some((mpv, ass, seq, idle_after)) = drawn else { return };
        let r = mpv
            .command(json!({
                "name": "osd-overlay",
                "id": OVERLAY,
                "format": "ass-events",
                "data": ass,
                "res_x": crate::screen_guide::WIDTH,
                "res_y": crate::screen_guide::HEIGHT,
                "z": 10,
            }))
            .await;
        if let Err(e) = r {
            tracing::warn!("TV guide on the screen: mpv: {e}");
        }
        // Closes by itself unless another key comes.
        let p = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(idle_after).await;
            let idle = p.screen_guide.lock().unwrap().as_ref().is_some_and(|o| o.seq == seq);
            if idle {
                p.screen_guide_close().await;
            }
        });
    }

    /// Open the guide over the channel playing (with none, start the
    /// channel watched last first), at that channel or at `to`: another
    /// one, and a time.
    pub async fn screen_guide_show(self: &Arc<Self>, to: Option<(i64, Option<i64>)>) -> Result<(), PlayerError> {
        self.channels()?;
        if self.screen_guide_open() {
            return Ok(());
        }
        if self.guide_target().is_none() {
            self.tv_play(tv_ctl::Pick::Last, true).await?;
        }
        let (playing, mpv) = self.guide_target().ok_or_else(|| PlayerError::Video("no channel plays".into()))?;
        if self.teletext_open() {
            self.teletext_hide().await;
        }
        self.page_hide();
        let (rows, guide) = self.guide_rows()?;
        if rows.is_empty() {
            return Err(PlayerError::BadRequest("no channels".into()));
        }
        {
            let mut g = self.screen_guide.lock().unwrap();
            let seq = g.as_ref().map(|o| o.seq + 1).unwrap_or(1);
            let now = crate::tv_guide::now();
            let mut screen = Screen::new(rows, guide, Some(playing), now);
            if let Some((channel, at)) = to {
                screen.go_to(channel, at, now);
            }
            *g = Some(Open { screen, mpv, seq });
        }
        tracing::info!("TV guide on the screen");
        self.guide_menu(true);
        self.guide_draw().await;
        Ok(())
    }

    /// Close the guide (if open).
    pub async fn screen_guide_close(&self) {
        let Some(o) = self.screen_guide.lock().unwrap().take() else { return };
        let _ = o.mpv.command(json!({"name": "osd-overlay", "id": OVERLAY, "format": "none", "data": ""})).await;
        self.guide_menu(false);
    }

    /// The channel in `mpv` ended: the guide drawn into it is gone too.
    pub(super) fn screen_guide_forget(&self, mpv: &Arc<Mpv>) {
        let mut g = self.screen_guide.lock().unwrap();
        if g.as_ref().is_some_and(|o| Arc::ptr_eq(&o.mpv, mpv)) {
            g.take();
            self.guide_menu(false);
        }
    }

    /// A key for the open guide. Returns whether it is still open.
    pub async fn screen_guide_key(self: &Arc<Self>, k: Key) -> Result<bool, PlayerError> {
        if !self.screen_guide_open() {
            return Ok(false);
        }
        let (outcome, chosen) = {
            let mut g = self.screen_guide.lock().unwrap();
            let Some(o) = g.as_mut() else { return Ok(false) };
            o.seq += 1;
            let now = crate::tv_guide::now();
            let outcome = o.screen.key(k, now);
            (outcome, o.screen.highlighted(now).map(|(id, p)| (id, p.clone())))
        };
        match outcome {
            Outcome::Record => {
                let done = chosen.map_or(Ok(()), |(channel, p)| self.guide_record(channel, &p));
                self.guide_draw().await;
                done.map(|_| true)
            }
            Outcome::Illustrated(channel, at) => {
                self.guide_page_show(Some(channel), at, true).await?;
                Ok(false)
            }
            Outcome::Redraw => {
                self.guide_draw().await;
                Ok(true)
            }
            Outcome::Close => {
                self.screen_guide_close().await;
                Ok(false)
            }
            Outcome::Switch(id) => {
                self.screen_guide_close().await;
                self.tv_play(tv_ctl::Pick::Id(id), true).await?;
                Ok(false)
            }
        }
    }

    /// Open the guide, or close it if open (the guide key).
    pub async fn screen_guide_toggle(self: &Arc<Self>) -> Result<(), PlayerError> {
        if self.screen_guide_open() {
            self.screen_guide_close().await;
            Ok(())
        } else {
            self.screen_guide_show(None).await
        }
    }

    /// A remote key while the guide may be open: true if the guide took it.
    /// Keys it does not use close it (and then do what they always do).
    pub(super) async fn screen_guide_remote(self: &Arc<Self>, code: u8) {
        let r = match guide_key(code, self.records()) {
            Some(GuideKey::Key(k)) => self.screen_guide_key(k).await.map(|_| ()),
            Some(GuideKey::Toggle) => self.screen_guide_toggle().await,
            None => return,
        };
        if let Err(e) = r {
            tracing::info!("TV guide, key {code:#04x}: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_keys_in_the_guide() {
        assert_eq!(guide_key(key::UP, true), Some(GuideKey::Key(Key::Up)));
        assert_eq!(guide_key(key::CHANNEL_DOWN, true), Some(GuideKey::Key(Key::PageDown)));
        assert_eq!(guide_key(key::AN_RETURN, true), Some(GuideKey::Key(Key::Back)));
        assert_eq!(guide_key(key::ELECTRONIC_PROGRAM_GUIDE, true), Some(GuideKey::Toggle));
        assert_eq!(guide_key(key::DISPLAY_INFORMATION, true), Some(GuideKey::Key(Key::Info)));
        assert_eq!(guide_key(key::F4_YELLOW, true), Some(GuideKey::Key(Key::Info)));
        assert_eq!(guide_key(key::F3_GREEN, true), Some(GuideKey::Key(Key::Evening)));
        assert_eq!(guide_key(key::F1_BLUE, true), Some(GuideKey::Key(Key::Channel)));
        assert_eq!(guide_key(key::FAST_FORWARD, true), Some(GuideKey::Key(Key::DayForward)));
        assert_eq!(guide_key(key::BACKWARD, true), Some(GuideKey::Key(Key::DayBack)));
        assert_eq!(guide_key(key::F2_RED, true), Some(GuideKey::Key(Key::Record)));
        assert_eq!(guide_key(crate::keys::RECORD, true), Some(GuideKey::Key(Key::Record)));
        assert_eq!(guide_key(key::F2_RED, false), None, "opens teletext as always");
        assert_eq!(guide_key(key::NUMBER_0 + 5, true), None, "numbers switch channels as always");
        assert_eq!(guide_key(key::PLAY, true), None);
    }
}
