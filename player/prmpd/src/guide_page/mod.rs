//! The illustrated TV guide on the TV (0.8.53): full screen, set like a
//! printed one, as in the app. A screen shows one part of the day of some
//! channels, a column each, with pictures and texts where there is room
//! ([`layout`]). The arrow keys leaf: left and right to other channels, up
//! and down to another part of the day. OK chooses: a programme is
//! highlighted, the arrow keys go from one to the next (and turn the page
//! at its edge), and OK shows its details, with buttons to watch and to
//! record it.
//!
//! This module holds the state and the keys (pure, tested) and draws
//! ([`draw`]). The drawing on the TV, its pictures and the remote's keys
//! are `player_guide_page.rs`.

mod draw;
pub mod layout;
pub mod look;

pub use draw::{Pictures, Wanted};

use crate::clock::Clock;
use crate::guide_common::{Button, Planned, SOON, beside, buttons, first_button, recording};
use crate::screen_guide::{Key, Row};
use crate::tv_guide::{Guide, Programme};
use crate::words::Lang;
use layout::{Cell, DayPart, Layout, Setter, When};
use std::sync::Arc;

/// What a key leads to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Redraw,
    /// Nothing to change (at the guide's end).
    Nothing,
    Close,
    /// Switch to this channel (and close the guide).
    Switch(i64),
    /// Record the chosen programme, or no longer.
    Record,
    /// Go on in the guide that is a list, at this channel and time (none:
    /// now).
    List(i64, Option<i64>),
}

/// The programme chosen: its channel and start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chosen {
    pub channel: i64,
    pub start: i64,
}

/// The details of the programme chosen: the first line of the text shown,
/// and the button the OK key presses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Details {
    pub line: usize,
    pub button: usize,
}

/// What the page is about; from the player.
#[derive(Debug, Clone, Default)]
pub struct Contents {
    pub rows: Vec<Row>,
    pub guide: Arc<Guide>,
    pub playing: Option<i64>,
    /// The recordings planned and running; `None`: the player does not
    /// record.
    pub planned: Option<Vec<Planned>>,
    /// Whether pictures can be fetched.
    pub pictures: bool,
    pub lang: Lang,
}

/// The guide on the TV.
#[derive(Debug, Clone)]
pub struct Page {
    of: Contents,
    clock: Clock,
    /// How wide the screen is where it is [`look::HEIGHT`] high.
    width: f32,
    layout: Arc<Layout>,
    /// Counts pages set: two with the same number look the same.
    set: u64,
    chosen: Option<Chosen>,
    details: Option<Details>,
    /// The left and right keys go to what is on at this time.
    time: i64,
}

/// What a page shows, for telling whether it has to be drawn again.
#[derive(Debug, Clone, PartialEq)]
pub struct Version {
    pub set: u64,
    pub playing: Option<i64>,
    pub planned: Option<Vec<Planned>>,
}

impl Page {
    /// The page with what is on now, on `channel` or the one playing.
    pub fn new(of: Contents, channel: Option<i64>, at: Option<i64>, now: i64) -> Page {
        Page::with(of, channel, at, now, Clock::Local)
    }

    fn with(of: Contents, channel: Option<i64>, at: Option<i64>, now: i64, clock: Clock) -> Page {
        let width = look::HEIGHT * 16.0 / 9.0;
        let n = columns(width);
        let first = channel.or(of.playing).and_then(|id| of.rows.iter().position(|r| r.id == id)).unwrap_or(0);
        let when = When::at(at.unwrap_or(now), clock);
        let layout = Layout { when, first: first / n * n, columns: vec![], width: 0.0 };
        let mut p = Page { of, clock, width, layout: Arc::new(layout), set: 0, chosen: None, details: None, time: now };
        p.lay(when, first / n * n);
        p
    }

