//! The base map: Germany and its neighbours, in the projection of the
//! German weather service's radar grid (polar stereographic), so that radar
//! pictures lie on it as they are.
//!
//! Places on the map are kilometres from the grid's upper left corner, to
//! the right and down. `data/README.md` names the sources of the lines;
//! `data/make_map.py` made the file.

use crate::Lang;
use crate::canvas::{Canvas, Color, Rect};
use crate::theme;
use std::sync::OnceLock;
use tiny_skia::PathBuilder;

/// Kilometres on the map: to the right and down.
pub type Point = (f32, f32);

/// The place on the map of a position in degrees.
pub fn grid(lat: f64, lon: f64) -> Point {
    // WGS 84, true scale at 60° N, the 10° E meridian upright: the grid of
    // the DWD's composites (DE1200).
    const A: f64 = 6_378_137.0;
    const B: f64 = 6_356_752.314_245_18;
    const X0: f64 = 543_196.835_217_764;
    const Y0: f64 = 3_622_588.861_931_002;
    let e = (1.0 - (B / A) * (B / A)).sqrt();
    let t = |lat: f64| {
        let s = e * lat.sin();
        (std::f64::consts::FRAC_PI_4 - lat / 2.0).tan() / ((1.0 - s) / (1.0 + s)).powf(e / 2.0)
    };
    let ts = 60f64.to_radians();
    let k = A * (ts.cos() / (1.0 - (e * ts.sin()).powi(2)).sqrt()) / t(ts);
    let rho = k * t(lat.clamp(-80.0, 89.9).to_radians());
    let (s, c) = (lon - 10.0).to_radians().sin_cos();
    (((X0 + rho * s) / 1000.0 + 0.5) as f32, ((rho * c - Y0) / 1000.0 + 0.5) as f32)
}

/// The distance of two positions in degrees, in km.
pub fn distance(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (la, lb) = (a.0.to_radians(), b.0.to_radians());
    let (dla, dlo) = ((lb - la) / 2.0, (b.1 - a.1).to_radians() / 2.0);
    let h = dla.sin().powi(2) + la.cos() * lb.cos() * dlo.sin().powi(2);
    12_742.0 * h.sqrt().min(1.0).asin()
}

struct Line {
    points: Vec<Point>,
    min: Point,
    max: Point,
}

struct Town {
    /// In thousands.
    people: u32,
    german: bool,
    at: Point,
    en: String,
    de: String,
}

struct Base {
    land: Vec<Line>,
    lakes: Vec<Line>,
    rivers: Vec<Line>,
    borders: Vec<Line>,
    states: Vec<Line>,
    motorways: Vec<(String, Line)>,
    towns: Vec<Town>,
}

struct Reader(&'static [u8], usize);

impl Reader {
    fn varint(&mut self) -> usize {
        let (mut v, mut shift) = (0, 0);
        loop {
            let b = self.0[self.1];
            self.1 += 1;
            v |= ((b & 127) as usize) << shift;
            if b < 128 {
                return v;
            }
            shift += 7;
        }
    }
    fn zigzag(&mut self) -> i32 {
        let v = self.varint() as i32;
        (v >> 1) ^ -(v & 1)
    }
    fn text(&mut self) -> String {
        let n = self.varint();
        self.1 += n;
        String::from_utf8_lossy(&self.0[self.1 - n..self.1]).into_owned()
    }
    fn line(&mut self) -> Line {
        let (mut x, mut y) = (0, 0);
        let points: Vec<Point> = (0..self.varint())
            .map(|_| {
                x += self.zigzag();
                y += self.zigzag();
                (x as f32 / 20.0, y as f32 / 20.0)
            })
            .collect();
        let edge = |f: fn(f32, f32) -> f32, s: f32| points.iter().fold((s, s), |m, p| (f(m.0, p.0), f(m.1, p.1)));
        Line { min: edge(f32::min, f32::MAX), max: edge(f32::max, f32::MIN), points }
    }
    fn lines(&mut self) -> Vec<Line> {
        (0..self.varint()).map(|_| self.line()).collect()
    }
}

fn base() -> &'static Base {
    static BASE: OnceLock<Base> = OnceLock::new();
    BASE.get_or_init(|| {
        let mut r = Reader(include_bytes!("../data/map.bin"), 0);
        Base {
            land: r.lines(),
            lakes: r.lines(),
            rivers: r.lines(),
            borders: r.lines(),
            states: r.lines(),
            motorways: (0..r.varint()).map(|_| (r.text(), r.line())).collect(),
            towns: (0..r.varint())
                .map(|_| {
                    let p = r.varint();
                    let at = (r.zigzag() as f32 / 20.0, r.zigzag() as f32 / 20.0);
                    let en = r.text();
                    let de = Some(r.text()).filter(|d| !d.is_empty()).unwrap_or_else(|| en.clone());
                    Town { people: (p / 2) as u32, german: p % 2 == 1, at, en, de }
                })
                .collect(),
        }
    })
}

