//! Symbols, drawn from simple shapes: the sky in all weathers, and small
//! marks for labels.

use crate::canvas::{Canvas, Color, Rect, polyline, round_rect};
use crate::theme;
use tiny_skia::{Path, PathBuilder};

/// What the sky looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sky {
    /// No clouds.
    Clear,
    /// A few clouds.
    FewClouds,
    /// Sun (or moon) and clouds.
    PartlyCloudy,
    /// Clouds all over.
    Cloudy,
    /// Fog.
    Fog,
    /// Fine rain.
    Drizzle,
    /// Rain; more drops for more of it (1 to 3).
    Rain(u8),
    /// Rain that freezes on the ground or comes with snow.
    FreezingRain,
    /// Snow; more flakes for more of it (1 to 3).
    Snow(u8),
    /// Rain and snow showers with the sun in between.
    Showers(u8),
    /// Snow showers.
    SnowShowers,
    /// A thunderstorm.
    Thunder,
    /// A thunderstorm with hail.
    Hail,
}

impl Sky {
    /// From a WMO weather code (table 4677, as Open-Meteo gives it).
    pub fn from_wmo(code: u8) -> Sky {
        match code {
            0 => Sky::Clear,
            1 => Sky::FewClouds,
            2 => Sky::PartlyCloudy,
            45 | 48 => Sky::Fog,
            51 | 53 | 55 => Sky::Drizzle,
            56 | 57 | 66..=69 => Sky::FreezingRain,
            61 => Sky::Rain(1),
            63 => Sky::Rain(2),
            65 => Sky::Rain(3),
            71 | 77 => Sky::Snow(1),
            73 => Sky::Snow(2),
            75 => Sky::Snow(3),
            80 => Sky::Showers(1),
            81 => Sky::Showers(2),
            82 => Sky::Showers(3),
            85 | 86 => Sky::SnowShowers,
            95 => Sky::Thunder,
            96 | 99 => Sky::Hail,
            _ => Sky::Cloudy,
        }
    }
}

const SUN_IN: Color = Color::hex(0xffd75e);
const SUN_OUT: Color = Color::hex(0xffa928);
const MOON_IN: Color = Color::hex(0xf4ecd2);
const MOON_OUT: Color = Color::hex(0xc9cfe6);
const CLOUD_TOP: Color = Color::hex(0xf6f9ff);
const CLOUD_LOW: Color = Color::hex(0xaebdd6);
const DARK_TOP: Color = Color::hex(0xb3c0d6);
const DARK_LOW: Color = Color::hex(0x72819d);
const DROP_TOP: Color = Color::hex(0x7cc4fb);
const DROP_LOW: Color = Color::hex(0x2f86ec);
const FLAKE: Color = Color::hex(0xe6f1ff);
const BOLT_TOP: Color = Color::hex(0xffdc5e);
const BOLT_LOW: Color = Color::hex(0xff9f1c);

/// The sun around (`x`, `y`), `r` its disc.
fn sun(c: &mut Canvas, x: f32, y: f32, r: f32) {
    for i in 0..8 {
        let (s, co) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
        c.line((x + co * r * 1.42, y + s * r * 1.42), (x + co * r * 1.8, y + s * r * 1.8), r * 0.22, SUN_OUT);
    }
    if let Some(p) = PathBuilder::from_circle(x, y, r) {
        c.fill_gradient(&p, (x - r * 0.6, y - r), (x + r * 0.6, y + r), &[(0.0, SUN_IN), (1.0, SUN_OUT)]);
    }
}

