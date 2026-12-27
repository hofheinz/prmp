//! Draws the illustrated TV guide ([`super::Page`]): the page itself, which
//! takes a while (some thousand letters), and on a copy of it the
//! programme chosen, its details and the line that names the keys.

use super::layout::{Cell, DayPart, Text, episode, print_time};
use super::look::{self, Dark};
use super::{Details, Page};
use crate::guide_common::recording;
use crate::screen_guide::Words;
use crate::tv_guide::Programme;
use prmp_info::canvas::{Canvas, Color, Rect, Style, polyline};
use prmp_info::theme::{medium, regular, semi};
use std::collections::HashMap;
use std::sync::Arc;

/// A picture in the size it is shown in.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Wanted {
    pub url: String,
    pub width: u32,
    pub height: u32,
}

/// The pictures there are; `None`: it cannot be had.
pub type Pictures = HashMap<Wanted, Option<Arc<Canvas>>>;

/// How dark a programme that is over gets.
const OVER: f32 = 0.5;

/// The panel with the details, and in it the picture's width, the text's
/// lines and the buttons' height.
const PANEL_WIDTH: f32 = 1500.0;
const PANEL_TOP: f32 = look::ABOVE;
const PANEL_BOTTOM: f32 = look::HEIGHT - look::FOOT - 24.0;
const PANEL_PAD: f32 = 44.0;
const PHOTO: f32 = 500.0;
const PHOTO_HEIGHT: f32 = 310.0;
const DETAIL_LINE: f32 = 40.0;
const BUTTON: f32 = 66.0;
const DETAIL: Style = regular(28.0);
const DETAIL_TITLE: Style = Style::new(50.0, prmp_info::font::Weight::NarrowHeavy, Dark::INK);
const DETAIL_TITLE_LINE: f32 = 56.0;

/// The words of a programme's details, broken into lines.
pub(super) struct Detail {
    title: Vec<String>,
    /// The lines of the text; true: the subtitle.
    lines: Vec<(String, bool)>,
    /// So many of them are shown at a time.
    pub rows: usize,
}

impl Detail {
    /// The last line the text can begin with.
    pub fn last(&self) -> usize {
        self.lines.len().saturating_sub(self.rows)
    }
}

/// A sign on the remote's keys, in the line that names them.
#[derive(Clone, Copy)]
enum Sign {
    Up,
    Down,
    Left,
    Right,
    Back2,
    Forward2,
    /// A colour key.
    Dot(u32),
    Word(&'static str),
}

const GREEN: u32 = 0x4caf50;
const BLUE: u32 = 0x3f82e8;
const RED: u32 = 0xe5484d;

fn faded(c: Color, ground: Color, over: bool) -> Color {
    if over { c.mix(ground, OVER) } else { c }
}

fn triangle(c: &mut Canvas, points: [(f32, f32); 3], color: Color) {
    if let Some(p) = polyline(&points, true) {
        c.fill(&p, color);
    }
}

/// Draw a sign; returns where the next thing begins.
fn sign(c: &mut Canvas, s: Sign, x: f32, y: f32, color: Color) -> f32 {
    let (a, b) = (8.5, 7.0);
    let mut left = |x: f32| triangle(c, [(x + 2.0 * b, y - a), (x + 2.0 * b, y + a), (x, y)], color);
    match s {
        Sign::Left => left(x),
        Sign::Back2 => {
            left(x);
            left(x + 2.0 * b);
            return x + 4.0 * b + 7.0;
        }
        Sign::Right => triangle(c, [(x, y - a), (x, y + a), (x + 2.0 * b, y)], color),
        Sign::Forward2 => {
            triangle(c, [(x, y - a), (x, y + a), (x + 2.0 * b, y)], color);
            triangle(c, [(x + 2.0 * b, y - a), (x + 2.0 * b, y + a), (x + 4.0 * b, y)], color);
            return x + 4.0 * b + 7.0;
        }
        Sign::Up => triangle(c, [(x, y + b), (x + 2.0 * a, y + b), (x + a, y - b)], color),
        Sign::Down => triangle(c, [(x, y - b), (x + 2.0 * a, y - b), (x + a, y + b)], color),
        Sign::Dot(d) => {
            c.circle(x + 9.0, y, 9.0, Color::hex(d));
            return x + 18.0 + 7.0;
        }
        Sign::Word(w) => return x + c.text_mid(x, y, w, &semi(23.0).color(Dark::INK)) + 9.0,
    }
    x + 2.0 * a + 7.0
}

impl Page {
    fn words(&self) -> &'static Words {
        self.of.lang.words()
    }

