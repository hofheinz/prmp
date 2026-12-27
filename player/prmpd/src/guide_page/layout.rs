//! How a page of the illustrated TV guide on the TV is set: which
//! programmes are in a part of the day, which pictures and texts fit into
//! a column, and where each stands. The rules are those of the app's guide
//! (`GuideLayout.kt`, `GuidePrint.kt`), except that a part of the day is as
//! high as the screen here instead of as high as its programmes need.

use super::Row;
use super::look::{self, Dark};
use crate::guide_kind::Kind;
use crate::screen_guide::{Clock, Lang};
use crate::tv_guide::{Guide, Programme};
use prmp_info::canvas::Style;
use std::sync::Arc;

/// The TV's day begins at five in the morning.
const DAY_HOUR: i32 = 5;

/// The parts of a TV day; each is a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DayPart {
    Early,
    Morning,
    Afternoon,
    EarlyEvening,
    /// With what begins at 20:15 (some channels: 20:05 or 20:10).
    Prime,
    Late,
    Night,
}

impl DayPart {
    pub const ALL: [DayPart; 7] = [
        DayPart::Early,
        DayPart::Morning,
        DayPart::Afternoon,
        DayPart::EarlyEvening,
        DayPart::Prime,
        DayPart::Late,
        DayPart::Night,
    ];

    /// When it begins, in minutes after midnight of the TV day.
    fn minutes(self) -> i32 {
        match self {
            DayPart::Early => DAY_HOUR * 60,
            DayPart::Morning => 9 * 60,
            DayPart::Afternoon => 13 * 60,
            DayPart::EarlyEvening => 17 * 60,
            DayPart::Prime => 20 * 60 + 5,
            DayPart::Late => 21 * 60 + 55,
            DayPart::Night => 24 * 60,
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        let (en, de) = match self {
            DayPart::Early => ("Early morning", "Früh"),
            DayPart::Morning => ("Morning", "Vormittag"),
            DayPart::Afternoon => ("Afternoon", "Nachmittag"),
            DayPart::EarlyEvening => ("Early evening", "Vorabend"),
            DayPart::Prime => ("20:15 Prime time", "20.15 Hauptprogramm"),
            DayPart::Late => ("Late evening", "Später Abend"),
            DayPart::Night => ("Night", "Nacht"),
        };
        if lang == Lang::De { de } else { en }
    }
}

/// A page of the day: its TV day (when that begins, Unix time) and part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct When {
    pub day: i64,
    pub part: DayPart,
}

impl When {
    /// `minutes` after midnight of the TV day, as on the clock (also on
    /// days of 23 or 25 hours).
    pub fn on(day: i64, minutes: i32, clock: Clock) -> i64 {
        let mut tm = clock.tm(day);
        tm.tm_mday += minutes / 1440;
        (tm.tm_hour, tm.tm_min, tm.tm_sec) = (minutes % 1440 / 60, minutes % 60, 0);
        clock.time(tm)
    }

    /// The page `t` is on.
    pub fn at(t: i64, clock: Clock) -> When {
        let mut tm = clock.tm(t);
        if tm.tm_hour < DAY_HOUR {
            tm.tm_mday -= 1;
        }
        (tm.tm_hour, tm.tm_min, tm.tm_sec) = (DAY_HOUR, 0, 0);
        let day = clock.time(tm);
        let part = DayPart::ALL.into_iter().rev().find(|p| When::on(day, p.minutes(), clock) <= t);
        When { day, part: part.unwrap_or(DayPart::Early) }
    }

    pub fn start(self, clock: Clock) -> i64 {
        When::on(self.day, self.part.minutes(), clock)
    }

    /// Where it ends: at the next one.
    pub fn end(self, clock: Clock) -> i64 {
        self.turn(true, clock).start(clock)
    }

    /// The same part `n` days later.
    pub fn days_later(self, n: i32, clock: Clock) -> When {
        When { day: clock.days_later(self.day, n), ..self }
    }