/// The moon's crescent around (`x`, `y`).
fn moon(c: &mut Canvas, x: f32, y: f32, r: f32) {
    let mut p = PathBuilder::new();
    // The outer edge from the upper tip, by the left, to the lower one;
    // the inner edge back.
    let tip = |a: f32| (x + r * a.cos(), y + r * a.sin());
    let (a0, a1) = (-1.12f32, 1.32f32 + 0.45);
    let steps = 28;
    let span = -(std::f32::consts::TAU - (a1 - a0));
    let first = tip(a0);
    p.move_to(first.0, first.1);
    for i in 1..=steps {
        let q = tip(a0 + span * i as f32 / steps as f32);
        p.line_to(q.0, q.1);
    }
    let end = tip(a1);
    // The inner curve bulges to the left of the line between the tips.
    let mid = ((first.0 + end.0) / 2.0, (first.1 + end.1) / 2.0);
    let (dx, dy) = (mid.0 - x, mid.1 - y);
    let d = (dx * dx + dy * dy).sqrt().max(1e-3);
    let (nx, ny) = (dx / d, dy / d);
    let pull = r * 0.74;
    let (tx, ty) = (-ny, nx);
    let half = ((end.0 - first.0) * tx + (end.1 - first.1) * ty) / 2.0;
    p.cubic_to(
        end.0 - nx * pull - tx * half * 0.10,
        end.1 - ny * pull - ty * half * 0.10,
        first.0 - nx * pull + tx * half * 0.10,
        first.1 - ny * pull + ty * half * 0.10,
        first.0,
        first.1,
    );
    p.close();
    if let Some(p) = p.finish() {
        c.fill_gradient(&p, (x - r, y - r), (x + r * 0.6, y + r), &[(0.0, MOON_IN), (1.0, MOON_OUT)]);
    }
}

/// The outline of a cloud `w` wide (and 0.62 `w` high) with its left end
/// at `x` and its foot at `y`.
fn cloud_path(x: f32, y: f32, w: f32) -> Option<Path> {
    let mut p = PathBuilder::new();
    let mut disc = |cx: f32, cy: f32, r: f32| p.push_circle(x + cx * w, y - cy * w, r * w);
    disc(0.19, 0.19, 0.19);
    disc(0.43, 0.36, 0.265);
    disc(0.70, 0.28, 0.20);
    disc(0.835, 0.165, 0.165);
    if let Some(r) = round_rect(Rect::new(x + 0.06 * w, y - 0.26 * w, 0.88 * w, 0.26 * w), 0.05 * w, 0.13 * w) {
        p.push_path(&r);
    }
    p.finish()
}

fn cloud(c: &mut Canvas, x: f32, y: f32, w: f32, dark: bool) {
    let (top, low) = if dark { (DARK_TOP, DARK_LOW) } else { (CLOUD_TOP, CLOUD_LOW) };
    if let Some(p) = cloud_path(x, y, w) {
        c.fill_gradient(&p, (x + w * 0.3, y - w * 0.62), (x + w * 0.45, y), &[(0.0, top), (1.0, low)]);
    }
}

/// A slanted drop with its tip at (`x`, `y`), `h` long.
fn drop(c: &mut Canvas, x: f32, y: f32, h: f32) {
    let r = h * 0.27;
    let (cx, cy) = (x - h * 0.18, y + h - r);
    let mut p = PathBuilder::new();
    p.move_to(x, y);
    p.quad_to(cx + r * 1.15, cy - r * 0.9, cx + r, cy + r * 0.05);
    p.cubic_to(cx + r, cy + r * 0.65, cx + r * 0.55, cy + r, cx, cy + r);
    p.cubic_to(cx - r * 0.6, cy + r, cx - r, cy + r * 0.55, cx - r, cy);
    p.quad_to(cx - r * 0.85, cy - r * 0.95, x, y);
    p.close();
    if let Some(p) = p.finish() {
        c.fill_gradient(&p, (x, y), (x, y + h), &[(0.0, DROP_TOP), (1.0, DROP_LOW)]);
    }
}

/// A snowflake with six arms.
pub fn flake(c: &mut Canvas, x: f32, y: f32, r: f32, color: Color) {
    for i in 0..3 {
        let (s, co) = (i as f32 * std::f32::consts::PI / 3.0 + std::f32::consts::FRAC_PI_6).sin_cos();
        c.line((x - co * r, y - s * r), (x + co * r, y + s * r), r * 0.26, color);
    }
    if r > 9.0 {
        for i in 0..6 {
            let a = i as f32 * std::f32::consts::PI / 3.0 + std::f32::consts::FRAC_PI_6;
            let (s, co) = a.sin_cos();
            let (bx, by) = (x + co * r * 0.6, y + s * r * 0.6);
            for d in [-0.75f32, 0.75] {
                let (s2, c2) = (a + d).sin_cos();
                c.line((bx, by), (bx + c2 * r * 0.36, by + s2 * r * 0.36), r * 0.18, color);
            }
        }
    }
}

