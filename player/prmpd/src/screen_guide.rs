//! The programme guide on the TV screen (0.7.18): the channels with what
//! runs on them, one of them highlighted and chosen with the TV remote,
//! like a set-top box's channel list. It shows one point in time (0.8.36):
//! now at first, then what left and right make of it, which follow the
//! highlighted channel's programmes; another view lists those of one
//! channel. prmpd draws it into
//! mpv's on-screen display (`osd-overlay` with ASS events on a 1920×1080
//! canvas, which mpv scales to the screen), over the channel playing.
//! Info (or the yellow key) opens the details of the highlighted programme
//! in the same panel: everything the guide has about it, to scroll (0.8.32).
//!
//! This module holds the list, what the keys do to it and the drawing;
//! `player_guide.rs` connects it to the player, the remote and mpv.

use crate::ass::{
    ACCENT, Align, BLUE, GREEN, GREY, HEIGHT, LIGHT, PANEL, PANEL_ALPHA, RED, WHITE, WIDTH, YELLOW, cut, rect, runs,
    text,
};
use crate::clock::{Clock, EVENING};
use crate::guide_common::{
    About, Button, Planned, SOON, beside, buttons, episode, extras, facts, first_button, minutes, on_air, record_hint,
    recording,
};
use crate::tv_guide::{Guide, Programme};
use crate::words::Lang;
use std::sync::Arc;

/// Channels shown at once.
pub const ROWS: usize = 8;

/// One channel of the list.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: i64,
    pub number: u32,
    pub name: String,
}

/// The point in time the guide shows (0.8.36): one for all channels, moved
/// along the programmes of the highlighted one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// What is on air, as time goes on.
    Now,
    /// What comes next on each channel.
    Next,
    /// What runs at this time (unix seconds), earlier or later.
    At(i64),
}

/// The two ways to look at it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// Every channel at one time.
    Channels,
    /// One channel, its programmes one below the other.
    Programmes,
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
    /// The next evening ([`EVENING`]).
    Evening,
    /// The same time a day earlier or later.
    DayBack,
    DayForward,
    /// The next view of the guide: the highlighted channel's programmes,
    /// the illustrated guide ([`crate::guide_page`]), all channels again.
    Channel,
    /// Record the highlighted programme, or no longer (0.8.53).
    Record,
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
            "evening" => Key::Evening,
            "day_back" => Key::DayBack,
            "day_forward" => Key::DayForward,
            "channel" => Key::Channel,
            "record" => Key::Record,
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
    /// Record the highlighted programme, or no longer.
    Record,
    /// Go on in the illustrated guide, at this channel and time (none:
    /// now).
    Illustrated(i64, Option<i64>),
}

/// A step where a channel's programmes are not known.
const HALF_HOUR: i64 = 1800;

/// The first one that begins after `t`, and the last one before.
fn after(l: &[Programme], t: i64) -> Option<&Programme> {
    l.get(l.partition_point(|p| p.start <= t))
}

fn before(l: &[Programme], t: i64) -> Option<&Programme> {
    l[..l.partition_point(|p| p.start < t)].last()
}

/// What to show for the time `t`: what runs then, or what begins shortly
/// after if that is about to end (or nothing runs).
fn at_time(l: &[Programme], t: i64) -> Option<&Programme> {
    let on = on_air(l, t);
    let soon = after(l, t).filter(|n| n.start <= t + SOON);
    if on.is_none_or(|p| p.start < t && p.stop <= t + SOON) && soon.is_some() { soon } else { on }
}

/// The guide on the screen: the channels, the one highlighted, the time
/// shown and how.
#[derive(Debug, Clone)]
pub struct Screen {
    pub rows: Vec<Row>,
    guide: Arc<Guide>,
    /// The highlighted channel.
    pub at: usize,
    pub when: When,
    pub view: View,
    /// The channel playing (marked in the list).
    pub playing: Option<i64>,
    /// The details of the highlighted programme are shown instead of the
    /// list, from this line of the text on.
    pub details: Option<usize>,
    /// The button below them that OK presses (0.8.53).
    pub button: usize,
    /// The recordings planned and running (0.8.53); `None`: the player does
    /// not record.
    pub planned: Option<Vec<Planned>>,
    clock: Clock,
    /// When it was last drawn or got a key.
    looked: i64,
}

impl Screen {
    /// The list with the channel playing highlighted.
    pub fn new(rows: Vec<Row>, guide: Arc<Guide>, playing: Option<i64>, now: i64) -> Screen {
        let at = playing.and_then(|id| rows.iter().position(|r| r.id == id)).unwrap_or(0);
        Screen {
            rows,
            guide,
            at,
            when: When::Now,
            view: View::Channels,
            playing,
            details: None,
            button: 0,
            planned: None,
            clock: Clock::Local,
            looked: now,
        }
    }

    /// From the other guide: show this channel, and that time if anything
    /// is known of it.
    pub fn go_to(&mut self, channel: i64, at: Option<i64>, now: i64) {
        self.at = self.rows.iter().position(|r| r.id == channel).unwrap_or(self.at);
        if let Some(t) = at {
            self.jump(t, now);
        }
    }

    /// The highlighted channel and its programme, to record it.
    pub fn highlighted(&self, now: i64) -> Option<(i64, &Programme)> {
        Some((self.rows.get(self.at)?.id, self.programme(now)?))
    }

    /// The recording of programme `p` of channel `id`.
    fn recording(&self, id: i64, p: &Programme) -> Option<&Planned> {
        recording(self.planned.as_deref()?, id, p, self.of(id))
    }

    /// Show the details of the highlighted programme, if anything is known
    /// of it, with the button that fits it.
    fn open_details(&mut self, now: i64) {
        self.button = self.programme(now).map_or(0, |p| first_button(p, now, self.planned.is_some()));
        self.details = self.programme(now).map(|_| 0);
    }