    fn setter(&self) -> Setter<'_> {
        Setter {
            rows: &self.of.rows,
            guide: &self.of.guide,
            clock: self.clock,
            lang: self.of.lang,
            pictures: self.of.pictures,
        }
    }

    /// Set the page `when` from channel `first` on.
    fn lay(&mut self, when: When, first: usize) {
        let n = columns(self.width);
        let width = (self.width - 2.0 * look::MARGIN) / n as f32;
        self.layout = Arc::new(self.setter().page(when, first, n, width));
        self.set += 1;
    }

    /// The picture is this wide where it is [`look::HEIGHT`] high.
    pub fn resize(&mut self, width: f32) {
        if (width - self.width).abs() < 0.5 || !(200.0..10_000.0).contains(&width) {
            return;
        }
        self.width = width;
        let n = columns(width);
        self.lay(self.layout.when, self.layout.first / n * n);
    }

    /// New contents: the same channels, time and programme stay if they
    /// are still there.
    pub fn refresh(&mut self, of: Contents) {
        let old = std::mem::replace(&mut self.of, of);
        let same = Arc::ptr_eq(&old.guide, &self.of.guide)
            && old.rows == self.of.rows
            && (old.pictures, old.lang) == (self.of.pictures, self.of.lang);
        if same {
            return;
        }
        let n = columns(self.width);
        let first = old.rows.get(self.layout.first).and_then(|r| self.of.rows.iter().position(|o| o.id == r.id));
        let first = first.unwrap_or(self.layout.first.min(self.of.rows.len().saturating_sub(1)));
        self.lay(self.layout.when, first / n * n);
        if let Some(c) = self.chosen
            && self.programme().is_none()
        {
            // Another one now: that at its time, or none.
            let l = self.of.guide.channels.get(&c.channel).map_or(&[][..], Vec::as_slice);
            let at = l.partition_point(|p| p.start <= c.start).checked_sub(1).map(|i| l[i].start);
            self.chosen = at.filter(|_| self.row(c.channel).is_some()).map(|start| Chosen { start, ..c });
            self.details = None;
        }
        if self.chosen.is_some() && self.details.is_none() && self.cell().is_none() {
            self.chosen = None;
        }
    }

    pub fn version(&self) -> Version {
        Version { set: self.set, playing: self.of.playing, planned: self.of.planned.clone() }
    }

    pub fn chosen(&self) -> Option<Chosen> {
        self.chosen
    }

    pub fn details(&self) -> Option<Details> {
        self.details
    }

    fn row(&self, channel: i64) -> Option<usize> {
        self.of.rows.iter().position(|r| r.id == channel)
    }

    /// The programmes of the channel chosen, and which of them it is.
    fn place(&self) -> Option<(&[Programme], usize)> {
        let c = self.chosen?;
        let l = self.of.guide.channels.get(&c.channel)?;
        Some((l, l.binary_search_by_key(&c.start, |p| p.start).ok()?))
    }

    /// The programme chosen.
    pub fn programme(&self) -> Option<&Programme> {
        self.place().map(|(l, i)| &l[i])
    }

    /// Its recording, planned or running.
    pub fn recording(&self) -> Option<&Planned> {
        let (l, i) = self.place()?;
        recording(self.of.planned.as_deref()?, self.chosen?.channel, &l[i], l)
    }

    /// Where the programme chosen is on the page: column and cell.
    fn cell(&self) -> Option<(usize, usize)> {
        let c = self.chosen?;
        let column = self.row(c.channel)?.checked_sub(self.layout.first)?;
        let cell = self.layout.columns.get(column)?.cells.iter().position(|x| x.start == c.start)?;
        Some((column, cell))
    }

    fn choose(&mut self, column: usize, cell: usize) {
        let c = &self.layout.columns[column].cells[cell];
        let channel = self.of.rows[self.layout.first + column].id;
        self.chosen = Some(Chosen { channel, start: c.start });
    }

    /// The cell of a column for the time `t`: what is on then, if it goes
    /// on for a while, else what begins nearest to it (at 20:15, the film
    /// that begins at 20:20).
    fn on_at(&self, column: usize, t: i64) -> Option<usize> {
        let cells = &self.layout.columns.get(column)?.cells;
        let on = |c: &Cell| c.start <= t && c.stop > t && c.stop - t >= SOON.min((c.stop - c.start) / 2);
        let nearest = || (0..cells.len()).min_by_key(|&i| (cells[i].start - t).abs());
        cells.iter().position(on).or_else(nearest)
    }

    /// The first and the last moment the guide knows of its channels.
    fn range(&self, now: i64) -> (i64, i64) {
        let of = |r: &Row| self.of.guide.channels.get(&r.id).filter(|l| !l.is_empty());
        let all = || self.of.rows.iter().filter_map(of);
        let from = all().map(|l| l[0].start).min().unwrap_or(now);
        let to = all().map(|l| l[l.len() - 1].stop).max().unwrap_or(now + 1);
        (from.min(now), to.max(now + 1))
    }

    /// Whether the guide says anything about the page `w`.
    fn known(&self, w: When, now: i64) -> bool {
        let (from, to) = self.range(now);
        w.start(self.clock) < to && w.end(self.clock) > from
    }

    /// To another part of the day, if the guide goes that far.
    fn turn_time(&mut self, w: When, now: i64) -> bool {
        let turns = w != self.layout.when && self.known(w, now);
        if turns {
            self.lay(w, self.layout.first);
        }
        turns
    }

    /// To the next channels or those before, around the list's ends.
    fn turn_channels(&mut self, forward: bool) -> bool {
        let (n, len) = (columns(self.width), self.of.rows.len());
        if len <= n {
            return false;
        }
        let first = match forward {
            true if self.layout.first + n >= len => 0,
            true => self.layout.first + n,
            false if self.layout.first == 0 => (len - 1) / n * n,
            false => self.layout.first - n,
        };
        self.lay(self.layout.when, first);
        true
    }

    /// The page a key other than the arrows leads to.
    fn other_time(&self, k: Key, now: i64) -> Option<When> {
        let w = self.layout.when;
        let prime = |w: When| When { part: DayPart::Prime, ..w };
        Some(match k {
            Key::DayBack => w.days_later(-1, self.clock),
            Key::DayForward => w.days_later(1, self.clock),
            // This day's prime time; from there, the next day's; after the
            // last one known, tonight's.
            Key::Evening => {
                let next = if w.part == DayPart::Prime { w.days_later(1, self.clock) } else { prime(w) };
                if self.known(next, now) { next } else { prime(When::at(now, self.clock)) }
            }
            _ => return None,
        })
    }

    pub fn key(&mut self, k: Key, now: i64) -> Outcome {
        if self.of.rows.is_empty() {
            return if matches!(k, Key::Ok | Key::Back) { Outcome::Close } else { Outcome::Nothing };
        }
        if k == Key::Channel {
            return self.list(now);
        }
        match self.details {
            Some(d) if self.programme().is_some() => self.details_key(k, d, now),
            _ if self.chosen.is_some() => self.chosen_key(k, now),
            _ => self.leaf_key(k, now),
        }
    }

    /// To the other guide, with the channel and time looked at.
    fn list(&self, now: i64) -> Outcome {
        let here = When::at(now, self.clock) == self.layout.when;
        let on = |p: &&Programme| p.start <= now && p.stop > now;
        match (self.chosen, self.programme()) {
            (Some(c), Some(p)) => Outcome::List(c.channel, (!on(&p)).then_some(p.start)),
            _ => {
                let shown = self.layout.first..self.layout.first + self.layout.columns.len();
                let playing = self.of.playing.filter(|&id| self.row(id).is_some_and(|i| shown.contains(&i)));
                let channel = playing.unwrap_or(self.of.rows[self.layout.first].id);
                Outcome::List(channel, (!here).then(|| self.layout.when.start(self.clock)))
            }
        }
    }

    /// Keys while nothing is chosen: they leaf.
    fn leaf_key(&mut self, k: Key, now: i64) -> Outcome {
        let w = self.layout.when;
        let turned = match k {
            Key::Left | Key::PageDown => self.turn_channels(false),
            Key::Right | Key::PageUp => self.turn_channels(true),
            Key::Up => self.turn_time(w.turn(false, self.clock), now),
            Key::Down => self.turn_time(w.turn(true, self.clock), now),
            Key::Evening | Key::DayBack | Key::DayForward => {
                self.other_time(k, now).is_some_and(|w| self.turn_time(w, now))
            }
            Key::Ok | Key::Info | Key::Record => self.enter(now),
            Key::Back => {
                let here = When::at(now, self.clock);
                if here == w {
                    return Outcome::Close;
                }
                self.lay(here, self.layout.first);
                true
            }
            Key::Channel => false,
        };
        if turned { Outcome::Redraw } else { Outcome::Nothing }
    }

    /// Choose a programme: in the column of the channel playing, else the
    /// first; what is on now, or the evening's main programme, else the
    /// first one.
    fn enter(&mut self, now: i64) -> bool {
        let playing = self.of.playing.and_then(|id| self.row(id)?.checked_sub(self.layout.first));
        let columns = || playing.into_iter().chain(0..self.layout.columns.len());
        let filled = |c: &usize| self.layout.columns.get(*c).is_some_and(|c| !c.cells.is_empty());
        let Some(column) = columns().find(filled) else { return false };
        let cells = &self.layout.columns[column].cells;
        let on = cells.iter().position(|c| c.start <= now && c.stop > now);
        let main = || cells.iter().position(|c| c.main);
        let cell = on.or_else(main).unwrap_or(0);
        self.time = cells[cell].start;
        self.choose(column, cell);
        true
    }

    /// Keys while a programme is chosen: they go to another one.
    fn chosen_key(&mut self, k: Key, now: i64) -> Outcome {
        let Some((column, cell)) = self.cell() else {
            self.chosen = None;
            return Outcome::Redraw;
        };
        let moved = match k {
            Key::Up | Key::Down => self.along(column, cell, k == Key::Down, now),
            Key::Left | Key::Right => self.across(column, k == Key::Right),
            Key::PageUp | Key::PageDown => self.turn_channels(k == Key::PageUp) && self.settle(column),
            Key::Evening | Key::DayBack | Key::DayForward => {
                let from = self.layout.when.start(self.clock);
                let turned = self.other_time(k, now).is_some_and(|w| self.turn_time(w, now));
                if turned {
                    let to = self.layout.when.start(self.clock);
                    self.time = if k == Key::Evening { to + SOON } else { self.time + to - from };
                }
                turned && self.settle(column)
            }
            Key::Ok | Key::Info => {
                self.open(None, now);
                true
            }
            Key::Back => {
                self.chosen = None;
                true
            }
            Key::Record => return Outcome::Record,
            Key::Channel => false,
        };
        if moved { Outcome::Redraw } else { Outcome::Nothing }
    }

    /// To the next programme of the column or the one before, on the next
    /// page if need be (an empty one is passed over).
    fn along(&mut self, column: usize, cell: usize, down: bool, now: i64) -> bool {
        let n = self.layout.columns[column].cells.len();
        let next = if down { Some(cell + 1).filter(|c| *c < n) } else { cell.checked_sub(1) };
        if let Some(c) = next {
            self.choose(column, c);
        } else {
            let (old, set, was) = (self.layout.clone(), self.set, self.chosen);
            loop {
                if !self.turn_time(self.layout.when.turn(down, self.clock), now) {
                    (self.layout, self.set) = (old, set);
                    return false;
                }
                let n = self.layout.columns[column].cells.len();
                if n == 0 {
                    continue;
                }
                self.choose(column, if down { 0 } else { n - 1 });
                if self.chosen != was || n == 1 {
                    break;
                }
                // The one chosen goes on here: to the next after it.
                self.choose(column, if down { 1 } else { n - 2 });
                break;
            }
        }
        self.keep_time();
        true
    }

    /// The left and right keys go by the programme chosen now.
    fn keep_time(&mut self) {
        self.time = self.chosen.map_or(self.time, |c| c.start);
    }

    /// To the programme on beside it, on the next page if need be (channels
    /// without programmes are passed over).
    fn across(&mut self, column: usize, right: bool) -> bool {
        let mut at = column;
        for _ in 0..self.of.rows.len() {
            let n = self.layout.columns.len();
            let next = if right { Some(at + 1).filter(|c| *c < n) } else { at.checked_sub(1) };
            at = match next {
                Some(c) => c,
                None => {
                    // With one page only, around it.
                    self.turn_channels(right);
                    if right { 0 } else { self.layout.columns.len() - 1 }
                }
            };
            if let Some(cell) = self.on_at(at, self.time) {
                self.choose(at, cell);
                return true;
            }
        }
        false
    }

    /// After the page turned: the programme at the same time.
    fn settle(&mut self, column: usize) -> bool {
        let last = self.layout.columns.len().saturating_sub(1);
        let columns = std::iter::once(column.min(last)).chain(0..=last);
        let found = columns.filter_map(|c| Some((c, self.on_at(c, self.time)?))).next();
        match found {
            Some((c, i)) => self.choose(c, i),
            None => self.chosen = None,
        }
        true
    }

    /// Show the details of the programme chosen, with `button` or the one
    /// that fits it.
    fn open(&mut self, button: Option<usize>, now: i64) {
        let records = self.of.planned.is_some();
        self.details = self.programme().map(|p| {
            let button = button.unwrap_or_else(|| first_button(p, now, records));
            Details { line: 0, button: button.min(buttons(p, now, records).len() - 1) }
        });
    }

    /// The buttons under the details.
    fn buttons(&self, now: i64) -> &'static [Button] {
        self.programme().map_or(&[], |p| buttons(p, now, self.of.planned.is_some()))
    }

    fn details_key(&mut self, k: Key, d: Details, now: i64) -> Outcome {
        let buttons = self.buttons(now);
        let button = d.button.min(buttons.len() - 1);
        let (last, rows) = self.programme().map(|p| self.detail(p)).map_or((0, 1), |d| (d.last(), d.rows));
        let line = d.line.min(last);
        // A page overlaps the one before by a line.
        let page = rows.max(2) - 1;
        let to = match k {
            Key::Up => line.saturating_sub(1),
            Key::Down => (line + 1).min(last),
            Key::PageUp => line.saturating_sub(page),
            Key::PageDown => (line + page).min(last),
            Key::Left | Key::Right => {
                let right = k == Key::Right;
                match beside(button, buttons.len(), right) {
                    Some(button) => self.details = Some(Details { button, ..d }),
                    None if !self.walk(right, button, now) => return Outcome::Nothing,
                    None => {}
                }
                return Outcome::Redraw;
            }
            Key::Ok => {
                return match buttons[button] {
                    Button::Watch => Outcome::Switch(self.chosen.map_or(0, |c| c.channel)),
                    Button::Record => Outcome::Record,
                };
            }
            Key::Record => return Outcome::Record,
            Key::Back | Key::Info => {
                self.details = None;
                self.close_details();
                return Outcome::Redraw;
            }
            // As in the other guide: the details of what is on then.
            Key::Evening | Key::DayBack | Key::DayForward => {
                self.close_details();
                let moved = self.chosen.is_some() && self.chosen_key(k, now) == Outcome::Redraw;
                self.open(None, now);
                return if moved { Outcome::Redraw } else { Outcome::Nothing };
            }
            Key::Channel => return Outcome::Nothing,
        };
        if to == d.line {
            return Outcome::Nothing;
        }
        self.details = Some(Details { line: to, button });
        Outcome::Redraw
    }

    /// Back on the page: a programme it had no room for gives way to the
    /// one next to it.
    fn close_details(&mut self) {
        let Some(c) = self.chosen.filter(|_| self.cell().is_none()) else { return };
        let column = self.row(c.channel).and_then(|r| r.checked_sub(self.layout.first));
        let cells = column.and_then(|i| self.layout.columns.get(i)).map_or(&[][..], |x| &x.cells);
        match cells.iter().rposition(|x| x.start <= c.start).or((!cells.is_empty()).then_some(0)) {
            Some(i) => self.choose(column.unwrap_or(0), i),
            None => self.chosen = None,
        }
        self.keep_time();
    }

    /// In the details, to the channel's programme before or after; the
    /// page behind follows.
    fn walk(&mut self, forward: bool, button: usize, now: i64) -> bool {
        let Some((l, i)) = self.place() else { return false };
        let next = if forward { l.get(i + 1) } else { i.checked_sub(1).map(|i| &l[i]) };
        let Some(start) = next.map(|p| p.start) else { return false };
        self.chosen = self.chosen.map(|c| Chosen { start, ..c });
        let when = When::at(start, self.clock);
        if when != self.layout.when && self.cell().is_none() {
            self.lay(when, self.layout.first);
        }
        self.keep_time();
        self.open(Some(button), now);
        true
    }
}

/// So many columns fit a screen this wide.
fn columns(width: f32) -> usize {
    (((width - 2.0 * look::MARGIN) / look::COLUMN) as usize).clamp(1, 12)
}

#[cfg(test)]
mod tests;
