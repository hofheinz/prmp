//! The programme guide on the TV screen (0.7.18): the channels with what
//! runs on them now (or next), one of them highlighted and chosen with the
//! TV remote, like a set-top box's channel list. prmpd draws it into
//! mpv's on-screen display (`osd-overlay` with ASS events on a 1920×1080
//! canvas, which mpv scales to the screen), over the channel playing.
//! Info (or the yellow key) opens the details of the highlighted programme
//! in the same panel: everything the guide has about it, to scroll (0.8.32).
//!
//! This module holds the list, what the keys do to it and the drawing;
//! `player_guide.rs` connects it to the player, the remote and mpv.

use crate::tv_guide::Programme;

/// The canvas the guide is drawn on (mpv scales it to the screen).
pub const WIDTH: i32 = 1920;
pub const HEIGHT: i32 = 1080;
/// Channels shown at once.
pub const ROWS: usize = 8;

/// One channel of the list, with the programme on air and the next one.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: i64,
    pub number: u32,
    pub name: String,
    pub now: Option<Programme>,
    pub next: Option<Programme>,
}

impl Row {
    /// A channel with its programmes from `upcoming` (those not over at
    /// `at`, in order).
    pub fn new(id: i64, number: u32, name: &str, upcoming: Vec<Programme>, at: i64) -> Row {
        let mut it = upcoming.into_iter().filter(|p| p.stop > at);
        let first = it.next();
        let (now, next) = match first {
            Some(p) if p.start <= at => (Some(p), it.next()),
            other => (None, other),
        };
        Row { id, number, name: name.to_string(), now, next }
    }
}

/// Which programme the list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Now,
    Next,
}

/// The keys the guide uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    PageUp,
    PageDown,
    Left,
    Right,
    Ok,
    Back,
    /// The highlighted programme's details, or back to the list.
    Info,
}

impl Key {
    pub fn parse(s: &str) -> Option<Key> {
        Some(match s {
            "up" => Key::Up,
            "down" => Key::Down,
            "page_up" => Key::PageUp,
            "page_down" => Key::PageDown,
            "left" => Key::Left,
            "right" => Key::Right,
            "ok" => Key::Ok,
            "back" => Key::Back,
            "info" => Key::Info,
            _ => return None,
        })
    }
}

/// What a key leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Redraw,
    /// Switch to this channel (and close the guide).
    Switch(i64),
    Close,
}

/// The language of the guide's few words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    De,
}

impl Lang {
    /// German if the first preferred language (mpv's `audio_languages`,
    /// else `subtitle_languages`) is German; else English.
    pub fn from_languages(audio: &str, subtitles: &str) -> Lang {
        let first = |s: &str| s.split([',', ' ']).map(str::trim).find(|l| !l.is_empty()).map(str::to_ascii_lowercase);
        match first(audio).or_else(|| first(subtitles)).as_deref() {
            Some("de" | "deu" | "ger" | "german" | "deutsch") => Lang::De,
            _ => Lang::En,
        }
    }

    /// The channel banner's "min left" ("Tagesschau  (14 min left)").
    pub fn min_left(self) -> &'static str {
        self.words().left
    }

    /// "3 min behind live" (0.7.19): Play continued a paused channel.
    pub fn behind(self, secs: f64) -> String {
        let s = secs.max(0.0) as u64;
        let n = if s < 60 { format!("{s} s") } else { format!("{} min", s / 60) };
        format!("{n} {}", self.words().behind)
    }

    /// Under the banner when Play started a channel again from live: it
    /// was paused longer than the player keeps (0.7.19).
    pub fn live_again(self) -> &'static str {
        self.words().live_again
    }

    pub(crate) fn words(self) -> &'static Words {
        match self {
            Lang::En => &EN,
            Lang::De => &DE,
        }
    }
}

pub(crate) struct Words {
    pub title: &'static str,
    pub now: &'static str,
    pub next: &'static str,
    pub then: &'static str,
    pub left: &'static str,
    pub starts_in: &'static str,
    pub nothing: &'static str,
    pub no_guide: &'static str,
    pub hint: &'static str,
    // The details of a programme (0.8.32).
    pub hint_details: &'static str,
    pub with_subtitles: &'static str,
    pub with_ad: &'static str,
    pub in_mediathek: &'static str,
    pub no_text: &'static str,
    pub behind: &'static str,
    pub live_again: &'static str,
    // A channel that does not start, or stood still (0.8.35).
    pub no_signal: &'static str,
    pub after_standstill: &'static str,
    // The cards on the TV (0.7.22, `video::card`).
    pub paused: &'static str,
    pub live: &'static str,
    pub chapter: &'static str,
    pub subtitles: &'static str,
    pub audio: &'static str,
    pub off: &'static str,
    pub deinterlace: &'static str,
    pub aspect: &'static str,
    pub zoom: &'static str,
    pub quality: &'static str,
    pub audio_delay: &'static str,
    pub removing_bars: &'static str,
    pub no_bars: &'static str,
    pub fill: &'static str,
    pub normal: &'static str,
    // The volume (0.8.33).
    pub volume: &'static str,
    pub player_volume: &'static str,
    pub muted: &'static str,
    pub louder: &'static str,
    pub quieter: &'static str,
    pub mute_key: &'static str,
}

