//! Teletext in the player (0.8.16, see [`crate::teletext`]): the pages of
//! the channel playing for the app, and a page drawn on the TV into the
//! mpv showing the channel, like the guide. While it is shown the remote's
//! digits choose a page, up and down (and the channel keys) step through
//! the pages, left and right through the subpages, the colour keys follow
//! the page's links (without links, red and green step back and forward),
//! OK switches between the page on black and over the picture, and Back
//! (or the teletext key a second time) closes it. Other keys close it and
//! do what they always do.

use super::*;
use crate::screen_guide::Lang;
use crate::teletext::draw::{self, Mode};
use crate::teletext::{Session, State, View};
use crate::video::mpv::Mpv;
use prmp_teletext::page::text_row;

/// The id of mpv's on-screen overlay the page is drawn into (the guide
/// has 47).
const OVERLAY: u64 = 45;
/// While shown, the page is drawn again when it changes; checked this often.
const REFRESH: Duration = Duration::from_millis(1000);
/// Digits typed are given up after so long without another.
const ENTRY_WAIT: Duration = Duration::from_secs(10);

/// The page on the TV.
pub struct Shown {
    mpv: Arc<Mpv>,
    session: Arc<Session>,
    page: u16,
    /// The subpage chosen; `None`: as they come.
    sub: Option<u16>,
    /// Digits typed so far, and when the last one came.
    entry: String,
    typed: Instant,
    mode: Mode,
    reveal: bool,
    /// The page as drawn last, to draw only changes.
    drawn: String,
    /// The subpages of the page shown, for left and right.
    subpages: Vec<u16>,
    links: [Option<u16>; 5],
    /// Counts shows, so that the refresh of an earlier one stops.
    id: u64,
}

/// What a key does while a page is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TtxKey {
    Digit(u8),
    Up,
    Down,
    Left,
    Right,
    /// Red, green, yellow, blue.
    Colour(usize),
    /// OK: on black or over the picture.
    Mode,
    /// The teletext key: over the picture, then closed.
    Text,
    /// The last digit typed goes; with none, the page closes.
    Back,
}

/// The teletext meaning of a remote key (by CEC code), if any.
pub fn ttx_key(code: u8) -> Option<TtxKey> {
    Some(match code {
        key::NUMBER_0..=key::NUMBER_9 => TtxKey::Digit(code - key::NUMBER_0),
        key::UP | key::CHANNEL_UP => TtxKey::Up,
        key::DOWN | key::CHANNEL_DOWN => TtxKey::Down,
        key::LEFT => TtxKey::Left,
        key::RIGHT => TtxKey::Right,
        key::F2_RED => TtxKey::Colour(0),
        key::F3_GREEN => TtxKey::Colour(1),
        key::F4_YELLOW => TtxKey::Colour(2),
        key::F1_BLUE => TtxKey::Colour(3),
        key::SELECT => TtxKey::Mode,
        key::DATA => TtxKey::Text,
        key::EXIT => TtxKey::Back,
        _ => return None,
    })
}

/// Keys that open teletext while a channel plays (unless assigned).
pub fn opens_teletext(code: u8) -> bool {
    matches!(code, key::DATA | key::F1_BLUE | key::F2_RED | key::F3_GREEN | key::F4_YELLOW)
}

/// The page number typed, once it has three digits; `None` before (or
/// for a number that is no page).
pub fn typed(entry: &mut String, d: u8) -> Option<u16> {
    if entry.is_empty() && !(1..=8).contains(&d) {
        return None;
    }
    entry.push(char::from(b'0' + d));
    if entry.len() < 3 {
        return None;
    }
    let n = entry.parse().ok();
    entry.clear();
    n
}

