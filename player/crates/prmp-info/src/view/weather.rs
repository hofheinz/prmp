//! The weather's views.

use super::{Drawing, age, missing, nothing, panel, title};
use crate::Lang;
use crate::canvas::{Canvas, Color, Rect, Style, curve, round_rect};
use crate::icons::{self, Mark, Sky};
use crate::map::{self, Taken, View};
use crate::page::{Data, Item, Place};
use crate::text::{Stamp, stamp};
use crate::theme::{self, ACCENT, FAINT, INK, LINE, RAIN, RAISED, SOFT, SUN};
use crate::weather::{DRY, End, Hour, Outlook, Radar, Warning, Weather, describe, strength};
use std::sync::Arc;
use tiny_skia::PathBuilder;

/// The radar map's sizes: kilometres across.
pub const ZOOMS: [f32; 3] = [260.0, 540.0, 130.0];
/// Warnings on one screen.
pub const WARNINGS: usize = 3;

/// The radar's pictures on their map, one after the other.
pub struct Movie {
    rect: Rect,
    radius: f32,
    view: View,
    ground: Canvas,
    over: Canvas,
    radar: Arc<Radar>,
    /// Which of the radar's pictures, and the time of day of each.
    frames: Vec<(usize, String)>,
    now: usize,
    lang: Lang,
}

/// How long one radar picture stays.
const STEP_MS: u64 = 320;
/// How many steps the picture of now, and the last one, stay longer.
const REST: usize = 4;

impl Movie {
    /// How many pictures there are.
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// The picture of now.
    pub fn now(&self) -> usize {
        self.now
    }

    /// The picture to show after `ms` milliseconds: it begins with now,
    /// goes on into the forecast, and starts over an hour ago.
    pub fn at(&self, ms: u64) -> usize {
        let n = self.frames.len();
        if n < 2 {
            return 0;
        }
        let mut order: Vec<usize> = Vec::with_capacity(n + 2 * REST);
        order.extend(std::iter::repeat_n(self.now, REST));
        order.extend(self.now..n);
        order.extend(std::iter::repeat_n(n - 1, REST));
        order.extend(0..self.now);
        order[(ms / STEP_MS) as usize % order.len()]
    }

    /// Draw picture `i` onto the page.
    pub fn draw(&self, c: &mut Canvas, i: usize) {
        let mut m = self.ground.clone();
        let Some((frame, time)) = self.frames.get(i) else { return };
        rain(&mut m, &self.view, &self.radar, *frame);
        m.draw(&self.over, 0.0, 0.0);
        // The time, and where it is between an hour ago and in two hours.
        let (w, h) = (self.rect.w, self.rect.h);
        let small = h < 420.0;
        let forecast = i > self.now;
        let size = if h < 260.0 {
            18.0
        } else if small {
            22.0
        } else {
            28.0
        };
        let what = if forecast { self.lang.pick("Forecast", "Vorhersage") } else { self.lang.pick("Radar", "Radar") };
        let s = theme::semi(size).tabular();
        let s2 = theme::medium(size * 0.78).color(SOFT);
        let wide = s.width("00:00").max(s.width(time)) + 10.0 + s2.width(self.lang.pick("Forecast", "Vorhersage"));
        let r = Rect::new(14.0, 14.0, wide + size * 1.2, size * 1.75);
        m.rrect(r, r.h / 2.0, Color::hex(0x0b1220).alpha(0.82));
        let x = r.x + size * 0.6;
        let tw = m.text_mid(x, r.cy(), time, &s);
        m.text_mid(x + tw + 10.0, r.cy(), what, &s2);
        let (x0, x1, y) = (18.0, w - 18.0, h - 14.0);
        let at = |k: usize| x0 + (x1 - x0) * k as f32 / (self.frames.len().max(2) - 1) as f32;
        m.line((x0, y), (x1, y), 5.0, Color::hex(0x0b1220).alpha(0.7));
        m.line((x0, y), (x1, y), 3.0, Color::hex(0xffffff).alpha(0.28));
        m.line((x0, y), (at(i), y), 3.0, if forecast { ACCENT } else { INK });
        m.line((at(self.now), y - 6.0), (at(self.now), y + 6.0), 3.0, INK);
        m.circle(at(i), y, 6.5, INK);
        m.round_corners(self.radius);
        c.draw(&m, self.rect.x, self.rect.y);
    }
}

/// The rain of a radar picture over the map.
fn rain(m: &mut Canvas, v: &View, radar: &Radar, frame: usize) {
    let k = m.scale();
    let (w, h) = m.size();
    let cells = &radar.frames[frame].cells;
    // The colours of all 256 levels, multiplied by their opacity.
    let mut colors = [[0u32; 4]; 256];
    for (i, c) in colors.iter_mut().enumerate().skip(1) {
        let q = theme::radar(strength(i as f32));
        let a = q.a as u32;
        *c = [q.r as u32 * a / 255, q.g as u32 * a / 255, q.b as u32 * a / 255, a];
    }
    let (gw, gh) = (radar.width as i32, radar.height as i32);
    let (x0, y0) = v.place(0.5 / k, 0.5 / k);
    let step = 1.0 / (v.zoom * k);
    // The middle of a cell is a whole number.
    let (x0, y0) = (x0 - radar.left as f32 - 0.5, y0 - radar.top as f32 - 0.5);
    let data = m.pixels();
    let columns: Vec<(i32, u32)> = (0..w)
        .map(|x| {
            let gx = x0 + x as f32 * step;
            (gx.floor() as i32, ((gx - gx.floor()) * 256.0) as u32)
        })
        .collect();
    for y in 0..h {
        let gy = y0 + y as f32 * step;
        let (j, fy) = (gy.floor() as i32, ((gy - gy.floor()) * 256.0) as u32);
        if j < 0 || j + 1 >= gh {
            continue;
        }
        let (upper, lower) = (&cells[(j * gw) as usize..], &cells[((j + 1) * gw) as usize..]);
        let row = &mut data[(y * w * 4) as usize..((y + 1) * w * 4) as usize];
        for (p, &(i, fx)) in row.as_chunks_mut::<4>().0.iter_mut().zip(&columns) {
            if i < 0 || i + 1 >= gw {
                continue;
            }
            let i = i as usize;
            let (a, b, c, d) = (upper[i] as u32, upper[i + 1] as u32, lower[i] as u32, lower[i + 1] as u32);
            if a | b | c | d == 0 {
                continue;
            }
            let v = ((a * (256 - fx) + b * fx) * (256 - fy) + (c * (256 - fx) + d * fx) * fy) >> 16;
            let q = &colors[v.min(255) as usize];
            let rest = 255 - q[3];
            for (o, s) in p.iter_mut().zip(q) {
                *o = (s + *o as u32 * rest / 255).min(255) as u8;
            }
        }
    }
}