const EN: Words = Words {
    title: "TV guide",
    now: "Now",
    next: "Next",
    then: "Then",
    left: "min left",
    starts_in: "in",
    nothing: "no information",
    no_guide: "No programme information for this channel",
    hint: "▲▼ choose    ◀ ▶ now / next    OK watch    Info or yellow: details    Back close",
    hint_details: "▲▼ scroll    ◀ ▶ now / next    OK watch    Back to the list",
    with_subtitles: "Subtitles",
    with_ad: "Audio description",
    in_mediathek: "In the Mediathek",
    no_text: "No description",
    behind: "behind live",
    live_again: "Live (paused too long)",
    no_signal: "No signal",
    after_standstill: "Live again (playback had stopped)",
    paused: "Paused",
    live: "Live",
    chapter: "Chapter",
    subtitles: "Subtitles",
    audio: "Audio track",
    off: "Off",
    deinterlace: "Deinterlacing",
    aspect: "Aspect ratio",
    zoom: "Zoom",
    quality: "Picture quality",
    audio_delay: "Audio delay",
    removing_bars: "Removing black bars …",
    no_bars: "No black bars found",
    fill: "fill the screen",
    normal: "normal",
    volume: "Volume",
    player_volume: "Player volume",
    muted: "Muted",
    louder: "Louder",
    quieter: "Quieter",
    mute_key: "Mute on or off",
};

const DE: Words = Words {
    title: "Programm",
    now: "Jetzt",
    next: "Danach",
    then: "Danach",
    left: "min übrig",
    starts_in: "in",
    nothing: "keine Angaben",
    no_guide: "Keine Programmangaben für diesen Sender",
    hint: "▲▼ wählen    ◀ ▶ jetzt / danach    OK ansehen    Info oder Gelb: Details    Zurück schließen",
    hint_details: "▲▼ blättern    ◀ ▶ jetzt / danach    OK ansehen    Zurück zur Liste",
    with_subtitles: "Untertitel",
    with_ad: "Audiodeskription",
    in_mediathek: "In der Mediathek",
    no_text: "Keine Beschreibung",
    behind: "zeitversetzt",
    live_again: "Live (zu lange angehalten)",
    no_signal: "Kein Signal",
    after_standstill: "Wieder live (die Wiedergabe war stehen geblieben)",
    paused: "Angehalten",
    live: "Live",
    chapter: "Kapitel",
    subtitles: "Untertitel",
    audio: "Tonspur",
    off: "Aus",
    deinterlace: "Deinterlacing",
    aspect: "Seitenverhältnis",
    zoom: "Zoom",
    quality: "Bildqualität",
    audio_delay: "Tonverzögerung",
    removing_bars: "Schwarze Balken werden entfernt …",
    no_bars: "Keine schwarzen Balken gefunden",
    fill: "Bild füllen",
    normal: "normal",
    volume: "Lautstärke",
    player_volume: "Lautstärke des Players",
    muted: "Stumm",
    louder: "Lauter",
    quieter: "Leiser",
    mute_key: "Stumm an oder aus",
};

/// The guide on the screen: the channels, the one highlighted and which
/// programme is shown.
#[derive(Debug, Clone)]
pub struct Screen {
    pub rows: Vec<Row>,
    /// The highlighted row.
    pub at: usize,
    pub column: Column,
    /// The channel playing (marked in the list).
    pub playing: Option<i64>,
    /// The details of the highlighted programme are shown instead of the
    /// list, from this line of the text on.
    pub details: Option<usize>,
}

impl Screen {
    /// The list with the channel playing highlighted.
    pub fn new(rows: Vec<Row>, playing: Option<i64>) -> Screen {
        let at = playing.and_then(|id| rows.iter().position(|r| r.id == id)).unwrap_or(0);
        Screen { rows, at, column: Column::Now, playing, details: None }
    }

    /// New contents (time went on, the list changed): the same channel
    /// stays highlighted if it is still there.
    pub fn refresh(&mut self, rows: Vec<Row>, playing: Option<i64>) {
        let id = self.rows.get(self.at).map(|r| r.id);
        self.at =
            id.and_then(|id| rows.iter().position(|r| r.id == id)).unwrap_or(self.at.min(rows.len().saturating_sub(1)));
        // The programme described may be another one now (the next began).
        let before = self.programme().map(|p| (p.start, p.title.clone()));
        self.rows = rows;
        self.playing = playing;
        if self.details.is_some() && self.programme().map(|p| (p.start, p.title.clone())) != before {
            self.details = self.programme().map(|_| 0);
        }
    }

    /// The highlighted channel's programme in the column shown.
    fn programme(&self) -> Option<&Programme> {
        let r = self.rows.get(self.at)?;
        match self.column {
            Column::Now => r.now.as_ref(),
            Column::Next => r.next.as_ref(),
        }
    }

    /// The first line the details can start with: the last page is full.
    fn last_scroll(&self) -> usize {
        self.programme().map_or(0, |p| describe(p).len().saturating_sub(DETAIL_LINES))
    }

    /// A key while the details are shown.
    fn details_key(&mut self, k: Key, line: usize) -> Outcome {
        let last = self.last_scroll();
        // A page overlaps the one before by a line.
        let page = DETAIL_LINES - 1;
        let to = |column, s: &mut Screen| {
            let old = std::mem::replace(&mut s.column, column);
            if s.programme().is_none() {
                s.column = old; // nothing known there: stay
            } else if old != column {
                s.details = Some(0);
            }
        };
        match k {
            Key::Up => self.details = Some(line.min(last).saturating_sub(1)),
            Key::Down => self.details = Some((line + 1).min(last)),
            Key::PageUp => self.details = Some(line.min(last).saturating_sub(page)),
            Key::PageDown => self.details = Some((line + page).min(last)),
            Key::Left => to(Column::Now, self),
            Key::Right => to(Column::Next, self),
            Key::Ok => return Outcome::Switch(self.rows[self.at].id),
            Key::Back | Key::Info => self.details = None,
        }
        Outcome::Redraw
    }

