//! Colours for the lights from an album cover: k-means in RGB on a small
//! thumbnail, preferring colourful, frequent colours over greys.

use serde::{Deserialize, Serialize};

/// A colour: red, green and blue, 0–255 each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// As `#rrggbb` (lower case).
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    /// Hue (0–360), saturation and value (0–1).
    pub fn hsv(self) -> (f32, f32, f32) {
        let [r, g, b] = [self.0, self.1, self.2].map(|c| c as f32 / 255.0);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let d = max - min;
        let h = if d == 0.0 {
            0.0
        } else if max == r {
            60.0 * (((g - b) / d) % 6.0)
        } else if max == g {
            60.0 * ((b - r) / d + 2.0)
        } else {
            60.0 * ((r - g) / d + 4.0)
        };
        (if h < 0.0 { h + 360.0 } else { h }, if max == 0.0 { 0.0 } else { d / max }, max)
    }

    /// From hue (degrees, 0–360), saturation and value (0–1).
    pub fn from_hsv(h: f32, s: f32, v: f32) -> Rgb {
        let c = v * s;
        let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
        let m = v - c;
        let (r, g, b) = match (h.rem_euclid(360.0) / 60.0) as u32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let f = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
        Rgb(f(r), f(g), f(b))
    }

    /// The same hue at full value, saturation at least `min_s`: bulbs show
    /// brightness separately, and pale colours look white on a bulb.
    pub fn for_bulb(self, min_s: f32) -> Rgb {
        let (h, s, _) = self.hsv();
        Rgb::from_hsv(h, s.max(min_s), 1.0)
    }
}

/// A warm white for covers without colour (black-and-white photos).
pub const WARM: Rgb = Rgb(255, 180, 107);

/// Up to `k` colours from decoded RGB pixels, best first.
pub fn from_pixels(pixels: &[[u8; 3]], k: usize) -> Vec<Rgb> {
    let px: Vec<[f32; 3]> = pixels.iter().map(|p| p.map(|c| c as f32)).collect();
    if px.is_empty() || k == 0 {
        return vec![WARM];
    }
    let k = k.min(px.len());
    // Deterministic start: pixels spread evenly through the image.
    let mut centres: Vec<[f32; 3]> = (0..k).map(|i| px[i * px.len() / k]).collect();
    let mut assign = vec![0usize; px.len()];
    for _ in 0..12 {
        for (a, p) in assign.iter_mut().zip(&px) {
            *a = (0..k).min_by(|&x, &y| dist(p, &centres[x]).total_cmp(&dist(p, &centres[y]))).unwrap();
        }
        let mut sums = vec![[0f32; 4]; k];
        for (a, p) in assign.iter().zip(&px) {
            let s = &mut sums[*a];
            s[0] += p[0];
            s[1] += p[1];
            s[2] += p[2];
            s[3] += 1.0;
        }
        for (c, s) in centres.iter_mut().zip(&sums) {
            if s[3] > 0.0 {
                *c = [s[0] / s[3], s[1] / s[3], s[2] / s[3]];
            }
        }
    }
    let mut counts = vec![0usize; k];
    for a in &assign {
        counts[*a] += 1;
    }
    let mut scored: Vec<(f32, Rgb)> = centres
        .iter()
        .zip(&counts)
        .filter(|(_, n)| **n > 0)
        .map(|(c, n)| {
            let rgb = Rgb(c[0].round() as u8, c[1].round() as u8, c[2].round() as u8);
            let (_, s, v) = rgb.hsv();
            // Colourful and not too dark; frequency counts, but less.
            let score = (s * v.sqrt()).powf(1.5) * (*n as f32 / px.len() as f32).sqrt();
            (score, rgb)
        })
        .filter(|(_, rgb)| {
            let (_, s, v) = rgb.hsv();
            s > 0.18 && v > 0.15
        })
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    // Drop near-duplicates (hue within 20° and similar saturation).
    let mut out: Vec<Rgb> = Vec::new();
    for (_, c) in scored {
        let (h, s, _) = c.hsv();
        if out.iter().all(|o| {
            let (oh, os, _) = o.hsv();
            let dh = (h - oh).abs().min(360.0 - (h - oh).abs());
            dh > 20.0 || (s - os).abs() > 0.35
        }) {
            out.push(c);
        }
    }
    if out.is_empty() {
        out.push(WARM);
    }
    out
}