/// Put a radar map into `r`.
fn radar_map(d: &mut Drawing, r: Rect, radius: f32, place: &Place, radar: &Arc<Radar>, km: f32, names: f32) {
    let center = map::grid(place.lat, place.lon);
    let view = View::around(center, km, r.w, r.h);
    let mut ground = panel(d.c, r);
    map::ground(&mut ground, &view, true);
    let mut over = panel(d.c, r);
    map::outlines(&mut over, &view, 0.75);
    let mut taken = Taken::default();
    // The caption's and the timeline's places stay free.
    taken.force(Rect::new(0.0, 0.0, if r.h < 420.0 { 200.0 } else { 260.0 }, if r.h < 260.0 { 48.0 } else { 66.0 }));
    taken.force(Rect::new(0.0, r.h - 28.0, r.w, 28.0));
    if r.h > 600.0 {
        // The scale's and the legend's.
        taken.force(Rect::new(r.w - 190.0, r.h - 84.0, 190.0, 84.0));
        taken.force(Rect::new(r.w - 480.0, 0.0, 480.0, 98.0));
    }
    let (x, y) = view.at(center);
    let s = theme::bold(names * 1.12);
    // On a small map the name would be cut; it stands beside the map.
    let w = Some(s.width(&place.name)).filter(|w| x + w + 30.0 < r.w);
    taken.force(Rect::new(x - 16.0, y - 18.0, w.unwrap_or(-8.0) + 40.0, 36.0));
    map::towns(&mut over, &view, d.look.lang, names, &mut taken);
    over.circle(x, y, 11.0, INK);
    over.circle(x, y, 7.0, theme::BAD);
    if w.is_some() {
        over.text_halo(x + 18.0, y + s.size * 0.36, &place.name, &s, Color::hex(0x0b1220).alpha(0.75), 3.0);
    }
    // Every ten minutes, and the latest one measured.
    let last = radar.frames.iter().rposition(|f| !f.forecast && f.t <= d.look.now + 60);
    let last = last.or_else(|| radar.frames.iter().rposition(|f| f.t <= d.look.now)).unwrap_or(0);
    let base = radar.frames[last].t;
    let mut frames = Vec::new();
    let mut now = 0;
    for (i, f) in radar.frames.iter().enumerate() {
        if (f.t - base) % 600 == 0 || radar.frames.len() < 8 {
            if i == last {
                now = frames.len();
            }
            frames.push((i, d.look.lang.time(&d.look.local(f.t))));
        }
    }
    d.movies.push(Movie { rect: r, radius, view, ground, over, radar: radar.clone(), frames, now, lang: d.look.lang });
}

/// What the parts of the weather are drawn from.
struct Known<'a> {
    place: &'a Place,
    w: &'a Weather,
    radar: Option<&'a Arc<Radar>>,
    warnings: &'a [Warning],
    /// The place's local time ahead of UTC: the player's own, if it has the
    /// same now (then a change of the clocks is respected).
    same_zone: bool,
}

impl Known<'_> {
    fn local(&self, d: &Drawing, t: i64) -> Stamp {
        if self.same_zone { d.look.local(t) } else { stamp(t, self.w.offset) }
    }

    /// "15:30", with the day of the week if it is not today: "Mon 15:30".
    fn time_on(&self, d: &Drawing, t: i64) -> String {
        let (lang, s) = (d.look.lang, self.local(d, t));
        if s.date == self.local(d, d.look.now).date {
            return lang.time(&s);
        }
        format!("{} {}", lang.weekday_short(&s), lang.time(&s))
    }
}

fn known<'a>(d: &Drawing, place: &'a Place, data: &'a Data) -> Option<Known<'a>> {
    let Data::Weather { weather, radar, warnings } = data else { return None };
    let w = weather.value.as_deref()?;
    let current: &[Warning] = warnings.value.as_ref().map_or(&[], |w| w);
    Some(Known {
        place,
        w,
        radar: radar.as_ref().and_then(|r| r.value.as_ref()),
        warnings: current,
        same_zone: (d.look.offset)(d.look.now) == w.offset,
    })
}

/// The weather filling the screen.
pub(crate) fn full(d: &mut Drawing, r: Rect, item: &Item, data: &Data, view: usize, step: usize) {
    let (Item::Weather { place, days, hours, .. }, Data::Weather { weather, radar, .. }) = (item, data) else { return };
    let lang = d.look.lang;
    let has_radar = radar.is_some();
    let Some(k) = known(d, place, data) else {
        theme::card(d.c, r, false);
        nothing(d.c, r, &missing(weather, lang));
        return;
    };
    let view = if view >= 2 && !has_radar { view + 1 } else { view };
    match view {
        0 => {
            let mut r = r;
            if let Some(w) = k.warnings.first() {
                let (a, rest) = r.split_top(66.0, 20.0);
                warning_line(d, a, &k, w);
                r = rest;
            }
            let (left, right) = r.split_left(560.0, 24.0);
            match k.radar {
                Some(rd) => {
                    let (a, b) = left.split_top(478.0, 24.0);
                    theme::card(d.c, a, false);
                    now(d, a, &k, &age(weather, d.look, 3600));
                    radar_map(d, b, theme::RADIUS, place, rd, 170.0, 21.0);
                }
                None => {
                    theme::card(d.c, left, false);
                    now(d, left, &k, &age(weather, d.look, 3600));
                }
            }
            let (a, b) = right.split_top(right.h - 372.0 - 24.0, 24.0);
            theme::card(d.c, a, false);
            let head = if lang == Lang::De {
                format!("Die nächsten {hours} Stunden")
            } else {
                format!("The next {hours} hours")
            };
            d.c.text_mid(a.x + 30.0, a.y + 36.0, &head, &theme::semi(27.0));
            legend(d, a.right() - 30.0, a.y + 36.0);
            let g = Rect::new(a.x + 22.0, a.y + 62.0, a.w - 44.0, a.h - 76.0);
            graph(d, g, &k, d.look.now, d.look.now + *hours as i64 * 3600, false);
            theme::card(d.c, b, false);
            columns(d, b, &k, (*days as usize).min(10));
        }
        1 => {
            theme::card(d.c, r, false);
            whole(d, r, &k, *days as usize);
        }
        2 => {
            if let Some(rd) = k.radar {
                let rain = outlook(d, &k);
                radar_map(d, r, theme::RADIUS, place, rd, ZOOMS[step.min(ZOOMS.len() - 1)], 25.0);
                let r2 = Rect::new(r.right() - 474.0, r.y + 14.0, 460.0, 78.0);
                // The legend is part of the still picture below the map;
                // the map draws it on top itself.
                if let Some(m) = d.movies.last_mut() {
                    let v = m.view;
                    let at = Rect::new(r2.x - r.x, r2.y - r.y, r2.w, r2.h);
                    scale(&mut m.over, at, lang);
                    map::scale_bar(&mut m.over, &v, m.rect.w - 24.0, m.rect.h - 44.0);
                    if let Some(RainWords { long: t, .. }) = rain {
                        let s = theme::semi(28.0);
                        let w = s.width(&t) + 76.0;
                        let b = Rect::new(18.0, m.rect.h - 92.0, w, 54.0);
                        m.over.rrect(b, 27.0, Color::hex(0x0b1220).alpha(0.82));
                        icons::mark(&mut m.over, Mark::Drop, b.x + 30.0, b.cy(), 27.0, RAIN.mix(INK, 0.25));
                        m.over.text_mid(b.x + 52.0, b.cy(), &t, &s);
                    }
                }
            } else {
                theme::card(d.c, r, false);
                let t = radar.as_ref().map(|r| missing(r, lang)).unwrap_or_default();
                nothing(d.c, r, &t);
            }
        }
        _ => warnings(d, r, &k, step),
    }
}

/// The rain of the next hours in words.
struct RainWords {
    /// No rain in the next two hours.
    dry: bool,
    /// "Rain from 18:25 to 19:10, again from 19:50".
    long: String,
    /// "Rain 18:25 – 19:10".
    short: String,
}

impl RainWords {
    /// The long form, if [`line_of`] need not cut it.
    fn fitting(&self, s: &Style, room: f32) -> &str {
        if shrink(s, &self.long, room) >= SMALLEST { &self.long } else { &self.short }
    }
}

/// The rain of the next hours in words; not known: `None`.
fn outlook(d: &Drawing, k: &Known) -> Option<RainWords> {
    let o = k.radar?.outlook(&k.w.hours, k.place.lat, k.place.lon, d.look.now)?;
    let time = |t: i64| d.look.lang.time(&k.local(d, t));
    Some(rain_words(d.look.lang, o, &time, &|t| k.time_on(d, t)))
}