    pub fn key(&mut self, k: Key) -> Outcome {
        let n = self.rows.len();
        if n == 0 {
            return if matches!(k, Key::Ok | Key::Back) { Outcome::Close } else { Outcome::Redraw };
        }
        if let Some(line) = self.details {
            return self.details_key(k, line);
        }
        match k {
            Key::Up => self.at = (self.at + n - 1) % n,
            Key::Down => self.at = (self.at + 1) % n,
            // A page further, the last (first) one first, then around.
            Key::PageUp => self.at = if self.at == 0 { n - 1 } else { self.at.saturating_sub(ROWS) },
            Key::PageDown => self.at = if self.at == n - 1 { 0 } else { (self.at + ROWS).min(n - 1) },
            Key::Left => self.column = Column::Now,
            Key::Right => self.column = Column::Next,
            // The channel playing too: the player decides (nothing to do
            // if it plays live; paused or behind live, live again).
            Key::Ok => return Outcome::Switch(self.rows[self.at].id),
            Key::Back => return Outcome::Close,
            // Nothing known of the programme: nothing to show.
            Key::Info => self.details = self.programme().map(|_| 0),
        }
        Outcome::Redraw
    }

    /// The first row shown: the highlighted one stays near the middle.
    pub fn top(&self) -> usize {
        let n = self.rows.len();
        self.at.saturating_sub(ROWS / 2).min(n.saturating_sub(ROWS))
    }

    /// The guide as ASS events for mpv's `osd-overlay`; `at` is now,
    /// `hm` writes a time of day ("20:15").
    pub fn render(&self, at: i64, lang: Lang, hm: &dyn Fn(i64) -> String) -> String {
        if let (Some(line), Some(r), Some(p)) = (self.details, self.rows.get(self.at), self.programme()) {
            return self.render_details(r, p, line, at, lang, hm);
        }
        let w = lang.words();
        let mut out: Vec<String> = Vec::new();
        let (x0, x1) = (PANEL_X0, PANEL_X1);
        let y0 = PANEL_Y0;
        // The panel, the header and its line.
        out.push(rect(x0, y0, x1, PANEL_Y1, PANEL, PANEL_ALPHA));
        let head_y = y0 + HEADER_H / 2;
        let column = match self.column {
            Column::Now => w.now,
            Column::Next => w.next,
        };
        out.push(text(x0 + 32, head_y, Align::Left, 40, WHITE, &format!("{}  ·  {column}", w.title), None, true));
        let count =
            if self.rows.is_empty() { String::new() } else { format!("{} / {}    ", self.at + 1, self.rows.len()) };
        out.push(text(x1 - 32, head_y, Align::Right, 36, GREY, &format!("{count}{}", hm(at)), None, false));
        out.push(rect(x0 + 24, y0 + HEADER_H - 2, x1 - 24, y0 + HEADER_H, GREY, "80"));
        // The rows.
        let list_y = y0 + HEADER_H + 8;
        let top = self.top();
        for (i, r) in self.rows.iter().enumerate().skip(top).take(ROWS) {
            let ry = list_y + (i - top) as i32 * ROW_H;
            let cy = ry + ROW_H / 2;
            if i == self.at {
                out.push(rect(x0 + 16, ry + 2, x1 - 16, ry + ROW_H - 2, HIGHLIGHT, "10"));
            }
            let playing = Some(r.id) == self.playing;
            let num = if r.number > 0 { r.number.to_string() } else { String::new() };
            let marker = if playing { format!("▶ {num}") } else { num };
            out.push(text(COL_NUM, cy, Align::Right, 34, if playing { ACCENT } else { GREY }, &marker, None, false));
            out.push(text(
                COL_NAME,
                cy,
                Align::Left,
                36,
                WHITE,
                &cut(&r.name, 18),
                Some((COL_NAME, COL_TIME - 24)),
                false,
            ));
            let p = match self.column {
                Column::Now => r.now.as_ref(),
                Column::Next => r.next.as_ref(),
            };
            match p {
                Some(p) => {
                    out.push(text(COL_TIME, cy, Align::Left, 32, GREY, &hm(p.start), None, false));
                    out.push(text(
                        COL_TITLE,
                        cy,
                        Align::Left,
                        36,
                        WHITE,
                        &cut(&p.title, 44),
                        Some((COL_TITLE, COL_RIGHT - 24)),
                        false,
                    ));
                    match self.column {
                        Column::Now => out.extend(bar(COL_RIGHT, cy, x1 - 40, p, at)),
                        Column::Next => out.push(text(
                            x1 - 40,
                            cy,
                            Align::Right,
                            30,
                            GREY,
                            &format!("{} {} min", w.starts_in, minutes(p.start - at)),
                            None,
                            false,
                        )),
                    }
                }
                None => out.push(text(COL_TITLE, cy, Align::Left, 32, GREY, w.nothing, None, false)),
            }
        }
        // The highlighted channel's programme, described.
        let dy = list_y + ROWS as i32 * ROW_H + 16;
        out.push(rect(x0 + 24, dy - 10, x1 - 24, dy - 8, GREY, "80"));
        let clip = Some((x0 + 32, x1 - 32));
        if let Some(r) = self.rows.get(self.at) {
            let (p, other, other_word) = match self.column {
                Column::Now => (r.now.as_ref(), r.next.as_ref(), w.then),
                Column::Next => (r.next.as_ref(), r.now.as_ref(), w.now),
            };
            match p {
                Some(p) => {
                    let mut head = format!("{}–{}  {}", hm(p.start), hm(p.stop), p.title);
                    if let Some(e) = &p.episode {
                        head.push_str(&format!("  ({e})"));
                    }
                    out.push(text(
                        x0 + 32,
                        dy + 24,
                        Align::Left,
                        36,
                        WHITE,
                        &cut(&head, 80),
                        Some((x0 + 32, x1 - 260)),
                        true,
                    ));
                    let when = if p.start <= at {
                        format!("{} {}", minutes(p.stop - at), w.left)
                    } else {
                        format!("{} {} min", w.starts_in, minutes(p.start - at))
                    };
                    out.push(text(x1 - 32, dy + 24, Align::Right, 30, GREY, &when, None, false));
                    let about: Vec<&str> = [p.subtitle.as_deref(), p.desc.as_deref()].into_iter().flatten().collect();
                    for (j, line) in wrap(&about.join(" – "), 100, 2).iter().enumerate() {
                        out.push(text(x0 + 32, dy + 72 + j as i32 * 40, Align::Left, 30, LIGHT, line, clip, false));
                    }
                }
                None => {
                    out.push(text(x0 + 32, dy + 24, Align::Left, 36, WHITE, &cut(&r.name, 60), clip, true));
                    let why = if other.is_some() { format!("{column}: {}", w.nothing) } else { w.no_guide.to_string() };
                    out.push(text(x0 + 32, dy + 72, Align::Left, 30, GREY, &why, clip, false));
                }
            }
            if let Some(o) = other {
                let line = format!("{other_word}  {}  {}", hm(o.start), o.title);
                out.push(text(x0 + 32, dy + 152, Align::Left, 30, GREY, &cut(&line, 100), clip, false));
            }
        }
        out.push(text((x0 + x1) / 2, PANEL_Y1 - 28, Align::Center, 26, GREY, w.hint, None, false));
        out.join("\n")
    }