/// The words on the TV while a page is not there.
fn waiting_words(lang: Lang, v: &View, state: State, message: Option<&str>) -> String {
    let de = lang == Lang::De;
    match state {
        State::Starting => if de { "Videotext wird empfangen …" } else { "Receiving teletext …" }.to_string(),
        State::NoTeletext => if de {
            "Der Stream dieses Senders hat keinen Videotext."
        } else {
            "This channel's stream carries no teletext."
        }
        .to_string(),
        State::Ended => format!("{} {}", if de { "Videotext:" } else { "Teletext:" }, message.unwrap_or("")),
        State::Receiving => match v.next {
            Some(n) if de => format!("Seite {} gibt es nicht, nächste: {n}", v.number),
            Some(n) => format!("There is no page {}; next: {n}", v.number),
            None if de => format!("Seite {} wird gesucht …", v.number),
            None => format!("Looking for page {} …", v.number),
        },
    }
}

/// `text` in rows of at most 38 characters (words kept whole).
fn wrapped(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in text.split_whitespace() {
        match out.last_mut() {
            Some(l) if l.chars().count() + 1 + w.chars().count() <= 38 => {
                l.push(' ');
                l.push_str(w);
            }
            _ => out.push(w.chars().take(38).collect()),
        }
    }
    out
}

impl Player {
    /// The channel for teletext: the one asked for, else the one playing.
    fn teletext_channel(&self, id: Option<i64>) -> Result<crate::tv::Channel, PlayerError> {
        let ch = self.channels()?;
        let id = id
            .or_else(|| self.active_video().and_then(|a| a.channel.map(|c| c.id)))
            .ok_or_else(|| PlayerError::BadRequest("no channel plays".into()))?;
        ch.get(id).map_err(|e| PlayerError::Video(e.to_string()))?.ok_or(PlayerError::NoSuchItem)
    }

    /// The teletext session of a channel (the one playing if `None`),
    /// started if need be.
    pub fn teletext_session(&self, channel: Option<i64>) -> Result<Arc<Session>, PlayerError> {
        let ch = self.teletext_channel(channel)?;
        self.teletext.session(&ch, || self.guide_names(ch.id)).map_err(|e| PlayerError::BadRequest(e.to_string()))
    }

    /// The names of the guide channel `channel` is paired with (0.8.24):
    /// its teletext site may be found by them.
    fn guide_names(&self, channel: i64) -> Vec<String> {
        let Ok(chs) = self.channels() else { return Vec::new() };
        let guide = chs.guide.get();
        if guide.guide_channels.is_empty() {
            return Vec::new();
        }
        let list = chs.list().unwrap_or_default();
        let paired = crate::xmltv::Matcher::new(&list).pair_all(&guide.guide_channels);
        crate::xmltv::paired_names(&paired, &guide.guide_channels, channel)
    }

    /// A page of a channel's teletext.
    pub async fn teletext_page(
        &self,
        channel: Option<i64>,
        number: u16,
        sub: Option<u16>,
    ) -> Result<(Arc<Session>, View), PlayerError> {
        if !(100..=899).contains(&number) {
            return Err(PlayerError::BadRequest("pages are 100 to 899".into()));
        }
        let s = self.teletext_session(channel)?;
        let v = self.teletext.page(&s, number, sub).await;
        Ok((s, v))
    }

    /// The page before or after `from` that there is.
    pub async fn teletext_step(&self, channel: Option<i64>, from: u16, up: bool) -> Result<Option<u16>, PlayerError> {
        let s = self.teletext_session(channel)?;
        Ok(self.teletext.step(&s, from.clamp(100, 899), up).await)
    }

    /// Stop collecting for a channel no one looks at and that does not play.
    pub fn teletext_sweep(&self) {
        let playing = self.active_video().and_then(|a| a.channel.map(|c| c.id));
        self.teletext.sweep(playing);
    }

    /// What the TV shows of teletext: `{channel, page, sub, mode}` or null.
    pub fn teletext_shown(&self) -> Value {
        match self.teletext_screen.lock().unwrap().as_ref() {
            Some(s) => json!({"channel": s.session.channel, "page": s.page, "sub": s.sub, "mode": s.mode}),
            None => Value::Null,
        }
    }

    fn teletext_event(&self) {
        let shown = self.teletext_shown();
        self.emit(json!({"type": "teletext", "shown": shown}));
    }