/// `time` writes a time of the next hours, `time_on` one that may be on
/// another day.
fn rain_words(lang: Lang, o: Outlook, time: &dyn Fn(i64) -> String, time_on: &dyn Fn(i64) -> String) -> RainWords {
    let Outlook::Rain { from, until, again } = o else {
        let t = lang.pick("No rain in the next two hours", "In den nächsten zwei Stunden trocken").to_owned();
        return RainWords { dry: true, short: t.clone(), long: t };
    };
    let end = match until {
        End::At(t) => time(t),
        End::About(t) => format!("{} {}", lang.pick("about", "etwa"), time_on(t)),
        End::After(t) => format!("{} {}", lang.pick("at least", "mindestens"), time(t)),
    };
    let (rain, to) = (lang.pick("Rain", "Regen"), lang.pick("to", "bis"));
    let (mut long, short) = match from {
        None => {
            let t = format!("{rain} {} {end}", lang.pick("until", "bis"));
            (t.clone(), t)
        }
        Some(f) => {
            let since = format!("{rain} {} {}", lang.pick("from", "ab"), time(f));
            match until {
                // So late that the radar says little of its length.
                End::After(t) if t - f < DRY => (since.clone(), since),
                End::After(_) => (format!("{rain} {} {} {to} {end}", lang.pick("from", "von"), time(f)), since),
                _ => (
                    format!("{rain} {} {} {to} {end}", lang.pick("from", "von"), time(f)),
                    format!("{rain} {} – {end}", time(f)),
                ),
            }
        }
    };
    match (again, until) {
        (Some(a), _) => long += &format!("{} {}", lang.pick(", again from", ", wieder ab"), time(a)),
        (None, End::At(_)) if from.is_none() => long += lang.pick(", then dry", ", dann trocken"),
        _ => {}
    }
    RainWords { dry: false, long, short }
}

/// The weather now, in a card of its own.
fn now(d: &mut Drawing, r: Rect, k: &Known, age: &str) {
    let lang = d.look.lang;
    let y = r.y + 40.0;
    icons::mark(d.c, Mark::Pin, r.x + 38.0, y, 30.0, SOFT);
    let s = theme::semi(31.0);
    let aw = if age.is_empty() {
        0.0
    } else {
        d.c.text_mid(r.right() - 26.0, y, age, &theme::regular(20.0).color(FAINT).right()) + 16.0
    };
    d.c.text_mid(r.x + 62.0, y, &s.fit(&k.place.name, r.w - 90.0 - aw), &s);
    let Some(n) = &k.w.now else { return };
    let mid = r.y + 160.0;
    icons::sky(d.c, Sky::from_wmo(n.code), n.day, r.x + 124.0, mid, 190.0);
    let t = theme::bold(124.0);
    d.c.text_mid(r.x + 238.0, mid - 14.0, &lang.degrees(n.temp), &t);
    if let Some(f) = n.feels {
        let t = format!("{} {}", lang.pick("Feels like", "Gefühlt"), lang.degrees(f));
        d.c.text_mid(r.x + 244.0, mid + 66.0, &t, &theme::medium(27.0).color(SOFT));
    }
    let s = theme::semi(34.0);
    d.c.text_mid(r.x + 32.0, r.y + 284.0, &s.fit(describe(n.code, lang), r.w - 60.0), &s);
    let mut y = r.y + 328.0;
    if let Some(o) = outlook(d, k) {
        icons::mark(d.c, Mark::Drop, r.x + 42.0, y, 24.0, RAIN);
        let s = theme::medium(26.0).color(SOFT);
        line_of(d.c, r.x + 64.0, y, o.fitting(&s, r.w - 88.0), &s, r.w - 88.0);
    }
    y += 52.0;
    // Two columns of details.
    let today = k.w.days.first();
    let time = |t: Option<i64>| t.map(|t| lang.time(&k.local(d, t)));
    let mut all: Vec<(Mark, String)> = Vec::new();
    if let Some(w) = n.wind {
        let mut t = format!("{} km/h", lang.number(w, 0));
        if let Some(g) = n.gusts.filter(|g| *g > w + 15.0) {
            t = format!("{} ({}) km/h", lang.number(w, 0), lang.number(g, 0));
        }
        all.push((Mark::Wind, t));
    }
    if let Some(h) = n.humidity {
        all.push((Mark::Drop, format!("{} %", lang.number(h, 0))));
    }
    let more = r.h > 600.0;
    let (rise, set) = (today.and_then(|t| t.sunrise), today.and_then(|t| t.sunset));
    if !more {
        all.extend(time(rise).map(|t| (Mark::Sunrise, t)));
        all.extend(time(set).map(|t| (Mark::Sunset, t)));
    } else {
        if let Some(u) = today.and_then(|t| t.uv) {
            all.push((Mark::Sun, format!("UV {}", lang.number(u, 0))));
        }
        if let Some(p) = n.pressure {
            all.push((Mark::Radar, format!("{} hPa", lang.number(p, 0))));
        }
    }
    let gap = if more { 66.0 } else { 54.0 };
    for (i, (m, t)) in all.iter().enumerate() {
        let (x, y) = (r.x + if i % 2 == 0 { 42.0 } else { 312.0 }, y + (i / 2) as f32 * gap);
        icons::mark(d.c, *m, x, y, 30.0, SOFT);
        let w = d.c.text_mid(x + 28.0, y, t, &theme::medium(27.0));
        if *m == Mark::Wind
            && let Some(f) = n.wind_from
        {
            icons::wind_arrow(d.c, x + 28.0 + w + 20.0, y, 24.0, f, SOFT);
        }
    }
    if let (true, Some(rise), Some(set)) = (more, rise, set) {
        sun_path(d, Rect::new(r.x + 44.0, r.bottom() - 300.0, r.w - 88.0, 264.0), k, rise, set);
    }
}

/// The sun's way from rising to setting, and where it is now.
fn sun_path(d: &mut Drawing, r: Rect, k: &Known, rise: i64, set: i64) {
    let lang = d.look.lang;
    let base = r.bottom() - 62.0;
    let (x0, x1, tall) = (r.x + 40.0, r.right() - 40.0, base - r.y - 34.0);
    // From before the rising until after the setting, along a cosine.
    let at = |f: f32| {
        let a = (f - 0.5) * std::f32::consts::PI;
        (x0 + (x1 - x0) * f, base - tall * a.cos())
    };
    let f = (d.look.now - rise) as f32 / (set - rise).max(1) as f32;
    let points: Vec<(f32, f32)> = (0..=48).map(|i| at(i as f32 / 48.0)).collect();
    if let Some(p) = crate::canvas::polyline(&points, false) {
        d.c.stroke_dashed(&p, 3.0, LINE.mix(SOFT, 0.45), 4.0, 10.0);
    }
    d.c.line((r.x, base), (r.right(), base), 1.6, LINE.mix(SOFT, 0.35));
    if (0.0..=1.0).contains(&f) {
        let n = (f * 48.0).ceil() as usize;
        let mut done: Vec<(f32, f32)> = points[..n.min(48)].to_vec();
        done.push(at(f));
        if let Some(p) = crate::canvas::polyline(&done, false) {
            d.c.stroke(&p, 4.0, SUN);
        }
        let (x, y) = at(f);
        d.c.circle(x, y, 21.0, theme::CARD);
        icons::mark(d.c, Mark::Sun, x, y, 38.0, SUN);
    }
    let s = theme::semi(26.0).center();
    let y = base + 38.0;
    for (x, m, t) in [(x0, Mark::Sunrise, rise), (x1, Mark::Sunset, set)] {
        let t = lang.time(&k.local(d, t));
        let w = s.width(&t) + 34.0;
        icons::mark(d.c, m, x - w / 2.0 + 12.0, y, 27.0, SOFT);
        d.c.text_mid(x + 17.0, y, &t, &s);
    }
    let long = (set - rise) / 60;
    let t = format!("{} h {:02} min", long / 60, long % 60);
    d.c.text_mid(r.cx(), base - 26.0, &t, &theme::medium(24.0).color(SOFT).center());
}