    fn inner(&self) -> f32 {
        self.layout.width - look::PAD_START - look::PAD_END
    }

    fn time(&self, t: i64) -> String {
        print_time(t, self.clock, self.of.lang)
    }

    /// The pictures the page needs in a drawing `scale` times as large as
    /// its measures: that of the details first, then from the top.
    pub fn wanted(&self, scale: f32) -> Vec<Wanted> {
        if !self.of.pictures {
            return vec![];
        }
        let mut all: Vec<Wanted> = Vec::new();
        if self.details.is_some() {
            all.extend(self.programme().and_then(|p| self.photo(p, scale)));
        }
        let mut cells: Vec<(f32, Wanted)> = Vec::new();
        for (i, c) in self.layout.columns.iter().enumerate() {
            let l = self.list_of(i);
            let shown = c.cells.iter().filter(|c| c.picture > 0.0);
            cells.extend(shown.filter_map(|c| Some((c.y, self.picture(&l[c.index], c, scale)?))));
        }
        cells.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.extend(cells.into_iter().map(|c| c.1));
        let mut seen = std::collections::HashSet::new();
        all.retain(|w| seen.insert(w.clone()));
        all
    }

    fn list_of(&self, column: usize) -> &[Programme] {
        let row = self.of.rows.get(self.layout.first + column);
        row.and_then(|r| self.of.guide.channels.get(&r.id)).map_or(&[], Vec::as_slice)
    }

    fn picture(&self, p: &Programme, c: &Cell, scale: f32) -> Option<Wanted> {
        wanted(p, self.inner(), c.picture, scale)
    }

    fn photo(&self, p: &Programme, scale: f32) -> Option<Wanted> {
        wanted(p, PHOTO, PHOTO_HEIGHT, scale)
    }

    /// Put a picture that has arrived onto a page drawn without it.
    pub fn add_picture(&self, base: &mut Canvas, w: &Wanted, picture: &Canvas, now: i64) {
        let ground = if self.layout.when.part == DayPart::Prime { Dark::PRIME } else { Dark::PAGE };
        for (i, column) in self.layout.columns.iter().enumerate() {
            let l = self.list_of(i);
            for c in column.cells.iter().filter(|c| c.picture > 0.0) {
                if self.picture(&l[c.index], c, base.scale()).as_ref() == Some(w) {
                    let x = look::MARGIN + i as f32 * self.layout.width;
                    self.photo_at(base, x, look::BAR + look::HEAD + c.y, c, picture, l[c.index].stop <= now, ground);
                }
            }
        }
    }

    /// Where a programme's picture is: on whole pixels, as pictures are
    /// drawn.
    fn photo_place(&self, c: &Canvas, x: f32, y: f32, cell: &Cell) -> Rect {
        let whole = |v: f32| (v * c.scale()).round() / c.scale();
        Rect::new(whole(x + look::PAD_START), whole(y), whole(self.inner()), whole(cell.picture))
    }

    /// A programme's picture in its place.
    #[allow(clippy::too_many_arguments)]
    fn photo_at(&self, c: &mut Canvas, x: f32, y: f32, cell: &Cell, picture: &Canvas, over: bool, ground: Color) {
        let r = self.photo_place(c, x, y, cell);
        // What stood for it.
        c.rect(r, ground);
        c.draw(picture, r.x, r.y);
        if over {
            c.rect(r, ground.alpha(OVER));
        }
    }