fn bolt(c: &mut Canvas, x: f32, y: f32, h: f32) {
    let q = [(0.10, 0.0), (-0.26, 0.56), (-0.02, 0.56), (-0.14, 1.0), (0.30, 0.38), (0.05, 0.38), (0.24, 0.0)];
    let pts: Vec<(f32, f32)> = q.iter().map(|(a, b)| (x + a * h, y + b * h)).collect();
    if let Some(p) = polyline(&pts, true) {
        c.fill_gradient(&p, (x, y), (x, y + h), &[(0.0, BOLT_TOP), (1.0, BOLT_LOW)]);
        c.stroke_gradient(&p, h * 0.05, (x, y), (x, y + h), &[(0.0, BOLT_TOP), (1.0, BOLT_LOW)]);
    }
}

/// The sky's symbol in a square of `size` around (`cx`, `cy`).
pub fn sky(c: &mut Canvas, kind: Sky, day: bool, cx: f32, cy: f32, size: f32) {
    let u = size / 100.0;
    let at = |x: f32, y: f32| (cx + (x - 50.0) * u, cy + (y - 50.0) * u);
    let light = |c: &mut Canvas, x: f32, y: f32, r: f32| {
        let (x, y) = at(x, y);
        if day { sun(c, x, y, r * u) } else { moon(c, x, y, r * 1.2 * u) }
    };
    let puff = |c: &mut Canvas, x: f32, y: f32, w: f32, dark: bool| {
        let (x, y) = at(x, y);
        cloud(c, x, y, w * u, dark);
    };
    let drops = |c: &mut Canvas, n: u8, y: f32| {
        let xs: &[f32] = match n {
            1 => &[42.0, 62.0],
            2 => &[34.0, 52.0, 70.0],
            _ => &[27.0, 42.0, 57.0, 72.0],
        };
        for (i, x) in xs.iter().enumerate() {
            let (x, y) = at(*x, y + if i % 2 == 1 { 5.0 } else { 0.0 });
            drop(c, x, y, if n == 1 { 17.0 } else { 20.0 } * u);
        }
    };
    let flakes = |c: &mut Canvas, n: u8, y: f32| {
        let xs: &[f32] = match n {
            1 => &[40.0, 62.0],
            2 => &[30.0, 50.0, 70.0],
            _ => &[24.0, 41.0, 58.0, 75.0],
        };
        for (i, x) in xs.iter().enumerate() {
            let (x, y) = at(*x, y + if i % 2 == 1 { 8.0 } else { 0.0 });
            flake(c, x, y, 7.5 * u, FLAKE);
        }
    };
    match kind {
        Sky::Clear => light(c, 50.0, 50.0, 24.0),
        Sky::FewClouds => {
            light(c, 48.0, 45.0, 22.0);
            puff(c, 50.0, 79.0, 46.0, false);
        }
        Sky::PartlyCloudy => {
            light(c, 38.0, 37.0, 18.0);
            puff(c, 24.0, 82.0, 68.0, false);
        }
        Sky::Cloudy => {
            puff(c, 34.0, 62.0, 58.0, true);
            puff(c, 8.0, 80.0, 72.0, false);
        }
        Sky::Fog => {
            puff(c, 18.0, 56.0, 64.0, false);
            for (x, w, y) in [(14.0, 58.0, 68.0), (28.0, 60.0, 79.0), (20.0, 46.0, 90.0)] {
                let (a, b) = (at(x, y), at(x + w, y));
                c.line(a, b, 5.0 * u, theme::SOFT);
            }
        }
        Sky::Drizzle => {
            puff(c, 14.0, 60.0, 72.0, false);
            for (i, x) in [30.0, 46.0, 62.0, 76.0].iter().enumerate() {
                let y = if i % 2 == 0 { 70.0 } else { 80.0 };
                let (a, b) = (at(*x, y), at(*x - 3.0, y + 8.0));
                c.line(a, b, 4.0 * u, DROP_TOP);
            }
        }
        Sky::Rain(n) => {
            puff(c, 14.0, 60.0, 72.0, n > 1);
            drops(c, n, 68.0);
        }
        Sky::FreezingRain => {
            puff(c, 14.0, 60.0, 72.0, true);
            let (x, y) = at(38.0, 68.0);
            drop(c, x, y, 20.0 * u);
            let (x, y) = at(62.0, 78.0);
            flake(c, x, y, 9.0 * u, FLAKE);
        }
        Sky::Snow(n) => {
            puff(c, 14.0, 58.0, 72.0, n > 2);
            flakes(c, n, 73.0);
        }
        Sky::Showers(n) => {
            light(c, 34.0, 30.0, 16.0);
            puff(c, 20.0, 65.0, 68.0, n > 2);
            drops(c, n.min(2), 72.0);
        }
        Sky::SnowShowers => {
            light(c, 34.0, 30.0, 16.0);
            puff(c, 20.0, 63.0, 68.0, false);
            flakes(c, 2, 77.0);
        }
        Sky::Thunder => {
            puff(c, 14.0, 58.0, 72.0, true);
            let (x, y) = at(50.0, 52.0);
            bolt(c, x, y, 44.0 * u);
            for x in [30.0, 74.0] {
                let (x, y) = at(x, 68.0);
                drop(c, x, y, 18.0 * u);
            }
        }
        Sky::Hail => {
            puff(c, 14.0, 58.0, 72.0, true);
            let (x, y) = at(50.0, 52.0);
            bolt(c, x, y, 44.0 * u);
            for (x, y) in [(28.0, 74.0), (34.0, 90.0), (70.0, 74.0), (76.0, 90.0)] {
                let (x, y) = at(x, y);
                c.circle(x, y, 4.6 * u, FLAKE);
            }
        }
    }
}