    /// The details of programme `p` on channel `r`, its text from `line` on.
    fn render_details(
        &self,
        r: &Row,
        p: &Programme,
        line: usize,
        at: i64,
        lang: Lang,
        hm: &dyn Fn(i64) -> String,
    ) -> String {
        let w = lang.words();
        let (x0, x1, y0) = (PANEL_X0, PANEL_X1, PANEL_Y0);
        let (left, right) = (x0 + 32, x1 - 32);
        let clip = Some((left, right));
        let mut out = vec![rect(x0, y0, x1, PANEL_Y1, PANEL, PANEL_ALPHA)];
        // The channel, now or next, and the clock.
        let head_y = y0 + HEADER_H / 2;
        let column = match self.column {
            Column::Now => w.now,
            Column::Next => w.next,
        };
        let number = if r.number > 0 { format!("{}  ", r.number) } else { String::new() };
        let head = format!("{number}{}  ·  {column}", cut(&r.name, 40));
        out.push(text(left, head_y, Align::Left, 40, WHITE, &head, None, true));
        out.push(text(right, head_y, Align::Right, 36, GREY, &hm(at), None, false));
        out.push(rect(x0 + 24, y0 + HEADER_H - 2, x1 - 24, y0 + HEADER_H, GREY, "80"));
        // The title, then when it runs and how far it has.
        let y = y0 + HEADER_H + 44;
        out.push(text(left, y, Align::Left, 46, WHITE, &cut(&p.title, 72), clip, true));
        let mut when = format!("{}–{}  ·  {} min", hm(p.start), hm(p.stop), minutes(p.stop - p.start));
        if p.start > at {
            when.push_str(&format!("  ·  {} {} min", w.starts_in, minutes(p.start - at)));
        } else if p.stop > at {
            when.push_str(&format!("  ·  {} {}", minutes(p.stop - at), w.left));
        }
        out.push(text(left, y + 52, Align::Left, 32, LIGHT, &when, clip, false));
        if p.start <= at {
            out.extend(bar(COL_RIGHT, y + 52, right, p, at));
        }
        // What it is: genre, year, episode, and what comes with it.
        let in_mediathek = p.mediathek.as_ref().is_some_and(|m| m.to.is_none_or(|t| t > at));
        let facts: Vec<String> = [
            p.category.clone(),
            p.year.map(|y| y.to_string()),
            p.episode.clone(),
            p.subtitles.then(|| w.with_subtitles.to_string()),
            p.audio_description.then(|| w.with_ad.to_string()),
            in_mediathek.then(|| w.in_mediathek.to_string()),
        ]
        .into_iter()
        .flatten()
        .collect();
        out.push(text(left, y + 96, Align::Left, 30, ACCENT, &cut(&facts.join("  ·  "), 100), clip, false));
        out.push(rect(x0 + 24, DETAIL_Y - 12, x1 - 24, DETAIL_Y - 10, GREY, "80"));
        // The text, as much as fits.
        let lines = describe(p);
        if lines.is_empty() {
            out.push(text(left, DETAIL_Y + DETAIL_LINE_H / 2, Align::Left, 32, GREY, w.no_text, clip, false));
        }
        let from = line.min(lines.len().saturating_sub(DETAIL_LINES));
        for (i, l) in lines.iter().skip(from).take(DETAIL_LINES).enumerate() {
            let y = DETAIL_Y + i as i32 * DETAIL_LINE_H + DETAIL_LINE_H / 2;
            let (c, bold) = if l.heading { (WHITE, true) } else { (LIGHT, false) };
            out.push(text(left, y, Align::Left, 32, c, &l.text, Some((left, SCROLL_X - 12)), bold));
        }
        // More than fits: where this page is, as a bar at the side.
        if lines.len() > DETAIL_LINES {
            let (top, h) = (DETAIL_Y, DETAIL_LINES as i32 * DETAIL_LINE_H);
            let part = |n: usize| (n as f64 / lines.len() as f64 * h as f64).round() as i32;
            out.push(rect(SCROLL_X, top, SCROLL_X + 6, top + h, GREY, "B0"));
            out.push(rect(SCROLL_X, top + part(from), SCROLL_X + 6, top + part(from + DETAIL_LINES), WHITE, "10"));
        }
        out.push(text((x0 + x1) / 2, PANEL_Y1 - 28, Align::Center, 26, GREY, w.hint_details, None, false));
        out.join("\n")
    }
}