    /// The page after or before.
    pub fn turn(self, forward: bool, clock: Clock) -> When {
        let i = self.part as usize;
        match forward {
            true if i + 1 == DayPart::ALL.len() => When { part: DayPart::Early, ..self }.days_later(1, clock),
            true => When { part: DayPart::ALL[i + 1], ..self },
            false if i == 0 => When { part: DayPart::Night, ..self }.days_later(-1, clock),
            false => When { part: DayPart::ALL[i - 1], ..self },
        }
    }
}

/// A gap at the start of a part this long names what still runs.
const CONTINUES_S: i64 = 20 * 60;

/// An entry of a column: a programme (by its place in the channel's list),
/// or the rest of one that began in an earlier part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub index: usize,
    pub continued: bool,
}

/// A channel's programmes in the page `when`: those that begin in it.
pub fn entries(l: &[Programme], when: When, clock: Clock) -> Vec<Entry> {
    let (from, to) = (when.start(clock), when.end(clock));
    let first = l.partition_point(|p| p.start < from);
    let end = l.partition_point(|p| p.start < to);
    let open = l.get(first).map_or(to, |p| p.start.min(to));
    let before = l[..first].iter().rposition(|p| p.stop > from + CONTINUES_S);
    let before = before.filter(|_| open - from >= CONTINUES_S);
    let before = before.map(|index| Entry { index, continued: true });
    before.into_iter().chain((first..end).map(|index| Entry { index, continued: false })).collect()
}

/// The main programme of the evening among `list`: the one on at 20:30,
/// unless another is twice as long.
fn main_of(list: &[Entry], l: &[Programme], when: When, clock: Clock) -> Option<Entry> {
    if when.part != DayPart::Prime {
        return None;
    }
    let at = When::on(when.day, 20 * 60 + 30, clock);
    let weight = |e: &Entry| {
        let p = &l[e.index];
        (p.stop - p.start) * if p.start <= at && p.stop > at { 2 } else { 1 }
    };
    // The first of equal ones.
    list.iter().filter(|e| !e.continued).rev().max_by_key(|e| weight(e)).copied()
}

/// How high the pieces of an entry are. What it cannot do without is its
/// head (time and title); the rest is shown where there is room.
#[derive(Debug, Clone, Copy, Default)]
struct Block {
    head: f32,
    /// The head cut to one line.
    short: f32,
    /// The second line (subtitle, episode, year), or 0.
    line: f32,
    /// Lines of the description, and the height of one.
    text_lines: usize,
    text_line: f32,
    /// The picture with the heading that goes with it, or 0.
    picture: f32,
    /// The longer a programme, the sooner it gets a picture and a text.
    weight: i64,
    /// The main programme of the evening: more text, before the others.
    main: bool,
    /// Always shown whole (the rest of a programme from before).
    fixed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Head {
    Full,
    Short,
    None,
}

/// What is shown of a [`Block`].
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shown {
    head: Head,
    line: bool,
    text_lines: usize,
    picture: bool,
}

impl Shown {
    const TITLE: Shown = Shown { head: Head::Full, line: false, text_lines: 0, picture: false };

