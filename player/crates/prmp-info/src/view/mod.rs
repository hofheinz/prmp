//! Drawing the pages.

use crate::Lang;
use crate::canvas::{Canvas, Color, Rect, round_rect};
use crate::football::Favourites;
use crate::icons::{self, Mark};
use crate::page::{Data, Fetched, Item, Page, Spot, Trouble, views};
use crate::teletext;
use crate::text::{Stamp, stamp};
use crate::theme::{self, CARD, DEEP, FAINT, INK, NIGHT, SOFT};

pub mod football;
pub mod fuel;
pub mod photo;
pub mod traffic;
pub mod weather;

pub use weather::Movie;

/// The size the pages are laid out in, whatever the picture's.
pub const WIDTH: f32 = 1920.0;
/// See [`WIDTH`].
pub const HEIGHT: f32 = 1080.0;

/// What the drawing depends on besides the data.
pub struct Look<'a> {
    /// The language.
    pub lang: Lang,
    /// Unix time now.
    pub now: i64,
    /// The player's local time: seconds ahead of UTC at a Unix time.
    pub offset: &'a dyn Fn(i64) -> i32,
}

impl Look<'_> {
    /// Local time at `t`.
    pub fn local(&self, t: i64) -> Stamp {
        stamp(t, (self.offset)(t))
    }
}

/// A page drawn: a still picture, and the radar maps that move on it.
pub struct Scene {
    base: Canvas,
    movies: Vec<Movie>,
    /// Draw it anew after this many seconds, for the leagues that take
    /// turns.
    pub turns: Option<i64>,
}

impl Scene {
    /// Whether anything on it moves.
    pub fn moves(&self) -> bool {
        self.movies.iter().any(|m| m.len() > 1)
    }

    /// The picture `ms` milliseconds after the page was shown.
    pub fn frame(&self, ms: u64) -> Canvas {
        let mut c = self.base.clone();
        for m in &self.movies {
            m.draw(&mut c, m.at(ms));
        }
        c
    }

    /// Which step of its movement the page is at after `ms` milliseconds:
    /// the picture changes when this does.
    pub fn step(&self, ms: u64) -> usize {
        self.movies.first().map_or(0, |m| m.at(ms))
    }

    /// The picture with the radar of now.
    pub fn still(&self) -> Canvas {
        let mut c = self.base.clone();
        for m in &self.movies {
            m.draw(&mut c, m.now());
        }
        c
    }
}

/// Where the pages are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    /// The picture's width in pixels.
    pub width: u32,
    /// The picture's height in pixels.
    pub height: u32,
    /// Over a video: what is behind shines through a little.
    pub over: bool,
    /// With the line that names the keys.
    pub keys: bool,
}

/// The places of `n` items on a page.
pub fn tiles(n: usize, r: Rect) -> Vec<Rect> {
    const GAP: f32 = 24.0;
    match n {
        0 => vec![],
        1 => vec![r],
        2 => r.columns(2, GAP),
        3 => {
            let (a, b) = r.split_left(r.w * 0.545, GAP);
            let (b, c) = b.split_top((b.h - GAP) / 2.0, GAP);
            vec![a, b, c]
        }
        _ => {
            let (a, b) = r.split_top((r.h - GAP) / 2.0, GAP);
            let mut v = a.columns(2, GAP);
            v.extend(b.columns(2, GAP));
            v
        }
    }
}

/// The space of a page between its heading and the line below: from the
/// left edge of a layout 1920 wide.
fn body(frame: Rect) -> Rect {
    Rect::new(frame.x, frame.y + 80.0, frame.w, frame.h - 80.0 - 40.0)
}

/// The page without its margins; `left` and `top`: where a picture of
/// another shape has the layout's corner.
fn frame(left: f32, top: f32) -> Rect {
    Rect::new(left + 48.0, top + 36.0, WIDTH - 96.0, HEIGHT - 62.0)
}

