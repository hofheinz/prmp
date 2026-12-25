//! The views of the motorways.

use super::fuel::{around, pages};
use super::{Drawing, age, missing, nothing, panel, title};
use crate::Lang;
use crate::canvas::{Canvas, Color, Rect};
use crate::icons::{self, Mark};
use crate::map::{self, Taken, View};
use crate::page::{Fetched, Item, Place};
use crate::theme::{self, BAD, FAINT, INK, LINE, SOFT, SUN, WARN};
use crate::traffic::{Entry, Kind};
use tiny_skia::PathBuilder;

/// Entries on one screen.
pub const ROWS: usize = 7;

fn color(k: Kind) -> Color {
    match k {
        Kind::Closed => BAD,
        Kind::Junction => Color::hex(0xf0708a),
        Kind::Report => SUN,
        Kind::Works => WARN,
    }
}

fn mark(k: Kind) -> Mark {
    match k {
        Kind::Closed | Kind::Junction => Mark::Closed,
        Kind::Report => Mark::Jam,
        Kind::Works => Mark::Works,
    }
}

fn name(e: &Entry, lang: Lang) -> &'static str {
    match e.kind {
        Kind::Closed if e.lorries => lang.pick("Closed to lorries", "Für Lkw gesperrt"),
        Kind::Closed => lang.pick("Closed", "Gesperrt"),
        Kind::Junction => lang.pick("Junction closed", "Anschluss gesperrt"),
        Kind::Report => lang.pick("Report", "Meldung"),
        Kind::Works => lang.pick("Roadworks", "Baustelle"),
    }
}

/// The entries a view shows: all, closures, roadworks or reports.
pub fn chosen<'a>(all: &'a [Entry], item: &Item, view: usize) -> Vec<&'a Entry> {
    let Item::Traffic { works, reports, .. } = item else { return vec![] };
    let wanted = |e: &&Entry| {
        let closed = matches!(e.kind, Kind::Closed | Kind::Junction);
        match view {
            0 => closed || (*works && e.kind == Kind::Works) || (*reports && e.kind == Kind::Report),
            1 => closed,
            2 if *works => e.kind == Kind::Works,
            _ => e.kind == Kind::Report,
        }
    };
    all.iter().filter(wanted).collect()
}

fn free(lang: Lang) -> &'static str {
    lang.pick("Nothing is reported on the motorways here.", "Auf den Autobahnen hier ist nichts gemeldet.")
}

/// Until when, or from when.
fn time(d: &Drawing, e: &Entry) -> String {
    let lang = d.look.lang;
    let at = |t: i64| {
        let s = d.look.local(t);
        let days = s.date - d.look.local(d.look.now).date;
        match days {
            0 => lang.time(&s),
            1..=6 => format!("{} {}", lang.weekday_short(&s), lang.time(&s)),
            _ if days > 330 => format!(
                "{}{}",
                lang.date_short(&s).trim_end_matches('/'),
                if lang == Lang::De { s.year.to_string() } else { format!("/{}", s.year) }
            ),
            _ => lang.date_short(&s),
        }
    };
    match (e.from, e.until) {
        (Some(f), _) if f > d.look.now => format!("{} {}", lang.pick("from", "ab"), at(f)),
        (_, Some(u)) => format!("{} {}", lang.pick("until", "bis"), at(u)),
        _ => String::new(),
    }
}