    fn height(&self, b: &Block) -> f32 {
        let head = match self.head {
            Head::None => return 0.0,
            Head::Short => b.short,
            Head::Full => b.head,
        };
        let line = if self.line { b.line } else { 0.0 };
        let picture = if self.picture { b.picture } else { 0.0 };
        head + line + self.text_lines as f32 * b.text_line + picture
    }
}

/// The height of the shown blocks with [`look::GAP`] after each.
fn height(blocks: &[Block], shown: &[Shown]) -> f32 {
    let each = blocks.iter().zip(shown).filter(|(_, s)| s.head != Head::None);
    each.map(|(b, s)| s.height(b) + look::GAP).sum()
}

const MAIN_LINES: usize = 7;
const FIRST_LINES: usize = 3;
const MORE_LINES: usize = 12;
/// Texts longer than this are for the details.
const ALL_LINES: usize = 24;
/// Programmes shorter than this get a picture only when nothing else is
/// left to show.
const SHORT_S: i64 = 25 * 60;

/// Fill `room` with what is worth most: every entry's time and title, then
/// a picture for the longest programme, second lines, short texts, more
/// pictures, longer texts. With too little room for the titles alone,
/// titles are cut to one line, the shortest programmes first, and then left
/// out; the place for a note about them (`more` high) is kept free.
fn fit(blocks: &[Block], room: f32, more: f32) -> Vec<Shown> {
    let mut shown = vec![Shown::TITLE; blocks.len()];
    let mut by_weight: Vec<usize> = (0..blocks.len()).collect();
    by_weight.sort_by_key(|&i| std::cmp::Reverse(blocks[i].weight));
    if height(blocks, &shown) > room {
        let light: Vec<usize> = by_weight.into_iter().rev().filter(|&i| !blocks[i].fixed).collect();
        for &i in &light {
            if height(blocks, &shown) <= room {
                break;
            }
            shown[i].head = Head::Short;
        }
        let mut left = 0.0;
        for &i in &light {
            if height(blocks, &shown) + left <= room {
                break;
            }
            shown[i].head = Head::None;
            left = more;
        }
        return shown;
    }
    struct Filling<'a> {
        blocks: &'a [Block],
        shown: Vec<Shown>,
        free: f32,
    }
    impl Filling<'_> {
        fn set(&mut self, i: usize, s: Shown) {
            let more = s.height(&self.blocks[i]) - self.shown[i].height(&self.blocks[i]);
            if more <= self.free {
                self.free -= more;
                self.shown[i] = s;
            }
        }
        fn text(&mut self, i: usize, max: usize) {
            let (b, s) = (&self.blocks[i], self.shown[i]);
            if b.text_lines == 0 {
                return;
            }
            let lines = b.text_lines.min(max).min(s.text_lines + (self.free / b.text_line) as usize);
            // A single line of a longer text says nothing.
            if lines > s.text_lines && (lines >= 2 || lines == b.text_lines) {
                self.set(i, Shown { text_lines: lines, ..s });
            }
        }
        fn picture(&mut self, i: usize) {
            if self.blocks[i].picture > 0.0 && !self.shown[i].picture {
                self.set(i, Shown { picture: true, ..self.shown[i] });
            }
        }
    }
    let free = room - height(blocks, &shown);
    let mut f = Filling { blocks, shown, free };
    let order: Vec<usize> = by_weight.into_iter().filter(|&i| !blocks[i].fixed).collect();
    for &i in order.iter().filter(|&&i| blocks[i].main) {
        f.picture(i);
        f.text(i, MAIN_LINES);
    }
    if f.shown.iter().all(|s| !s.picture)
        && let Some(&i) = order.iter().find(|&&i| blocks[i].picture > 0.0)
    {
        f.picture(i);
    }
    for &i in order.iter().filter(|&&i| blocks[i].line > 0.0) {
        f.set(i, Shown { line: true, ..f.shown[i] });
    }
    order.iter().for_each(|&i| f.text(i, FIRST_LINES));
    order.iter().filter(|&&i| blocks[i].weight >= SHORT_S).for_each(|&i| f.picture(i));
    order.iter().for_each(|&i| f.text(i, MORE_LINES));
    order.iter().for_each(|&i| f.picture(i));
    order.iter().for_each(|&i| f.text(i, ALL_LINES));
    f.shown
}