/// A line of a programme's description.
#[derive(Debug, Clone, PartialEq)]
struct Line {
    text: String,
    /// The subtitle, above the text.
    heading: bool,
}

/// What the guide says about a programme, in lines that fit the panel: the
/// subtitle, then the description with its own line breaks (paragraphs, and
/// lines such as "Regie: …").
fn describe(p: &Programme) -> Vec<Line> {
    let filled = |s: &Option<String>| s.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(String::from);
    let mut out: Vec<Line> = Vec::new();
    let subtitle = filled(&p.subtitle);
    if let Some(s) = &subtitle {
        out.extend(wrap_all(s).into_iter().map(|text| Line { text, heading: true }));
    }
    for para in filled(&p.desc).iter().flat_map(|d| d.lines()) {
        let lines = wrap_all(para);
        // An empty line between paragraphs, never two, and none on top.
        if lines.is_empty() && out.last().is_some_and(|l| !l.text.is_empty()) {
            out.push(Line { text: String::new(), heading: false });
        }
        out.extend(lines.into_iter().map(|text| Line { text, heading: false }));
    }
    out
}

/// How wide a character is about, in thousandths of the font size as ASS
/// counts it (measured on the sans-serif fonts mpv uses, on the wide side).
fn char_width(c: char) -> u32 {
    match c {
        'i' | 'j' | 'l' | 'I' | '.' | ',' | ':' | ';' | '\'' | '|' | '!' | ' ' => 270,
        'f' | 't' | 'r' | '(' | ')' | '[' | ']' | '-' | '/' | '"' | '„' | '“' | '”' => 370,
        'm' | 'w' | 'M' | 'W' | '@' | '%' | '…' | '—' => 850,
        c if c.is_uppercase() => 620,
        c if (c as u32) < 0x2000 => 520,
        _ => 900,
    }
}

/// `s` in lines that fit the details' width, words kept whole (a word
/// longer than a line is broken).
fn wrap_all(s: &str) -> Vec<String> {
    let max = (SCROLL_X - 12 - (PANEL_X0 + 32)) as u32 * 1000 / 32;
    let width = |s: &str| s.chars().map(char_width).sum::<u32>();
    let mut out: Vec<String> = Vec::new();
    let mut used = 0;
    for word in s.split_whitespace() {
        let w = width(word);
        if let Some(cur) = out.last_mut().filter(|_| used + char_width(' ') + w <= max) {
            cur.push(' ');
            cur.push_str(word);
            used += char_width(' ') + w;
            continue;
        }
        out.push(String::new());
        used = 0;
        for c in word.chars() {
            if used + char_width(c) > max {
                out.push(String::new());
                used = 0;
            }
            out.last_mut().unwrap().push(c);
            used += char_width(c);
        }
    }
    out
}

// Layout (canvas pixels) and colours (ASS: blue, green, red).
const PANEL_X0: i32 = 96;
const PANEL_X1: i32 = WIDTH - 96;
const HEADER_H: i32 = 72;
const ROW_H: i32 = 60;
const DETAIL_H: i32 = 196;
const FOOTER_H: i32 = 52;
const PANEL_Y1: i32 = HEIGHT - 40;
const PANEL_Y0: i32 = PANEL_Y1 - (HEADER_H + 8 + ROWS as i32 * ROW_H + 16 + DETAIL_H + FOOTER_H);
const COL_NUM: i32 = PANEL_X0 + 120;
const COL_NAME: i32 = PANEL_X0 + 148;
const COL_TIME: i32 = PANEL_X0 + 560;
const COL_TITLE: i32 = PANEL_X0 + 680;
const COL_RIGHT: i32 = PANEL_X1 - 240;
/// The details' text: where it starts, its lines, and the scroll bar.
const DETAIL_Y: i32 = PANEL_Y0 + HEADER_H + 180;
const DETAIL_LINE_H: i32 = 42;
pub const DETAIL_LINES: usize = ((PANEL_Y1 - FOOTER_H - DETAIL_Y) / DETAIL_LINE_H) as usize;
const SCROLL_X: i32 = PANEL_X1 - 38;
pub(crate) const WHITE: &str = "FFFFFF";
pub(crate) const LIGHT: &str = "D8D8D8";
pub(crate) const GREY: &str = "A0A0A0";
pub(crate) const ACCENT: &str = "00C8FF";
pub(crate) const PANEL: &str = "100C0A";
pub(crate) const PANEL_ALPHA: &str = "0C";
const HIGHLIGHT: &str = "8A5A28";

#[derive(Clone, Copy)]
pub(crate) enum Align {
    Left,
    Center,
    Right,
}