/// What the graph's line and bars are.
fn legend(d: &mut Drawing, right: f32, y: f32) {
    let lang = d.look.lang;
    let s = theme::medium(21.0).color(SOFT).right();
    let mut x = right;
    x -= d.c.text_mid(x, y, lang.pick("Rain, snow", "Regen, Schnee"), &s) + 12.0;
    d.c.rrect(Rect::new(x - 14.0, y - 9.0, 14.0, 18.0), 3.0, RAIN);
    x -= 14.0 + 28.0;
    x -= d.c.text_mid(x, y, lang.pick("Temperature", "Temperatur"), &s) + 12.0;
    if let Some(p) = crate::canvas::polyline(&[(x - 34.0, y), (x, y)], false) {
        let c = [(0.0, theme::temperature(2.0)), (0.5, theme::temperature(14.0)), (1.0, theme::temperature(27.0))];
        d.c.stroke_gradient(&p, 5.0, (x - 34.0, y), (x, y), &c);
    }
}

/// Temperature as a line and rain as bars over the time from `from` to
/// `to`. `days`: several days without the hours' symbols (they stand above
/// each day elsewhere).
fn graph(d: &mut Drawing, r: Rect, k: &Known, from: i64, to: i64, days: bool) {
    let lang = d.look.lang;
    let from = from - from.rem_euclid(3600);
    let hours: Vec<_> = k.w.hours.iter().filter(|h| h.t >= from && h.t <= to).collect();
    if hours.len() < 3 {
        return;
    }
    let small = r.h < 300.0;
    let left = 62.0;
    let (top, bottom) = if days {
        (14.0, 14.0)
    } else if small {
        (62.0, 34.0)
    } else {
        (74.0, 70.0)
    };
    let p = Rect::new(r.x + left, r.y + top, r.w - left - 14.0, r.h - top - bottom);
    let end = hours[hours.len() - 1].t;
    let x = |t: i64| p.x + p.w * (t - from) as f32 / (end - from) as f32;
    // Nights are darker.
    let mut t = from;
    while t < end {
        let night = hours.iter().find(|h| h.t >= t).is_some_and(|h| !h.day);
        let mut e = t + 3600;
        while e < end && hours.iter().find(|h| h.t >= e).is_some_and(|h| !h.day) == night {
            e += 3600;
        }
        if night {
            d.c.rect(Rect::new(x(t), p.y, x(e.min(end)) - x(t), p.h), Color::hex(0x060a13).alpha(0.38));
        }
        t = e;
    }
    // The temperatures take the upper two thirds, the rain grows from
    // below: the two rarely meet, and the bars carry their own amounts.
    let (lo, hi) = hours.iter().fold((f32::MAX, f32::MIN), |m, h| (m.0.min(h.temp), m.1.max(h.temp)));
    let mid = (lo + hi) / 2.0;
    let span = (hi - lo).max(6.0) / 2.0 + 0.6;
    let (lo_t, hi_t) = (mid - span, mid + span);
    let head = if small { 28.0 } else { 36.0 };
    let foot = p.h * 0.34;
    let y = |t: f32| p.bottom() - foot - (p.h - foot - head) * (t - lo_t) / (hi_t - lo_t);
    let degree = (p.h - foot - head) / (hi_t - lo_t);
    let step =
        [2.0f32, 5.0, 10.0, 20.0].into_iter().find(|s| s * degree >= if small { 27.0 } else { 34.0 }).unwrap_or(20.0);
    let mut g = (lo_t / step).ceil() * step;
    let label = theme::medium(if small { 20.0 } else { 22.0 }).color(FAINT).right().tabular();
    while g <= hi_t {
        let strong = g == 0.0;
        d.c.line(
            (p.x, y(g)),
            (p.right(), y(g)),
            if strong { 2.0 } else { 1.2 },
            if strong { theme::SNOW.alpha(0.5) } else { LINE },
        );
        d.c.text_mid(p.x - 12.0, y(g), &lang.degrees(g), &label);
        g += step;
    }
    d.c.line((p.x, p.bottom()), (p.right(), p.bottom()), 1.6, LINE.mix(SOFT, 0.35));
    // Midnights.
    let mut midnights: Vec<(f32, Stamp)> = Vec::new();
    for h in &hours {
        let s = k.local(d, h.t);
        if s.hour == 0 && h.t > from {
            midnights.push((x(h.t), s));
        }
    }
    for (mx, _) in &midnights {
        d.c.line((*mx, p.y), (*mx, p.bottom()), 1.6, LINE.mix(SOFT, 0.35));
    }
    // Rain: bars of an hour, or of three on many days.
    let group = if hours.len() > 84 { 3 } else { 1 };
    let bars: Vec<(i64, f32, f32)> = hours[1..]
        .chunks(group)
        .map(|c| (c[0].t - 3600, c.iter().map(|h| h.rain).sum(), c.iter().map(|h| h.snow).sum()))
        .collect();
    let most = bars.iter().map(|b| b.1).fold(0.0, f32::max);
    let full = most.max(if group > 1 { 4.0 } else { 2.0 });
    // Small amounts stay visible: the root of the amount. The highest bar
    // ends below the lowest temperature.
    let tall = |mm: f32| (mm / full).sqrt() * (foot - 6.0);
    let w = p.w * (group as f32 * 3600.0) / (end - from) as f32;
    let mut peaks: Vec<(usize, f32)> = Vec::new();
    for (i, (t, mm, snow)) in bars.iter().enumerate() {
        if *mm < 0.05 {
            continue;
        }
        let h = tall(*mm).max(4.0);
        let bw = (w - 2.5).clamp(2.0, 26.0);
        let b = Rect::new(x(*t) + (w - bw) / 2.0, p.bottom() - h, bw, h);
        let c = if *snow > 0.05 { theme::SNOW } else { RAIN };
        if let Some(q) = round_rect(b, 4.0, 0.0) {
            d.c.fill_gradient(&q, (0.0, b.y), (0.0, b.bottom()), &[(0.0, c), (1.0, c.alpha(0.62))]);
        }
        let around = |j: usize| bars.get(j).map_or(0.0, |b| b.1);
        if *mm >= 0.3 && *mm >= around(i.wrapping_sub(1)) && *mm > around(i + 1) {
            peaks.push((i, *mm));
        }
    }
    // The line, in the colours of its temperatures.
    let points: Vec<(f32, f32)> = hours.iter().map(|h| (x(h.t), y(h.temp))).collect();
    let colors: Vec<(f32, Color)> = (0..=10)
        .map(|i| {
            let f = i as f32 / 10.0;
            (f, theme::temperature(hi_t + (lo_t - hi_t) * f))
        })
        .collect();
    let (gy0, gy1) = (y(hi_t), y(lo_t));
    let mut area = PathBuilder::new();
    curve(&points, &mut area, false);
    area.line_to(points[points.len() - 1].0, p.bottom());
    area.line_to(points[0].0, p.bottom());
    area.close();
    if let Some(a) = area.finish() {
        let c = theme::temperature(mid);
        d.c.fill_gradient(
            &a,
            (0.0, gy0),
            (0.0, p.bottom()),
            &[(0.0, c.alpha(0.20)), (0.75, c.alpha(0.03)), (1.0, c.alpha(0.0))],
        );
    }
    let mut line = PathBuilder::new();
    curve(&points, &mut line, false);
    if let Some(l) = line.finish() {
        d.c.stroke(&l, if small { 9.0 } else { 11.0 }, theme::CARD.alpha(0.55));
        d.c.stroke_gradient(&l, if small { 4.5 } else { 5.5 }, (0.0, gy0), (0.0, gy1), &colors);
    }
    let mut taken = Taken::default();
    extremes(d, k, &hours, &points, small, &mut taken);
    // The largest amounts, where there is room beside the line and the
    // temperatures.
    peaks.sort_by(|a, b| b.1.total_cmp(&a.1));
    let s = theme::semi(if small { 18.0 } else { 20.0 }).center();
    let mut named = 0;
    for (i, mm) in peaks {
        let t = lang.number(mm, if mm < 9.95 { 1 } else { 0 }) + " mm";
        let (cx, cy) = (x(bars[i].0) + w / 2.0, p.bottom() - tall(mm) - 14.0);
        let half = s.width(&t) / 2.0;
        let clear = |q: &(f32, f32)| points.iter().all(|l| (l.0 - q.0).abs() > half || (l.1 - q.1).abs() > 17.0);
        let spots = [(cx, cy), (cx + half + 14.0, cy + 8.0), (cx - half - 14.0, cy + 8.0)];
        for q in spots {
            let b = Rect::new(q.0 - half - 5.0, q.1 - 12.0, half * 2.0 + 10.0, 24.0);
            if named < 6 && b.x > p.x && b.right() < p.right() && clear(&q) && taken.take(b) {
                d.c.text_halo(q.0, q.1 + s.size * 0.36, &t, &s, theme::CARD.alpha(0.7), 2.5);
                named += 1;
                break;
            }
        }
    }
    if days {
        return;
    }
    // Symbols above, hours below; as many as fit.
    let every =
        [1, 2, 3, 6, 12].into_iter().find(|e| p.w / ((end - from) as f32 / 3600.0) * *e as f32 >= 62.0).unwrap_or(12);
    let icon = if small { 40.0 } else { 50.0 };
    let hs = theme::medium(if small { 19.0 } else { 22.0 }).color(SOFT).center().tabular();
    for h in &hours {
        let s = k.local(d, h.t);
        if s.hour as i64 % every != 0 {
            continue;
        }
        let hx = x(h.t);
        if hx - 24.0 < p.x - 10.0 || hx + 24.0 > p.right() + 14.0 {
            continue;
        }
        icons::sky(d.c, Sky::from_wmo(h.code), h.day, hx, r.y + if small { 34.0 } else { 46.0 }, icon);
        if s.hour == 0 {
            // The new day by its name.
            d.c.text_mid(hx, p.bottom() + 20.0, lang.weekday_short(&s), &hs.color(INK));
        } else {
            d.c.text_mid(hx, p.bottom() + 20.0, &s.hour.to_string(), &hs);
        }
        if !small && let Some(c) = h.chance.filter(|c| *c >= 15.0) {
            let t = format!("{} %", (c / 5.0).round() as i32 * 5);
            d.c.text_mid(hx, p.bottom() + 48.0, &t, &theme::medium(20.0).color(RAIN.mix(INK, 0.45)).center());
        }
    }
}