/// Break `text` into lines of at most `width`, the first one shorter by
/// `indent`: between words, after hyphens, and a word longer than a line
/// anywhere. At most `max` lines; more end with "…".
pub fn wrap(text: &str, s: &Style, width: f32, indent: f32, max: usize) -> Vec<String> {
    let space = s.width("x x") - 2.0 * s.width("x");
    let mut out = vec![String::new()];
    let mut used = indent;
    for word in text.split_whitespace() {
        for (i, part) in word.split_inclusive('-').enumerate() {
            if out.len() > max {
                break;
            }
            let gap = if i == 0 && !out.last().unwrap().is_empty() { space } else { 0.0 };
            let w = s.width(part);
            if used + gap + w <= width {
                let line = out.last_mut().unwrap();
                if gap > 0.0 {
                    line.push(' ');
                }
                line.push_str(part);
                used += gap + w;
                continue;
            }
            // On the next line, unless that is where it stands already.
            if !out.last().unwrap().is_empty() || used > 0.0 && w <= width {
                out.push(String::new());
                used = 0.0;
            }
            if w <= width {
                out.last_mut().unwrap().push_str(part);
                used = w;
                continue;
            }
            for c in part.chars() {
                let w = s.width(c.encode_utf8(&mut [0; 4]));
                if used + w > width {
                    out.push(String::new());
                    used = 0.0;
                }
                out.last_mut().unwrap().push(c);
                used += w;
            }
        }
    }
    if out.len() > max {
        out.truncate(max);
        let width = if max == 1 { width - indent } else { width };
        let last = out.pop().unwrap_or_default();
        out.push(ellipsis(&last, s, width));
    }
    out.retain(|l| !l.is_empty());
    out
}

/// A line that goes on, ended with "…" after its last whole word there is
/// room for.
fn ellipsis(line: &str, s: &Style, width: f32) -> String {
    let mut words: &str = line.trim_end();
    loop {
        let text = format!("{words} …");
        if s.width(&text) <= width {
            return text;
        }
        match words.rsplit_once(' ') {
            Some((w, _)) => words = w.trim_end(),
            None => return s.fit(&text, width),
        }
    }
}

/// A time as printed: "20.15" in German, else "20:15".
pub fn print_time(t: i64, clock: Clock, lang: Lang) -> String {
    let tm = clock.tm(t);
    format!("{}{}{:02}", tm.tm_hour, if lang == Lang::De { '.' } else { ':' }, tm.tm_min)
}

/// Whether a subtitle is only the day of the programme ("Sendung vom
/// 24.12.2026", "2026-12-24").
fn only_a_date(s: &str) -> bool {
    let s = s.trim();
    let Some(at) = s.find(|c: char| c.is_ascii_digit()) else { return false };
    let (before, date) = s.split_at(at);
    let word = before.chars().count() <= 21
        && before.chars().all(|c| c.is_alphabetic() || c == ' ' || c == ':')
        && (before.is_empty() || before.ends_with([' ', ':']));
    let number = |t: &str, digits: &[usize]| digits.contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit());
    let german = date.split('.').map(str::trim).collect::<Vec<_>>();
    let iso = date.split('-').collect::<Vec<_>>();
    word && (matches!(german[..], [d, m, y] if number(d, &[1, 2]) && number(m, &[1, 2]) && number(y, &[2, 4]))
        || matches!(iso[..], [y, m, d] if number(y, &[4]) && number(m, &[2]) && number(d, &[2])))
}

/// What is printed under a programme's title: the second line's parts and
/// the text. ARD's texts begin with "Spielfilm Deutschland 2022 +++": that
/// is for the second line, unless it has something better. The year only
/// where it says something: for a film, and for an episode or documentary
/// that is older than this showing.
pub fn printed(p: &Programme, clock: Clock, lang: Lang) -> (Vec<String>, Option<String>) {
    let text = p.desc.as_deref().map(|d| d.split_whitespace().collect::<Vec<_>>().join(" "));
    let cut = text.as_deref().and_then(|t| Some((t, t.find("+++")?)));
    let cut = cut.filter(|(t, at)| (1..=100).contains(&t[..*at].chars().count())).map(|c| c.1);
    let (intro, text) = match (text, cut) {
        (Some(t), Some(at)) => (Some(t[..at].trim().to_string()), Some(t[at + 3..].trim().to_string())),
        (t, _) => (None, t),
    };
    let name = p.subtitle.clone().filter(|s| !only_a_date(s)).or(intro).filter(|s| !s.is_empty());
    let shown_in = clock.tm(p.start).tm_year + 1900;
    let year = p.year.filter(|y| {
        let said = p.title.contains(&y.to_string()) || name.as_deref().is_some_and(|n| n.contains(&y.to_string()));
        // Of these the year tells when this one was made; of others,
        // often, when the first one was.
        let made_once = matches!(p.kind, Some(Kind::Series | Kind::Documentary | Kind::Music));
        !said && (p.kind == Some(Kind::Film) || made_once && *y < shown_in)
    });
    // Seasons numbered by the year say no more than the date.
    let yearly = |e: &str| {
        let season = e.strip_prefix('S').map(|s| s.split(|c: char| !c.is_ascii_digit()).next().unwrap_or_default());
        season.is_some_and(|s| s.len() == 4 && (s.starts_with("19") || s.starts_with("20")))
    };
    let episode = p.episode.as_deref().filter(|e| !yearly(e)).map(|e| episode(e, lang));
    (name.into_iter().chain(episode).chain(year.map(|y| y.to_string())).collect(), text.filter(|t| !t.is_empty()))
}