    /// The page without what is chosen, `width` × `height` pixels large.
    pub fn base(&self, pictures: &Pictures, now: i64, width: u32, height: u32) -> Canvas {
        let scale = height as f32 / look::HEIGHT;
        let mut c = Canvas::new(width, height, scale);
        let prime = self.layout.when.part == DayPart::Prime;
        let ground = if prime { Dark::PRIME } else { Dark::PAGE };
        c.rect(Rect::new(0.0, 0.0, self.width + 2.0, look::HEIGHT), ground);
        self.bar(&mut c, prime, now);
        // A column is a thread's work: the letters take most of the time.
        let size = |v: f32| (v * scale).round() as u32;
        let drawn: Vec<Canvas> = std::thread::scope(|s| {
            let each = self.layout.columns.iter().enumerate().map(|(i, _)| {
                s.spawn(move || {
                    let mut c = Canvas::new(size(self.layout.width), size(look::ROOM + look::HEAD), scale);
                    c.rect(Rect::new(0.0, 0.0, self.layout.width + 2.0, look::HEIGHT), ground);
                    self.column(&mut c, i, ground, pictures, now);
                    c
                })
            });
            each.collect::<Vec<_>>().into_iter().filter_map(|t| t.join().ok()).collect()
        });
        c.rect(Rect::new(0.0, look::BAR, self.width + 2.0, look::HEAD), Dark::HEAD);
        for (i, column) in drawn.iter().enumerate() {
            // On whole pixels: it is a copy.
            let x = ((look::MARGIN + i as f32 * self.layout.width) * scale).round() / scale;
            c.draw(column, x, look::BAR);
            let rule = Rect::new(x - 1.0, look::BAR, 1.5, look::HEIGHT - look::BAR - look::FOOT);
            c.rect(rule, Dark::RULE);
        }
        let end = look::MARGIN + drawn.len() as f32 * self.layout.width;
        c.rect(Rect::new(end - 1.0, look::BAR, 1.5, look::HEIGHT - look::BAR - look::FOOT), Dark::RULE);
        c
    }

    /// On top: the day and its part, the channels shown and the clock.
    fn bar(&self, c: &mut Canvas, prime: bool, now: i64) {
        let (ground, ink) = if prime { (Dark::PRIME_BAR, Dark::ON_PRIME_BAR) } else { (Dark::BAR, Dark::INK) };
        c.rect(Rect::new(0.0, 0.0, self.width + 2.0, look::BAR), ground);
        let y = look::BAR / 2.0;
        let title = look::MAIN_TITLE.color(ink);
        let when = self.layout.when;
        let x = look::MARGIN + c.text_mid(look::MARGIN, y, &self.day(when.start(self.clock), now), &title);
        c.text_mid(x + 26.0, y, when.part.label(self.of.lang), &title.weight(prmp_info::font::Weight::Narrow));
        let right = self.width - look::MARGIN;
        let w = c.text_mid(right, y, &self.time(now), &title.right());
        let (first, n) = (self.layout.first + 1, self.layout.columns.len());
        if self.of.rows.len() > n {
            let words = self.words();
            let shown = format!("{} {first}–{} {} {}", words.channels, first + n - 1, words.of, self.of.rows.len());
            c.text_mid(right - w - 40.0, y, &shown, &look::TITLE.color(ink.alpha(0.75)).right());
        }
    }

    /// "Today, Sunday 27 Dec".
    fn day(&self, t: i64, now: i64) -> String {
        let lang = self.of.lang;
        let tm = self.clock.tm(t);
        let weekday = self.words().long_weekdays[tm.tm_wday.rem_euclid(7) as usize];
        let date = self.clock.date(t, lang);
        match self.clock.near(t, now, lang) {
            Some(word) => format!("{word}, {weekday} {date}"),
            None => format!("{weekday} {date}"),
        }
    }

    /// A channel's name and programmes, on a canvas of their own.
    fn column(&self, c: &mut Canvas, i: usize, ground: Color, pictures: &Pictures, now: i64) {
        let row = &self.of.rows[self.layout.first + i];
        let column = &self.layout.columns[i];
        let width = self.layout.width;
        c.rect(Rect::new(0.0, 0.0, width + 2.0, look::HEAD), Dark::HEAD);
        let playing = self.of.playing == Some(row.id);
        let y = look::HEAD / 2.0;
        let mut x = look::PAD_START;
        if row.number > 0 {
            x += c.text_mid(x, y, &row.number.to_string(), &look::TITLE.color(Dark::GREY)) + 10.0;
        }
        let style = look::TITLE.size(29.0).color(if playing { Dark::RING } else { Dark::INK });
        let end = width - look::PAD_END - if playing { 26.0 } else { 0.0 };
        let name = c.text_mid(x, y, &style.fit(&column.name, end - x), &style);
        if playing {
            let x = x + name + 12.0;
            triangle(c, [(x, y - 9.0), (x, y + 9.0), (x + 15.0, y)], Dark::RING);
        }
        let l = self.list_of(i);
        for cell in &column.cells {
            self.cell_at(c, 0.0, look::HEAD, cell, &l[cell.index], l, row.id, ground, pictures, now);
        }
        if column.cells.is_empty() && column.left == 0 {
            c.text_mid(look::PAD_START, look::HEAD + 40.0, self.words().nothing, &look::TEXT.color(Dark::GREY));
        }
        if column.left > 0 {
            let y = look::HEAD + look::ROOM - look::MORE / 2.0;
            let text = format!("+ {} {}", column.left, self.words().more);
            c.text_mid(look::PAD_START, y, &text, &look::SECOND);
        }
    }