/// Text at (`x`, `y`) (vertically centred there), in colour `c` (BGR),
/// clipped to the columns `clip` if given.
#[allow(clippy::too_many_arguments)]
pub(crate) fn text(
    x: i32,
    y: i32,
    align: Align,
    size: u32,
    c: &str,
    s: &str,
    clip: Option<(i32, i32)>,
    bold: bool,
) -> String {
    let an = match align {
        Align::Left => 4,
        Align::Center => 5,
        Align::Right => 6,
    };
    let clip = clip.map(|(a, b)| format!("\\clip({a},{},{b},{})", y - 40, y + 40)).unwrap_or_default();
    format!(
        "{{\\an{an}\\pos({x},{y}){clip}\\fs{size}\\b{}\\q2\\bord1.5\\shad0\\3c&H000000&\\1c&H{c}&\\1a&H00&}}{}",
        u8::from(bold),
        esc(s)
    )
}

/// A filled rectangle; `alpha` 00 is opaque, FF invisible.
pub(crate) fn rect(x0: i32, y0: i32, x1: i32, y1: i32, c: &str, alpha: &str) -> String {
    format!(
        "{{\\an7\\pos(0,0)\\bord0\\shad0\\1c&H{c}&\\1a&H{alpha}&\\p1}}m {x0} {y0} l {x1} {y0} l {x1} {y1} l {x0} {y1}{{\\p0}}"
    )
}

/// How far the programme has run, as a bar from `x0` to `x1`.
fn bar(x0: i32, y: i32, x1: i32, p: &Programme, at: i64) -> [String; 2] {
    let len = (p.stop - p.start).max(1);
    let done = ((at - p.start).clamp(0, len) as f64 / len as f64 * (x1 - x0) as f64).round() as i32;
    [rect(x0, y - 5, x1, y + 5, GREY, "90"), rect(x0, y - 5, x0 + done, y + 5, WHITE, "10")]
}

/// Whole minutes, rounded up.
fn minutes(s: i64) -> i64 {
    (s.max(0) + 59) / 60
}

/// Text for an ASS event: no override blocks or line breaks from outside.
pub(crate) fn esc(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '{' => '(',
            '}' => ')',
            '\\' => '/',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect()
}

/// At most `n` characters, else cut with "…".
pub(crate) fn cut(s: &str, n: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= n {
        return s.to_string();
    }
    let mut t: String = s.chars().take(n.saturating_sub(1)).collect();
    t = t.trim_end().to_string();
    t.push('…');
    t
}

/// `s` in at most `lines` lines of about `width` characters (words kept
/// whole); "…" if there is more.
fn wrap(s: &str, width: usize, lines: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in s.split_whitespace() {
        let fits = out.last().is_some_and(|cur| cur.chars().count() + 1 + word.chars().count() <= width);
        if fits {
            let cur = out.last_mut().unwrap();
            cur.push(' ');
            cur.push_str(word);
        } else if out.len() == lines {
            // More than fits: the last line ends with "…".
            let last = out.pop().unwrap_or_default();
            let mut t: String = last.chars().take(width.saturating_sub(1)).collect();
            t = t.trim_end().to_string();
            t.push('…');
            out.push(t);
            return out;
        } else {
            out.push(word.to_string());
        }
    }
    out.into_iter().map(|l| cut(&l, width)).collect()
}