/// Whether the map (and the weather radar) covers a position.
pub fn covers(lat: f64, lon: f64) -> bool {
    let p = grid(lat, lon);
    (0.0..1100.0).contains(&p.0) && (0.0..1200.0).contains(&p.1)
}

/// The German motorways within `km` of a position, the nearest first, with
/// their distance.
pub fn motorways_near(lat: f64, lon: f64, km: f32) -> Vec<(String, f32)> {
    let at = grid(lat, lon);
    let mut found: Vec<(String, f32)> = Vec::new();
    for (name, line) in &base().motorways {
        if name.is_empty() {
            continue;
        }
        let d = line.points.windows(2).map(|w| to_segment(at, w[0], w[1])).fold(f32::MAX, f32::min);
        if d <= km {
            match found.iter_mut().find(|(n, _)| n == name) {
                Some(f) => f.1 = f.1.min(d),
                None => found.push((name.clone(), d)),
            }
        }
    }
    found.sort_by(|a, b| a.1.total_cmp(&b.1));
    found
}

fn to_segment(p: Point, a: Point, b: Point) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let n = dx * dx + dy * dy;
    let t = if n > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / n).clamp(0.0, 1.0) } else { 0.0 };
    ((a.0 + t * dx - p.0).powi(2) + (a.1 + t * dy - p.1).powi(2)).sqrt()
}

/// The part of the map shown in a picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    /// The place in the middle.
    pub center: Point,
    /// Units of the picture per kilometre.
    pub zoom: f32,
    /// The picture's width in units.
    pub w: f32,
    /// The picture's height in units.
    pub h: f32,
}

impl View {
    /// `km` across the shorter side, around `center`.
    pub fn around(center: Point, km: f32, w: f32, h: f32) -> View {
        View { center, zoom: w.min(h) / km, w, h }
    }
    /// Where a place is in the picture.
    pub fn at(&self, p: Point) -> (f32, f32) {
        ((p.0 - self.center.0) * self.zoom + self.w / 2.0, (p.1 - self.center.1) * self.zoom + self.h / 2.0)
    }
    /// The place at a point of the picture.
    pub fn place(&self, x: f32, y: f32) -> Point {
        ((x - self.w / 2.0) / self.zoom + self.center.0, (y - self.h / 2.0) / self.zoom + self.center.1)
    }
    fn sees(&self, l: &Line) -> bool {
        let (a, b) = (self.at(l.min), self.at(l.max));
        a.0 < self.w + 20.0 && b.0 > -20.0 && a.1 < self.h + 20.0 && b.1 > -20.0
    }
    fn path(&self, lines: &[Line], close: bool) -> Option<tiny_skia::Path> {
        let mut p = PathBuilder::new();
        for l in lines.iter().filter(|l| self.sees(l)) {
            self.add(&mut p, &l.points, close);
        }
        p.finish()
    }
    /// Add a line of places to a path. Points closer together than the eye
    /// could tell are left out.
    pub fn add(&self, p: &mut PathBuilder, points: &[Point], close: bool) {
        let mut last = (f32::MAX, f32::MAX);
        for (i, q) in points.iter().enumerate() {
            let a = self.at(*q);
            if i == 0 {
                p.move_to(a.0, a.1);
            } else if (a.0 - last.0).abs() + (a.1 - last.1).abs() < 0.7 && i + 1 < points.len() {
                continue;
            } else {
                p.line_to(a.0, a.1);
            }
            last = a;
        }
        if close {
            p.close();
        }
    }
}

const SEA: Color = Color::hex(0x101d33);
const LAND: Color = Color::hex(0x212c40);
const WATER: Color = Color::hex(0x2a476e);
const STATE: Color = Color::hex(0x445470);
const BORDER: Color = Color::hex(0x8494b0);
/// Motorways in the background.
const ROAD: Color = Color::hex(0x53658a);
/// The blue of German motorway signs.
pub const MOTORWAY: Color = Color::hex(0x1f5fbf);

/// Land, water, borders and motorways, to put something on.
pub fn ground(c: &mut Canvas, v: &View, roads: bool) {
    let b = base();
    c.rect(Rect::new(0.0, 0.0, v.w, v.h), SEA);
    if let Some(p) = v.path(&b.land, true) {
        c.fill(&p, LAND);
    }
    if let Some(p) = v.path(&b.rivers, false) {
        c.stroke(&p, 1.8, WATER);
    }
    if let Some(p) = v.path(&b.lakes, true) {
        c.fill(&p, WATER);
    }
    if roads {
        let w = if v.zoom > 5.0 {
            3.6
        } else if v.zoom > 2.2 {
            2.4
        } else {
            1.4
        };
        let mut p = PathBuilder::new();
        for (_, l) in b.motorways.iter().filter(|(_, l)| v.sees(l)) {
            v.add(&mut p, &l.points, false);
        }
        if let Some(p) = p.finish() {
            c.stroke(&p, w, ROAD);
        }
    }
    outlines(c, v, 1.0);
}