    /// A programme, in a column that begins at `x` and `y`.
    #[allow(clippy::too_many_arguments)]
    fn cell_at(
        &self,
        c: &mut Canvas,
        x: f32,
        y: f32,
        cell: &Cell,
        p: &Programme,
        l: &[Programme],
        channel: i64,
        ground: Color,
        pictures: &Pictures,
        now: i64,
    ) {
        let y = y + cell.y;
        let over = p.stop <= now;
        if cell.picture > 0.0 {
            let there = self.picture(p, cell, c.scale()).and_then(|w| pictures.get(&w)?.clone());
            match there {
                Some(i) => self.photo_at(c, x, y, cell, &i, over, ground),
                None => c.rrect(self.photo_place(c, x, y, cell), 5.0, faded(Dark::PICTURE, ground, over)),
            }
        }
        if p.start <= now && !over {
            c.rrect(Rect::new(x + 4.0, y, 4.0, cell.h), 2.0, Dark::NOW);
        }
        for Text { x: dx, y: dy, text, style } in &cell.texts {
            let s = style.color(faded(style.color, ground, over));
            c.text_mid(x + look::PAD_START + dx, y + dy, text, &s);
        }
        if self.of.planned.as_deref().and_then(|all| recording(all, channel, p, l)).is_some() {
            dot(c, x + 6.0, y + cell.title, ground);
        }
    }

    /// The page as it is on the TV now, on `base`.
    pub fn paint(&self, base: &Canvas, pictures: &Pictures, now: i64) -> Canvas {
        let mut c = base.clone();
        if let Some((column, cell)) = self.cell() {
            let cell = &self.layout.columns[column].cells[cell];
            let x = look::MARGIN + column as f32 * self.layout.width;
            let y = look::BAR + look::HEAD;
            let r = Rect::new(x + 1.0, y + cell.y - 7.0, self.layout.width - 3.0, cell.h + 13.0);
            c.rrect(r, 8.0, Dark::CHOSEN);
            let l = self.list_of(column);
            let row = &self.of.rows[self.layout.first + column];
            self.cell_at(&mut c, x, y, cell, &l[cell.index], l, row.id, Dark::CHOSEN, pictures, now);
            c.frame(r, 8.0, 3.0, Dark::RING);
        }
        if let (Some(d), Some(p)) = (self.details, self.programme()) {
            c.rect(Rect::new(0.0, 0.0, self.width + 2.0, look::HEIGHT - look::FOOT), Color::hex(0).alpha(0.6));
            self.panel(&mut c, d, p, pictures, now);
        }
        self.foot(&mut c, now);
        c
    }

    /// The panel's place, and that of the text in it.
    fn panel_place(&self, p: &Programme) -> (Rect, Rect) {
        let width = PANEL_WIDTH.min(self.width - 2.0 * look::MARGIN);
        let photo = PHOTO + PANEL_PAD;
        // Without a picture the panel is narrower: long lines are hard to
        // read.
        let has = self.of.pictures && p.image.is_some();
        let width = if has { width } else { width.min(1240.0) };
        let r = Rect::new((self.width - width) / 2.0, PANEL_TOP, width, PANEL_BOTTOM - PANEL_TOP);
        let side = if has { photo } else { 300.0 + PANEL_PAD };
        let text = Rect::new(r.x + PANEL_PAD + side, r.y + 92.0, width - 2.0 * PANEL_PAD - side, 0.0);
        (r, Rect { h: r.bottom() - PANEL_PAD - BUTTON - 30.0 - text.y, ..text })
    }

