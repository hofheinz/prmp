//! The views of fuel prices.

use super::{Drawing, age, missing, nothing, panel, title};
use crate::Lang;
use crate::canvas::{Canvas, Color, Rect};
use crate::fuel::{Fuel, Station, by_price};
use crate::icons::Mark;
use crate::map::{self, Taken, View};
use crate::page::{Fetched, Place};
use crate::theme::{self, BAD, FAINT, GOOD, INK, LINE, RAISED, SOFT};

/// Stations on one screen.
pub const ROWS: usize = 9;

/// The colours of brands, ground and letter, by the beginning of the name.
const BRANDS: [(&str, u32, u32); 22] = [
    ("aral", 0x0b63ce, 0xffffff),
    ("shell", 0xfbce07, 0xdd1d21),
    ("esso", 0xffffff, 0xe0202e),
    ("jet", 0xffd400, 0x003a70),
    ("total", 0xffffff, 0xe2001a),
    ("avia", 0xe2001a, 0xffffff),
    ("star", 0x7a2483, 0xffffff),
    ("orlen", 0xe2001a, 0xffffff),
    ("hem", 0xf39200, 0xffffff),
    ("omv", 0x003366, 0x8dc63f),
    ("agip", 0xffd500, 0x111111),
    ("eni", 0xffd500, 0x111111),
    ("raiffeisen", 0x00793d, 0xffdd00),
    ("westfalen", 0xe2001a, 0xffffff),
    ("bft", 0x1c4f9c, 0xffffff),
    ("markant", 0x0a7b4b, 0xffffff),
    ("q1", 0x00a0e3, 0xffffff),
    ("oil", 0x1c4f9c, 0xffffff),
    ("hoyer", 0x0a5aa6, 0xffffff),
    ("classic", 0xe2001a, 0xffffff),
    ("nordoel", 0x1c4f9c, 0xffffff),
    ("sprint", 0xffd400, 0x111111),
];

fn brand(c: &mut Canvas, r: Rect, name: &str) {
    let low = name.to_lowercase();
    let (g, i) = BRANDS.iter().find(|b| low.starts_with(b.0)).map_or((0x44536e, 0xf1f5fb), |b| (b.1, b.2));
    c.rrect(r, r.h * 0.26, Color::hex(g));
    let t: String = name.chars().filter(|c| c.is_alphanumeric()).take(1).flat_map(char::to_uppercase).collect();
    c.text_mid(r.cx(), r.cy(), &t, &theme::bold(r.h * 0.6).color(Color::hex(i)).center());
}

/// A price as the boards show it, "1,65" with a raised 9, its right end at
/// `x`; its width.
fn price(c: &mut Canvas, x: f32, y: f32, thousandths: u32, size: f32, lang: Lang, color: Color) -> f32 {
    let last = ["⁰", "¹", "²", "³", "⁴", "⁵", "⁶", "⁷", "⁸", "⁹"][thousandths as usize % 10];
    let cents = thousandths / 10;
    let t = format!("{}{}{:02}", cents / 100, lang.pick(".", ","), cents % 100);
    let s = theme::bold(size).color(color).tabular();
    let (w, w9) = (s.width(&t), s.width(last));
    c.text_mid(x - w9 - w, y, &t, &s);
    c.text_mid(x - w9 + size * 0.02, y, last, &s);
    w + w9
}

fn price_width(size: f32) -> f32 {
    let s = theme::bold(size).tabular();
    s.width("0,00") + s.width("⁹")
}