/// The borders alone, to draw over a radar picture.
pub fn outlines(c: &mut Canvas, v: &View, strength: f32) {
    let b = base();
    // Too coarse for a map of a town.
    if v.w.min(v.h) / v.zoom > 60.0
        && let Some(p) = v.path(&b.states, false)
    {
        c.stroke(&p, 1.6, STATE.alpha(strength));
    }
    if let Some(p) = v.path(&b.borders, false) {
        c.stroke(&p, 2.4, BORDER.alpha(0.9 * strength));
    }
}

/// What already has a place on a map: names do not cover each other.
#[derive(Default)]
pub struct Taken(Vec<Rect>);

impl Taken {
    /// Take the place `r` if it is free; whether it was.
    pub fn take(&mut self, r: Rect) -> bool {
        let free =
            self.0.iter().all(|o| r.x >= o.right() || r.right() <= o.x || r.y >= o.bottom() || r.bottom() <= o.y);
        if free {
            self.0.push(r);
        }
        free
    }
    /// Take the place `r`, free or not.
    pub fn force(&mut self, r: Rect) {
        self.0.push(r);
    }
}

/// Names of towns, as many as have room, the largest first.
pub fn towns(c: &mut Canvas, v: &View, lang: Lang, size: f32, taken: &mut Taken) {
    // Fewer names than there is room for: about one per 190×110 units.
    let mut left = (v.w * v.h / 21_000.0) as usize;
    for t in &base().towns {
        let (x, y) = v.at(t.at);
        if x < 8.0 || y < size || x > v.w - 8.0 || y > v.h - 8.0 {
            continue;
        }
        // Districts and small towns only on maps of a small area.
        let least = 60.0 / (v.zoom * v.zoom).max(0.5);
        if (t.people as f32) < least.min(if t.german { 100.0 } else { 250.0 }) {
            continue;
        }
        let name = if lang == Lang::De { &t.de } else { &t.en };
        let big = t.people >= 500;
        let s = if big { theme::semi(size * 1.12) } else { theme::medium(size) }.color(theme::INK.alpha(0.92));
        let w = s.width(name);
        let h = s.size * 1.44;
        let places =
            [(x + 5.0, y - h / 2.0), (x - w - 13.0, y - h / 2.0), (x - w / 2.0, y - h - 2.0), (x - w / 2.0, y + 2.0)];
        let fits = |r: &Rect| r.x > 4.0 && r.right() < v.w - 4.0 && r.y > 2.0 && r.bottom() < v.h - 2.0;
        let Some(r) = places.into_iter().map(|(x, y)| Rect::new(x, y, w + 8.0, h)).find(|r| {
            // A little more distance than touching.
            fits(r) && taken.take(Rect::new(r.x - 9.0, r.y - 4.0, r.w + 18.0, r.h + 8.0))
        }) else {
            continue;
        };
        c.circle(x, y, 4.6, Color::hex(0x0b1220).alpha(0.7));
        c.circle(x, y, 3.0, theme::INK);
        c.text_halo(r.x + 4.0, r.cy() + s.size * 0.36, name, &s, Color::hex(0x0b1220).alpha(0.62), 2.6);
        left -= 1;
        if left == 0 {
            break;
        }
    }
}

/// A motorway's sign around (`x`, `y`), e.g. "A45"; its width.
pub fn shield(c: &mut Canvas, x: f32, y: f32, name: &str, size: f32) -> f32 {
    let s = theme::bold(size).center();
    let w = s.width(name) + size * 0.9;
    let r = Rect::new(x - w / 2.0, y - size * 0.75, w, size * 1.5);
    c.rrect(r, size * 0.35, MOTORWAY);
    c.frame(r.inset(1.6), size * 0.28, 1.5, Color::hex(0xffffff));
    c.text_mid(x, y, name, &s);
    w
}