/// The highest and the lowest temperature of each day, on the line.
fn extremes(d: &mut Drawing, k: &Known, hours: &[&Hour], points: &[(f32, f32)], small: bool, taken: &mut Taken) {
    let mut marks: Vec<(usize, bool)> = Vec::new();
    let mut i = 0;
    while i < hours.len() {
        let day = k.local(d, hours[i].t).date;
        let e = (i..hours.len()).find(|j| k.local(d, hours[*j].t).date != day).unwrap_or(hours.len());
        if e - i >= 7 {
            let by =
                |f: fn(&f32, &f32) -> std::cmp::Ordering| (i..e).max_by(|a, b| f(&hours[*a].temp, &hours[*b].temp));
            marks.extend(by(f32::total_cmp).map(|m| (m, true)));
            marks.extend(by(|a, b| b.total_cmp(a)).map(|m| (m, false)));
        }
        i = e;
    }
    let mut used: Vec<(f32, f32)> = Vec::new();
    for (m, high) in marks {
        let (mx, my) = points[m];
        // Not at the edge of a day, where the next one goes on.
        let edge = m == 0 || m + 1 == hours.len();
        let turns = !edge
            && if high {
                hours[m - 1].temp <= hours[m].temp && hours[m + 1].temp <= hours[m].temp
            } else {
                hours[m - 1].temp >= hours[m].temp && hours[m + 1].temp >= hours[m].temp
            };
        if !turns || used.iter().any(|u| (u.0 - mx).abs() < 46.0) {
            continue;
        }
        used.push((mx, my));
        d.c.circle(mx, my, 7.5, theme::CARD);
        d.c.circle(mx, my, 5.0, theme::temperature(hours[m].temp));
        let s = theme::bold(if small { 23.0 } else { 27.0 }).center();
        let ty = my + if high { -24.0 } else { 27.0 };
        let t = d.look.lang.degrees(hours[m].temp);
        let w = s.width(&t);
        taken.force(Rect::new(mx - w / 2.0, ty - 14.0, w, 28.0));
        d.c.text_halo(mx, ty + s.size * 0.36, &t, &s, theme::CARD.alpha(0.8), 3.0);
    }
}

/// How warm it gets each day: a column per day.
fn columns(d: &mut Drawing, r: Rect, k: &Known, n: usize) {
    let lang = d.look.lang;
    let today = k.local(d, d.look.now).date;
    let days: Vec<_> = k.w.days.iter().filter(|q| k.local(d, q.t + 43_200).date >= today).take(n).collect();
    if days.is_empty() {
        return;
    }
    let (lo, hi) = days.iter().fold((f32::MAX, f32::MIN), |m, q| (m.0.min(q.min), m.1.max(q.max)));
    let cols = r.inset(14.0).columns(days.len(), 0.0);
    let narrow = cols[0].w < 150.0;
    // The middle of the picture: from below the symbol to above the rain.
    let (top, bottom) = (r.y + 168.0, r.bottom() - 122.0);
    let y = |t: f32| bottom - (bottom - top) * (t - lo) / (hi - lo).max(1.0);
    for (i, (q, c)) in days.iter().zip(&cols).enumerate() {
        let s = k.local(d, q.t + 43_200);
        if i > 0 {
            d.c.line((c.x, r.y + 28.0), (c.x, r.bottom() - 28.0), 1.4, LINE);
        }
        let name = if narrow { lang.weekday_short(&s) } else { lang.day(&s, today) };
        let name = if narrow && s.date == today { lang.pick("Today", "Heute") } else { name };
        let ns = theme::semi(25.0).center().color(if s.date == today { INK } else { SOFT });
        d.c.text_mid(c.cx(), r.y + 38.0, &ns.fit(name, c.w - 8.0), &ns);
        icons::sky(d.c, Sky::from_wmo(q.code), true, c.cx(), r.y + 95.0, 82.0);
        range(d.c, c.cx(), y(q.max), y(q.min), q.max, q.min);
        let t = theme::bold(28.0).center();
        d.c.text_mid(c.cx(), y(q.max) - 22.0, &lang.degrees(q.max), &t);
        d.c.text_mid(
            c.cx(),
            y(q.min).max(y(q.max) + 14.0) + 21.0,
            &lang.degrees(q.min),
            &theme::semi(25.0).center().color(SOFT),
        );
        below(d, c, r.bottom() - 50.0, q, narrow);
    }
}