/// Prices around a place filling the screen: a list and a map.
#[allow(clippy::too_many_arguments)]
pub(crate) fn full(
    d: &mut Drawing,
    r: Rect,
    place: &Place,
    km: f32,
    f: &Fetched<Vec<Station>>,
    view: usize,
    step: usize,
) {
    let lang = d.look.lang;
    let fuel = [Fuel::E5, Fuel::E10, Fuel::Diesel][view.min(2)];
    let Some(all) = f.value.as_deref() else {
        theme::card(d.c, r, false);
        nothing(d.c, r, &missing(f, lang));
        return;
    };
    let list = by_price(all, fuel);
    let (a, b) = r.split_left(r.w - 690.0 - 24.0, 24.0);
    theme::card(d.c, a, false);
    let head = format!("{} · {}", fuel.name(), around(place, km, lang));
    let when = if f.at > 0 { lang.age(d.look.now - f.at) } else { String::new() };
    let y = title(d.c, a, Mark::Fuel, &head, &when);
    if list.is_empty() {
        nothing(d.c, a, none(lang));
    }
    let best = list.iter().find(|s| s.open).and_then(|s| s.price(fuel));
    let h = (a.bottom() - 12.0 - y) / ROWS as f32;
    let first = step * ROWS;
    for (i, s) in list.iter().skip(first).take(ROWS).enumerate() {
        let c = Rect::new(a.x + 28.0, y + i as f32 * h, a.w - 56.0, h);
        if i > 0 {
            d.c.line((c.x, c.y), (c.right(), c.y), 1.2, LINE);
        }
        station(d, c, s, fuel, best, 46.0);
    }
    if list.len() > ROWS {
        pages(d, a, step, list.len().div_ceil(ROWS));
    }
    // The map: prices where the stations are.
    let mut m = panel(d.c, b);
    let center = map::grid(place.lat, place.lon);
    let v = View::around(center, km * 2.15, b.w, b.h);
    map::ground(&mut m, &v, true);
    m.ring(b.w / 2.0, b.h / 2.0, km * v.zoom, 2.0, INK.alpha(0.18));
    let mut taken = Taken::default();
    let s = theme::bold(21.0).tabular();
    let pin = |p: u32| price_width(21.0) + if p > 0 { 22.0 } else { 0.0 };
    // The cheapest ones keep their place.
    let mut shown = Vec::new();
    for st in &list {
        let (x, y) = v.at(map::grid(st.lat, st.lon));
        if !(0.0..b.w).contains(&x) || !(0.0..b.h).contains(&y) {
            continue;
        }
        let p = st.price(fuel).unwrap_or(0);
        let w = pin(p);
        let x = x.clamp(w / 2.0 + 6.0, b.w - w / 2.0 - 6.0);
        let q = Rect::new(x - w / 2.0, y - 44.0, w, 32.0);
        shown.push((st, x, y, q, taken.take(q)));
    }
    map::shields(&mut m, &v, 17.0, &mut taken);
    map::towns(&mut m, &v, lang, 21.0, &mut taken);
    m.circle(b.w / 2.0, b.h / 2.0, 9.0, INK);
    m.circle(b.w / 2.0, b.h / 2.0, 5.5, BAD);
    for (st, x, y, q, free) in shown.iter().rev() {
        let cheap = st.open && st.price(fuel) == best;
        let ground = if cheap {
            GOOD
        } else if st.open {
            INK
        } else {
            FAINT
        };
        if !free {
            m.circle(*x, *y, 7.0, Color::hex(0x0b1220));
            m.circle(*x, *y, 5.0, ground);
            continue;
        }
        if let Some(t) = crate::canvas::polyline(&[(x - 7.0, y - 13.0), (x + 7.0, y - 13.0), (*x, *y)], true) {
            m.fill(&t, ground);
        }
        m.rrect(*q, 8.0, ground);
        let ink = if cheap { Color::hex(0xffffff) } else { Color::hex(0x10151f) };
        price(&mut m, q.right() - 10.0, q.cy(), st.price(fuel).unwrap_or(0), s.size, lang, ink);
    }
    map::scale_bar(&mut m, &v, b.w - 22.0, b.h - 18.0);
    m.round_corners(theme::RADIUS);
    d.c.draw(&m, b.x, b.y);
}