/// An episode as shown: "S2 E5", or a bare number with the word for it.
pub fn episode(e: &str, lang: Lang) -> String {
    if !e.is_empty() && e.bytes().all(|b| b.is_ascii_digit()) {
        format!("{} {e}", if lang == Lang::De { "Folge" } else { "Episode" })
    } else {
        e.to_string()
    }
}

/// Channel names for the heads of the columns: without "HD", where that
/// does not tell two channels apart.
pub fn head_names(rows: &[Row]) -> Vec<String> {
    let short = |name: &str| {
        let name = name.trim();
        let end = name
            .rsplit_once(char::is_whitespace)
            .filter(|(_, w)| ["HD", "UHD", "4K"].iter().any(|x| w.eq_ignore_ascii_case(x)));
        end.map_or(name, |(n, _)| n.trim_end()).to_string()
    };
    let all: Vec<String> = rows.iter().map(|r| short(&r.name)).collect();
    let mut count = std::collections::HashMap::new();
    for s in &all {
        *count.entry(s.to_lowercase()).or_insert(0) += 1;
    }
    all.into_iter().zip(rows).map(|(s, r)| if count[&s.to_lowercase()] == 1 { s } else { r.name.clone() }).collect()
}

/// A line of text, placed: from the left edge of its column and the top of
/// its programme; `y` is the middle of its capital letters.
#[derive(Debug, Clone)]
pub struct Text {
    pub x: f32,
    pub y: f32,
    pub text: String,
    pub style: Style,
}

/// A programme as placed on the page.
#[derive(Debug, Clone)]
pub struct Cell {
    /// Its place in the channel's list, and when it begins.
    pub index: usize,
    pub start: i64,
    pub stop: i64,
    /// From the top of the columns.
    pub y: f32,
    pub h: f32,
    /// The height of its picture, or 0.
    pub picture: f32,
    pub texts: Vec<Text>,
    /// The middle of its title's first line (beside it: the recording dot).
    pub title: f32,
    /// The main programme of the evening.
    pub main: bool,
}

/// A channel's column.
#[derive(Debug, Clone)]
pub struct Column {
    pub name: String,
    pub cells: Vec<Cell>,
    /// So many programmes had no room.
    pub left: usize,
}

/// A page: some channels in one part of the day.
#[derive(Debug, Clone)]
pub struct Layout {
    pub when: When,
    /// The first channel's place in the list.
    pub first: usize,
    pub columns: Vec<Column>,
    /// How wide a column is.
    pub width: f32,
}

/// What a page is set from.
pub struct Setter<'a> {
    pub rows: &'a [Row],
    pub guide: &'a Arc<Guide>,
    pub clock: Clock,
    pub lang: Lang,
    /// Whether pictures can be shown at all.
    pub pictures: bool,
}

/// A piece of a cell being set.
struct Piece {
    entry: Entry,
    main: bool,
    head: Vec<Text>,
    second: Vec<String>,
    text: Vec<String>,
    block: Block,
}