/// The bar from the lowest to the highest temperature.
fn range(c: &mut Canvas, x: f32, top: f32, bottom: f32, max: f32, min: f32) {
    let b = Rect::new(x - 7.0, top, 14.0, (bottom - top).max(14.0));
    if let Some(p) = round_rect(b, 7.0, 7.0) {
        let mid = (max + min) / 2.0;
        let c3 = [(0.0, theme::temperature(max)), (0.5, theme::temperature(mid)), (1.0, theme::temperature(min))];
        c.fill_gradient(&p, (0.0, b.y), (0.0, b.bottom()), &c3);
    }
}

/// A day's rain or snow in words, its mark (none: a snowflake) and colour.
fn amount(q: &crate::weather::Day, lang: Lang) -> (String, Option<Mark>, Color) {
    if q.snow >= 0.5 {
        (format!("{} cm", lang.number(q.snow, if q.snow < 9.95 { 1 } else { 0 })), None, theme::SNOW)
    } else if q.rain >= 0.1 {
        (lang.millimetres(q.rain), Some(Mark::Drop), RAIN)
    } else {
        ("–".to_owned(), Some(Mark::Drop), FAINT.alpha(0.6))
    }
}

/// The mark of [`amount`].
fn drop(c: &mut Canvas, mark: Option<Mark>, x: f32, y: f32, color: Color) {
    match mark {
        Some(m) => icons::mark(c, m, x, y, 19.0, color),
        None => icons::flake(c, x, y, 9.0, color),
    }
}

/// Rain and sunshine of a day, in two lines.
fn below(d: &mut Drawing, c: &Rect, y: f32, q: &crate::weather::Day, narrow: bool) {
    let lang = d.look.lang;
    let s = theme::medium(if narrow { 19.0 } else { 21.0 });
    let mut line = |y: f32, mark: Option<Mark>, color: Color, t: &str, ink: Color| {
        let w = s.width(t);
        let x = c.cx() - (w + 24.0) / 2.0;
        drop(d.c, mark, x + 9.0, y, color);
        d.c.text_mid(x + 24.0, y, t, &s.color(ink));
    };
    let (t, mark, color) = amount(q, lang);
    line(y - 14.0, mark, color, &t, if color == RAIN || mark.is_none() { INK } else { FAINT });
    if let Some(h) = q.sunshine {
        let bright = h >= 0.5;
        let t = format!("{} h", lang.number(h, 0));
        line(
            y + 18.0,
            Some(Mark::Sun),
            if bright { SUN } else { FAINT.alpha(0.6) },
            &t,
            if bright { INK } else { FAINT },
        );
    }
}

/// All days side by side, over one graph.
fn whole(d: &mut Drawing, r: Rect, k: &Known, n: usize) {
    let lang = d.look.lang;
    let today = k.local(d, d.look.now).date;
    let days: Vec<_> = k.w.days.iter().filter(|q| k.local(d, q.t + 43_200).date >= today).take(n.max(2)).collect();
    let (Some(first), Some(last)) = (days.first(), days.last()) else { return };
    let (from, to) = (first.t, last.t + 86_400);
    let g = Rect::new(r.x + 16.0, r.y + 236.0, r.w - 32.0, r.h - 236.0 - 180.0);
    // The columns stand over their part of the graph.
    let plot = (g.x + 62.0, g.w - 62.0 - 14.0);
    let end = k.w.hours.iter().map(|h| h.t).filter(|t| *t <= to).max().unwrap_or(to);
    let x = |t: i64| plot.0 + plot.1 * (t - from) as f32 / (end - from).max(1) as f32;
    let narrow = plot.1 / (days.len() as f32) < 165.0;
    for (i, q) in days.iter().enumerate() {
        let c = Rect::new(x(q.t), r.y, x((q.t + 86_400).min(end)) - x(q.t), r.h);
        let s = k.local(d, q.t + 43_200);
        if i > 0 {
            d.c.line((c.x, r.y + 28.0), (c.x, r.bottom() - 28.0), 1.4, LINE);
        }
        if s.weekday >= 5 {
            // The weekend stands out a little.
            d.c.rect(Rect::new(c.x, r.y + 14.0, c.w, r.h - 28.0), RAISED.alpha(0.32));
        }
        let name = if narrow && s.date != today { lang.weekday_short(&s) } else { lang.day(&s, today) };
        let ns = theme::semi(27.0).center();
        d.c.text_mid(c.cx(), r.y + 40.0, &ns.fit(name, c.w - 8.0), &ns);
        d.c.text_mid(c.cx(), r.y + 72.0, &lang.date_short(&s), &theme::regular(21.0).center().color(FAINT));
        icons::sky(d.c, Sky::from_wmo(q.code), true, c.cx(), r.y + 134.0, if narrow { 80.0 } else { 96.0 });
        let (a, b) = (lang.degrees(q.max), lang.degrees(q.min));
        let (sa, sb) = (theme::bold(30.0), theme::semi(26.0).color(SOFT));
        let w = sa.width(&a) + 12.0 + sb.width(&b);
        d.c.text_mid(c.cx() - w / 2.0, r.y + 210.0, &a, &sa);
        d.c.text_mid(c.cx() + w / 2.0, r.y + 211.0, &b, &sb.right());
        below(d, &c, r.bottom() - 124.0, q, narrow);
        if let Some(w) = q.gusts.or(q.wind) {
            let s = theme::medium(if narrow { 18.0 } else { 20.0 }).color(SOFT);
            let t = if narrow { lang.number(w, 0) } else { format!("{} km/h", lang.number(w, 0)) };
            let tw = s.width(&t) + 26.0;
            if let Some(f) = q.wind_from {
                icons::wind_arrow(d.c, c.cx() - tw / 2.0 + 9.0, r.bottom() - 72.0, 21.0, f, SOFT);
            }
            d.c.text_mid(c.cx() - tw / 2.0 + 26.0, r.bottom() - 72.0, &t, &s);
        }
        if let Some(c2) = q.chance.filter(|c| *c >= 10.0) {
            let t = format!("{} %", (c2 / 5.0).round() as i32 * 5);
            d.c.text_mid(c.cx(), r.bottom() - 168.0, &t, &theme::medium(20.0).center().color(RAIN.mix(INK, 0.45)));
        }
    }
    graph(d, g, k, from, end, true);
}

/// What the radar's colours mean.
fn scale(c: &mut Canvas, r: Rect, lang: Lang) {
    c.rrect(r, 16.0, Color::hex(0x0b1220).alpha(0.82));
    let b = Rect::new(r.x + 20.0, r.y + 18.0, r.w - 100.0, 14.0);
    let (lo, hi) = (0.1f32, 60.0f32);
    let at = |v: f32| (v / lo).ln() / (hi / lo).ln();
    let stops: Vec<(f32, Color)> = (0..=20)
        .map(|i| {
            let f = i as f32 / 20.0;
            let q = theme::radar(lo * (hi / lo).powf(f));
            (f, map_ground().mix(Color { a: 255, ..q }, q.a as f32 / 255.0))
        })
        .collect();
    if let Some(p) = round_rect(b, 7.0, 7.0) {
        c.fill_gradient(&p, (b.x, 0.0), (b.right(), 0.0), &stops);
    }
    let s = theme::medium(20.0).color(SOFT).center();
    for (v, t) in [(0.5, lang.pick("0.5", "0,5")), (2.5, lang.pick("2.5", "2,5")), (10.0, "10"), (30.0, "30")] {
        c.text_mid(b.x + b.w * at(v), r.y + 54.0, t, &s);
    }
    c.text_mid(b.x, r.y + 54.0, lang.pick("light", "leicht"), &theme::medium(20.0).color(SOFT));
    c.text_mid(r.right() - 16.0, r.y + 25.0, "mm/h", &theme::medium(20.0).color(SOFT).right());
}

fn map_ground() -> Color {
    Color::hex(0x212c40)
}

