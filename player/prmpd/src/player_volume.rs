//! The volume on the TV when it changes (0.8.33, `[audio] volume_on_tv`):
//! a card over the video or the web page. The player's own volume has a
//! level. With CEC the TV or soundbar is asked for its level; many do not
//! answer, and then the card says only what was pressed. Music and radio
//! have no picture to show it on.

use super::*;
use crate::power::VolumeCmd;
use crate::screen_guide::Lang;
use crate::video::card::Card;

/// The card stays this long after the last change.
const SHOWN_MS: u64 = 2000;

/// A device gets this long to act on the key before it is asked.
const SETTLE: Duration = Duration::from_millis(150);

/// Volume keys sent by CEC whose level is being asked for.
#[derive(Debug, Default)]
pub(super) struct VolumeKeys {
    /// Counts the keys, so that the last one's level is shown.
    sent: u64,
    /// A task is asking; it takes later keys along.
    asking: bool,
}

/// What the card says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shown {
    Level {
        level: u8,
        muted: bool,
        /// The player's own level on top of the TV's (with CEC).
        own: bool,
    },
    /// Level unknown: the key.
    Key(VolumeCmd),
}

impl Shown {
    /// (heading, text, level for the bar)
    fn words(self, lang: Lang) -> (&'static str, String, Option<u8>) {
        let w = lang.words();
        match self {
            Shown::Level { muted: true, own, .. } => {
                (if own { w.player_volume } else { w.volume }, w.muted.to_string(), None)
            }
            Shown::Level { level, own, .. } => {
                (if own { w.player_volume } else { w.volume }, level.to_string(), Some(level))
            }
            Shown::Key(c) => {
                let text = match c {
                    VolumeCmd::Up => w.louder,
                    VolumeCmd::Down => w.quieter,
                    VolumeCmd::Mute => w.mute_key,
                };
                (w.volume, text.to_string(), None)
            }
        }
    }
}

impl Player {
    /// Whether volume changes are to be shown, and there is a picture.
    fn volume_shows(&self) -> bool {
        self.state.lock().unwrap().volume_on_tv.unwrap_or(self.cfg.audio.volume_on_tv)
            && (self.active_video().is_some() || self.web_session().is_some() || self.info_open())
    }

    async fn show_volume(&self, s: Shown) {
        let (kicker, text, level) = s.words(self.guide_lang());
        if self.info_message(kicker, &text, level, SHOWN_MS) {
        } else if let Some(a) = self.active_video() {
            a.mpv.show_card(&Card::volume(kicker, &text, level), SHOWN_MS).await;
        } else if let Some(w) = self.web_session() {
            w.browser.show_message(kicker, &text, level, SHOWN_MS).await;
        }
    }

    /// The player's own volume, after it changed.
    pub(super) async fn show_player_volume(&self) {
        if !self.volume_shows() {
            return;
        }
        let kind = self.volume_kind();
        let (level, muted) = self.state.lock().unwrap().player_volume(kind);
        self.show_volume(Shown::Level { level, muted, own: kind != VolumeKind::Software }).await;
    }

    /// The TV or soundbar took a volume key: its level, if it says so.
    pub(super) fn show_volume_key(self: &Arc<Self>, key: VolumeCmd) {
        if !self.volume_shows() {
            return;
        }
        let expect = self.power.volume_level_expected();
        // One task asks at a time and takes later keys along.
        let ask = expect != Some(false) && {
            let mut k = self.volume_keys.lock().unwrap();
            k.sent += 1;
            !std::mem::replace(&mut k.asking, true)
        };
        let p = self.clone();
        tokio::spawn(async move {
            // Not known to answer: the key at once, the level when it comes.
            if expect != Some(true) {
                p.show_volume(Shown::Key(key)).await;
            }
            if !ask {
                return;
            }
            loop {
                let seen = p.volume_keys.lock().unwrap().sent;
                tokio::time::sleep(SETTLE).await;
                let power = p.power.clone();
                let level = tokio::task::spawn_blocking(move || power.volume_level_blocking()).await.ok().flatten();
                match level {
                    Some((level, muted)) => p.show_volume(Shown::Level { level, muted, own: false }).await,
                    None if expect == Some(true) => p.show_volume(Shown::Key(key)).await,
                    None => {}
                }
                let gave_up = p.power.volume_level_expected() == Some(false);
                let mut k = p.volume_keys.lock().unwrap();
                if k.sent == seen || gave_up {
                    k.asking = false;
                    return;
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_card_says() {
        let level = |level, muted, own| Shown::Level { level, muted, own }.words(Lang::En);
        assert_eq!(level(35, false, false), ("Volume", "35".into(), Some(35)));
        assert_eq!(level(0, false, false), ("Volume", "0".into(), Some(0)));
        assert_eq!(level(80, false, true), ("Player volume", "80".into(), Some(80)));
        assert_eq!(level(80, true, false), ("Volume", "Muted".into(), None));
        assert_eq!(Shown::Key(VolumeCmd::Up).words(Lang::De), ("Lautstärke", "Lauter".into(), None));
        assert_eq!(Shown::Key(VolumeCmd::Mute).words(Lang::En), ("Volume", "Mute on or off".into(), None));
    }
}