/// Where a page's `n` items are in a picture of 1920×1080.
pub fn places(n: usize) -> Vec<Rect> {
    tiles(n, body(frame(0.0, 0.0)))
}

/// Draw a page.
pub fn page(pages: &[Page], spot: &Spot, data: &[Data], look: &Look, to: Target) -> Scene {
    // The whole layout fits into the picture; a wider or taller one gets
    // more backdrop.
    let scale = (to.width as f32 / WIDTH).min(to.height as f32 / HEIGHT);
    let (w, h) = (to.width as f32 / scale, to.height as f32 / scale);
    let mut c = Canvas::new(to.width, to.height, scale);
    let all = round_rect(Rect::new(0.0, 0.0, w, h), 0.0, 0.0).expect("the size is not zero");
    let a = if to.over { 0.9 } else { 1.0 };
    c.fill_gradient(&all, (0.0, 0.0), (0.0, h), &[(0.0, NIGHT.alpha(a)), (1.0, DEEP.alpha(a))]);
    let frame = frame((w - WIDTH) / 2.0, (h - HEIGHT) / 2.0);
    let mut movies = Vec::new();
    let mut turns = None;
    let empty = Page::default();
    let p = pages.get(spot.page).unwrap_or(&empty);
    header(&mut c, frame, pages, spot, p, data, look);
    let body = body(frame);
    match spot.open.and_then(|i| Some((p.items.get(i)?, data.get(i)?))) {
        Some((item, d)) => {
            let mut cx = Drawing { c: &mut c, look, movies: &mut movies };
            match (item, d) {
                (Item::Weather { .. }, Data::Weather { .. }) => {
                    weather::full(&mut cx, body, item, d, spot.view, spot.step)
                }
                (Item::Football { leagues, table, teams, highlight }, Data::Football(l)) => {
                    let show = football::Show { table: *table, teams: Favourites(teams), highlight: *highlight };
                    football::full(&mut cx, body, leagues, l, &show, spot.view);
                }
                (Item::Fuel { place, km, .. }, Data::Fuel(s)) => {
                    fuel::full(&mut cx, body, place, *km, s, spot.view, spot.step);
                }
                (Item::Traffic { place, km, .. }, Data::Traffic(e)) => {
                    traffic::full(&mut cx, body, item, place, *km, e, spot.view, spot.step);
                }
                _ => {}
            }
        }
        None => {
            let places = tiles(p.items.len(), body);
            if places.is_empty() {
                nothing(&mut c, body, look.lang.pick("This page is empty", "Diese Seite ist leer"));
            }
            for (i, ((item, d), r)) in p.items.iter().zip(data).zip(places).enumerate() {
                let sel = spot.focus == Some(i);
                if matches!(item, Item::Football { leagues, .. } if football::turns(r, leagues.len())) {
                    turns = Some(football::TURN);
                }
                theme::card(&mut c, r, sel);
                let mut cx = Drawing { c: &mut c, look, movies: &mut movies };
                match (item, d) {
                    (Item::Weather { .. }, Data::Weather { .. }) => weather::tile(&mut cx, r, item, d),
                    (Item::Football { leagues, teams, .. }, Data::Football(l)) => {
                        football::tile(&mut cx, r, leagues, l, Favourites(teams))
                    }
                    (Item::Fuel { place, km, fuel }, Data::Fuel(s)) => fuel::tile(&mut cx, r, place, *km, *fuel, s),
                    (Item::Traffic { place, km, .. }, Data::Traffic(e)) => {
                        traffic::tile(&mut cx, r, item, place, *km, e)
                    }
                    _ => {}
                }
            }
        }
    }
    footer(&mut c, frame, pages, spot, p, data, look, to.keys);
    Scene { base: c, movies, turns }
}

/// What the views draw with.
pub(crate) struct Drawing<'a, 'b> {
    pub c: &'a mut Canvas,
    pub look: &'a Look<'b>,
    pub movies: &'a mut Vec<Movie>,
}