/// The colours of the warnings' levels, as the weather service uses them.
fn level(l: u8) -> Color {
    match l {
        1 => Color::hex(0xf7d23e),
        2 => Color::hex(0xf5902a),
        3 => Color::hex(0xe5484d),
        _ => Color::hex(0xb8399f),
    }
}

/// From when until when a warning holds.
fn span(d: &Drawing, k: &Known, w: &Warning) -> String {
    let lang = d.look.lang;
    let at = |t: i64| k.time_on(d, t);
    match (w.from > d.look.now, w.until) {
        (true, Some(u)) => format!("{} – {}", at(w.from), at(u)),
        (true, None) => format!("{} {}", lang.pick("from", "ab"), at(w.from)),
        (false, Some(u)) => format!("{} {}", lang.pick("until", "bis"), at(u)),
        (false, None) => String::new(),
    }
}

/// The gravest warning in one line.
fn warning_line(d: &mut Drawing, r: Rect, k: &Known, w: &Warning) {
    let lang = d.look.lang;
    let c = level(w.level);
    d.c.rrect(r, 18.0, c);
    let ink = theme::ink_on(c);
    icons::mark(d.c, Mark::Warning, r.x + 38.0, r.cy() - 1.0, 34.0, ink);
    let more = k.warnings.len() - 1;
    let s = theme::semi(27.0).color(ink);
    let mut right = r.right() - 26.0;
    if more > 0 {
        let t = if lang == Lang::De { format!("+{more} weitere") } else { format!("+{more} more") };
        right -= d.c.text_mid(right, r.cy(), &t, &theme::medium(23.0).color(ink).right()) + 24.0;
    }
    let when = span(d, k, w);
    let t = format!("{}: {}", lang.pick("Weather warning", "Wetterwarnung"), w.event[lang as usize]);
    let ws = theme::medium(25.0).color(ink);
    let t = s.fit(&t, right - r.x - 70.0 - ws.width(&when) - 20.0);
    let tw = d.c.text_mid(r.x + 66.0, r.cy(), &t, &s);
    d.c.text_mid(r.x + 66.0 + tw + 20.0, r.cy(), &when, &ws);
}

/// The warnings in full, each in a card as high as its text.
fn warnings(d: &mut Drawing, r: Rect, k: &Known, step: usize) {
    let lang = d.look.lang as usize;
    let part: Vec<&Warning> = k.warnings.iter().skip(step * WARNINGS).take(WARNINGS).collect();
    let (gap, lead) = (24.0, 38.0);
    let t = theme::regular(27.0);
    // Lines there is room for, shared by the warnings.
    let n = part.len().max(1) as f32;
    let most = (((r.h - gap * (n - 1.0)) / n - 116.0) / lead).floor().max(2.0) as usize;
    let mut y = r.y;
    for w in part {
        let wrap = |t: &Style, text: &str, lines: usize| t.wrap(&text.replace('\n', " "), r.w - 150.0, lines);
        let advice = wrap(&t, &w.advice[lang], (most / 3).max(1));
        let advice: Vec<String> = advice.into_iter().filter(|l| !l.is_empty()).collect();
        let text = wrap(&t, &w.text[lang], most - advice.len());
        let h = 116.0 + lead * (text.len() + advice.len()) as f32 + if advice.is_empty() { 0.0 } else { 8.0 };
        let b = Rect::new(r.x, y, r.w, h);
        theme::card(d.c, b, false);
        let c = level(w.level);
        d.c.rrect(Rect::new(b.x + 18.0, b.y + 24.0, 10.0, b.h - 48.0), 5.0, c);
        icons::mark(d.c, Mark::Warning, b.x + 66.0, b.y + 50.0, 44.0, c);
        let s = theme::semi(34.0);
        let tw = d.c.text_mid(b.x + 104.0, b.y + 50.0, &s.fit(&w.event[lang], b.w * 0.6), &s);
        d.c.text_mid(b.x + 104.0 + tw + 24.0, b.y + 51.0, &span(d, k, w), &theme::medium(27.0).color(SOFT));
        let end = d.c.lines(b.x + 104.0, b.y + 112.0, &text, &t, lead);
        d.c.lines(b.x + 104.0, end + 8.0, &advice, &t.color(SOFT), lead);
        y += h + gap;
    }
}

/// The weather as one of several items.
pub(crate) fn tile(d: &mut Drawing, r: Rect, item: &Item, data: &Data) {
    let (Item::Weather { place, days, .. }, Data::Weather { weather, .. }) = (item, data) else { return };
    let lang = d.look.lang;
    let Some(k) = known(d, place, data) else {
        title(d.c, r, Mark::Cloud, &place.name, "");
        nothing(d.c, r, &missing(weather, lang));
        return;
    };
    let tall = r.h > 600.0;
    // A small radar map in the corner, if there is room.
    let map =
        (tall && k.radar.is_some()).then(|| Rect::new(r.right() - r.w * 0.29 - 16.0, r.y + 16.0, r.w * 0.29, 218.0));
    let edge = map.map_or(r.right(), |m| m.x);
    title(d.c, Rect::new(r.x, r.y, edge - r.x, r.h), Mark::Cloud, &place.name, &age(weather, d.look, 3600));
    if let (Some(m), Some(rd)) = (map, k.radar) {
        radar_map(d, m, 14.0, place, rd, 150.0, 18.0);
    }
    // Now: symbol, temperature, and what it is in words.
    let (iy, isize) = if tall { (r.y + 156.0, 156.0) } else { (r.y + 134.0, 128.0) };
    let mut x = r.x + 28.0;
    if let Some(n) = &k.w.now {
        icons::sky(d.c, Sky::from_wmo(n.code), n.day, x + isize / 2.0, iy, isize);
        x += isize + 14.0;
        let ts = theme::bold(if tall { 96.0 } else { 82.0 });
        let w = d.c.text_mid(x, iy, &lang.degrees(n.temp), &ts);
        x += w + 22.0;
        let room = edge - x - 16.0;
        let s = theme::semi(if tall { 30.0 } else { 26.0 });
        let s2 = theme::medium(if tall { 25.0 } else { 22.0 }).color(SOFT);
        let mut lines: Vec<(String, bool)> = vec![(describe(n.code, lang).to_owned(), true)];
        if let Some(w) = k.warnings.first() {
            lines.push((format!("! {}", w.event[lang as usize]), false));
        }
        if let Some(o) = outlook(d, &k).filter(|o| !o.dry) {
            lines.push((o.fitting(&s2, room).to_owned(), false));
        } else if let Some(f) = n.feels {
            lines.push((format!("{} {}", lang.pick("Feels like", "Gefühlt"), lang.degrees(f)), false));
        }
        if let (true, Some(w)) = (tall && lines.len() < 3, n.wind) {
            lines.push((format!("{} {} km/h", lang.pick("Wind", "Wind"), lang.number(w, 0)), false));
        }
        let lead = if tall { 40.0 } else { 35.0 };
        let y0 = iy - (lines.len() as f32 - 1.0) * lead / 2.0;
        for (i, (t, strong)) in lines.iter().enumerate() {
            let y = y0 + i as f32 * lead;
            if let Some(t) = t.strip_prefix("! ") {
                let c = level(k.warnings[0].level);
                icons::mark(d.c, Mark::Warning, x + 12.0, y, 25.0, c);
                line_of(d.c, x + 32.0, y, t, &s2.color(INK), room - 32.0);
            } else {
                line_of(d.c, x, y, t, if *strong { &s } else { &s2 }, room);
            }
        }
    }
    if tall {
        let g = Rect::new(r.x + 10.0, r.y + 244.0, r.w - 24.0, 258.0);
        graph(d, g, &k, d.look.now, d.look.now + 30 * 3600, false);
        rows(d, Rect::new(r.x + 28.0, r.y + 520.0, r.w - 56.0, r.h - 536.0), &k, (*days as usize).min(6));
    } else {
        // The next days in a row.
        let today = k.local(d, d.look.now).date;
        let n = if r.w > 860.0 { 6 } else { 5 };
        let days: Vec<_> =
            k.w.days.iter().filter(|q| k.local(d, q.t + 43_200).date >= today).take(n.min(*days as usize)).collect();
        let b = Rect::new(r.x + 14.0, r.y + 216.0, r.w - 28.0, r.h - 226.0);
        d.c.line((b.x + 14.0, b.y), (b.right() - 14.0, b.y), 1.4, LINE);
        for (q, c) in days.iter().zip(b.columns(days.len(), 0.0)) {
            let s = k.local(d, q.t + 43_200);
            let name = if s.date == today { lang.pick("Today", "Heute") } else { lang.weekday_short(&s) };
            d.c.text_mid(c.cx(), c.y + 30.0, name, &theme::semi(23.0).center().color(SOFT));
            icons::sky(d.c, Sky::from_wmo(q.code), true, c.cx(), c.y + 82.0, 74.0);
            let (a, b2) = (lang.degrees(q.max), lang.degrees(q.min));
            let (sa, sb) = (theme::bold(26.0), theme::semi(22.0).color(SOFT));
            let w = sa.width(&a) + 9.0 + sb.width(&b2);
            d.c.text_mid(c.cx() - w / 2.0, c.y + 140.0, &a, &sa);
            d.c.text_mid(c.cx() + w / 2.0, c.y + 141.0, &b2, &sb.right());
            let (t, mark, color) = amount(q, lang);
            let ts = theme::medium(20.0).color(if q.rain >= 0.1 { INK } else { FAINT });
            let w = ts.width(&t) + 22.0;
            drop(d.c, mark, c.cx() - w / 2.0 + 8.0, c.y + 176.0, color);
            d.c.text_mid(c.cx() - w / 2.0 + 22.0, c.y + 176.0, &t, &ts);
        }
    }
}