impl Setter<'_> {
    pub fn of(&self, row: &Row) -> &[Programme] {
        self.guide.channels.get(&row.id).map_or(&[], Vec::as_slice)
    }

    /// Set the page `when` with `n` channels from `first` on, each `width`
    /// wide.
    pub fn page(&self, when: When, first: usize, n: usize, width: f32) -> Layout {
        let names = head_names(self.rows);
        let shown = self.rows.iter().zip(names).skip(first).take(n);
        let columns = shown.map(|(r, name)| self.column(self.of(r), name, when, width)).collect();
        Layout { when, first, columns, width }
    }

    /// The time and title: the title in the kind's colour, beside and below
    /// the time.
    fn head(&self, p: &Programme, main: bool, continued: bool, width: f32) -> Vec<Text> {
        let (title, line) =
            if main { (look::MAIN_TITLE, look::MAIN_TITLE_LINE) } else { (look::TITLE, look::TITLE_LINE) };
        let max = if main { 4 } else { 3 };
        let mid = |i: usize| (i as f32 + 0.5) * line;
        if continued {
            let until =
                format!("… {}, {} {}", p.title, look::until(self.lang), print_time(p.stop, self.clock, self.lang));
            let s = title.weight(prmp_info::font::Weight::NarrowMedium).color(Dark::GREY);
            let lines = wrap(&until, &s, width, 0.0, max);
            return lines.into_iter().enumerate().map(|(i, text)| Text { x: 0.0, y: mid(i), text, style: s }).collect();
        }
        let time = print_time(p.start, self.clock, self.lang);
        // News and magazines come in between: less weight.
        let weight = match p.kind {
            Some(Kind::News | Kind::Magazine) if !main => prmp_info::font::Weight::NarrowMedium,
            _ => title.weight,
        };
        let s = title.weight(weight).color(look::kind_color(p.kind));
        let indent = title.width(&time) + title.size * 0.26;
        let mut out = vec![Text { x: 0.0, y: mid(0), text: time, style: title }];
        // A title whose first word does not fit beside the time begins
        // below it.
        let first = p.title.split_whitespace().next().unwrap_or_default();
        let beside = indent + s.width(first.split_inclusive('-').next().unwrap_or_default()) <= width;
        let lines = wrap(&p.title, &s, width, if beside { indent } else { 0.0 }, if beside { max } else { max - 1 });
        for (i, text) in lines.into_iter().enumerate() {
            let (x, i) = if beside { (if i == 0 { indent } else { 0.0 }, i) } else { (0.0, i + 1) };
            out.push(Text { x, y: mid(i), text, style: s });
        }
        out
    }

    fn piece(&self, p: &Programme, entry: Entry, main: bool, width: f32) -> Piece {
        let head = self.head(p, main, entry.continued, width);
        let line = if main { look::MAIN_TITLE_LINE } else { look::TITLE_LINE };
        let lines = |t: &[Text]| t.last().map_or(0.0, |t| ((t.y / line).floor() + 1.0) * line);
        let kind = if p.kind.is_some() { look::KIND_LINE } else { 0.0 };
        let mut block = Block {
            head: lines(&head) + if main { kind } else { 0.0 },
            short: line,
            text_line: look::TEXT_LINE,
            weight: if main { i64::MAX } else { (p.stop - p.start).min(4 * 3600) },
            main,
            fixed: entry.continued,
            ..Default::default()
        };
        if entry.continued {
            return Piece { entry, main, head, second: vec![], text: vec![], block };
        }
        let (mut parts, text) = printed(p, self.clock, self.lang);
        if main {
            parts.push(format!("{} {}", look::until(self.lang), print_time(p.stop, self.clock, self.lang)));
        }
        let second = wrap(&parts.join(" · "), &look::SECOND, width, 0.0, 2);
        let text = text.map(|t| wrap(&t, &look::TEXT, width, 0.0, ALL_LINES + 1)).unwrap_or_default();
        block.line = second.len() as f32 * look::SECOND_LINE;
        block.text_lines = text.len();
        if self.pictures && p.image.as_deref().is_some_and(|u| u.starts_with("https://")) {
            // The kind stands above the title then (the main programme has
            // it anyway).
            block.picture = picture_height(width, main) + look::UNDER + if main { 0.0 } else { kind };
        }
        Piece { entry, main, head, second, text, block }
    }

    fn column(&self, l: &[Programme], name: String, when: When, width: f32) -> Column {
        let list = entries(l, when, self.clock);
        let main = main_of(&list, l, when, self.clock);
        let width = width - look::PAD_START - look::PAD_END;
        let mut pieces: Vec<Piece> = list.iter().map(|&e| self.piece(&l[e.index], e, main == Some(e), width)).collect();
        let blocks: Vec<Block> = pieces.iter().map(|p| p.block).collect();
        let shown = fit(&blocks, look::ROOM, look::MORE);
        let mut y = look::GAP;
        let mut cells = Vec::new();
        for (piece, (block, s)) in pieces.iter_mut().zip(blocks.iter().zip(shown)) {
            if s.head == Head::None {
                continue;
            }
            let h = s.height(block);
            cells.push(self.cell(&l[piece.entry.index], piece, s, width, y, h));
            y += h + look::GAP;
        }
        Column { name, left: list.len() - cells.len(), cells }
    }

    /// From the top: picture, kind, time and title, second line, text.
    fn cell(&self, p: &Programme, piece: &mut Piece, s: Shown, width: f32, top: f32, h: f32) -> Cell {
        let mut texts = Vec::new();
        let picture = if s.picture { picture_height(width, piece.main) } else { 0.0 };
        let mut y = if picture > 0.0 { picture + look::UNDER } else { 0.0 };
        if (piece.main || s.picture)
            && let Some(k) = p.kind
        {
            let style = look::KIND.color(look::kind_color(Some(k)));
            let text = look::kind_name(k, self.lang).to_uppercase();
            texts.push(Text { x: 0.0, y: y + look::KIND_LINE / 2.0, text, style });
            y += look::KIND_LINE;
        }
        let title = y + piece.head[0].y;
        if s.head == Head::Short {
            // One line: the title is cut, or not there if it began below.
            let line = piece.head[0].y;
            let x = piece.head.get(1).map_or(0.0, |t| t.x);
            piece.head.retain(|t| t.y == line);
            if let Some(t) = piece.head.get_mut(1) {
                t.text = t.style.fit(&p.title, width - x);
            } else if !piece.entry.continued {
                let style = look::TITLE.color(look::kind_color(p.kind));
                let x = look::TITLE.width(&piece.head[0].text) + style.size * 0.26;
                piece.head.push(Text { x, y: line, text: style.fit(&p.title, width - x), style });
            }
            y += piece.block.short;
        } else {
            y += piece.block.head - if piece.main && p.kind.is_some() { look::KIND_LINE } else { 0.0 };
        }
        let of = title - piece.head[0].y;
        texts.extend(piece.head.drain(..).map(|t| Text { y: t.y + of, ..t }));
        if s.line {
            for l in piece.second.drain(..) {
                texts.push(Text { x: 0.0, y: y + look::SECOND_LINE / 2.0, text: l, style: look::SECOND });
                y += look::SECOND_LINE;
            }
        }
        let more = piece.text.len() > s.text_lines;
        for (i, l) in piece.text.drain(..).take(s.text_lines).enumerate() {
            let last = more && i + 1 == s.text_lines;
            let text = if last { ellipsis(&l, &look::TEXT, width) } else { l };
            texts.push(Text { x: 0.0, y: y + look::TEXT_LINE / 2.0, text, style: look::TEXT });
            y += look::TEXT_LINE;
        }
        Cell {
            index: piece.entry.index,
            start: p.start,
            stop: p.stop,
            y: top,
            h,
            picture,
            texts,
            title,
            main: piece.main,
        }
    }
}

/// A picture as wide as the column's text.
pub fn picture_height(width: f32, main: bool) -> f32 {
    (width * if main { 0.7 } else { 0.62 }).round()
}
