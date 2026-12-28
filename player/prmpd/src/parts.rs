//! The parts of the player that can be switched off, and the one way to say
//! that one is: `404` with a code of its own (docs/API.md), and the setting
//! that switches it on.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Music,
    /// The film library.
    Videos,
    LiveTv,
    Recordings,
    Online,
    Mediathek,
    Radio,
    Web,
    Info,
    Photos,
    Lights,
}

impl Part {
    /// The code, the name with its verb, and the setting.
    fn words(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Part::Music => ("no_music", "the music library is", "[music] enabled"),
            Part::Videos => ("no_videos", "films are", "[video] enabled"),
            Part::LiveTv => ("no_tv", "live TV is", "[live_tv] enabled"),
            Part::Recordings => ("no_recordings", "recording is", "[recordings] enabled"),
            Part::Online => ("no_online_video", "online videos are", "[online_video] enabled"),
            Part::Mediathek => ("no_mediathek", "the Mediathek search is", "[online_video] mediathek"),
            Part::Radio => ("no_radio", "internet radio is", "[radio] enabled"),
            Part::Web => ("no_web", "web pages are", "[web] enabled"),
            Part::Info => ("no_info_pages", "information pages are", "[info_pages] enabled"),
            Part::Photos => ("no_photos", "photos are", "[photos] enabled"),
            Part::Lights => ("no_lights", "the lights are", "[lights] enabled"),
        }
    }
}

/// That part is switched off on this player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Off(pub Part);

impl Off {
    pub fn code(self) -> &'static str {
        self.0.words().0
    }
}

impl std::fmt::Display for Off {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (_, what, setting) = self.0.words();
        write!(f, "{what} switched off on the player ({setting} = false)")
    }
}

impl std::error::Error for Off {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_is_off() {
        assert_eq!(Off(Part::Radio).code(), "no_radio");
        let text = Off(Part::LiveTv).to_string();
        assert_eq!(text, "live TV is switched off on the player ([live_tv] enabled = false)");
    }
}