/// The map with the entries on it; those of `listed` have numbers.
fn draw_map(d: &mut Drawing, r: Rect, place: &Place, km: f32, all: &[&Entry], listed: std::ops::Range<usize>) {
    let lang = d.look.lang;
    let mut m = panel(d.c, r);
    let center = map::grid(place.lat, place.lon);
    let v = View::around(center, km * 2.12, r.w, r.h);
    map::ground(&mut m, &v, true);
    m.ring(r.w / 2.0, r.h / 2.0, km * v.zoom, 2.0, INK.alpha(0.16));
    // The stretches, the gravest on top.
    for e in all.iter().rev() {
        let mut p = PathBuilder::new();
        v.add(&mut p, &e.line, false);
        if let Some(p) = p.finish() {
            m.stroke(&p, 11.0, Color::hex(0x0b1220).alpha(0.6));
            m.stroke(&p, 6.5, color(e.kind));
        }
    }
    let mut taken = Taken::default();
    let mut spots: Vec<(usize, f32, f32)> = Vec::new();
    for (i, e) in all.iter().enumerate() {
        let (x, y) = v.at(e.at);
        if (0.0..r.w).contains(&x) && (0.0..r.h).contains(&y) {
            let r = if listed.contains(&i) { 17.0 } else { 9.0 };
            taken.force(Rect::new(x - r, y - r, 2.0 * r, 2.0 * r));
            spots.push((i, x, y));
        }
    }
    // The scale's place.
    taken.force(Rect::new(r.w - 190.0, r.h - 58.0, 190.0, 58.0));
    map::shields(&mut m, &v, 18.0, &mut taken);
    map::towns(&mut m, &v, lang, 21.0, &mut taken);
    let (x, y) = v.at(center);
    m.circle(x, y, 9.0, Color::hex(0x0b1220));
    m.circle(x, y, 7.0, INK);
    // Numbers of the same place move apart.
    let mut placed: Vec<(f32, f32)> = Vec::new();
    for (i, x, y) in spots.iter().rev() {
        let c = color(all[*i].kind);
        if !listed.contains(i) {
            m.circle(*x, *y, 7.0, Color::hex(0x0b1220));
            m.circle(*x, *y, 5.0, c);
        }
    }
    for (i, x, y) in spots.iter().filter(|s| listed.contains(&s.0)) {
        let (mut x, mut y) = (*x, *y);
        for k in 1..12 {
            if placed.iter().all(|p| (p.0 - x).hypot(p.1 - y) > 30.0) {
                break;
            }
            let a = k as f32 * 1.05;
            (x, y) = (x + a.cos() * 17.0, y + a.sin() * 17.0);
        }
        placed.push((x, y));
        number(&mut m, x, y, i + 1, all[*i].kind, 17.0);
    }
    map::scale_bar(&mut m, &v, r.w - 22.0, r.h - 18.0);
    m.round_corners(theme::RADIUS);
    d.c.draw(&m, r.x, r.y);
}

fn number(c: &mut Canvas, x: f32, y: f32, n: usize, k: Kind, r: f32) {
    let col = color(k);
    c.circle(x, y, r + 2.5, Color::hex(0x0b1220));
    c.circle(x, y, r, col);
    c.text_mid(x, y, &n.to_string(), &theme::bold(r * 1.12).color(theme::ink_on(col)).center());
}

/// The motorways around a place filling the screen: a map and a list.
#[allow(clippy::too_many_arguments)]
pub(crate) fn full(
    d: &mut Drawing,
    r: Rect,
    item: &Item,
    place: &Place,
    km: f32,
    f: &Fetched<Vec<Entry>>,
    view: usize,
    step: usize,
) {
    let lang = d.look.lang;
    let Some(all) = f.value.as_deref() else {
        theme::card(d.c, r, false);
        nothing(d.c, r, &missing(f, lang));
        return;
    };
    let list = chosen(all, item, view);
    let (a, b) = r.split_left(960.0, 24.0);
    draw_map(d, a, place, km, &list, step * ROWS..(step + 1) * ROWS);
    theme::card(d.c, b, false);
    let y = title(d.c, b, Mark::Pin, &around(place, km, lang), &age(f, d.look, 1800));
    if list.is_empty() {
        nothing(d.c, b, free(lang));
        return;
    }
    let h = (b.bottom() - 10.0 - y) / ROWS as f32;
    for (i, e) in list.iter().enumerate().skip(step * ROWS).take(ROWS) {
        let c = Rect::new(b.x + 26.0, y + (i - step * ROWS) as f32 * h, b.w - 56.0, h);
        if i > step * ROWS {
            d.c.line((c.x, c.y), (c.right(), c.y), 1.2, LINE);
        }
        number(d.c, c.x + 20.0, c.cy(), i + 1, e.kind, 19.0);
        entry(d, Rect::new(c.x + 56.0, c.y, c.w - 56.0, c.h), e, true);
    }
    if list.len() > ROWS {
        pages(d, b, step, list.len().div_ceil(ROWS));
    }
}