fn dist(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

impl Rgb {
    /// The colour of CIE 1931 `x`, `y` at full brightness (as bulbs report it).
    pub fn from_xy(x: f64, y: f64) -> Rgb {
        if y <= 0.0 {
            return Rgb(255, 255, 255);
        }
        let (cx, cy, cz) = (x / y, 1.0, (1.0 - x - y) / y);
        let lin = [
            3.2406 * cx - 1.5372 * cy - 0.4986 * cz,
            -0.9689 * cx + 1.8758 * cy + 0.0415 * cz,
            0.0557 * cx - 0.2040 * cy + 1.0570 * cz,
        ]
        .map(|c: f64| c.max(0.0));
        let max = lin.iter().cloned().fold(0.0, f64::max).max(1e-9);
        let [r, g, b] = lin.map(|c| {
            let c = c / max;
            let c = if c <= 0.0031308 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
            (c.clamp(0.0, 1.0) * 255.0).round() as u8
        });
        Rgb(r, g, b)
    }

    /// Approximate colour of white light at `mired` (1e6 / kelvin).
    pub fn from_mired(mired: f64) -> Rgb {
        // Tanner Helland's fit of the Planckian locus, for display only.
        let t = (1e6 / mired.max(1.0) / 100.0).clamp(10.0, 400.0);
        let r = if t <= 66.0 { 255.0 } else { 329.7 * (t - 60.0).powf(-0.1332) };
        let g = if t <= 66.0 { 99.47 * t.ln() - 161.12 } else { 288.12 * (t - 60.0).powf(-0.0755) };
        let b = if t >= 66.0 {
            255.0
        } else if t <= 19.0 {
            0.0
        } else {
            138.52 * (t - 10.0).ln() - 305.04
        };
        Rgb(r.clamp(0.0, 255.0) as u8, g.clamp(0.0, 255.0) as u8, b.clamp(0.0, 255.0) as u8)
    }

    /// From `#rrggbb`.
    pub fn parse(hex: &str) -> Option<Rgb> {
        let h = hex.strip_prefix('#').unwrap_or(hex);
        if h.len() != 6 || !h.is_ascii() {
            return None;
        }
        let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
        Some(Rgb(c(0)?, c(2)?, c(4)?))
    }
}

/// Colours from an encoded image (JPEG or PNG), scaled down first.
pub fn from_image(data: &[u8], k: usize) -> Vec<Rgb> {
    let Ok(img) = image::load_from_memory(data) else { return vec![WARM] };
    let small = img.thumbnail(48, 48).to_rgb8();
    let px: Vec<[u8; 3]> = small.pixels().map(|p| p.0).collect();
    from_pixels(&px, k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_round_trip() {
        for c in [Rgb(255, 0, 0), Rgb(10, 200, 90), Rgb(30, 30, 200), Rgb(255, 255, 255), Rgb(0, 0, 0)] {
            let (h, s, v) = c.hsv();
            let back = Rgb::from_hsv(h, s, v);
            assert!(
                (back.0 as i32 - c.0 as i32).abs() <= 1 && (back.1 as i32 - c.1 as i32).abs() <= 1,
                "{c:?} → {back:?}"
            );
        }
        assert_eq!(Rgb(128, 0, 0).for_bulb(0.5), Rgb(255, 0, 0));
        assert_eq!(Rgb(255, 0, 128).hex(), "#ff0080");
        assert_eq!(Rgb::parse("#ff0080"), Some(Rgb(255, 0, 128)));
        assert_eq!(Rgb::parse("ff0080"), Some(Rgb(255, 0, 128)));
        assert_eq!(Rgb::parse("#ff00"), None);
        // sRGB primaries and white.
        let red = Rgb::from_xy(0.64, 0.33);
        assert!(red.0 == 255 && red.1 < 10 && red.2 < 10, "{red:?}");
        let white = Rgb::from_xy(0.3127, 0.3290);
        assert!(white.0 > 250 && white.1 > 250 && white.2 > 250, "{white:?}");
        let warm = Rgb::from_mired(454.0); // 2200 K
        assert!(warm.0 == 255 && warm.2 < 100, "{warm:?}");
        let cool = Rgb::from_mired(167.0); // 6000 K
        assert!(cool.2 > 230, "{cool:?}");
    }

    #[test]
    fn cover_colours() {
        // Mostly black, a big blue area, a small orange spot, some grey text.
        let mut px = vec![[5u8, 5, 5]; 1000];
        px.extend(vec![[20u8, 60, 200]; 600]);
        px.extend(vec![[240u8, 120, 20]; 150]);
        px.extend(vec![[180u8, 180, 180]; 250]);
        let p = from_pixels(&px, 5);
        assert!(p.len() >= 2, "{p:?}");
        let hues: Vec<f32> = p.iter().map(|c| c.hsv().0).collect();
        assert!(hues.iter().any(|h| (200.0..240.0).contains(h)), "blue in {p:?}");
        assert!(hues.iter().any(|h| (15.0..45.0).contains(h)), "orange in {p:?}");
        assert!(p.iter().all(|c| c.hsv().1 > 0.18), "no greys: {p:?}");
        // A black-and-white cover gives warm white.
        assert_eq!(from_pixels(&[[0, 0, 0], [255, 255, 255], [128, 128, 128]], 3), vec![WARM]);
        assert_eq!(from_image(b"not an image", 3), vec![WARM]);
    }
}