    pub(super) fn detail(&self, p: &Programme) -> Detail {
        let (_, text) = self.panel_place(p);
        let title = DETAIL_TITLE.wrap(&p.title, text.w, 3);
        let mut lines: Vec<(String, bool)> = Vec::new();
        let wrap = |s: &str, bold: bool| {
            let style = if bold { DETAIL.weight(prmp_info::font::Weight::SemiBold) } else { DETAIL };
            super::layout::wrap(s, &style, text.w - 24.0, 0.0, 1000)
        };
        if let Some(s) = p.subtitle.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            lines.extend(wrap(s, true).into_iter().map(|l| (l, true)));
        }
        for para in p.desc.as_deref().unwrap_or_default().lines() {
            let l = wrap(para, false);
            // An empty line between paragraphs, never two, and none on top.
            if l.is_empty() && lines.last().is_some_and(|l| !l.0.is_empty()) {
                lines.push((String::new(), false));
            }
            lines.extend(l.into_iter().map(|l| (l, false)));
        }
        let room = text.h - title.len() as f32 * DETAIL_TITLE_LINE - 16.0;
        Detail { title, lines, rows: (room / DETAIL_LINE) as usize }
    }

    fn panel(&self, c: &mut Canvas, d: Details, p: &Programme, pictures: &Pictures, now: i64) {
        let (r, text) = self.panel_place(p);
        c.rrect(r, 18.0, Color::hex(0x1b1c1f));
        c.frame(r, 18.0, 2.0, Color::hex(0x3b3e44));
        let Some(channel) = self.chosen.and_then(|c| self.row(c.channel)).map(|i| &self.of.rows[i]) else { return };
        // The channel and when.
        let hm = |t| self.time(t);
        let (x, y) = (r.x + PANEL_PAD, r.y + 50.0);
        let kicker = medium(28.0).color(Dark::RING);
        let when = format!("{}  ·  {}–{}", self.day(p.start, now), hm(p.start), hm(p.stop));
        let w = c.text_mid(r.right() - PANEL_PAD, y, &when, &regular(28.0).color(Dark::INK).right());
        let number = if channel.number > 0 { format!("{}  ", channel.number) } else { String::new() };
        let name = kicker.fit(&format!("{number}{}", channel.name), r.w - 2.0 * PANEL_PAD - w - 40.0);
        c.text_mid(x, y, &name, &kicker);
        self.facts(c, x, text.x - PANEL_PAD - x, text.y, p, pictures, now);
        // Title and text.
        let detail = self.detail(p);
        let mut y = text.y - 4.0;
        for l in &detail.title {
            c.text_mid(text.x, y + DETAIL_TITLE_LINE / 2.0, l, &DETAIL_TITLE.color(look::kind_color(p.kind)));
            y += DETAIL_TITLE_LINE;
        }
        y += 16.0;
        let from = d.line.min(detail.last());
        for (l, bold) in detail.lines.iter().skip(from).take(detail.rows) {
            let (weight, color) = if *bold {
                (prmp_info::font::Weight::SemiBold, Dark::INK)
            } else {
                (prmp_info::font::Weight::Regular, Color::hex(0xd6d8dc))
            };
            c.text_mid(text.x, y + DETAIL_LINE / 2.0, l, &DETAIL.weight(weight).color(color));
            y += DETAIL_LINE;
        }
        if detail.lines.is_empty() {
            c.text_mid(text.x, y + DETAIL_LINE / 2.0, self.words().no_text, &DETAIL.color(Dark::GREY));
        }
        // More than fits: where this page is, as a bar at the side.
        if detail.last() > 0 {
            let h = detail.rows as f32 * DETAIL_LINE;
            let bar = Rect::new(text.right() - 6.0, y - h, 6.0, h);
            c.rrect(bar, 3.0, Dark::RULE);
            let part = |n: usize| n as f32 / detail.lines.len() as f32 * h;
            c.rrect(Rect { y: bar.y + part(from), h: part(detail.rows), ..bar }, 3.0, Dark::GREY);
        }
        self.panel_foot(c, r, d, p, now);
    }

    /// Beside the text: the picture, how long it runs, and what it is.
    #[allow(clippy::too_many_arguments)]
    fn facts(&self, c: &mut Canvas, x: f32, width: f32, y: f32, p: &Programme, pictures: &Pictures, now: i64) {
        let w = self.words();
        let mut y = y;
        if let Some(wanted) = self.photo(p, c.scale()).filter(|_| self.of.pictures) {
            match pictures.get(&wanted) {
                Some(Some(i)) => c.draw(i, x, y),
                _ => c.rrect(Rect::new(x, y, PHOTO, PHOTO_HEIGHT), 5.0, Dark::PICTURE),
            }
            y += PHOTO_HEIGHT + 22.0;
        } else {
            y += 8.0;
        }
        let minutes = |s: i64| (s + 30) / 60;
        let mut line = |c: &mut Canvas, text: &str, s: &Style| {
            for l in s.wrap(text, width, 3) {
                c.text_mid(x, y + 18.0, &l, s);
                y += 36.0;
            }
        };
        let plain = regular(25.0).color(Color::hex(0xc4c7cc));
        let on = p.start <= now && p.stop > now;
        let far = match () {
            _ if on => format!("  ·  {} {}", minutes(p.stop - now).max(1), w.left),
            _ if p.stop <= now => format!("  ·  {}", w.over),
            _ => String::new(),
        };
        line(c, &format!("{} min{far}", minutes(p.stop - p.start)), &plain);
        // What it is; the guide's own word is more exact.
        let kind = p.category.clone().or_else(|| p.kind.map(|k| look::kind_name(k, self.of.lang).to_string()));
        let facts: Vec<String> = [kind, p.year.map(|y| y.to_string())].into_iter().flatten().collect();
        for text in [facts.join("  ·  "), p.episode.as_deref().map(|e| episode(e, self.of.lang)).unwrap_or_default()] {
            line(c, &text, &plain);
        }
        let mediathek = p.mediathek.as_ref().is_some_and(|m| m.to.is_none_or(|t| t > now));
        for (is, word) in
            [(p.subtitles, w.with_subtitles), (p.audio_description, w.with_ad), (mediathek, w.in_mediathek)]
        {
            if is {
                line(c, word, &plain);
            }
        }
        if let Some(r) = self.recording() {
            dot(c, x + 9.0, y + 18.0, Color::hex(0x1b1c1f));
            let word = if r.running { w.recording_now } else { w.recording_planned };
            c.text_mid(x + 28.0, y + 18.0, word, &semi(25.0).color(Dark::NOW));
        }
    }

    /// The buttons, and at their sides the programmes before and after.
    fn panel_foot(&self, c: &mut Canvas, r: Rect, d: Details, p: &Programme, now: i64) {
        let all = self.buttons(now);
        let rec = self.recording();
        let style = semi(27.0);
        let y = r.bottom() - PANEL_PAD - BUTTON / 2.0;
        c.rect(Rect::new(r.x + PANEL_PAD, y - BUTTON / 2.0 - 22.0, r.w - 2.0 * PANEL_PAD, 1.5), Dark::RULE);
        let red = 30.0;
        let widths: Vec<(&str, f32, bool)> = all
            .iter()
            .map(|b| {
                let (label, record) = (b.label(p, now, rec, self.of.lang), *b == crate::guide_common::Button::Record);
                (label, style.width(label) + 60.0 + if record { red } else { 0.0 }, record)
            })
            .collect();
        let total = widths.iter().map(|w| w.1).sum::<f32>() + 20.0 * (all.len() - 1) as f32;
        let mut x = r.cx() - total / 2.0;
        let (from, to) = (x, x + total);
        for (i, (label, w, record)) in widths.into_iter().enumerate() {
            let b = Rect::new(x, y - BUTTON / 2.0, w, BUTTON);
            let chosen = i == d.button.min(all.len() - 1);
            if chosen {
                c.rrect(b, BUTTON / 2.0, Dark::RING);
            } else {
                c.rrect(b, BUTTON / 2.0, Color::hex(0x2a2d32));
            }
            let ink = if chosen { Color::hex(0x0b1a2b) } else { Dark::INK };
            let mut at = b.x + 30.0;
            if record {
                let color = if chosen { Color::hex(0xb3121a) } else { Dark::NOW };
                if rec.is_some() {
                    c.circle(at + 9.0, y, 9.0, color)
                } else {
                    c.ring(at + 9.0, y, 8.0, 3.0, color)
                }
                at += red;
            }
            c.text_mid(at, y, label, &style.color(ink));
            x += w + 20.0;
        }
        let Some((l, i)) = self.place() else { return };
        let grey = regular(23.0).color(Dark::GREY);
        let side = |p: &Programme| format!("{} {}", self.time(p.start), p.title);
        let room = from - r.x - PANEL_PAD - 26.0 - 30.0;
        if let Some(p) = i.checked_sub(1).map(|i| &l[i]) {
            sign(c, Sign::Left, r.x + PANEL_PAD, y, Dark::GREY);
            c.text_mid(r.x + PANEL_PAD + 26.0, y, &grey.fit(&side(p), room), &grey);
        }
        if let Some(p) = l.get(i + 1) {
            let end = r.right() - PANEL_PAD;
            sign(c, Sign::Right, end - 14.0, y, Dark::GREY);
            c.text_mid(end - 26.0, y, &grey.fit(&side(p), end - 26.0 - to - 30.0), &grey.right());
        }
    }

    /// What the keys do.
    fn foot(&self, c: &mut Canvas, now: i64) {
        let w = self.words();
        let y0 = look::HEIGHT - look::FOOT;
        c.rect(Rect::new(0.0, y0, self.width + 2.0, look::FOOT + 2.0), Dark::BAR);
        let back = Sign::Word(w.key_back);
        let record = self.of.planned.is_some();
        let mut hints: Vec<(Vec<Sign>, &str)> = Vec::new();
        if self.details.is_some() {
            if self.programme().is_some_and(|p| self.detail(p).last() > 0) {
                hints.push((vec![Sign::Up, Sign::Down], w.does_text));
            }
            hints.push((vec![Sign::Left, Sign::Right], w.does_buttons));
            hints.push((vec![Sign::Word("OK")], w.does_press));
            hints.push((vec![back], w.does_page));
        } else if self.chosen.is_some() {
            hints.push((vec![Sign::Left, Sign::Right, Sign::Up, Sign::Down], w.does_programmes));
            hints.push((vec![Sign::Word("OK")], w.does_details));
            if record && self.programme().is_some_and(|p| p.stop > now) {
                let does = if self.recording().is_some() { w.does_not_record } else { w.does_record };
                hints.push((vec![Sign::Dot(RED)], does));
            }
            hints.push((vec![back], w.does_leaf));
        } else {
            hints.push((vec![Sign::Left, Sign::Right], w.does_channels));
            hints.push((vec![Sign::Up, Sign::Down], w.does_time));
            hints.push((vec![Sign::Back2, Sign::Forward2], w.does_day));
            hints.push((vec![Sign::Word("OK")], w.does_choose));
            hints.push((
                vec![Sign::Dot(GREEN)],
                if self.of.lang == crate::screen_guide::Lang::De { "20.15" } else { "20:15" },
            ));
            let here = super::When::at(now, self.clock) == self.layout.when;
            hints.push((vec![back], if here { w.does_close } else { w.does_now }));
        }
        if self.of.playing.is_some() && self.details.is_none() {
            hints.push((vec![Sign::Dot(BLUE)], w.does_list));
        }
        let style = regular(23.0).color(Dark::GREY);
        let mut x = look::MARGIN;
        for (signs, text) in hints {
            for s in signs {
                x = sign(c, s, x, y0 + look::FOOT / 2.0, Dark::INK);
            }
            x += c.text_mid(x + 3.0, y0 + look::FOOT / 2.0, text, &style) + 42.0;
        }
    }
}

/// The mark of a recording, planned or running.
fn dot(c: &mut Canvas, x: f32, y: f32, ground: Color) {
    c.circle(x, y, 9.0, ground);
    c.circle(x, y, 7.0, Dark::NOW);
}

fn wanted(p: &Programme, width: f32, height: f32, scale: f32) -> Option<Wanted> {
    let url = p.image.clone().filter(|u| u.starts_with("https://"))?;
    Some(Wanted { url, width: (width * scale).round() as u32, height: (height * scale).round() as u32 })
}