/// The local time of day: "20:15".
pub fn local_hm(t: i64) -> String {
    let tt = t as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: tt and tm are valid; localtime_r is thread-safe.
    if unsafe { libc::localtime_r(&tt, &mut tm) }.is_null() {
        return String::new();
    }
    format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(start: i64, stop: i64, title: &str) -> Programme {
        Programme { start, stop, title: title.into(), ..Default::default() }
    }

    fn rows(n: i64) -> Vec<Row> {
        (1..=n).map(|i| Row::new(i * 10, i as u32, &format!("Channel {i}"), vec![], 0)).collect()
    }

    fn hm(t: i64) -> String {
        format!("{:02}:{:02}", t / 3600 % 24, t / 60 % 60)
    }

    #[test]
    fn now_and_next() {
        let at = 20 * 3600 + 30 * 60;
        let list =
            vec![p(at - 7200, at - 3600, "Over"), p(at - 1800, at + 900, "On air"), p(at + 900, at + 4500, "Later")];
        let r = Row::new(1, 1, "Das Erste", list, at);
        assert_eq!((r.now.unwrap().title.as_str(), r.next.unwrap().title.as_str()), ("On air", "Later"));
        // A gap: nothing on air, the next one known.
        let r = Row::new(1, 1, "x", vec![p(at + 600, at + 1200, "Soon")], at);
        assert_eq!((r.now, r.next.unwrap().title.as_str()), (None, "Soon"));
    }

    #[test]
    fn keys() {
        let mut s = Screen::new(rows(20), Some(30));
        assert_eq!(s.at, 2, "the channel playing is highlighted");
        assert_eq!(s.key(Key::Up), Outcome::Redraw);
        assert_eq!(s.key(Key::Up), Outcome::Redraw);
        assert_eq!(s.at, 0);
        s.key(Key::Up);
        assert_eq!(s.at, 19, "around");
        s.key(Key::Down);
        assert_eq!(s.at, 0);
        s.key(Key::PageDown);
        assert_eq!(s.at, ROWS);
        s.key(Key::PageDown);
        s.key(Key::PageDown);
        assert_eq!(s.at, 19);
        s.key(Key::PageDown);
        assert_eq!(s.at, 0, "from the last one to the first");
        s.key(Key::PageUp);
        assert_eq!(s.at, 19);
        s.key(Key::Right);
        assert_eq!(s.column, Column::Next);
        s.key(Key::Left);
        assert_eq!(s.column, Column::Now);
        assert_eq!(s.key(Key::Ok), Outcome::Switch(200));
        s.at = 2;
        assert_eq!(s.key(Key::Ok), Outcome::Switch(30), "the channel playing: the player decides");
        assert_eq!(s.key(Key::Back), Outcome::Close);
        let mut empty = Screen::new(vec![], None);
        assert_eq!(empty.key(Key::Down), Outcome::Redraw);
        assert_eq!(empty.key(Key::Ok), Outcome::Close);
        assert_eq!(Key::parse("page_down"), Some(Key::PageDown));
        assert_eq!(Key::parse("menu"), None);
    }

    fn long(start: i64, stop: i64) -> Programme {
        Programme {
            subtitle: Some("Der lange Weg".into()),
            desc: Some(format!(
                "{}\n\n\nRegie: Erika Beispiel\nMit: Max Muster, {{x}}",
                "Ein Fall für das Team. ".repeat(80)
            )),
            category: Some("Krimi".into()),
            year: Some(2024),
            episode: Some("S2 E5".into()),
            subtitles: true,
            audio_description: true,
            ..p(start, stop, "Tatort")
        }
    }

    #[test]
    fn details() {
        let at = 20 * 3600 + 30 * 60;
        let list = vec![
            Row::new(1, 3, "Das Erste HD", vec![long(at - 900, at + 2700), p(at + 2700, at + 3600, "Tagesthemen")], at),
            Row::new(2, 4, "ZDF", vec![], at),
        ];
        let mut s = Screen::new(list.clone(), Some(1));
        assert_eq!(s.key(Key::Info), Outcome::Redraw);
        assert_eq!(s.details, Some(0));
        let ass = s.render(at, Lang::De, &hm);
        for part in [
            "3  Das Erste HD  ·  Jetzt",
            "}Tatort",
            "20:15–21:15  ·  60 min  ·  45 min übrig",
            "Krimi  ·  2024  ·  S2 E5  ·  Untertitel  ·  Audiodeskription",
            "}Der lange Weg",
            "}Ein Fall für das Team.",
            "Zurück zur Liste",
        ] {
            assert!(ass.contains(part), "{part}: {ass}");
        }
        assert!(!ass.contains("Regie:"), "further down");
        for line in ass.lines() {
            assert!(line.starts_with("{\\an"), "one event per line: {line}");
        }
        // Down to the end, and no further; a page up again.
        let n = describe(s.programme().unwrap()).len();
        assert!(n > DETAIL_LINES + 3, "{n}");
        for _ in 0..n + 5 {
            s.key(Key::Down);
        }
        assert_eq!(s.details, Some(n - DETAIL_LINES));
        let ass = s.render(at, Lang::De, &hm);
        assert!(ass.contains("}Regie: Erika Beispiel") && ass.contains("}Mit: Max Muster, (x)"), "{ass}");
        s.key(Key::PageUp);
        assert_eq!(s.details, Some((n - DETAIL_LINES).saturating_sub(DETAIL_LINES - 1)));
        // The next programme, from its top; it has no text.
        s.key(Key::Right);
        assert_eq!((s.column, s.details), (Column::Next, Some(0)));
        let ass = s.render(at, Lang::En, &hm);
        assert!(ass.contains("Next") && ass.contains("}Tagesthemen") && ass.contains("}No description"), "{ass}");
        assert!(ass.contains("in 45 min"));
        // It has begun meanwhile and nothing is known after it: the details
        // close (nothing to describe).
        let later = at + 2800;
        s.refresh(vec![Row::new(1, 3, "Das Erste HD", vec![p(at + 2700, at + 3600, "Tagesthemen")], later)], Some(1));
        assert_eq!(s.details, None);
        // Back and Info lead to the list, Back from there closes the guide.
        let mut s = Screen::new(list, Some(1));
        s.key(Key::Info);
        assert_eq!((s.key(Key::Info), s.details), (Outcome::Redraw, None));
        s.key(Key::Info);
        assert_eq!((s.key(Key::Back), s.details), (Outcome::Redraw, None));
        assert_eq!(s.key(Key::Back), Outcome::Close);
        s.key(Key::Info);
        assert_eq!(s.key(Key::Ok), Outcome::Switch(1));
        // Nothing known of the programme: no details.
        s.details = None;
        s.key(Key::Down);
        s.key(Key::Info);
        assert_eq!(s.details, None);
        assert_eq!(Key::parse("info"), Some(Key::Info));
    }

    #[test]
    fn descriptions_in_lines() {
        let text = |d: &str| {
            describe(&Programme { desc: Some(d.into()), ..Default::default() })
                .into_iter()
                .map(|l| l.text)
                .collect::<Vec<_>>()
        };
        assert_eq!(text("One.\n\n\nTwo.\nThree.\n"), ["One.", "", "Two.", "Three."]);
        assert_eq!(text("  "), Vec::<String>::new());
        // No line is wider than the panel, and no word is lost.
        let words = "Donaudampfschifffahrtsgesellschaft WWW mmm iii ".repeat(40);
        let lines = text(&words);
        assert!(lines.len() > 5);
        assert_eq!(lines.join(" "), words.trim());
        let one = "W".repeat(300);
        assert!(text(&one).len() > 3, "a word longer than a line is broken");
        assert_eq!(text(&one).concat(), one);
    }

    /// Writes the guide and its details as ASS events into
    /// `PRMP_CARD_DIR`, to look at in mpv.
    #[test]
    #[ignore]
    fn dump_guide() {
        let Ok(dir) = std::env::var("PRMP_CARD_DIR") else { return };
        let at = 20 * 3600 + 30 * 60;
        let mut list =
            vec![Row::new(1, 1, "Das Erste HD", vec![long(at - 900, at + 2700), long(at + 2700, at + 7200)], at)];
        list.extend(
            (2..=12).map(|i| {
                Row::new(i, i as u32, &format!("Sender {i} HD"), vec![p(at - 60, at + 600, "Nachrichten")], at)
            }),
        );
        let mut s = Screen::new(list, Some(1));
        std::fs::write(format!("{dir}/guide.ass"), s.render(at, Lang::De, &hm)).unwrap();
        s.key(Key::Info);
        std::fs::write(format!("{dir}/details.ass"), s.render(at, Lang::De, &hm)).unwrap();
        s.key(Key::PageDown);
        s.key(Key::PageDown);
        std::fs::write(format!("{dir}/details-end.ass"), s.render(at, Lang::En, &hm)).unwrap();
    }

    #[test]
    fn scrolling_and_refresh() {
        let mut s = Screen::new(rows(20), None);
        assert_eq!(s.top(), 0);
        s.at = 10;
        assert_eq!(s.top(), 10 - ROWS / 2);
        s.at = 19;
        assert_eq!(s.top(), 20 - ROWS);
        let mut few = Screen::new(rows(3), None);
        few.at = 2;
        assert_eq!(few.top(), 0);
        // Channel 120 stays highlighted when one before it goes.
        s.at = 11;
        let mut fewer = rows(20);
        fewer.remove(0);
        s.refresh(fewer, None);
        assert_eq!(s.rows[s.at].id, 120);
        s.refresh(rows(2), None);
        assert_eq!(s.at, 1, "gone: the nearest place");
    }

    #[test]
    fn drawing() {
        let at = 20 * 3600 + 30 * 60;
        let mut on_air = p(at - 1800, at + 900, "Tatort {Spezial}\\N");
        on_air.desc = Some("Ein Fall ".repeat(60));
        on_air.episode = Some("S2 E5".into());
        let list = vec![
            Row::new(1, 1, "Das Erste HD", vec![on_air, p(at + 900, at + 2700, "Tagesthemen")], at),
            Row::new(2, 2, "ZDF", vec![], at),
        ];
        let mut s = Screen::new(list, Some(1));
        let ass = s.render(at, Lang::De, &hm);
        assert!(ass.contains("Programm  ·  Jetzt"), "{ass}");
        assert!(ass.contains("1 / 2    20:30"));
        assert!(ass.contains("▶ 1"), "the channel playing is marked");
        assert!(ass.contains("Tatort (Spezial)/N"), "no ASS codes from outside: {ass}");
        assert!(ass.contains("20:00–20:45  Tatort (Spezial)/N  (S2 E5)"));
        assert!(ass.contains("15 min übrig"));
        assert!(ass.contains("Danach  20:45  Tagesthemen"));
        assert!(ass.contains("keine Angaben"), "ZDF has no programmes");
        assert!(ass.contains('…'), "the description is cut");
        assert!(!ass.contains("Ein Fall Ein Fall Ein Fall Ein Fall Ein Fall Ein Fall Ein Fall Ein Fall Ein Fall Ein Fall Ein Fall Ein Fall Ein Fall"));
        for line in ass.lines() {
            assert!(line.starts_with("{\\an"), "one event per line: {line}");
        }
        s.key(Key::Right);
        let ass = s.render(at, Lang::En, &hm);
        assert!(ass.contains("TV guide  ·  Next"));
        assert!(ass.contains("in 15 min"));
        assert!(ass.contains("Now  20:00  Tatort"));
        s.key(Key::Down);
        let ass = s.render(at, Lang::En, &hm);
        assert!(ass.contains("No programme information for this channel"));
        // Only the next one missing: said so.
        s.rows[1] = Row::new(2, 2, "ZDF", vec![p(at - 60, at + 60, "heute")], at);
        let ass = s.render(at, Lang::En, &hm);
        assert!(ass.contains("Next: no information"), "{ass}");
        assert!(ass.contains("Now  20:29  heute"));
    }

    #[test]
    fn time_shift_words() {
        assert_eq!(Lang::En.behind(45.7), "45 s behind live");
        assert_eq!(Lang::En.behind(185.0), "3 min behind live");
        assert_eq!(Lang::De.behind(185.0), "3 min zeitversetzt");
        assert_eq!(Lang::De.min_left(), "min übrig");
        assert_eq!(Lang::En.live_again(), "Live (paused too long)");
    }

    #[test]
    fn helpers() {
        assert_eq!(cut("  abc  ", 3), "abc");
        assert_eq!(cut("abcdef", 4), "abc…");
        assert_eq!(wrap("one two three four", 9, 2), ["one two", "three…"]);
        assert_eq!(wrap("one two", 9, 2), ["one two"]);
        assert_eq!(wrap("", 9, 2), Vec::<String>::new());
        assert_eq!(minutes(61), 2);
        assert_eq!(minutes(-5), 0);
        assert_eq!(Lang::from_languages("ger,eng", ""), Lang::De);
        assert_eq!(Lang::from_languages("", "de"), Lang::De);
        assert_eq!(Lang::from_languages("eng", "de"), Lang::En);
        assert_eq!(Lang::from_languages("", ""), Lang::En);
        assert_eq!(local_hm(0).len(), 5);
    }
}