/// An entry: road and kind, where, and which way.
fn entry(d: &mut Drawing, r: Rect, e: &Entry, long: bool) {
    let lang = d.look.lang;
    let lead = if long { 33.0 } else { 30.0 };
    let y = r.cy() - if long { lead } else { lead / 2.0 };
    let sw = theme::bold(20.0).width(&e.road) + 18.0;
    map::shield(d.c, r.x + sw / 2.0, y, &e.road, 20.0);
    let t = time(d, e);
    let tw = d.c.text_mid(r.right(), y, &t, &theme::medium(21.0).color(SOFT).right());
    let s = theme::semi(24.0);
    if long {
        d.c.text_mid(r.x + sw + 16.0, y, &s.fit(name(e, lang), r.w - sw - tw - 40.0), &s);
        let p = theme::medium(23.0);
        d.c.text_mid(r.x, y + lead, &p.fit(&e.place, r.w), &p);
        let way = if e.text.is_empty() {
            e.direction.clone()
        } else if e.direction.is_empty() {
            e.text.clone()
        } else {
            format!("{} · {}", e.direction, e.text)
        };
        let p = theme::regular(20.0).color(FAINT);
        d.c.text_mid(r.x, y + 2.0 * lead - 2.0, &p.fit(&way, r.w), &p);
    } else {
        d.c.text_mid(r.x + sw + 14.0, y, &s.fit(&e.place, r.w - sw - tw - 34.0), &s);
        let p = theme::regular(21.0).color(SOFT);
        let t = if e.direction.is_empty() {
            name(e, lang).to_owned()
        } else {
            format!("{} · {}", name(e, lang), e.direction)
        };
        d.c.text_mid(r.x, y + lead + 2.0, &p.fit(&t, r.w), &p);
    }
}

/// The motorways as one of several items.
pub(crate) fn tile(d: &mut Drawing, r: Rect, item: &Item, place: &Place, km: f32, f: &Fetched<Vec<Entry>>) {
    let lang = d.look.lang;
    let head = format!("{} · {}", lang.pick("Motorways", "Autobahnen"), around(place, km, lang));
    let y = title(d.c, r, Mark::Works, &head, &age(f, d.look, 1800));
    let Some(all) = f.value.as_deref() else {
        nothing(d.c, r, &missing(f, lang));
        return;
    };
    let list = chosen(all, item, 0);
    let mut b = Rect::new(r.x + 24.0, y, r.w - 48.0, r.bottom() - y - 12.0);
    if r.h > 600.0 {
        let (m, rest) = b.split_top(b.h * 0.50, 12.0);
        draw_map(d, m, place, km, &list, 0..0);
        b = rest;
    }
    if list.is_empty() {
        nothing(d.c, b, free(lang));
        return;
    }
    let rows = ((b.h / 74.0) as usize).max(1);
    let more = list.len() > rows;
    let h = (b.h - if more { 26.0 } else { 0.0 }) / rows as f32;
    let h = h.min(92.0);
    for (i, e) in list.iter().take(rows).enumerate() {
        let c = Rect::new(b.x + 4.0, b.y + i as f32 * h, b.w - 8.0, h);
        if i > 0 {
            d.c.line((c.x, c.y), (c.right(), c.y), 1.2, LINE);
        }
        icons::mark(d.c, mark(e.kind), c.x + 22.0, c.cy(), 40.0, color(e.kind));
        entry(d, Rect::new(c.x + 58.0, c.y, c.w - 58.0, c.h), e, false);
    }
    if more {
        let n = list.len() - rows;
        let t = if lang == Lang::De { format!("+{n} weitere") } else { format!("+{n} more") };
        d.c.text_mid(b.right() - 6.0, b.bottom() - 10.0, &t, &theme::medium(20.0).color(FAINT).right());
    }
}