/// Small marks next to labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// Wind.
    Wind,
    /// A drop: humidity, rain.
    Drop,
    /// The sun at the horizon, rising.
    Sunrise,
    /// The sun at the horizon, setting.
    Sunset,
    /// The sun: UV index, hours of sunshine.
    Sun,
    /// A warning triangle.
    Warning,
    /// A place on the map.
    Pin,
    /// A fuel pump.
    Fuel,
    /// A football.
    Ball,
    /// A closed road.
    Closed,
    /// Roadworks.
    Works,
    /// Traffic jam or danger.
    Jam,
    /// A cloud: weather.
    Cloud,
    /// Weather radar.
    Radar,
}

/// A small mark in a square of `s` around (`x`, `y`).
pub fn mark(c: &mut Canvas, m: Mark, x: f32, y: f32, s: f32, color: Color) {
    let u = s / 24.0;
    let w = 2.1 * u;
    let p = |a: f32, b: f32| (x + (a - 12.0) * u, y + (b - 12.0) * u);
    match m {
        Mark::Wind => {
            for (y0, x1, r) in [(9.0, 13.0, 3.0), (13.0, 18.0, 3.0), (17.0, 11.0, 2.4)] {
                let mut b = PathBuilder::new();
                let up = if y0 < 14.0 { -1.0 } else { 1.0 };
                let (a, e) = (p(3.0, y0), p(x1, y0));
                b.move_to(a.0, a.1);
                b.line_to(e.0, e.1);
                let (c1, c2, q) = (p(x1 + r * 1.7, y0), p(x1 + r * 1.7, y0 + up * r * 2.0), p(x1, y0 + up * r * 2.0));
                b.cubic_to(c1.0, c1.1, c2.0, c2.1, q.0, q.1);
                let q = p(x1 - r * 0.7, y0 + up * r * 1.4);
                let c1 = p(x1 - r * 0.5, y0 + up * r * 2.0);
                b.quad_to(c1.0, c1.1, q.0, q.1);
                if let Some(b) = b.finish() {
                    c.stroke(&b, w, color);
                }
            }
        }
        Mark::Drop => {
            let mut b = PathBuilder::new();
            let t = p(12.0, 3.0);
            b.move_to(t.0, t.1);
            let (a, e) = (p(18.5, 10.5), p(18.0, 15.0));
            b.quad_to(a.0, a.1, e.0, e.1);
            let (a, d, e) = (p(18.0, 18.5), p(15.3, 21.0), p(12.0, 21.0));
            b.cubic_to(a.0, a.1, d.0, d.1, e.0, e.1);
            let (a, d, e) = (p(8.7, 21.0), p(6.0, 18.5), p(6.0, 15.0));
            b.cubic_to(a.0, a.1, d.0, d.1, e.0, e.1);
            let a = p(5.5, 10.5);
            b.quad_to(a.0, a.1, t.0, t.1);
            b.close();
            if let Some(b) = b.finish() {
                c.fill(&b, color);
            }
        }
        Mark::Sunrise | Mark::Sunset => {
            let mut b = PathBuilder::new();
            let (a, c1, c2, e) = (p(7.0, 18.0), p(7.0, 11.3), p(17.0, 11.3), p(17.0, 18.0));
            b.move_to(a.0, a.1);
            b.cubic_to(c1.0, c1.1, c2.0, c2.1, e.0, e.1);
            if let Some(b) = b.finish() {
                c.stroke(&b, w, color);
            }
            c.line(p(2.0, 18.0), p(22.0, 18.0), w, color);
            c.line(p(12.0, 2.5), p(12.0, 9.0), w, color);
            let (tip, side) = if m == Mark::Sunrise { (2.5, 5.5) } else { (9.0, 6.0) };
            c.line(p(12.0, tip), p(9.0, side), w, color);
            c.line(p(12.0, tip), p(15.0, side), w, color);
            c.line(p(3.6, 11.0), p(5.0, 12.2), w, color);
            c.line(p(20.4, 11.0), p(19.0, 12.2), w, color);
        }
        Mark::Sun => {
            let o = p(12.0, 12.0);
            c.circle(o.0, o.1, 4.6 * u, color);
            for i in 0..8 {
                let (s, k) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                c.line((o.0 + k * 7.4 * u, o.1 + s * 7.4 * u), (o.0 + k * 9.6 * u, o.1 + s * 9.6 * u), w, color);
            }
        }
        Mark::Warning | Mark::Jam => {
            let t = [p(12.0, 3.5), p(21.5, 20.0), p(2.5, 20.0)];
            if let Some(t) = polyline(&t, true) {
                c.fill(&t, color);
                c.stroke(&t, 2.4 * u, color);
            }
            let ink = theme::ink_on(color);
            c.line(p(12.0, 9.5), p(12.0, 14.3), 2.3 * u, ink);
            let o = p(12.0, 18.0);
            c.circle(o.0, o.1, 1.4 * u, ink);
        }
        Mark::Pin => {
            let mut b = PathBuilder::new();
            let t = p(12.0, 22.0);
            b.move_to(t.0, t.1);
            let (a, e) = (p(5.0, 14.0), p(5.0, 9.5));
            b.quad_to(a.0, a.1, e.0, e.1);
            let (a, d, e) = (p(5.0, 5.4), p(8.0, 2.5), p(12.0, 2.5));
            b.cubic_to(a.0, a.1, d.0, d.1, e.0, e.1);
            let (a, d, e) = (p(16.0, 2.5), p(19.0, 5.4), p(19.0, 9.5));
            b.cubic_to(a.0, a.1, d.0, d.1, e.0, e.1);
            let a = p(19.0, 14.0);
            b.quad_to(a.0, a.1, t.0, t.1);
            b.close();
            if let Some(b) = b.finish() {
                c.fill(&b, color);
            }
            let o = p(12.0, 9.5);
            c.circle(o.0, o.1, 2.7 * u, theme::ink_on(color));
        }
        Mark::Fuel => {
            let q = p(4.5, 3.5);
            c.rrect(Rect::new(q.0, q.1, 10.0 * u, 17.0 * u), 2.0 * u, color);
            let q = p(6.7, 6.0);
            c.rrect(Rect::new(q.0, q.1, 5.6 * u, 4.6 * u), 0.8 * u, theme::ink_on(color));
            c.line(p(3.0, 20.5), p(16.0, 20.5), w, color);
            let mut b = PathBuilder::new();
            let a = p(15.0, 12.5);
            b.move_to(a.0, a.1);
            let e = p(17.0, 12.5);
            b.line_to(e.0, e.1);
            let e = p(17.0, 16.5);
            b.line_to(e.0, e.1);
            let (d, e) = (p(18.6, 19.5), p(20.4, 16.5));
            b.quad_to(d.0, d.1, e.0, e.1);
            let e = p(20.4, 8.5);
            b.line_to(e.0, e.1);
            let e = p(17.6, 5.5);
            b.line_to(e.0, e.1);
            if let Some(b) = b.finish() {
                c.stroke(&b, 1.7 * u, color);
            }
        }
        Mark::Ball => {
            let o = p(12.0, 12.0);
            c.circle(o.0, o.1, 9.6 * u, color);
            let ink = theme::ink_on(color);
            let corner = |i: usize, r: f32| {
                let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / 5.0;
                (o.0 + a.cos() * r * u, o.1 + a.sin() * r * u)
            };
            let inner: Vec<(f32, f32)> = (0..5).map(|i| corner(i, 3.6)).collect();
            if let Some(q) = polyline(&inner, true) {
                c.fill(&q, ink);
            }
            for (i, q) in inner.iter().enumerate() {
                c.line(*q, corner(i, 7.0), 1.3 * u, ink);
                let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / 5.0;
                let e = |d: f32, r: f32| (o.0 + (a + d).cos() * r * u, o.1 + (a + d).sin() * r * u);
                if let Some(t) = polyline(&[e(0.0, 6.6), e(0.36, 9.0), e(0.0, 9.5), e(-0.36, 9.0)], true) {
                    c.fill(&t, ink);
                }
            }
        }
        Mark::Closed => {
            let o = p(12.0, 12.0);
            c.circle(o.0, o.1, 10.0 * u, color);
            let q = p(5.6, 9.8);
            c.rrect(Rect::new(q.0, q.1, 12.8 * u, 4.4 * u), 0.8 * u, Color::hex(0xffffff));
        }
        Mark::Works => {
            let t = [p(12.0, 3.0), p(21.8, 20.3), p(2.2, 20.3)];
            if let Some(t) = polyline(&t, true) {
                c.fill(&t, color);
                c.stroke(&t, 2.0 * u, color);
            }
            // A digging figure, reduced to head, back, shovel and heap.
            let ink = theme::ink_on(color);
            let o = p(11.2, 8.8);
            c.circle(o.0, o.1, 1.35 * u, ink);
            c.line(p(10.6, 11.2), p(9.4, 14.4), 2.0 * u, ink);
            c.line(p(9.4, 14.4), p(10.6, 18.2), 1.5 * u, ink);
            c.line(p(9.4, 14.4), p(7.6, 18.2), 1.5 * u, ink);
            c.line(p(10.8, 11.6), p(14.6, 15.8), 1.2 * u, ink);
            if let Some(t) = polyline(&[p(13.0, 18.9), p(15.6, 15.9), p(18.2, 18.9)], true) {
                c.fill(&t, ink);
            }
        }
        Mark::Cloud => {
            let q = p(1.5, 19.0);
            if let Some(b) = cloud_path(q.0, q.1, 21.0 * u) {
                c.fill(&b, color);
            }
        }
        Mark::Radar => {
            let o = p(12.0, 12.0);
            c.ring(o.0, o.1, 9.4 * u, 1.7 * u, color);
            c.ring(o.0, o.1, 5.0 * u, 1.5 * u, color.alpha(0.8));
            c.line(o, p(18.5, 5.5), 1.9 * u, color);
            c.circle(o.0, o.1, 1.8 * u, color);
        }
    }
}

/// An arrow in the direction the wind blows to (`from` is where it comes
/// from, in degrees from north).
pub fn wind_arrow(c: &mut Canvas, x: f32, y: f32, s: f32, from: f32, color: Color) {
    let (sn, cs) = (from + 180.0).to_radians().sin_cos();
    let q = [(0.0, -0.5), (0.34, 0.42), (0.0, 0.22), (-0.34, 0.42)];
    let pts: Vec<(f32, f32)> = q.iter().map(|(a, b)| (x + (a * cs - b * sn) * s, y + (a * sn + b * cs) * s)).collect();
    if let Some(p) = polyline(&pts, true) {
        c.fill(&p, color);
    }
}
