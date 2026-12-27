//! The programme guide on the TV screen (see [`crate::screen_guide`]):
//! opened with the remote's OK key while a channel plays (or its guide
//! key, or a key assigned to it), drawn by prmpd into the mpv showing the
//! channel. While it is open the arrow, OK and Back keys are the guide's;
//! Info and the yellow key open the highlighted programme's details, green
//! shows the evening, blue one channel's programmes, then the illustrated
//! guide ([`super::guide_page_ctl`]), red or the Record key records the
//! highlighted programme (0.8.53), and fast forward and rewind go by a day;
//! any other key closes it and does what it always does. It closes by itself after [`IDLE`], [`PLANNING`] or [`READING`].

use super::layer_ctl::Kind;
use super::*;
use crate::screen_guide::{Key, Outcome, Row, Screen, View, When};
use crate::video::mpv::{Mpv, Overlay};
use crate::words::Lang;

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
    pub(super) mpv: Arc<Mpv>,
}

impl Open {
    /// It closes this long after the last key.
    fn stays(&self) -> Duration {
        if self.screen.details.is_some() {
            READING
        } else if (self.screen.view, self.screen.when) == (View::Channels, When::Now) {
            IDLE
        } else {
            PLANNING
        }
    }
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
        key::EXIT => GuideKey::Key(Key::Back),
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
    /// The language on the TV: German if the preferred languages say so.
    pub fn lang(&self) -> Lang {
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

    /// Draw the guide until it is closed: after a key, every minute, and
    /// when recordings change (0.8.58; before, after a key only).
    async fn screen_guide_run(self: Arc<Self>, id: u64) {
        let _one = self.layers.running.lock().await;
        let mut on: Option<Arc<Mpv>> = None;
        let mut drawn = String::new();
        loop {
            let (rows, guide) = self.guide_rows().unwrap_or_default();
            let playing = self.guide_target().map(|t| t.0);
            let planned = self.guide_planned();
            let lang = self.lang();
            let now = crate::clock::now();
            let Some((mpv, ass, left)) = self.layer_of(id, |o: &mut Open, c| {
                o.screen.refresh(rows, guide, playing, now);
                o.screen.planned = planned;
                (o.mpv.clone(), o.screen.render(now, lang), o.stays().saturating_sub(c.touched.elapsed()))
            }) else {
                break;
            };
            if left.is_zero() {
                self.layer_end(id);
                break;
            }
            if ass != drawn {
                if let Err(e) = mpv.draw(Overlay::Guide, &ass, (crate::ass::WIDTH, crate::ass::HEIGHT)).await {
                    tracing::warn!("TV guide on the TV: mpv: {e}");
                    self.layer_end(id);
                    break;
                }
                (on, drawn) = (Some(mpv), ass);
            }
            let minute = Duration::from_secs((60 - now.rem_euclid(60)) as u64);
            tokio::select! {
                _ = self.layers.poke.notified() => {}
                _ = tokio::time::sleep(left.min(minute)) => {}
            }
        }
        if let Some(mpv) = on {
            mpv.wipe(Overlay::Guide).await;
        }
    }

    /// Open the guide over the channel playing (with none, start the
    /// channel watched last first), at that channel or at another, now or
    /// at another time.
    pub async fn screen_guide_show(
        self: &Arc<Self>,
        channel: Option<i64>,
        at: Option<i64>,
        force: bool,
    ) -> Result<(), PlayerError> {
        self.channels()?;
        if self.layer() == Some(Kind::List) {
            return Ok(());
        }
        let (playing, mpv) = self.layer_channel(force).await?;
        let (rows, guide) = self.guide_rows()?;
        if rows.is_empty() {
            return Err(PlayerError::BadRequest("no channels".into()));
        }
        let now = crate::clock::now();
        let mut screen = Screen::new(rows, guide, Some(playing), now);
        if channel.is_some() || at.is_some() {
            screen.go_to(channel.unwrap_or(playing), at, now);
        }
        if let Some(id) = self.layer_open(Open { screen, mpv }) {
            tokio::spawn(self.clone().screen_guide_run(id));
        }
        Ok(())
    }

    /// A key for the guide shown, whichever it is; with none, nothing.
    pub async fn guide_press(self: &Arc<Self>, k: Key) -> Result<(), PlayerError> {
        if self.layer() == Some(Kind::Illustrated) {
            return self.guide_page_key(k).await;
        }
        let now = crate::clock::now();
        let Some((outcome, chosen)) = self.layer_with(|o: &mut Open, c| {
            c.touched = Instant::now();
            let outcome = o.screen.key(k, now);
            (outcome, o.screen.highlighted(now).map(|(id, p)| (id, p.clone())))
        }) else {
            return Ok(());
        };
        match outcome {
            Outcome::Record => {
                if let Some((channel, p)) = chosen {
                    self.guide_record(channel, &p)?;
                }
            }
            Outcome::Illustrated(channel, at) => self.guide_page_show(Some(channel), at, true).await?,
            Outcome::Redraw => {}
            Outcome::Close => self.layer_close(),
            Outcome::Switch(id) => {
                self.layer_close();
                self.tv_play(tv_ctl::Pick::Id(id), true).await?;
            }
        }
        self.layer_poke();
        Ok(())
    }

    /// Open the guide, or close it if open (the guide key).
    pub async fn screen_guide_toggle(self: &Arc<Self>) -> Result<(), PlayerError> {
        if self.layer() == Some(Kind::List) {
            self.layer_close();
            return Ok(());
        }
        self.screen_guide_show(None, None, true).await
    }

    /// A remote key (by CEC code) for the guide shown, whichever it is. The
    /// guide key closes both (0.8.57; before, it opened the list from the
    /// illustrated one, for which it started live TV).
    pub(super) async fn guide_remote(self: &Arc<Self>, code: u8) {
        match guide_key(code, self.records()) {
            Some(GuideKey::Key(k)) => {
                if let Err(e) = self.guide_press(k).await {
                    tracing::info!("TV guide, key {code:#04x}: {e}");
                }
            }
            Some(GuideKey::Toggle) => self.layer_close(),
            None => {}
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