    /// Whether a page is shown over the channel playing. One whose channel
    /// ended or changed is forgotten here (its overlay removed).
    pub fn teletext_open(&self) -> bool {
        let target = self.guide_target();
        let mut t = self.teletext_screen.lock().unwrap();
        let live = match (t.as_ref(), &target) {
            (Some(s), Some((id, mpv))) => Arc::ptr_eq(&s.mpv, mpv) && s.session.channel == *id,
            _ => false,
        };
        if !live && let Some(s) = t.take() {
            let mpv = s.mpv.clone();
            tokio::spawn(async move {
                let _ = mpv.command(json!({"name": "osd-overlay", "id": OVERLAY, "format": "none", "data": ""})).await;
            });
            self.guide_menu(false);
            drop(t);
            self.teletext_event();
        }
        live
    }

    /// Show a page on the TV over the channel playing (with none, the
    /// channel watched last starts first); the guide closes.
    pub async fn teletext_show(
        self: &Arc<Self>,
        page: Option<u16>,
        sub: Option<u16>,
        mode: Option<Mode>,
    ) -> Result<(), PlayerError> {
        self.channels()?;
        if self.guide_target().is_none() {
            self.tv_play(tv_ctl::Pick::Last, true).await?;
        }
        let (channel, mpv) = self.guide_target().ok_or_else(|| PlayerError::Video("no channel plays".into()))?;
        let session = self.teletext_session(Some(channel))?;
        if self.screen_guide_open() {
            self.screen_guide_close().await;
        }
        self.page_hide();
        let page = page.filter(|p| (100..=899).contains(p));
        let (id, open) = {
            let mut t = self.teletext_screen.lock().unwrap();
            let same = t.as_ref().filter(|s| Arc::ptr_eq(&s.mpv, &mpv) && s.session.channel == channel);
            let open = same.is_some();
            let id = same
                .map(|s| s.id)
                .unwrap_or_else(|| self.teletext_shows.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1);
            let (old_page, old_mode) = same.map(|s| (s.page, s.mode)).unzip();
            let page = page.or(old_page).unwrap_or_else(|| session.initial_page());
            *t = Some(Shown {
                mpv,
                session,
                page,
                sub,
                entry: String::new(),
                typed: Instant::now(),
                mode: mode.or(old_mode).unwrap_or(Mode::Page),
                reveal: false,
                drawn: String::new(),
                subpages: vec![],
                links: [None; 5],
                id,
            });
            (id, open)
        };
        if !open {
            tracing::info!("teletext on the TV");
        }
        self.guide_menu(true);
        self.teletext_draw().await;
        self.teletext_event();
        // Drawn again as pages come (subpages, the clock), until closed:
        // by the task of the page shown first (0.8.57; before, one more for
        // every page chosen in the app).
        if open {
            return Ok(());
        }
        let p = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(REFRESH).await;
                let still = p.teletext_open() && p.teletext_screen.lock().unwrap().as_ref().is_some_and(|s| s.id == id);
                if !still {
                    break;
                }
                p.teletext_renew(channel);
                p.teletext_draw().await;
            }
        });
        Ok(())
    }

    /// The page shown reads from a session that ended, or that made way
    /// for another channel looked at in the app: a new one, once it may
    /// start (0.8.57; before, the page stood still until it was opened
    /// again).
    fn teletext_renew(&self, channel: i64) {
        let gone = self.teletext_screen.lock().unwrap().as_ref().is_some_and(|s| self.teletext.renew(&s.session));
        if gone
            && let Ok(new) = self.teletext_session(Some(channel))
            && let Some(s) = self.teletext_screen.lock().unwrap().as_mut()
        {
            s.session = new;
        }
    }

    /// Close the page on the TV (if shown).
    pub async fn teletext_hide(&self) {
        let Some(s) = self.teletext_screen.lock().unwrap().take() else { return };
        let _ = s.mpv.command(json!({"name": "osd-overlay", "id": OVERLAY, "format": "none", "data": ""})).await;
        self.guide_menu(false);
        self.teletext_event();
    }

    /// Draw the page shown, if it changed.
    async fn teletext_draw(&self) {
        let Some((session, page, sub, entry, mode, reveal)) = self.teletext_screen.lock().unwrap().as_mut().map(|s| {
            if s.typed.elapsed() > ENTRY_WAIT {
                s.entry.clear();
            }
            (s.session.clone(), s.page, s.sub, s.entry.clone(), s.mode, s.reveal)
        }) else {
            return;
        };
        let v = self.teletext.page(&session, page, sub).await;
        let mut rows = v.rows.clone();
        if !v.found {
            let (state, message) = session.state();
            for (i, line) in
                wrapped(&waiting_words(self.guide_lang(), &v, state, message.as_deref())).iter().enumerate().take(4)
            {
                rows[3 + i] = text_row(&format!(" {line}"), 7);
            }
        }
        // Digits typed show where the page number is.
        if !entry.is_empty() {
            let typed = format!("{entry:-<3}");
            for (c, ch) in rows[0].iter_mut().skip(1).zip(typed.chars()) {
                c.ch = ch;
                c.fg = 2;
                c.bg = 0;
            }
        }
        let ass = draw::render(&rows, mode, reveal);
        let mpv = {
            let mut t = self.teletext_screen.lock().unwrap();
            let Some(s) = t.as_mut().filter(|s| Arc::ptr_eq(&s.session, &session)) else { return };
            s.subpages = v.subpages.clone();
            s.links = v.links;
            if s.drawn == ass {
                return;
            }
            s.drawn = ass.clone();
            s.mpv.clone()
        };
        let r = mpv
            .command(json!({
                "name": "osd-overlay",
                "id": OVERLAY,
                "format": "ass-events",
                "data": ass,
                "res_x": draw::WIDTH,
                "res_y": draw::HEIGHT,
                "z": 11,
            }))
            .await;
        if let Err(e) = r {
            tracing::warn!("teletext on the TV: mpv: {e}");
            // Tried again with the next look at the page.
            if let Some(s) = self.teletext_screen.lock().unwrap().as_mut() {
                s.drawn.clear();
            }
        }
    }

    /// A key for the page shown.
    async fn teletext_key(&self, k: TtxKey) -> Result<(), PlayerError> {
        let Some((session, page, sub, subpages, links, mode)) = self
            .teletext_screen
            .lock()
            .unwrap()
            .as_ref()
            .map(|s| (s.session.clone(), s.page, s.sub, s.subpages.clone(), s.links, s.mode))
        else {
            return Ok(());
        };
        let mut goto: Option<u16> = None;
        let mut new_sub = sub;
        match k {
            TtxKey::Digit(d) => {
                let mut t = self.teletext_screen.lock().unwrap();
                if let Some(s) = t.as_mut() {
                    goto = typed(&mut s.entry, d);
                    s.typed = Instant::now();
                }
            }
            TtxKey::Up | TtxKey::Down => {
                let up = k == TtxKey::Up;
                let stepped = self.teletext.step(&session, page, up).await;
                goto = Some(stepped.unwrap_or(if up { (page + 1).min(899) } else { (page - 1).max(100) }));
            }
            TtxKey::Left | TtxKey::Right if !subpages.is_empty() => {
                let at = sub.and_then(|s| subpages.iter().position(|x| *x == s)).unwrap_or(0);
                let n = subpages.len();
                let i = if k == TtxKey::Right { (at + 1) % n } else { (at + n - 1) % n };
                new_sub = Some(subpages[i]);
            }
            TtxKey::Left | TtxKey::Right => {}
            TtxKey::Colour(i) => {
                goto = match (links[i], i) {
                    (Some(n), _) => Some(n),
                    (None, 0 | 1) => self.teletext.step(&session, page, i == 1).await,
                    (None, _) => None,
                }
            }
            TtxKey::Mode => {
                if let Some(s) = self.teletext_screen.lock().unwrap().as_mut() {
                    s.mode = if mode == Mode::Page { Mode::Mix } else { Mode::Page };
                }
            }
            TtxKey::Text if mode == Mode::Page => {
                if let Some(s) = self.teletext_screen.lock().unwrap().as_mut() {
                    s.mode = Mode::Mix;
                }
            }
            TtxKey::Text | TtxKey::Back => {
                let digit = k == TtxKey::Back
                    && self.teletext_screen.lock().unwrap().as_mut().is_some_and(|s| s.entry.pop().is_some());
                if !digit {
                    self.teletext_hide().await;
                    return Ok(());
                }
            }
        }
        if let Some(s) = self.teletext_screen.lock().unwrap().as_mut() {
            if let Some(n) = goto.filter(|n| (100..=899).contains(n)) {
                s.page = n;
                s.sub = None;
                s.entry.clear();
            } else {
                s.sub = new_sub;
            }
        }
        self.teletext_draw().await;
        if goto.is_some() || new_sub != sub || matches!(k, TtxKey::Mode | TtxKey::Text) {
            self.teletext_event();
        }
        Ok(())
    }

    /// One of teletext's keys (see [`ttx_key`]), by CEC code.
    pub(super) async fn teletext_remote(self: &Arc<Self>, code: u8) {
        if let Some(k) = ttx_key(code)
            && let Err(e) = self.teletext_key(k).await
        {
            tracing::info!("teletext, key {code:#04x}: {e}");
        }
    }

    /// The number of the page on the TV.
    pub(super) fn teletext_page_shown(&self) -> Option<u16> {
        self.teletext_open().then(|| self.teletext_screen.lock().unwrap().as_ref().map(|s| s.page)).flatten()
    }

    /// Open teletext on the TV, or close it if shown (the "teletext"
    /// action).
    pub async fn teletext_toggle(self: &Arc<Self>) -> Result<(), PlayerError> {
        if self.teletext_open() {
            self.teletext_hide().await;
            Ok(())
        } else {
            self.teletext_show(None, None, None).await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_keys() {
        assert_eq!(ttx_key(key::NUMBER_0 + 7), Some(TtxKey::Digit(7)));
        assert_eq!(ttx_key(key::CHANNEL_UP), Some(TtxKey::Up));
        assert_eq!(ttx_key(key::F2_RED), Some(TtxKey::Colour(0)));
        assert_eq!(ttx_key(key::F1_BLUE), Some(TtxKey::Colour(3)));
        assert_eq!(ttx_key(key::EXIT), Some(TtxKey::Back));
        assert_eq!(ttx_key(key::PLAY), None);
        assert!(opens_teletext(key::DATA) && opens_teletext(key::F3_GREEN) && !opens_teletext(key::SELECT));
    }

    #[test]
    fn page_numbers_typed() {
        let mut e = String::new();
        assert_eq!(typed(&mut e, 0), None, "no page starts with 0");
        assert_eq!(typed(&mut e, 1), None);
        assert_eq!(typed(&mut e, 2), None);
        assert_eq!(e, "12");
        assert_eq!(typed(&mut e, 3), Some(123));
        assert!(e.is_empty());
        assert_eq!(typed(&mut e, 9), None);
        assert!(e.is_empty());
    }

    #[test]
    fn words_while_waiting() {
        let v = View {
            number: 123,
            found: false,
            sub: 0,
            subpages: vec![],
            rows: vec![],
            links: [None; 5],
            version: 0,
            next: Some(125),
        };
        assert_eq!(waiting_words(Lang::De, &v, State::Receiving, None), "Seite 123 gibt es nicht, nächste: 125");
        assert_eq!(waiting_words(Lang::En, &v, State::Ended, Some("refused")), "Teletext: refused");
        let long = "Der Stream dieses Senders hat keinen Videotext, und dieser Satz ist lang genug für zwei Zeilen.";
        let rows = wrapped(long);
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|r| r.chars().count() <= 38));
    }
}