fn header(c: &mut Canvas, r: Rect, pages: &[Page], spot: &Spot, p: &Page, data: &[Data], look: &Look) {
    let s = look.local(look.now);
    let y = r.y + 26.0;
    let clock = theme::semi(46.0).tabular().right();
    let w = c.text_mid(r.right(), y, &look.lang.time(&s), &clock);
    let day = format!("{}, {}", look.lang.weekday(&s), look.lang.date(&s));
    let mut w = w + 26.0 + c.text_mid(r.right() - w - 26.0, y, &day, &theme::medium(28.0).color(SOFT).right());
    if pages.len() > 1 {
        // Which of the pages this is.
        w += 22.0;
        for i in (0..pages.len()).rev() {
            c.circle(r.right() - w - 5.0, y + 1.0, 5.0, if i == spot.page { INK } else { theme::RAISED });
            w += 20.0;
        }
    }
    let mut x = r.x;
    let title = theme::semi(42.0);
    // In full, the item's views stand beside the name; the current one is
    // lit.
    let open = spot.open.and_then(|i| Some((p.items.get(i)?, data.get(i)?)));
    let names = open.map(|(i, d)| views(i, d, look.lang)).unwrap_or_default();
    let name = title.fit(&p.name, if names.len() > 1 { 520.0 } else { 1000.0 });
    if !name.is_empty() {
        x += c.text_mid(x, y, &name, &title) + 30.0;
    }
    if names.len() > 1 {
        let room = r.right() - w - 40.0 - x;
        let mut size = 25.0;
        let width = |size: f32| -> f32 { names.iter().map(|n| theme::semi(size).width(n) + size * 1.5).sum() };
        while width(size) > room && size > 19.0 {
            size -= 1.0;
        }
        if width(size) <= room {
            let h = size * 1.85;
            c.rrect(Rect::new(x, y - h / 2.0, width(size) + 8.0, h), h / 2.0, CARD);
            let mut x = x + 4.0;
            for (i, n) in names.iter().enumerate() {
                let w = theme::semi(size).width(n) + size * 1.5;
                let on = i == spot.view;
                if on {
                    c.rrect(Rect::new(x, y - h / 2.0 + 4.0, w, h - 8.0), h / 2.0 - 4.0, INK);
                }
                let ink = if on { DEEP } else { SOFT };
                c.text_mid(x + w / 2.0, y, n, &theme::semi(size).color(ink).center());
                x += w;
            }
        } else if let Some(n) = names.get(spot.view) {
            // Too many to stand side by side: the current one and where it
            // is among them.
            let t = theme::semi(27.0).fit(n, room - 90.0);
            let w = c.text_mid(x, y, &t, &theme::semi(27.0).color(SOFT));
            c.text_mid(
                x + w + 16.0,
                y,
                &format!("{}/{}", spot.view + 1, names.len()),
                &theme::medium(23.0).color(FAINT),
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn footer(c: &mut Canvas, r: Rect, pages: &[Page], spot: &Spot, p: &Page, data: &[Data], look: &Look, keys: bool) {
    let y = r.bottom() - 6.0;
    let s = theme::regular(20.0).color(FAINT);
    let shown: Vec<(&Item, &Data)> = match spot.open {
        Some(i) => p.items.iter().zip(data).skip(i).take(1).collect(),
        None => p.items.iter().zip(data).collect(),
    };
    // Each source's name, with its licence and without.
    let mut sources: Vec<(&'static str, &'static str)> = Vec::new();
    let mut add = |long: &'static str, short: &'static str| {
        if !sources.contains(&(long, short)) {
            sources.push((long, short));
        }
    };
    let (mut map, mut roads) = (false, false);
    for (i, d) in shown {
        match i {
            Item::Weather { warnings, .. } => {
                let dwd = matches!(d, Data::Weather { weather, .. } if weather.value.as_ref().is_some_and(|w| w.dwd));
                if !dwd {
                    add("Open-Meteo.com (CC BY 4.0)", "Open-Meteo.com");
                }
                let radar = matches!(d, Data::Weather { radar: Some(_), .. });
                if dwd || radar || *warnings {
                    add(
                        look.lang
                            .pick("Deutscher Wetterdienst via Bright Sky", "Deutscher Wetterdienst über Bright Sky"),
                        "DWD, Bright Sky",
                    );
                }
                map |= radar;
                roads |= radar;
            }
            Item::Football { leagues, .. } => {
                for l in leagues {
                    match teletext::source(&l.key) {
                        Some(s) => add(s.service, s.service),
                        None => add("OpenLigaDB (ODbL)", "OpenLigaDB"),
                    }
                }
            }
            Item::Fuel { .. } => {
                add("Tankerkönig (tankerkoenig.de, CC BY 4.0), MTS-K", "tankerkoenig.de");
                map = true;
                roads = true;
            }
            Item::Traffic { .. } => {
                add("Autobahn GmbH", "Autobahn GmbH");
                map = true;
                roads = true;
            }
        }
    }
    if map {
        add("Natural Earth, GeoNames", "Natural Earth, GeoNames");
    }
    if roads {
        add("© OpenStreetMap", "© OpenStreetMap");
    }
    let mut left = r.w;
    if keys {
        // The keys are small pictures of themselves.
        let several = p.items.len() > 1;
        let mut hints: Vec<(&str, &str)> = Vec::new();
        if spot.open.is_some() {
            hints.push(("◀ ▶", look.lang.pick("View", "Ansicht")));
        } else if several {
            hints.push(("OK", look.lang.pick("Open", "Öffnen")));
        }
        if pages.len() > 1 {
            hints.push(("CH ±", look.lang.pick("Page", "Seite")));
        }
        let back = spot.open.is_some() && several;
        hints.push(("↩", if back { look.lang.pick("Back", "Zurück") } else { look.lang.pick("Close", "Schließen") }));
        let mut x = r.right();
        for (key, what) in hints.iter().rev() {
            let w = s.color(SOFT).width(what);
            c.text(x - w, y, what, &s.color(SOFT));
            x -= w + 9.0;
            x -= keycap(c, x, y - 7.0, key) + 26.0;
        }
        left = x - r.x;
    }
    if !sources.is_empty() {
        let line = |f: fn(&(&'static str, &'static str)) -> &'static str| {
            let names: Vec<&str> = sources.iter().map(f).collect();
            format!("{}: {}", look.lang.pick("Data", "Daten"), names.join(" · "))
        };
        let (long, short) = (line(|s| s.0), line(|s| s.1));
        let t = if s.width(&long) <= left { long } else { short };
        c.text(r.x, y, &s.fit(&t, left), &s);
    }
}

/// A key ending at `x`; its width.
fn keycap(c: &mut Canvas, x: f32, cy: f32, key: &str) -> f32 {
    let s = theme::semi(19.0).color(INK).center();
    // The back key's arrow is drawn; the font has none.
    let w = if key == "↩" { 34.0 } else { s.width(key) + 18.0 };
    let r = Rect::new(x - w, cy - 15.0, w, 30.0);
    c.rrect(r, 7.0, theme::RAISED);
    if key == "↩" {
        let mut p = tiny_skia::PathBuilder::new();
        let (cx, cy) = (r.cx(), r.cy());
        p.move_to(cx - 7.0, cy - 2.0);
        p.line_to(cx + 3.0, cy - 2.0);
        p.cubic_to(cx + 9.5, cy - 2.0, cx + 9.5, cy + 6.5, cx + 3.0, cy + 6.5);
        p.line_to(cx - 1.0, cy + 6.5);
        p.move_to(cx - 3.0, cy - 6.5);
        p.line_to(cx - 7.5, cy - 2.0);
        p.line_to(cx - 3.0, cy + 2.5);
        if let Some(p) = p.finish() {
            c.stroke(&p, 2.2, INK);
        }
    } else {
        c.text_mid(r.cx(), cy, key, &s);
    }
    w
}

/// A line in the middle of a card, for what is missing.
pub(crate) fn nothing(c: &mut Canvas, r: Rect, text: &str) {
    let s = theme::medium(28.0).color(SOFT).center();
    let lines = s.wrap(text, r.w - 90.0, 4);
    let y = r.cy() - (lines.len() as f32 - 1.0) * 19.0 + 10.0;
    c.lines(r.cx(), y, &lines, &s, 38.0);
}

/// What to say when there is no data: it is being fetched, or why not.
pub(crate) fn missing<T>(f: &Fetched<T>, lang: Lang) -> String {
    match &f.trouble {
        None => lang.pick("Loading…", "Wird geladen…").to_owned(),
        Some(t) => trouble(t, lang),
    }
}

fn trouble(t: &Trouble, lang: Lang) -> String {
    match t {
        Trouble::Unreachable => lang
            .pick("The provider can’t be reached at the moment.", "Der Anbieter ist gerade nicht erreichbar.")
            .to_owned(),
        Trouble::NoKey => lang
            .pick(
                "Fuel prices need a free key from tankerkoenig.de. Enter it in the prmp app.",
                "Für Kraftstoffpreise wird ein kostenloser Schlüssel von tankerkoenig.de gebraucht. Trage ihn in der prmp-App ein.",
            )
            .to_owned(),
        Trouble::Says(t) => t.clone(),
    }
}

/// A card's title with a mark, at its upper left corner; where the content
/// can begin. To the right, how old the data is (if it matters).
pub(crate) fn title(c: &mut Canvas, r: Rect, mark: Mark, text: &str, right: &str) -> f32 {
    let y = r.y + 40.0;
    icons::mark(c, mark, r.x + 40.0, y, 30.0, SOFT);
    let s = theme::regular(20.0).color(FAINT).right();
    let w = if right.is_empty() { 0.0 } else { c.text_mid(r.right() - 28.0, y, right, &s) + 20.0 };
    let t = theme::semi(29.0);
    c.text_mid(r.x + 66.0, y, &t.fit(text, r.w - 66.0 - 28.0 - w), &t);
    r.y + 72.0
}

/// The age of data worth mentioning: older than `after` seconds, or not
/// renewed because of trouble.
pub(crate) fn age<T>(f: &Fetched<T>, look: &Look, after: i64) -> String {
    let old = look.now - f.at;
    if f.value.is_some() && (f.trouble.is_some() && old > 120 || old > after) {
        look.lang.age(old)
    } else {
        String::new()
    }
}

/// A short message over the lower edge of a finished picture: a changed
/// volume. `label` in small letters, `text` large, `level` (0 to 100) as a
/// bar.
pub fn toast(c: &mut Canvas, label: &str, text: &str, level: Option<u8>) {
    let h = c.size().1 as f32 / c.scale();
    toast_at(c, h - (h - HEIGHT) / 2.0 - 196.0, label, text, level);
}

/// How high the card of [`toast`] is.
pub const TOAST: f32 = 118.0;

/// As [`toast`], with the card's upper edge at `y`.
pub fn toast_at(c: &mut Canvas, y: f32, label: &str, text: &str, level: Option<u8>) {
    let w = c.size().0 as f32 / c.scale();
    let (small, large) = (theme::medium(24.0).color(SOFT), theme::semi(40.0).tabular());
    let bar = if level.is_some() { 420.0 } else { 0.0 };
    let room = w - 288.0 - bar;
    let (label, text) = (&small.fit(label, room), &large.fit(text, room));
    let words = small.width(label).max(large.width(text));
    let width = words + 88.0 + if bar > 0.0 { bar + 34.0 } else { 0.0 };
    let r = Rect::new((w - width) / 2.0, y, width, TOAST);
    c.rrect(r, 22.0, DEEP);
    c.frame(r, 22.0, 2.0, theme::LINE);
    c.text(r.x + 44.0, r.y + 44.0, label, &small);
    c.text(r.x + 44.0, r.y + 90.0, text, &large);
    if let Some(l) = level {
        let t = Rect::new(r.right() - 44.0 - bar, r.cy() - 6.0, bar, 12.0);
        c.rrect(t, 6.0, theme::RAISED);
        let done = Rect::new(t.x, t.y, (bar * l.min(100) as f32 / 100.0).max(12.0), 12.0);
        c.rrect(done, 6.0, theme::ACCENT);
    }
}

/// A number being typed on the remote control: `digits` large in the upper
/// right corner of an otherwise empty picture, `label` above it and `name`,
/// what it stands for, below.
pub fn number(c: &mut Canvas, label: &str, digits: &str, name: &str) {
    let (w, h) = (c.size().0 as f32 / c.scale(), c.size().1 as f32 / c.scale());
    let small = theme::medium(28.0).color(SOFT);
    let (large, under) = (theme::semi(150.0).tabular(), theme::semi(42.0));
    let name = under.fit(name, 760.0);
    let width = small.width(label).max(large.width(digits)).max(under.width(&name)).max(240.0) + 96.0;
    let edge = |all: f32, page: f32| ((all - page) / 2.0).max(0.0);
    let r = Rect::new(w - edge(w, WIDTH) - 72.0 - width, edge(h, HEIGHT) + 64.0, width, 296.0);
    c.rrect(r, 26.0, DEEP);
    c.frame(r, 26.0, 2.0, theme::LINE);
    c.text(r.x + 48.0, r.y + 58.0, label, &small);
    c.text(r.x + 48.0, r.y + 190.0, digits, &large);
    c.text(r.x + 48.0, r.y + 254.0, &name, &under);
}

/// An empty picture as large as `r`, for a map.
pub(crate) fn panel(c: &Canvas, r: Rect) -> Canvas {
    let k = c.scale();
    Canvas::new((r.w * k).round() as u32, (r.h * k).round() as u32, k)
}

/// A colour that stays visible on a card.
pub(crate) fn on_card(c: Color) -> Color {
    if c.luminance() < 0.04 { c.mix(INK, 0.25) } else { c }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the panel of [`number`] is on a screen of `w` × `h` pixels:
    /// left, top, right and bottom of what is drawn, in per mille.
    fn number_at(w: u32, h: u32, digits: &str, name: &str) -> [u32; 4] {
        let mut c = Canvas::new(w, h, h as f32 / HEIGHT);
        number(&mut c, "CHANNEL", digits, name);
        let drawn: Vec<(u32, u32)> = (0..w * h)
            .filter(|i| c.data()[*i as usize * 4..][..3].iter().any(|v| *v > 8))
            .map(|i| (i % w, i / w))
            .collect();
        let xs = drawn.iter().map(|p| p.0 * 1000 / w);
        let ys = drawn.iter().map(|p| p.1 * 1000 / h);
        [xs.clone().min().unwrap(), ys.clone().min().unwrap(), xs.max().unwrap(), ys.max().unwrap()]
    }

    #[test]
    fn number_in_the_corner() {
        // A wide and an old 4:3 screen: within the picture, upper right.
        for (w, h) in [(1920, 1080), (1280, 720), (640, 480), (720, 576)] {
            let [l, t, r, b] = number_at(w, h, "155", "Beispiel TV");
            assert!(l > 500 && (900..990).contains(&r), "{w}x{h}: {l}…{r}");
            assert!((20..100).contains(&t) && b < 400, "{w}x{h}: {t}…{b}");
        }
        // A long name makes it wider, but not without end.
        let [l, _, r, _] = number_at(1920, 1080, "1234", &"Ein sehr langer Sendername ".repeat(5));
        assert!(l > 400 && r < 990, "{l}…{r}");
    }
}