/// "Beispielstadt, 5 km".
pub(crate) fn around(place: &Place, km: f32, lang: Lang) -> String {
    let km = lang.number(km, if km.fract() > 0.05 { 1 } else { 0 });
    format!("{}, {km} km", place.name)
}

fn none(lang: Lang) -> &'static str {
    lang.pick(
        "No station nearby reports a price for this fuel.",
        "Keine Tankstelle in der Nähe meldet einen Preis für diesen Kraftstoff.",
    )
}

/// Which part of a list is shown, as dots at the card's lower edge.
pub(crate) fn pages(d: &mut Drawing, r: Rect, step: usize, n: usize) {
    for i in 0..n {
        let y = r.cy() + (i as f32 - (n as f32 - 1.0) / 2.0) * 18.0;
        d.c.circle(r.right() - 11.0, y, 4.5, if i == step { INK } else { RAISED });
    }
}

fn station(d: &mut Drawing, r: Rect, s: &Station, fuel: Fuel, best: Option<u32>, size: f32) {
    let lang = d.look.lang;
    let y = r.cy();
    let w = price_width(size);
    let cheap = s.open && s.price(fuel) == best;
    let ink = if !s.open { FAINT } else { INK };
    if cheap {
        // The cheapest stands out by its ground, not by its figures.
        d.c.rrect(Rect::new(r.x - 14.0, y - size * 0.72, w + 26.0, size * 1.44), 12.0, GOOD.alpha(0.9));
    }
    price(d.c, r.x + w, y, s.price(fuel).unwrap_or(0), size, lang, ink);
    let b = size * 0.98;
    let x = r.x + w + 34.0;
    brand(d.c, Rect::new(x, y - b / 2.0, b, b), &s.brand);
    let x = x + b + 20.0;
    let far = format!("{} km", lang.number(s.km, 1));
    let fw = d.c.text_mid(r.right(), y, &far, &theme::semi(size * 0.56).color(SOFT).right().tabular());
    let mut right = r.right() - fw - 20.0;
    if !s.open {
        let t = lang.pick("closed", "geschlossen");
        let cs = size * 0.40;
        let cw = theme::semi(cs).width(t) + cs * 1.1;
        theme::chip(d.c, right - cw, y, t, cs, RAISED, SOFT);
        right -= cw + 14.0;
    }
    let (n, a) = (theme::semi(size * 0.60).color(ink), theme::regular(size * 0.47).color(SOFT));
    d.c.text_mid(x, y - size * 0.34, &n.fit(&s.brand, right - x), &n);
    let at = if s.town.is_empty() { s.street.clone() } else { format!("{}, {}", s.street, s.town) };
    d.c.text_mid(x, y + size * 0.40, &a.fit(&at, right - x), &a);
}

/// Prices as one of several items.
pub(crate) fn tile(d: &mut Drawing, r: Rect, place: &Place, km: f32, fuel: Fuel, f: &Fetched<Vec<Station>>) {
    let lang = d.look.lang;
    let head = format!("{} · {}", fuel.name(), around(place, km, lang));
    let y = title(d.c, r, Mark::Fuel, &head, &age(f, d.look, 1200));
    let Some(all) = f.value.as_deref() else {
        nothing(d.c, r, &missing(f, lang));
        return;
    };
    let list = by_price(all, fuel);
    if list.is_empty() {
        nothing(d.c, r, none(lang));
        return;
    }
    let best = list.iter().find(|s| s.open).and_then(|s| s.price(fuel));
    let b = Rect::new(r.x + 30.0, y, r.w - 60.0, r.bottom() - y - 12.0);
    let n = ((b.h / 68.0) as usize).clamp(1, 10);
    let h = (b.h / n as f32).min(84.0);
    for (i, s) in list.iter().take(n).enumerate() {
        let c = Rect::new(b.x, b.y + i as f32 * h, b.w, h);
        if i > 0 {
            d.c.line((c.x, c.y), (c.right(), c.y), 1.2, LINE);
        }
        station(d, c, s, fuel, best, 40.0);
    }
}