/// How much smaller [`line_of`] may write a text.
const SMALLEST: f32 = 0.76;

/// How much smaller a text has to be for `room`, with a little to spare, as
/// widths are not quite in step with the size.
fn shrink(s: &Style, t: &str, room: f32) -> f32 {
    0.98 * room / s.width(t)
}

/// A line of text, a little smaller if it is too long, cut if that is not
/// enough.
fn line_of(c: &mut Canvas, x: f32, y: f32, t: &str, s: &Style, room: f32) {
    let s = s.size(s.size * shrink(s, t, room).clamp(SMALLEST, 1.0));
    c.text_mid(x, y, &s.fit(t, room), &s);
}

/// The next days as rows, with bars on one common scale.
fn rows(d: &mut Drawing, r: Rect, k: &Known, n: usize) {
    let lang = d.look.lang;
    let today = k.local(d, d.look.now).date;
    let days: Vec<_> = k.w.days.iter().filter(|q| k.local(d, q.t + 43_200).date >= today).take(n).collect();
    if days.is_empty() {
        return;
    }
    let (lo, hi) = days.iter().fold((f32::MAX, f32::MIN), |m, q| (m.0.min(q.min), m.1.max(q.max)));
    let h = r.h / days.len() as f32;
    let bar = (r.x + r.w * 0.52, r.x + r.w - 74.0);
    let at = |t: f32| bar.0 + (bar.1 - bar.0) * (t - lo) / (hi - lo).max(1.0);
    for (i, q) in days.iter().enumerate() {
        let y = r.y + (i as f32 + 0.5) * h;
        if i > 0 {
            d.c.line((r.x, y - h / 2.0), (r.right(), y - h / 2.0), 1.2, LINE);
        }
        let s = k.local(d, q.t + 43_200);
        let name = if s.date == today { lang.pick("Today", "Heute") } else { lang.weekday(&s) };
        let ns = theme::semi(26.0);
        d.c.text_mid(r.x, y, &ns.fit(name, r.w * 0.21), &ns);
        icons::sky(d.c, Sky::from_wmo(q.code), true, r.x + r.w * 0.265, y, 54.0);
        if q.rain >= 0.1 {
            let (t, mark, color) = amount(q, lang);
            drop(d.c, mark, r.x + r.w * 0.325, y, color);
            d.c.text_mid(r.x + r.w * 0.345, y, &t, &theme::medium(21.0).color(SOFT));
        }
        d.c.text_mid(bar.0 - 16.0, y, &lang.degrees(q.min), &theme::semi(25.0).color(SOFT).right());
        d.c.rrect(Rect::new(bar.0, y - 5.0, bar.1 - bar.0, 10.0), 5.0, RAISED);
        let (a, b) = (at(q.min), at(q.max).max(at(q.min) + 10.0));
        if let Some(p) = round_rect(Rect::new(a, y - 5.0, b - a, 10.0), 5.0, 5.0) {
            let mid = (q.min + q.max) / 2.0;
            let c =
                [(0.0, theme::temperature(q.min)), (0.5, theme::temperature(mid)), (1.0, theme::temperature(q.max))];
            d.c.fill_gradient(&p, (a, 0.0), (b, 0.0), &c);
        }
        d.c.text_mid(bar.1 + 16.0, y, &lang.degrees(q.max), &theme::bold(25.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rain_is_put_into_words() {
        let time = |t: i64| format!("{}:{:02}", 18 + t / 3600, t % 3600 / 60);
        let words = |lang, from: Option<i64>, until, again: Option<i64>| {
            let w = rain_words(lang, Outlook::Rain { from, until, again }, &time, &|t| format!("Mo {}", time(t)));
            assert!(!w.dry);
            [w.long, w.short]
        };
        let de = |from, until, again| words(Lang::De, from, until, again);
        let (at, soon) = (End::At(4200), Some(1500));
        assert_eq!(de(soon, at, None), ["Regen von 18:25 bis 19:10", "Regen 18:25 – 19:10"]);
        assert_eq!(de(soon, at, Some(6600)), ["Regen von 18:25 bis 19:10, wieder ab 19:50", "Regen 18:25 – 19:10"]);
        let about = End::About(10_800);
        assert_eq!(de(soon, about, None), ["Regen von 18:25 bis etwa Mo 21:00", "Regen 18:25 – etwa Mo 21:00"]);
        let after = End::After(7200);
        assert_eq!(de(soon, after, None), ["Regen von 18:25 bis mindestens 20:00", "Regen ab 18:25"]);
        assert_eq!(de(Some(6300), after, None), ["Regen ab 19:45", "Regen ab 19:45"]);
        assert_eq!(de(None, at, None), ["Regen bis 19:10, dann trocken", "Regen bis 19:10"]);
        assert_eq!(de(None, at, Some(6600)), ["Regen bis 19:10, wieder ab 19:50", "Regen bis 19:10"]);
        assert_eq!(de(None, after, None)[0], "Regen bis mindestens 20:00");
        let en = |from, until, again| words(Lang::En, from, until, again);
        assert_eq!(en(soon, at, None), ["Rain from 18:25 to 19:10", "Rain 18:25 – 19:10"]);
        assert_eq!(en(soon, after, None)[1], "Rain from 18:25");
        assert_eq!(en(None, at, None), ["Rain until 19:10, then dry", "Rain until 19:10"]);
        assert_eq!(en(None, at, Some(6600))[0], "Rain until 19:10, again from 19:50");
        assert_eq!(en(None, about, None)[0], "Rain until about Mo 21:00");
        assert!(rain_words(Lang::En, Outlook::Dry, &time, &time).dry);
    }
}