    fn buttons(&self, now: i64) -> &'static [Button] {
        self.programme(now).map_or(&[Button::Watch], |p| buttons(p, now, self.planned.is_some()))
    }

    /// New contents (time went on, the list changed): the same channel
    /// stays highlighted if it is still there.
    pub fn refresh(&mut self, rows: Vec<Row>, guide: Arc<Guide>, playing: Option<i64>, now: i64) {
        let id = self.rows.get(self.at).map(|r| r.id);
        // The programme described may be another one now (the next began).
        let what = |s: &Screen, now| s.programme(now).map(|p| (p.start, p.title.clone()));
        let old = what(self, self.looked);
        self.looked = now;
        self.at =
            id.and_then(|id| rows.iter().position(|r| r.id == id)).unwrap_or(self.at.min(rows.len().saturating_sub(1)));
        (self.rows, self.guide, self.playing) = (rows, guide, playing);
        if self.details.is_some() {
            let new = what(self, now);
            if new != old {
                self.details = new.map(|_| 0);
            }
        }
    }

    /// A channel's programmes.
    fn of(&self, id: i64) -> &[Programme] {
        self.guide.channels.get(&id).map_or(&[], Vec::as_slice)
    }

    /// The highlighted channel's.
    fn list(&self) -> &[Programme] {
        self.rows.get(self.at).map_or(&[], |r| self.of(r.id))
    }

    /// The time shown, as a time.
    fn time(&self, now: i64) -> i64 {
        match self.when {
            When::Now | When::Next => now,
            When::At(t) => t,
        }
    }

    /// The programme of `l` at the time shown.
    fn shown<'a>(&self, l: &'a [Programme], now: i64) -> Option<&'a Programme> {
        match self.when {
            When::Now => on_air(l, now),
            When::Next => after(l, now),
            When::At(t) => at_time(l, t),
        }
    }

    /// Where a channel's own list stands: at the programme shown, else at
    /// the nearest one.
    fn cursor(&self, now: i64) -> usize {
        let l = self.list();
        match self.shown(l, now) {
            Some(p) => l.partition_point(|x| x.start <= p.start).saturating_sub(1),
            None => l.partition_point(|x| x.start <= self.time(now)).min(l.len().saturating_sub(1)),
        }
    }

    /// The highlighted programme.
    fn programme(&self, now: i64) -> Option<&Programme> {
        match self.view {
            View::Channels => self.shown(self.list(), now),
            View::Programmes => self.list().get(self.cursor(now)),
        }
    }

    /// The time at which programme `p` of the highlighted channel is shown.
    fn when_of(&self, p: &Programme, now: i64) -> When {
        let is = |x: Option<&Programme>| x.is_some_and(|x| x.start == p.start);
        if is(on_air(self.list(), now)) {
            When::Now
        } else if is(after(self.list(), now)) {
            When::Next
        } else {
            When::At(p.start)
        }
    }

    /// To the channel's next (previous) programme, wherever it is.
    fn walk(&mut self, forward: bool, now: i64) {
        let Some(from) = self.programme(now).map(|p| p.start) else { return };
        let to = if forward { after(self.list(), from) } else { before(self.list(), from) };
        if let Some(w) = to.map(|p| self.when_of(p, now)) {
            self.when = w;
        }
    }

    /// The same with all channels in view: the time follows the highlighted
    /// channel's programmes, and goes on in half hours where they are not
    /// known. It never passes by now.
    fn go(&mut self, forward: bool, now: i64) {
        let l = self.list();
        let from = self.time(now);
        // The programme shown began earlier (or begins shortly).
        let start = self.shown(l, now).map_or(from, |p| p.start);
        let to = match (self.when, forward) {
            (When::Next, false) => return self.when = When::Now,
            (When::Now, true) => after(l, now),
            (_, true) => after(l, start),
            (_, false) => before(l, start),
        };
        if let Some(p) = to {
            let passes = if forward { from < now && p.start > now } else { from > now && p.start <= now };
            self.when = match self.when {
                _ if passes => When::Now,
                // "Next" is another time on every channel: not from later.
                When::At(t) if forward && t >= now => When::At(p.start),
                _ => self.when_of(p, now),
            };
            return;
        }
        let half = from.div_euclid(HALF_HOUR) * HALF_HOUR;
        let t = match forward {
            true => half + HALF_HOUR,
            false if half < from => half,
            false => half - HALF_HOUR,
        };
        self.jump(t, now);
    }

    /// Show the time `t` if anything is known of it; now if that lies in
    /// between.
    fn jump(&mut self, t: i64, now: i64) {
        let from = self.time(now);
        let passes = (from < now && t > now) || (from > now && t < now);
        if passes || (t - now).abs() < 60 {
            self.when = When::Now;
        } else if self.known(t) {
            self.when = When::At(t);
        }
    }

    fn known(&self, t: i64) -> bool {
        self.rows.iter().any(|r| at_time(self.of(r.id), t).is_some())
    }

    /// The keys that go far; false: `k` is another one.
    fn far(&mut self, k: Key, now: i64) -> bool {
        let from = self.time(now);
        match k {
            // Evening after evening; after the last one known, tonight.
            Key::Evening => {
                let next = [self.clock.evening(from), self.clock.evening(now)];
                if let Some(t) = next.into_iter().find(|&t| self.known(t)) {
                    self.when = When::At(t);
                }
            }
            Key::DayBack => self.jump(self.clock.days_later(from, -1), now),
            Key::DayForward => self.jump(self.clock.days_later(from, 1), now),
            _ => return false,
        }
        true
    }

    /// The first line the details can start with: the last page is full.
    fn last_scroll(&self, now: i64) -> usize {
        self.programme(now).map_or(0, |p| describe(p).len().saturating_sub(DETAIL_LINES))
    }

    /// A key while the details are shown.
    fn details_key(&mut self, k: Key, line: usize, now: i64) -> Outcome {
        let last = self.last_scroll(now);
        // A page overlaps the one before by a line.
        let page = DETAIL_LINES - 1;
        let when = self.when;
        let buttons = self.buttons(now);
        self.button = self.button.min(buttons.len() - 1);
        match k {
            Key::Up => self.details = Some(line.min(last).saturating_sub(1)),
            Key::Down => self.details = Some((line + 1).min(last)),
            Key::PageUp => self.details = Some(line.min(last).saturating_sub(page)),
            Key::PageDown => self.details = Some((line + page).min(last)),
            Key::Left | Key::Right => match beside(self.button, buttons.len(), k == Key::Right) {
                Some(b) => self.button = b,
                None => self.walk(k == Key::Right, now),
            },
            Key::Ok if buttons[self.button] == Button::Record => return Outcome::Record,
            Key::Ok => return Outcome::Switch(self.rows[self.at].id),
            Key::Record => return Outcome::Record,
            Key::Back | Key::Info => self.details = None,
            Key::Channel => (self.view, self.details) = (View::Programmes, None),
            Key::Evening | Key::DayBack | Key::DayForward => {
                self.far(k, now);
            }
        }
        if self.when != when {
            self.details = self.programme(now).map(|_| 0);
        }
        Outcome::Redraw
    }

    /// To the illustrated guide, with the channel and time highlighted.
    fn illustrated(&self) -> Outcome {
        let at = match self.when {
            When::At(t) => Some(t),
            When::Now | When::Next => None,
        };
        Outcome::Illustrated(self.rows[self.at].id, at)
    }

    /// A key while one channel's programmes are shown.
    fn programmes_key(&mut self, k: Key, now: i64) -> Outcome {
        let n = self.rows.len();
        let (at, last) = (self.cursor(now), self.list().len().saturating_sub(1));
        let page = |s: &mut Screen, i: usize| {
            if let Some(w) = s.list().get(i).map(|p| s.when_of(p, now)) {
                s.when = w;
            }
        };
        match k {
            Key::Up => self.walk(false, now),
            Key::Down => self.walk(true, now),
            Key::PageUp => page(self, at.saturating_sub(ROWS)),
            Key::PageDown => page(self, (at + ROWS).min(last)),
            Key::Left => self.at = (self.at + n - 1) % n,
            Key::Right => self.at = (self.at + 1) % n,
            Key::Ok => return Outcome::Switch(self.rows[self.at].id),
            Key::Back => self.view = View::Channels,
            Key::Channel => return self.illustrated(),
            Key::Record => return Outcome::Record,
            Key::Info => self.open_details(now),
            Key::Evening | Key::DayBack | Key::DayForward => {
                self.far(k, now);
            }
        }
        Outcome::Redraw
    }

    pub fn key(&mut self, k: Key, now: i64) -> Outcome {
        self.looked = now;
        let n = self.rows.len();
        if n == 0 {
            return if matches!(k, Key::Ok | Key::Back) { Outcome::Close } else { Outcome::Redraw };
        }
        if let Some(line) = self.details {
            return self.details_key(k, line, now);
        }
        if self.view == View::Programmes {
            return self.programmes_key(k, now);
        }
        match k {
            Key::Up => self.at = (self.at + n - 1) % n,
            Key::Down => self.at = (self.at + 1) % n,
            // A page further, the last (first) one first, then around.
            Key::PageUp => self.at = if self.at == 0 { n - 1 } else { self.at.saturating_sub(ROWS) },
            Key::PageDown => self.at = if self.at == n - 1 { 0 } else { (self.at + ROWS).min(n - 1) },
            Key::Left => self.go(false, now),
            Key::Right => self.go(true, now),
            // The channel playing too: the player decides (nothing to do
            // if it plays live; paused or behind live, live again).
            Key::Ok => return Outcome::Switch(self.rows[self.at].id),
            // From another time back to now first.
            Key::Back if matches!(self.when, When::At(_)) => self.when = When::Now,
            Key::Back => return Outcome::Close,
            // Nothing known of the programme: nothing to show.
            Key::Info => self.open_details(now),
            Key::Record => return Outcome::Record,
            Key::Channel => self.view = View::Programmes,
            Key::Evening | Key::DayBack | Key::DayForward => {
                self.far(k, now);
            }
        }
        Outcome::Redraw
    }

    /// The first of `n` rows shown: the highlighted one, `at`, stays near
    /// the middle.
    fn top(at: usize, n: usize) -> usize {
        at.saturating_sub(ROWS / 2).min(n.saturating_sub(ROWS))
    }

    /// The guide as ASS events for mpv's `osd-overlay`.
    pub fn render(&self, now: i64, lang: Lang) -> String {
        if let (Some(line), Some(r), Some(p)) = (self.details, self.rows.get(self.at), self.programme(now)) {
            return self.render_details(r, p, line, now, lang);
        }
        let mut out = vec![rect(PANEL_X0, PANEL_Y0, PANEL_X1, PANEL_Y1, PANEL, PANEL_ALPHA)];
        match self.view {
            View::Channels => self.render_channels(&mut out, now, lang),
            View::Programmes => self.render_programmes(&mut out, now, lang),
        }
        self.render_about(&mut out, now, lang);
        out.push(self.hint(now, lang));
        out.join("\n")
    }

    /// The time shown, in words: "Now", "Tomorrow 20:15".
    fn when_words(&self, now: i64, lang: Lang) -> String {
        match self.when {
            When::Now => lang.words().now.to_string(),
            When::Next => lang.words().next.to_string(),
            When::At(t) => format!("{} {}", self.clock.day(t, now, lang), self.clock.hm(t)),
        }
    }

    /// The panel's head: `title`, how far off the time shown is, and at
    /// the right `right` and the clock.
    fn head(&self, title: &str, right: &str, now: i64, lang: Lang) -> [String; 3] {
        let y = PANEL_Y0 + HEADER_H / 2;
        let off = match self.when {
            When::At(t) if self.view == View::Channels => {
                distance(t - now, lang).map(|d| format!("    {d}")).unwrap_or_default()
            }
            _ => String::new(),
        };
        [
            runs(PANEL_X0 + 32, y, Align::Left, 40, &[(WHITE, true, title), (GREY, false, &off)], None),
            text(PANEL_X1 - 32, y, Align::Right, 36, GREY, &format!("{right}{}", self.clock.hm(now)), None, false),
            rect(PANEL_X0 + 24, PANEL_Y0 + HEADER_H - 2, PANEL_X1 - 24, PANEL_Y0 + HEADER_H, GREY, "80"),
        ]
    }

    /// Every channel with its programme at the time shown.
    fn render_channels(&self, out: &mut Vec<String>, now: i64, lang: Lang) {
        let w = lang.words();
        let x1 = PANEL_X1;
        let count =
            if self.rows.is_empty() { String::new() } else { format!("{} / {}    ", self.at + 1, self.rows.len()) };
        out.extend(self.head(&format!("{}  ·  {}", w.title, self.when_words(now, lang)), &count, now, lang));
        let top = Self::top(self.at, self.rows.len());
        for (i, r) in self.rows.iter().enumerate().skip(top).take(ROWS) {
            let cy = row(out, i - top, i == self.at);
            let grey = if i == self.at { LIGHT } else { GREY };
            let playing = Some(r.id) == self.playing;
            let num = if r.number > 0 { r.number.to_string() } else { String::new() };
            let marker = if playing { format!("▶ {num}") } else { num };
            out.push(text(COL_NUM, cy, Align::Right, 34, if playing { ACCENT } else { grey }, &marker, None, false));
            let clip = Some((COL_NAME, COL_TIME - 24));
            out.push(text(COL_NAME, cy, Align::Left, 36, WHITE, &cut(&r.name, 18), clip, false));
            let Some(p) = self.shown(self.of(r.id), now) else {
                out.push(text(COL_TITLE, cy, Align::Left, 32, grey, w.nothing, None, false));
                continue;
            };
            // Another time: what begins then stands out from what has been
            // running for a while.
            let begins = matches!(self.when, When::At(t) if p.start > t - SOON);
            let c = if begins { WHITE } else { grey };
            out.push(text(COL_TIME, cy, Align::Left, 32, c, &self.clock.hm(p.start), None, false));
            self.record_mark(out, COL_TITLE - 22, cy, r.id, p);
            let clip = Some((COL_TITLE, COL_RIGHT - 24));
            out.push(text(COL_TITLE, cy, Align::Left, 36, WHITE, &cut(&p.title, 44), clip, false));
            // How far it is at that time; how long it takes if it only begins.
            let right = match self.when {
                When::Next => distance(p.start - now, lang).unwrap_or_default(),
                When::At(_) if begins => format!("{} min", minutes(p.stop - p.start)),
                _ => {
                    out.extend(bar(COL_RIGHT, cy, x1 - 40, p, self.time(now)));
                    continue;
                }
            };
            out.push(text(x1 - 40, cy, Align::Right, 30, grey, &right, None, false));
        }
    }

    /// A red dot at a programme that is or will be recorded.
    fn record_mark(&self, out: &mut Vec<String>, x: i32, y: i32, id: i64, p: &Programme) {
        if self.recording(id, p).is_some() {
            out.push(text(x, y, Align::Center, 30, RED, "●", None, true));
        }
    }

    /// The highlighted channel's programmes, one below the other.
    fn render_programmes(&self, out: &mut Vec<String>, now: i64, lang: Lang) {
        let w = lang.words();
        let Some(r) = self.rows.get(self.at) else { return };
        let number = if r.number > 0 { format!("{}  ", r.number) } else { String::new() };
        // The times are in the list.
        let when = match self.programme(now) {
            Some(p) if matches!(self.when, When::At(_)) => self.clock.day(p.start, now, lang),
            _ => self.when_words(now, lang),
        };
        out.extend(self.head(&format!("{number}{}  ·  {when}", cut(&r.name, 40)), "", now, lang));
        let l = self.list();
        if l.is_empty() {
            let y = row(out, 0, false);
            out.push(text(COL_DAY, y, Align::Left, 32, GREY, w.no_guide, None, false));
        }
        let at = self.cursor(now);
        let top = Self::top(at, l.len());
        let on = on_air(l, now).map(|p| p.start);
        let mut day = String::new();
        for (i, p) in l.iter().enumerate().skip(top).take(ROWS) {
            let cy = row(out, i - top, i == at);
            // The day, where it begins.
            let d = self.clock.day(p.start, now, lang);
            if d != day {
                out.push(text(COL_DAY, cy, Align::Left, 32, LIGHT, &d, None, false));
                day = d;
            }
            let (live, over) = (on == Some(p.start), p.stop <= now);
            let grey = if i == at { LIGHT } else { GREY };
            let (c, bright) = (if live { ACCENT } else { grey }, if over { grey } else { WHITE });
            out.push(text(COL_START, cy, Align::Left, 32, c, &self.clock.hm(p.start), None, false));
            self.record_mark(out, COL_START_TITLE - 18, cy, r.id, p);
            let subtitle = About::of(p).subtitle.filter(|s| *s != p.title);
            let title = cut(&p.title, 64);
            let more = subtitle
                .filter(|_| title.chars().count() < 52)
                .map(|s| format!("   {}", cut(s, 64 - title.chars().count())))
                .unwrap_or_default();
            let clip = Some((COL_START_TITLE, COL_RIGHT - 24));
            let parts = [(bright, false, title.as_str()), (grey, false, more.as_str())];
            out.push(runs(COL_START_TITLE, cy, Align::Left, 36, &parts, clip));
            if live {
                out.extend(bar(COL_RIGHT, cy, PANEL_X1 - 40, p, now));
            } else {
                let len = format!("{} min", minutes(p.stop - p.start));
                out.push(text(PANEL_X1 - 40, cy, Align::Right, 30, grey, &len, None, false));
            }
        }
    }

    /// Below the list: the highlighted programme, described.
    fn render_about(&self, out: &mut Vec<String>, now: i64, lang: Lang) {
        let w = lang.words();
        let Some(r) = self.rows.get(self.at) else { return };
        let (x0, x1) = (PANEL_X0, PANEL_X1);
        let dy = LIST_Y + ROWS as i32 * ROW_H + 16;
        out.push(rect(x0 + 24, dy - 10, x1 - 24, dy - 8, GREY, "80"));
        let clip = Some((x0 + 32, x1 - 32));
        let line = |i: i32, c: &str, s: &str| text(x0 + 32, dy + 72 + i * 40, Align::Left, 30, c, s, clip, false);
        let alone = self.view == View::Programmes;
        let p = self.programme(now);
        match p {
            Some(p) => {
                let mut head = format!("{}–{}  {}", self.clock.hm(p.start), self.clock.hm(p.stop), p.title);
                if let Some(e) = &p.episode {
                    head.push_str(&format!("  ({})", episode(e, lang)));
                }
                let clip = Some((x0 + 32, x1 - 380));
                out.push(text(x0 + 32, dy + 24, Align::Left, 36, WHITE, &cut(&head, 72), clip, true));
                // The head says how far off another time is.
                let when = match self.when {
                    When::At(_) if !alone && (p.start > now || p.stop <= now) => facts(p, lang).join("  ·  "),
                    _ => progress(p, now, lang),
                };
                out.push(text(x1 - 32, dy + 24, Align::Right, 30, GREY, &cut(&when, 24), None, false));
                let of = About::of(p);
                let about: Vec<&str> = [of.heading(), of.text].into_iter().flatten().collect();
                let lines = wrap(&about.join(" – "), 100, if alone { 3 } else { 2 });
                out.extend((0..).zip(&lines).map(|(i, l)| line(i, LIGHT, l)));
            }
            None => {
                out.push(text(x0 + 32, dy + 24, Align::Left, 36, WHITE, &cut(&r.name, 60), clip, true));
                let why = if self.list().is_empty() {
                    w.no_guide.to_string()
                } else {
                    format!("{}: {}", self.when_words(now, lang), w.nothing)
                };
                out.push(line(0, GREY, &why));
            }
        }
        // What comes after it (one channel's list shows that itself).
        let then = after(self.list(), p.map_or(self.time(now), |p| p.start));
        if let Some(o) = then.filter(|_| !alone) {
            out.push(line(2, GREY, &cut(&format!("{}  {}  {}", w.then, self.clock.hm(o.start), o.title), 100)));
        }
    }

    /// The keys, at the foot of the panel; the colour keys as dots.
    fn hint(&self, now: i64, lang: Lang) -> String {
        let w = lang.words();
        let evening = format!("{}:{:02}", EVENING.0, EVENING.1);
        let (keys, blue, back) = match (self.view, self.when) {
            (View::Channels, When::At(_)) => (w.hint_channels, w.hint_one, w.hint_now),
            (View::Channels, _) => (w.hint_channels, w.hint_one, w.hint_close),
            (View::Programmes, _) => (w.hint_programmes, w.hint_pictures, w.hint_all_back),
        };
        let mut parts = vec![(GREY, false, keys)];
        let shown = self.programme(now).filter(|_| self.planned.is_some());
        let does = shown.and_then(|p| record_hint(p, self.recording(self.rows.get(self.at)?.id, p), now, lang));
        let record = does.map(|does| (RED, does));
        let colours = [(GREEN, evening.as_str()), (YELLOW, w.hint_info), (BLUE, blue)];
        for (c, s) in record.into_iter().chain(colours) {
            parts.extend([(GREY, false, "    "), (c, false, "● "), (GREY, false, s)]);
        }
        let ok = self.hint_ok(now, lang);
        parts.extend([(GREY, false, "    "), (GREY, false, ok), (GREY, false, "    "), (GREY, false, back)]);
        runs((PANEL_X0 + PANEL_X1) / 2, PANEL_Y1 - 28, Align::Center, 26, &parts, None)
    }

    /// OK leads to the channel, also from a programme that is not on now.
    fn hint_ok(&self, now: i64, lang: Lang) -> &'static str {
        let w = lang.words();
        if self.programme(now).is_none_or(|p| p.start <= now && p.stop > now) { w.hint_watch } else { w.hint_switch }
    }

    /// The details of programme `p` on channel `r`, its text from `line` on.
    fn render_details(&self, r: &Row, p: &Programme, line: usize, now: i64, lang: Lang) -> String {
        let w = lang.words();
        let (x0, x1, y0) = (PANEL_X0, PANEL_X1, PANEL_Y0);
        let (left, right) = (x0 + 32, x1 - 32);
        let clip = Some((left, right));
        let mut out = vec![rect(x0, y0, x1, PANEL_Y1, PANEL, PANEL_ALPHA)];
        // The channel, now, next or the day, and the clock.
        let head_y = y0 + HEADER_H / 2;
        let when = match self.when {
            When::At(_) => self.clock.day(p.start, now, lang),
            _ => self.when_words(now, lang),
        };
        let rec = self.recording(r.id, p);
        let number = if r.number > 0 { format!("{}  ", r.number) } else { String::new() };
        let head = format!("{number}{}  ·  {when}", cut(&r.name, 40));
        out.push(text(left, head_y, Align::Left, 40, WHITE, &head, None, true));
        out.push(text(right, head_y, Align::Right, 36, GREY, &self.clock.hm(now), None, false));
        out.push(rect(x0 + 24, y0 + HEADER_H - 2, x1 - 24, y0 + HEADER_H, GREY, "80"));
        // The title, then when it runs and how far it has.
        let y = y0 + HEADER_H + 44;
        out.push(text(left, y, Align::Left, 46, WHITE, &cut(&p.title, 72), clip, true));
        let hm = |t| self.clock.hm(t);
        let mut when = format!("{}–{}  ·  {} min", hm(p.start), hm(p.stop), minutes(p.stop - p.start));
        let far = progress(p, now, lang);
        if !far.is_empty() {
            when.push_str(&format!("  ·  {far}"));
        }
        out.push(text(left, y + 52, Align::Left, 32, LIGHT, &when, clip, false));
        if p.start <= now && p.stop > now {
            out.extend(bar(COL_RIGHT, y + 52, right, p, now));
        }
        // What it is: genre, year, episode, and what comes with it.
        let mut facts = facts(p, lang);
        facts.extend(p.episode.as_deref().map(|e| episode(e, lang)));
        facts.extend(extras(p, now, lang).into_iter().map(String::from));
        out.push(text(left, y + 96, Align::Left, 30, ACCENT, &cut(&facts.join("  ·  "), 80), clip, false));
        if let Some(rec) = rec {
            let word = format!("● {}", if rec.running { w.recording_now } else { w.recording_planned });
            out.push(text(right, y + 96, Align::Right, 30, RED, &word, None, true));
        }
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
        self.render_buttons(&mut out, p, rec, now, lang);
        let mut parts = vec![(GREY, false, w.hint_details)];
        if let Some(does) = self.planned.as_ref().and_then(|_| record_hint(p, rec, now, lang)) {
            parts.extend([(GREY, false, "    "), (RED, false, "● "), (GREY, false, does)]);
        }
        parts.extend([(GREY, false, "    "), (GREY, false, w.hint_list)]);
        out.push(runs((x0 + x1) / 2, PANEL_Y1 - 28, Align::Center, 26, &parts, None));
        out.join("\n")
    }

    /// The buttons under the details, and at their sides the channel's
    /// programmes before and after.
    fn render_buttons(&self, out: &mut Vec<String>, p: &Programme, rec: Option<&Planned>, now: i64, lang: Lang) {
        let y = BUTTON_Y + BUTTON_H / 2;
        let all: Vec<(String, i32)> = self
            .buttons(now)
            .iter()
            .map(|b| {
                let label = b.label(p, now, rec, lang);
                // As in the app: a ring where nothing is planned yet.
                let mark = if rec.is_some() { "●" } else { "○" };
                let label = if *b == Button::Record { format!("{mark}  {label}") } else { label.to_string() };
                let width = label.chars().map(char_width).sum::<u32>() * 32 / 1000 + 56;
                (label, width as i32)
            })
            .collect();
        let total = all.iter().map(|b| b.1).sum::<i32>() + 20 * (all.len() as i32 - 1);
        let from = (PANEL_X0 + PANEL_X1 - total) / 2;
        let mut x = from;
        for (i, (label, width)) in all.iter().enumerate() {
            let chosen = i == self.button.min(all.len() - 1);
            let (ground, ink) = if chosen { (HIGHLIGHT, WHITE) } else { ("3A3430", LIGHT) };
            out.push(rect(x, BUTTON_Y, x + width, BUTTON_Y + BUTTON_H, ground, "00"));
            if chosen {
                out.push(rect(x, BUTTON_Y + BUTTON_H - 4, x + width, BUTTON_Y + BUTTON_H, WHITE, "00"));
            }
            let label = match label.split_at_checked("●".len()) {
                Some((mark @ ("●" | "○"), rest)) => vec![(RED, true, mark), (ink, chosen, rest)],
                _ => vec![(ink, chosen, label.as_str())],
            };
            out.push(runs(x + width / 2, y, Align::Center, 32, &label, None));
            x += width + 20;
        }
        let l = self.list();
        let side = |p: &Programme| format!("{}  {}", self.clock.hm(p.start), p.title);
        let (left, right) = (PANEL_X0 + 32, PANEL_X1 - 32);
        if let Some(b) = before(l, p.start) {
            let s = format!("◀  {}", cut(&side(b), 34));
            out.push(text(left, y, Align::Left, 26, GREY, &s, Some((left, from - 24)), false));
        }
        if let Some(a) = after(l, p.start) {
            let s = format!("{}  ▶", cut(&side(a), 34));
            out.push(text(right, y, Align::Right, 26, GREY, &s, Some((x + 4, right)), false));
        }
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
    let about = About::of(p);
    let mut out: Vec<Line> = Vec::new();
    if let Some(s) = about.heading() {
        out.extend(wrap_all(s).into_iter().map(|text| Line { text, heading: true }));
    }
    for para in about.paragraphs() {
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

// Layout (canvas pixels).
const PANEL_X0: i32 = 96;
const PANEL_X1: i32 = WIDTH - 96;
const HEADER_H: i32 = 72;
const ROW_H: i32 = 60;
const DETAIL_H: i32 = 196;
const FOOTER_H: i32 = 52;
const PANEL_Y1: i32 = HEIGHT - 40;
pub const PANEL_Y0: i32 = PANEL_Y1 - (HEADER_H + 8 + ROWS as i32 * ROW_H + 16 + DETAIL_H + FOOTER_H);
const COL_NUM: i32 = PANEL_X0 + 120;
const COL_NAME: i32 = PANEL_X0 + 148;
const COL_TIME: i32 = PANEL_X0 + 560;
const COL_TITLE: i32 = PANEL_X0 + 680;
const COL_RIGHT: i32 = PANEL_X1 - 240;
const LIST_Y: i32 = PANEL_Y0 + HEADER_H + 8;
/// One channel's programmes: the day, the time, the title.
const COL_DAY: i32 = PANEL_X0 + 40;
const COL_START: i32 = PANEL_X0 + 220;
const COL_START_TITLE: i32 = PANEL_X0 + 330;
/// The details' text: where it starts, its lines, and the scroll bar.
const DETAIL_Y: i32 = PANEL_Y0 + HEADER_H + 180;
const DETAIL_LINE_H: i32 = 42;
/// The buttons below it.
const BUTTON_H: i32 = 54;
const BUTTON_Y: i32 = PANEL_Y1 - FOOTER_H - BUTTON_H - 6;
pub const DETAIL_LINES: usize = ((BUTTON_Y - 10 - DETAIL_Y) / DETAIL_LINE_H) as usize;
const SCROLL_X: i32 = PANEL_X1 - 38;
const HIGHLIGHT: &str = "8A5A28";
/// Row `i` of the list: its bar if highlighted; the middle of its height.
fn row(out: &mut Vec<String>, i: usize, highlighted: bool) -> i32 {
    let y = LIST_Y + i as i32 * ROW_H;
    if highlighted {
        out.push(rect(PANEL_X0 + 16, y + 2, PANEL_X1 - 16, y + ROW_H - 2, HIGHLIGHT, "10"));
    }
    y + ROW_H / 2
}

/// How far the programme has run, as a bar from `x0` to `x1`.
fn bar(x0: i32, y: i32, x1: i32, p: &Programme, at: i64) -> [String; 2] {
    let len = (p.stop - p.start).max(1);
    let done = ((at - p.start).clamp(0, len) as f64 / len as f64 * (x1 - x0) as f64).round() as i32;
    [rect(x0, y - 5, x1, y + 5, GREY, "90"), rect(x0, y - 5, x0 + done, y + 5, WHITE, "10")]
}

/// How far off something `s` seconds from now is: "in 45 min", "2 h 5 min
/// ago"; nothing from a day on.
fn distance(s: i64, lang: Lang) -> Option<String> {
    let m = if s < 0 { -s / 60 } else { minutes(s) };
    let n = match m {
        ..=90 => format!("{m} min"),
        m if m % 60 == 0 => format!("{} h", m / 60),
        m => format!("{} h {} min", m / 60, m % 60),
    };
    let w = lang.words();
    match (s < 0, lang) {
        _ if m >= 24 * 60 => None,
        (false, _) => Some(format!("{} {n}", w.starts_in)),
        (true, Lang::De) => Some(format!("{} {n}", w.ago)),
        (true, Lang::En) => Some(format!("{n} {}", w.ago)),
    }
}

/// Where programme `p` stands: how long it still runs, when it begins (if
/// today), or that it is over.
fn progress(p: &Programme, now: i64, lang: Lang) -> String {
    let w = lang.words();
    if p.stop <= now {
        w.over.to_string()
    } else if p.start <= now {
        format!("{} {}", minutes(p.stop - now), w.left)
    } else {
        distance(p.start - now, lang).unwrap_or_default()
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::local_hm;

    fn p(start: i64, stop: i64, title: &str) -> Programme {
        Programme { start, stop, title: title.into(), ..Default::default() }
    }

    /// Channels with ids 1, 2, … and their programmes.
    fn screen(channels: Vec<(&str, Vec<Programme>)>, now: i64) -> Screen {
        let row =
            |(i, c): (usize, &(&str, Vec<Programme>))| Row { id: i as i64 + 1, number: i as u32 + 1, name: c.0.into() };
        let rows = channels.iter().enumerate().map(row).collect();
        let channels = channels.into_iter().enumerate().map(|(i, c)| (i as i64 + 1, c.1)).collect();
        let mut s = Screen::new(rows, Arc::new(Guide { channels, ..Default::default() }), Some(1), now);
        s.clock = Clock::Utc;
        s
    }

    fn names(n: usize) -> Vec<(&'static str, Vec<Programme>)> {
        vec![("Channel", vec![]); n]
    }

    /// The title shown for each channel.
    fn titles(s: &Screen, now: i64) -> Vec<String> {
        s.rows.iter().map(|r| s.shown(s.of(r.id), now).map_or("-".into(), |p| p.title.clone())).collect()
    }

    const DAY: i64 = 86_400;
    /// 20:30 on Wednesday 23 December 2026.
    const AT: i64 = 1_798_057_800;

    /// The time `hhmm`, `day` days after the one of [`AT`].
    fn t(day: i64, hhmm: i64) -> i64 {
        AT.div_euclid(DAY) * DAY + day * DAY + (hhmm / 100) * 3600 + (hhmm % 100) * 60
    }

    /// Programmes one after the other: the times they begin, and the last
    /// one's end.
    fn day(day: i64, times: &[(i64, &str)], end: i64) -> Vec<Programme> {
        let ends = times.iter().skip(1).map(|x| x.0).chain([end]);
        times.iter().zip(ends).map(|(x, e)| p(t(day, x.0), t(day, e), x.1)).collect()
    }

    /// Three channels whose programmes begin at different times, today and
    /// tomorrow; the fourth has none.
    fn evening() -> Screen {
        let one =
            |d| day(d, &[(1800, "Sport"), (2000, "News"), (2015, "Film"), (2145, "Report"), (2215, "Late film")], 2359);
        let two = |d| {
            day(d, &[(1900, "Bulletin"), (1925, "Series"), (2015, "Crime"), (2115, "Journal"), (2145, "Talk")], 2330)
        };
        let three = |d| day(d, &[(1850, "Magazine"), (2020, "Documentary"), (2150, "Concert")], 2350);
        let both = |f: &dyn Fn(i64) -> Vec<Programme>| [f(0), f(1)].concat();
        screen(vec![("One", both(&one)), ("Two", both(&two)), ("Three", both(&three)), ("Four", vec![])], AT)
    }

    #[test]
    fn at_a_time() {
        let l = day(0, &[(1900, "a"), (2000, "b"), (2020, "c"), (2200, "d")], 2300);
        let show = |hhmm| at_time(&l, t(0, hhmm)).map(|p| p.title.as_str());
        assert_eq!(show(1930), Some("a"));
        assert_eq!(show(2000), Some("b"));
        assert_eq!(show(2009), Some("b"));
        assert_eq!(show(2015), Some("c"), "b ends in 5 minutes");
        assert_eq!(show(1852), Some("a"), "nothing yet, but soon");
        assert_eq!((show(1830), show(2300)), (None, None));
        // A short one that begins right then is what was asked for.
        let l = day(0, &[(2000, "news"), (2005, "weather"), (2010, "film")], 2200);
        assert_eq!(at_time(&l, t(0, 2005)).unwrap().title, "weather");
        // Two sources overlap: the later one.
        let l = vec![p(0, 100, "x"), p(50, 150, "y")];
        assert_eq!((on_air(&l, 60).unwrap().title.as_str(), before(&l, 50).unwrap().title.as_str()), ("y", "x"));
    }

    #[test]
    fn along_the_programmes() {
        let mut s = evening();
        assert_eq!(titles(&s, AT), ["Film", "Crime", "Documentary", "-"]);
        s.key(Key::Right, AT);
        assert_eq!(
            (s.when, titles(&s, AT)),
            (When::Next, ["Report", "Journal", "Concert", "-"].map(String::from).to_vec())
        );
        // Then the highlighted channel sets the time for all.
        s.key(Key::Right, AT);
        assert_eq!(s.when, When::At(t(0, 2215)));
        assert_eq!(titles(&s, AT), ["Late film", "Talk", "Concert", "-"]);
        // Up and down leave the time alone, however far they go.
        for k in [Key::Down, Key::Down, Key::Down, Key::Up, Key::Up] {
            s.key(k, AT);
        }
        assert_eq!((s.at, s.when), (1, When::At(t(0, 2215))));
        // Now along the second channel's.
        s.key(Key::Right, AT);
        assert_eq!(s.when, When::At(t(1, 1900)));
        s.key(Key::Left, AT);
        s.key(Key::Left, AT);
        assert_eq!(s.when, When::Next, "Talk, then Journal: its next one");
        s.key(Key::Left, AT);
        assert_eq!(s.when, When::Now);
        // The past.
        s.key(Key::Left, AT);
        assert_eq!((s.when, titles(&s, AT)[0].as_str()), (When::At(t(0, 1925)), "Sport"));
        s.key(Key::Left, AT);
        assert_eq!(s.when, When::At(t(0, 1900)));
        s.key(Key::Right, AT);
        s.key(Key::Right, AT);
        assert_eq!(s.when, When::Now);
        // Back leads to now, then closes.
        s.key(Key::Evening, AT);
        assert_eq!((s.key(Key::Back, AT), s.when), (Outcome::Redraw, When::Now));
        assert_eq!(s.key(Key::Back, AT), Outcome::Close);
    }

    #[test]
    fn a_later_time_does_not_go_back() {
        // At 21:30, the first channel still shows what is on air now; right
        // leads to what follows, for all at that time.
        let mut s = evening();
        s.when = When::At(t(0, 2130));
        assert_eq!(titles(&s, AT)[0], "Film");
        s.key(Key::Right, AT);
        assert_eq!(s.when, When::At(t(0, 2145)));
        assert_eq!(titles(&s, AT), ["Report", "Talk", "Concert", "-"], "Three: begins in 5 minutes");
        s.key(Key::Left, AT);
        assert_eq!(s.when, When::Now);
        // From the past over a gap (nothing on air now): now comes first.
        let gap = |now| screen(vec![("A", day(0, &[(1800, "a")], 1900)), ("A", day(0, &[(2200, "b")], 2300))], now);
        let mut s = gap(AT);
        s.when = When::At(t(0, 1800));
        s.key(Key::Right, AT);
        assert_eq!(s.when, When::At(t(0, 1830)), "nothing further known here: half hours");
        s.at = 1;
        s.key(Key::Right, AT);
        assert_eq!(s.when, When::Now);
        s.key(Key::Right, AT);
        assert_eq!(s.when, When::Next);
        s.key(Key::Right, AT);
        assert_eq!(s.when, When::Next, "nothing known of any channel later");
    }

    #[test]
    fn a_channel_without_programmes() {
        let mut s = evening();
        s.at = 3;
        s.key(Key::Right, AT);
        assert_eq!(s.when, When::At(t(0, 2100)));
        s.key(Key::Right, AT);
        assert_eq!(s.when, When::At(t(0, 2130)));
        s.key(Key::Left, AT);
        s.key(Key::Left, AT);
        assert_eq!(s.when, When::Now);
        s.key(Key::Left, AT);
        assert_eq!(s.when, When::At(t(0, 2000)));
        // Nothing to describe or to list, but both can be asked for.
        s.key(Key::Info, AT);
        assert_eq!(s.details, None);
        s.key(Key::Channel, AT);
        for k in [Key::Down, Key::Up, Key::PageDown, Key::PageUp, Key::Info] {
            assert_eq!(s.key(k, AT), Outcome::Redraw);
        }
        assert!(s.render(AT, Lang::En).contains("No programme information for this channel"));
        // No guide at all: every key is harmless.
        let mut s = screen(names(3), AT);
        for k in [Key::Right, Key::Left, Key::Evening, Key::DayForward, Key::DayBack] {
            s.key(k, AT);
            assert_eq!(s.when, When::Now);
        }
    }

    #[test]
    fn evenings_and_days() {
        let mut s = evening();
        s.key(Key::Evening, AT);
        assert_eq!(s.when, When::At(t(1, 2015)), "today's has begun: tomorrow's");
        assert_eq!(titles(&s, AT), ["Film", "Crime", "Documentary", "-"]);
        s.key(Key::Evening, AT);
        assert_eq!(s.when, When::At(t(1, 2015)), "none known after that");
        s.key(Key::DayBack, AT);
        assert_eq!(s.when, When::Now, "today's 20:15 is past: now comes first");
        // In the afternoon.
        let noon = t(0, 1830);
        s.key(Key::Evening, noon);
        assert_eq!(s.when, When::At(t(0, 2015)));
        s.key(Key::Evening, noon);
        assert_eq!(s.when, When::At(t(1, 2015)));
        s.key(Key::Evening, noon);
        assert_eq!(s.when, When::At(t(0, 2015)), "after the last one, tonight's");
        s.when = When::Now;
        s.key(Key::DayForward, noon);
        assert_eq!(s.when, When::At(t(1, 1830)));
        s.key(Key::DayForward, noon);
        assert_eq!(s.when, When::At(t(1, 1830)), "no further day known");
        s.key(Key::DayBack, noon + 5);
        assert_eq!(s.when, When::Now, "the same time today");
        s.key(Key::DayBack, noon);
        assert_eq!(s.when, When::Now, "nothing known of yesterday");
    }

    #[test]
    fn one_channel() {
        let mut s = evening();
        s.key(Key::Channel, AT);
        assert_eq!((s.view, s.cursor(AT)), (View::Programmes, 2));
        s.key(Key::Down, AT);
        assert_eq!(s.when, When::Next);
        s.key(Key::Down, AT);
        assert_eq!(s.when, When::At(t(0, 2215)));
        s.key(Key::Down, AT);
        assert_eq!(s.when, When::At(t(1, 1800)), "the next day");
        let ass = s.render(AT, Lang::De);
        for part in ["1  One  ·  Morgen", "in 21 h 30 min", "}Heute", "}Morgen", "}Sport", "mit Bildern", "90 min"] {
            assert!(ass.contains(part), "{part}: {ass}");
        }
        s.key(Key::PageUp, AT);
        assert_eq!(s.cursor(AT), 0);
        s.key(Key::Up, AT);
        assert_eq!(s.cursor(AT), 0, "the first one known");
        s.key(Key::PageDown, AT);
        s.key(Key::PageDown, AT);
        assert_eq!(s.cursor(AT), 9, "the last one");
        // The other channels at the same time; the list keeps it too.
        s.key(Key::Evening, AT);
        s.key(Key::Evening, AT);
        s.key(Key::Right, AT);
        assert_eq!((s.at, s.when, s.programme(AT).unwrap().title.as_str()), (1, When::At(t(1, 2015)), "Crime"));
        s.key(Key::Left, AT);
        s.key(Key::Left, AT);
        assert_eq!(s.at, 3, "around");
        s.key(Key::Right, AT);
        s.key(Key::Back, AT);
        assert_eq!((s.view, s.when, s.at), (View::Channels, When::At(t(1, 2015)), 0));
        // The details of one lead along the programmes, and back here.
        s.key(Key::Channel, AT);
        s.key(Key::Info, AT);
        s.key(Key::Right, AT);
        assert_eq!((s.programme(AT).unwrap().title.as_str(), s.details), ("Report", Some(0)));
        let ass = s.render(AT, Lang::En);
        for part in ["1  One  ·  Tomorrow", "}Go to channel", "OK press", "}Back to the list", "}◀  20:15"] {
            assert!(ass.contains(part), "{part}: {ass}");
        }
        s.key(Key::Back, AT);
        assert_eq!((s.view, s.details), (View::Programmes, None));
        assert_eq!(s.key(Key::Ok, AT), Outcome::Switch(1));
        s.key(Key::Info, AT);
        s.key(Key::Channel, AT);
        assert_eq!((s.view, s.details), (View::Programmes, None));
        // Then the illustrated guide, at the time shown; Back: all channels.
        assert_eq!(s.key(Key::Channel, AT), Outcome::Illustrated(1, Some(t(1, 2145))));
        s.when = When::Next;
        assert_eq!(s.key(Key::Channel, AT), Outcome::Illustrated(1, None));
        s.key(Key::Back, AT);
        assert_eq!(s.view, View::Channels);
        // And from there, at another channel and time.
        s.go_to(2, Some(t(1, 2015)), AT);
        assert_eq!((s.at, s.when), (1, When::At(t(1, 2015))));
        s.go_to(99, None, AT);
        assert_eq!(s.at, 1);
    }

    /// Marks and buttons for recordings.
    #[test]
    fn recording_from_the_list() {
        let mut s = evening();
        assert_eq!(s.key(Key::Record, AT), Outcome::Record);
        let (id, p) = s.highlighted(AT).map(|(id, p)| (id, p.clone())).unwrap();
        assert!(!s.render(AT, Lang::De).contains("aufnehmen"), "a player that does not record");
        let planned =
            |running| Planned { id: 5, channel: id, title: p.title.clone(), start: p.start, stop: p.stop, running };
        s.planned = Some(vec![]);
        let ass = s.render(AT, Lang::De);
        // The colour keys' dots.
        let dots = |ass: &str| ass.matches('●').count();
        assert!(ass.contains("aufnehmen"), "{ass}");
        let keys = dots(&ass);
        s.planned = Some(vec![planned(false)]);
        assert_eq!(dots(&s.render(AT, Lang::De)), keys + 1);
        s.planned = Some(vec![planned(true)]);
        assert_eq!(dots(&s.render(AT, Lang::De)), keys + 1);
        // The details: on now, so it can be watched; then the recording.
        s.key(Key::Info, AT);
        let ass = s.render(AT, Lang::De);
        assert!(ass.contains("● Wird gerade aufgenommen") && ass.contains("Aufnahme beenden"), "{ass}");
        assert_eq!((s.button, s.key(Key::Ok, AT)), (0, Outcome::Switch(id)));
        s.key(Key::Right, AT);
        assert_eq!((s.button, s.key(Key::Ok, AT)), (1, Outcome::Record));
        // On to the next programme, with the same button.
        s.key(Key::Right, AT);
        assert_eq!((s.when, s.button, s.key(Key::Ok, AT)), (When::Next, 1, Outcome::Record));
        let ass = s.render(AT, Lang::De);
        assert!(
            ass.contains("Zum Sender") && ass.contains("○") && ass.contains("Aufnehmen") && ass.contains("▶"),
            "{ass}"
        );
        // Opened at one still to come: recording it is what OK offers.
        s.key(Key::Back, AT);
        s.key(Key::Info, AT);
        assert_eq!(s.button, 1);
    }

    #[test]
    fn keys() {
        let mut s = screen(names(20), 0);
        s.at = 2;
        assert_eq!(s.key(Key::Up, 0), Outcome::Redraw);
        assert_eq!(s.key(Key::Up, 0), Outcome::Redraw);
        assert_eq!(s.at, 0);
        s.key(Key::Up, 0);
        assert_eq!(s.at, 19, "around");
        s.key(Key::Down, 0);
        assert_eq!(s.at, 0);
        s.key(Key::PageDown, 0);
        assert_eq!(s.at, ROWS);
        s.key(Key::PageDown, 0);
        s.key(Key::PageDown, 0);
        assert_eq!(s.at, 19);
        s.key(Key::PageDown, 0);
        assert_eq!(s.at, 0, "from the last one to the first");
        s.key(Key::PageUp, 0);
        assert_eq!(s.at, 19);
        assert_eq!(s.key(Key::Ok, 0), Outcome::Switch(20));
        s.at = 0;
        assert_eq!(s.key(Key::Ok, 0), Outcome::Switch(1), "the channel playing: the player decides");
        assert_eq!(s.key(Key::Back, 0), Outcome::Close);
        let row = |id| Row { id, number: 0, name: String::new() };
        let playing = Screen::new((1..5).map(row).collect(), Default::default(), Some(3), 0);
        assert_eq!(playing.at, 2, "the channel playing is highlighted");
        let mut empty = screen(vec![], 0);
        for k in [Key::Down, Key::Right, Key::Evening, Key::Channel, Key::Info] {
            assert_eq!(empty.key(k, 0), Outcome::Redraw);
        }
        assert!(empty.render(0, Lang::En).contains("TV guide"));
        assert_eq!(empty.key(Key::Ok, 0), Outcome::Close);
        assert_eq!(Key::parse("page_down"), Some(Key::PageDown));
        assert_eq!(Key::parse("day_forward"), Some(Key::DayForward));
        assert_eq!(Key::parse("menu"), None);
    }

    #[test]
    fn days_in_words() {
        let day = |d, lang| Clock::Utc.day(t(d, 2015), AT, lang);
        assert_eq!([-1, 0, 1].map(|d| day(d, Lang::De)), ["Gestern", "Heute", "Morgen"]);
        assert_eq!([2, 9].map(|d| day(d, Lang::De)), ["Fr 25.12.", "Fr 1.1."]);
        assert_eq!([-2, 9].map(|d| day(d, Lang::En)), ["Mon 21 Dec", "Fri 1 Jan"]);
        assert_eq!(Clock::Utc.evening(AT), t(1, 2015));
        assert_eq!(Clock::Utc.evening(t(8, 2014)), t(8, 2015));
        assert_eq!(Clock::Utc.days_later(AT, 9), AT + 9 * DAY);
        assert_eq!(distance(45 * 60, Lang::En).unwrap(), "in 45 min");
        assert_eq!(distance(200 * 60, Lang::De).unwrap(), "in 3 h 20 min");
        assert_eq!(distance(-120 * 60, Lang::De).unwrap(), "vor 2 h");
        assert_eq!(distance(-30 * 60 - 40, Lang::En).unwrap(), "30 min ago");
        assert_eq!(distance(DAY, Lang::En), None);
        // The local clock agrees with itself, whatever the zone.
        let e = Clock::Local.evening(AT);
        assert_eq!(local_hm(e), "20:15");
        assert_eq!(local_hm(Clock::Local.days_later(e, 200)), "20:15", "across daylight saving");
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
        let at = AT;
        let list = vec![
            ("Das Erste HD", vec![long(at - 900, at + 2700), p(at + 2700, at + 3600, "Tagesthemen")]),
            ("ZDF", vec![]),
        ];
        let mut s = screen(list.clone(), at);
        assert_eq!(s.key(Key::Info, at), Outcome::Redraw);
        assert_eq!(s.details, Some(0));
        let ass = s.render(at, Lang::De);
        for part in [
            "1  Das Erste HD  ·  Jetzt",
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
        let n = describe(s.programme(at).unwrap()).len();
        assert!(n > DETAIL_LINES + 3, "{n}");
        for _ in 0..n + 5 {
            s.key(Key::Down, at);
        }
        assert_eq!(s.details, Some(n - DETAIL_LINES));
        let ass = s.render(at, Lang::De);
        assert!(ass.contains("}Regie: Erika Beispiel") && ass.contains("}Mit: Max Muster, (x)"), "{ass}");
        s.key(Key::PageUp, at);
        assert_eq!(s.details, Some((n - DETAIL_LINES).saturating_sub(DETAIL_LINES - 1)));
        // The next programme, from its top; it has no text.
        s.key(Key::Right, at);
        assert_eq!((s.when, s.details), (When::Next, Some(0)));
        let ass = s.render(at, Lang::En);
        assert!(ass.contains("Next") && ass.contains("}Tagesthemen") && ass.contains("}No description"), "{ass}");
        assert!(ass.contains("in 45 min"));
        // It has begun meanwhile and nothing is known after it: the details
        // close (nothing to describe).
        let (rows, guide, later) = (s.rows.clone(), s.guide.clone(), at + 2800);
        s.refresh(rows, guide, Some(1), later);
        assert_eq!(s.details, None);
        // Back and Info lead to the list, Back from there closes the guide.
        let mut s = screen(list, at);
        s.key(Key::Info, at);
        assert_eq!((s.key(Key::Info, at), s.details), (Outcome::Redraw, None));
        s.key(Key::Info, at);
        assert_eq!((s.key(Key::Back, at), s.details), (Outcome::Redraw, None));
        assert_eq!(s.key(Key::Back, at), Outcome::Close);
        s.key(Key::Info, at);
        assert_eq!(s.key(Key::Ok, at), Outcome::Switch(1));
        // Nothing known of the programme: no details.
        s.details = None;
        s.key(Key::Down, at);
        s.key(Key::Info, at);
        assert_eq!(s.details, None);
        assert_eq!(Key::parse("info"), Some(Key::Info));
        // One that is over says so.
        let mut s = evening();
        s.when = When::At(t(0, 1800));
        s.key(Key::Info, AT);
        assert!(s.render(AT, Lang::En).contains("18:00–20:00  ·  120 min  ·  over"));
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

    /// Writes the guide's views as ASS events into `PRMP_CARD_DIR`, to look
    /// at in mpv. The programmes are made up.
    #[test]
    #[ignore]
    fn dump_guide() {
        let Ok(dir) = std::env::var("PRMP_CARD_DIR") else { return };
        let mut one = day(0, &[(1750, "Quizshow"), (1850, "Vorabendserie"), (2000, "Nachrichten")], 2015);
        one.push(long(t(0, 2015), t(0, 2145)));
        one.extend(day(
            0,
            &[(2145, "Reportage: Leben am Fluss"), (2215, "Nachrichten am Abend"), (2245, "Der Spätfilm")],
            2359,
        ));
        let morning = [
            (0, "Kurzfilme"),
            (530, "Morgenmagazin"),
            (900, "Nachrichten"),
            (905, "Garten und Küche"),
            (955, "Zoogeschichten"),
        ];
        one.extend(day(
            1,
            &[&morning[..], &[(1800, "Quizshow"), (2000, "Nachrichten"), (2015, "Die große Samstagsshow")]].concat(),
            2330,
        ));
        let two = |d| {
            day(
                d,
                &[
                    (1900, "Nachrichten"),
                    (1925, "Die Bergretter"),
                    (2015, "Ein starkes Team"),
                    (2145, "Auslandsmagazin"),
                    (2230, "Gespräch am Abend"),
                ],
                2330,
            )
        };
        let three =
            |d| day(d, &[(1830, "Kulturmagazin"), (2020, "Unter Wasser: die Welt der Riffe"), (2150, "Konzert")], 2350);
        let late = |d| {
            day(
                d,
                &[
                    (1945, "Aktuelle Stunde"),
                    (2015, "Reise in den Süden"),
                    (2100, "Wissen kompakt"),
                    (2145, "Regional aktuell"),
                    (2215, "Kabarett"),
                ],
                2359,
            )
        };
        let two_days = |f: &dyn Fn(i64) -> Vec<Programme>| [f(0), f(1)].concat();
        let mut list = vec![
            ("Erstes HD", one),
            ("Zweites HD", two_days(&two)),
            ("Kultur HD", two_days(&three)),
            ("Region West", two_days(&late)),
            ("Musik", vec![]),
        ];
        for n in ["Region Nord", "Region Süd", "Info HD", "Doku", "Kinder"] {
            list.push((n, two_days(if n.len() % 2 == 0 { &two } else { &late })));
        }
        let mut s = screen(list, AT);
        let planned = |id, channel, hhmm, end, running| {
            let (start, stop) = (t(0, hhmm), t(0, end));
            Planned { id, channel, title: String::new(), start, stop, running }
        };
        s.planned = Some(vec![planned(1, 1, 2015, 2145, true), planned(2, 1, 2215, 2245, false)]);
        let save =
            |name: &str, s: &Screen| std::fs::write(format!("{dir}/{name}.ass"), s.render(AT, Lang::De)).unwrap();
        save("1-now", &s);
        s.key(Key::Right, AT);
        save("2-next", &s);
        s.key(Key::Right, AT);
        save("3-later", &s);
        s.key(Key::Evening, AT);
        save("4-evening", &s);
        s.key(Key::Back, AT);
        s.key(Key::Channel, AT);
        save("5-channel", &s);
        for _ in 0..5 {
            s.key(Key::Down, AT);
        }
        save("6-channel-night", &s);
        s.key(Key::Back, AT);
        s.key(Key::Back, AT);
        s.key(Key::Info, AT);
        save("7-details", &s);
        s.key(Key::Back, AT);
        s.key(Key::Left, AT);
        std::fs::write(format!("{dir}/8-past-en.ass"), s.render(AT, Lang::En)).unwrap();
        s.key(Key::Channel, AT);
        std::fs::write(format!("{dir}/9-channel-en.ass"), s.render(AT, Lang::En)).unwrap();
    }

    #[test]
    fn scrolling_and_refresh() {
        assert_eq!(Screen::top(0, 20), 0);
        assert_eq!(Screen::top(10, 20), 10 - ROWS / 2);
        assert_eq!(Screen::top(19, 20), 20 - ROWS);
        assert_eq!(Screen::top(2, 3), 0);
        // Channel 12 stays highlighted when one before it goes.
        let mut s = screen(names(20), 0);
        s.at = 11;
        let mut fewer = s.rows.clone();
        fewer.remove(0);
        s.refresh(fewer.clone(), Default::default(), None, 0);
        assert_eq!(s.rows[s.at].id, 12);
        fewer.truncate(2);
        s.refresh(fewer, Default::default(), None, 0);
        assert_eq!(s.at, 1, "gone: the nearest place");
        s.refresh(vec![], Default::default(), None, 0);
        assert_eq!((s.at, s.key(Key::Ok, 0)), (0, Outcome::Close));
    }

    #[test]
    fn drawing() {
        let at = AT;
        let mut on_air = p(at - 1800, at + 900, "Tatort {Spezial}\\N");
        on_air.desc = Some("Ein Fall ".repeat(60));
        on_air.episode = Some("S2 E5".into());
        let list = vec![("Das Erste HD", vec![on_air, p(at + 900, at + 2700, "Tagesthemen")]), ("ZDF", vec![])];
        let mut s = screen(list, at);
        let ass = s.render(at, Lang::De);
        assert!(ass.contains("Programm  ·  Jetzt"), "{ass}");
        assert!(ass.contains("1 / 2    20:30"));
        assert!(ass.contains("▶ 1"), "the channel playing is marked");
        assert!(ass.contains("Tatort (Spezial)/N"), "no ASS codes from outside: {ass}");
        assert!(ass.contains("20:00–20:45  Tatort (Spezial)/N  (S2 E5)"));
        assert!(ass.contains("15 min übrig"));
        assert!(ass.contains("Danach  20:45  Tagesthemen"));
        assert!(ass.contains("keine Angaben"), "ZDF has no programmes");
        assert!(ass.contains('…'), "the description is cut");
        assert!(!ass.contains(&"Ein Fall ".repeat(13)));
        assert!(ass.contains("20:15") && ass.contains("Zurück schließen"), "the keys");
        for line in ass.lines() {
            assert!(line.starts_with("{\\an"), "one event per line: {line}");
        }
        s.key(Key::Right, at);
        let ass = s.render(at, Lang::En);
        assert!(ass.contains("TV guide  ·  Next"));
        assert!(ass.contains("in 15 min"));
        s.key(Key::Down, at);
        let ass = s.render(at, Lang::En);
        assert!(ass.contains("No programme information for this channel"));
        // Another time: its day, and how far off it is.
        let mut s = evening();
        s.key(Key::Right, at);
        s.key(Key::Right, at);
        let ass = s.render(at, Lang::En);
        for part in ["TV guide  ·  Today 22:15", "    in 1 h 45 min", "}104 min", "OK go to channel", "Back to now"] {
            assert!(ass.contains(part), "{part}: {ass}");
        }
        assert_eq!(ass.matches("in 1 h 45 min").count(), 1, "said once");
        s.at = 1;
        assert!(s.render(at, Lang::En).contains("Then  19:00  Bulletin"), "tomorrow's first");
        // Only the time shown is not known.
        s.when = When::At(t(0, 2345));
        assert!(s.render(at, Lang::En).contains("Today 23:45: no information"));
    }

    #[test]
    fn time_shift_words() {
        assert_eq!(Lang::En.behind(45.7), "45 s behind live");
        assert_eq!(Lang::En.behind(185.0), "3 min behind live");
        assert_eq!(Lang::De.behind(185.0), "3 min zeitversetzt");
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