/// The numbers of the motorways, each where its line passes.
pub fn shields(c: &mut Canvas, v: &View, size: f32, taken: &mut Taken) {
    let mut done: Vec<(&str, (f32, f32))> = Vec::new();
    for (name, l) in base().motorways.iter().filter(|(n, l)| !n.is_empty() && v.sees(l)) {
        let s = theme::bold(size);
        let w = s.width(name) + size * 0.9;
        // Points on the line, a few units apart, from its middle outwards.
        let seen: Vec<(f32, f32)> = l
            .points
            .iter()
            .map(|p| v.at(*p))
            .filter(|p| p.0 > w && p.0 < v.w - w && p.1 > size * 1.5 && p.1 < v.h - size * 1.5)
            .collect();
        let m = seen.len() / 2;
        for i in (0..seen.len())
            .map(|i| if i % 2 == 0 { m.saturating_sub(i / 2) } else { (m + i / 2 + 1).min(seen.len() - 1) })
        {
            let (x, y) = seen[i];
            let far = |d: &(&str, (f32, f32))| d.0 != name || (d.1.0 - x).hypot(d.1.1 - y) > 340.0;
            let r = Rect::new(x - w / 2.0 - 5.0, y - size * 0.75 - 5.0, w + 10.0, size * 1.5 + 10.0);
            if done.iter().all(far) && taken.take(r) {
                shield(c, x, y, name, size);
                done.push((name, (x, y)));
            }
        }
    }
}

/// A scale bar with its lower right corner at (`x`, `y`).
pub fn scale_bar(c: &mut Canvas, v: &View, x: f32, y: f32) {
    let km = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0].into_iter().find(|k| k * v.zoom >= 70.0).unwrap_or(200.0);
    let w = km * v.zoom;
    c.line((x - w, y), (x, y), 5.0, Color::hex(0x0b1220).alpha(0.7));
    c.line((x - w, y), (x, y), 2.4, theme::INK);
    let s = theme::medium(19.0).center();
    c.text_halo(x - w / 2.0, y - 9.0, &format!("{km} km"), &s, Color::hex(0x0b1220).alpha(0.7), 2.6);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_has_the_corners_of_the_radar_pictures() {
        // The corners the weather service gives for its composite; the grid
        // counts the pixels' middles, half a kilometre inside.
        for (lat, lon, x, y) in [
            (55.86208711, 1.463301510, 0.0, 0.0),
            (55.84543856, 18.73161645, 1100.0, 0.0),
            (45.68460578, 16.58086935, 1100.0, 1200.0),
            (45.69642538, 3.566994635, 0.0, 1200.0),
        ] {
            let p = grid(lat, lon);
            assert!((p.0 - x).abs() < 0.02 && (p.1 - y).abs() < 0.02, "{p:?} is not {x}, {y}");
        }
        assert!(covers(50.0, 10.0) && !covers(40.4, -3.7) && !covers(64.1, -21.9));
    }

    #[test]
    fn distances_and_motorways_nearby() {
        // Kassel to Göttingen, a good 38 km as the crow flies.
        let d = distance((51.3127, 9.4797), (51.5413, 9.9158));
        assert!((d - 39.6).abs() < 1.0, "{d}");
        let near = motorways_near(51.3127, 9.4797, 20.0);
        let names: Vec<&str> = near.iter().map(|n| n.0.as_str()).collect();
        assert!(names.contains(&"A7") && names.contains(&"A44") && names.contains(&"A49"), "{names:?}");
        assert!(!names.contains(&"A5"));
        assert!(near.windows(2).all(|w| w[0].1 <= w[1].1));
        // Fewer than two kilometres to the motorway junction itself.
        let k = motorways_near(50.0536, 8.5953, 2.0);
        assert!(k.iter().any(|n| n.0 == "A3") && k.iter().any(|n| n.0 == "A5"), "{k:?}");
    }

    #[test]
    fn motorways_have_their_numbers() {
        let near = |lat, lon| motorways_near(lat, lon, 2.0).into_iter().map(|r| r.0).collect::<Vec<_>>();
        // Stretches the source has no number for, and their neighbours.
        for (lat, lon, road) in [
            (49.998, 8.099, "A60"),
            (51.220, 7.066, "A46"),
            (50.057, 8.450, "A66"),
            (53.058, 8.534, "A28"),
            (50.737, 7.147, "A59"),
            (49.947, 8.609, "A5"),
            (49.894, 8.543, "A67"),
            (48.125, 11.495, "A96"),
            (51.310, 9.540, "A7"),
        ] {
            assert_eq!(near(lat, lon).first().map(String::as_str), Some(road), "{lat}, {lon}: {:?}", near(lat, lon));
        }
        assert!(base().motorways.iter().all(|(n, _)| n.is_empty() || n.starts_with('A')));
    }

    #[test]
    fn a_view_goes_both_ways() {
        let v = View::around(grid(50.0, 10.0), 100.0, 800.0, 600.0);
        assert_eq!(v.zoom, 6.0);
        assert_eq!(v.at(v.center), (400.0, 300.0));
        let p = v.place(100.0, 50.0);
        let q = v.at(p);
        assert!((q.0 - 100.0).abs() < 0.01 && (q.1 - 50.0).abs() < 0.01);
    }
}
