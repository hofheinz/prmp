//! The embedded fonts, both under the SIL Open Font License and reduced to
//! Latin: Inter (see `data/Inter-LICENSE.txt`), and for the illustrated TV
//! guide Roboto Condensed (`data/RobotoCondensed-LICENSE.txt`). Glyph
//! outlines, widths, kerning and figures of equal width.

use std::collections::HashMap;
use std::sync::OnceLock;
use tiny_skia::PathBuilder;
use ttf_parser::gpos::{PairAdjustment, PositioningSubtable};
use ttf_parser::gsub::{SingleSubstitution, SubstitutionSubtable};
use ttf_parser::{Face, GlyphId, OutlineBuilder, Tag};

/// How heavy the letters are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    /// For running text.
    Regular,
    /// Slightly heavier: labels.
    Medium,
    /// Titles and values.
    SemiBold,
    /// The largest figures.
    Bold,
    /// Narrow, for running text in columns (Roboto Condensed).
    Narrow,
    /// The same, for labels.
    NarrowMedium,
    /// The same, for titles.
    NarrowBold,
    /// The same, for headings.
    NarrowHeavy,
}

/// A font face with what [`layout`] needs, looked up once.
pub struct Font {
    face: Face<'static>,
    /// Digits (and the point and comma) of equal width.
    tabular: HashMap<GlyphId, GlyphId>,
    /// The kerning lookups of the GPOS table.
    kern: Vec<PairAdjustment<'static>>,
}

fn load(data: &'static [u8]) -> Font {
    let face = Face::parse(data, 0).expect("the embedded font is valid");
    let mut tabular = HashMap::new();
    if let Some(gsub) = face.tables().gsub {
        let lookups = gsub.features.into_iter().filter(|f| f.tag == Tag::from_bytes(b"tnum"));
        for index in lookups.flat_map(|f| f.lookup_indices) {
            let Some(lookup) = gsub.lookups.get(index) else { continue };
            for table in lookup.subtables.into_iter::<SubstitutionSubtable>() {
                let SubstitutionSubtable::Single(s) = table else { continue };
                for c in "0123456789.,:-+".chars() {
                    let Some(g) = face.glyph_index(c) else { continue };
                    let Some(i) = s.coverage().get(g) else { continue };
                    let to = match s {
                        SingleSubstitution::Format1 { delta, .. } => Some(GlyphId((g.0 as i32 + delta as i32) as u16)),
                        SingleSubstitution::Format2 { substitutes, .. } => substitutes.get(i),
                    };
                    if let Some(to) = to {
                        tabular.insert(g, to);
                    }
                }
            }
        }
    }
    let mut kern = Vec::new();
    if let Some(gpos) = face.tables().gpos {
        let mut seen = Vec::new();
        let lookups = gpos.features.into_iter().filter(|f| f.tag == Tag::from_bytes(b"kern"));
        for index in lookups.flat_map(|f| f.lookup_indices) {
            if seen.contains(&index) {
                continue;
            }
            seen.push(index);
            let Some(lookup) = gpos.lookups.get(index) else { continue };
            for table in lookup.subtables.into_iter::<PositioningSubtable>() {
                if let PositioningSubtable::Pair(p) = table {
                    kern.push(p);
                }
            }
        }
    }
    Font { face, tabular, kern }
}

/// The face of a weight.
pub fn font(weight: Weight) -> &'static Font {
    static FONTS: [OnceLock<Font>; 8] = [const { OnceLock::new() }; 8];
    let (i, data): (usize, &'static [u8]) = match weight {
        Weight::Regular => (0, include_bytes!("../data/Inter-Regular.ttf")),
        Weight::Medium => (1, include_bytes!("../data/Inter-Medium.ttf")),
        Weight::SemiBold => (2, include_bytes!("../data/Inter-SemiBold.ttf")),
        Weight::Bold => (3, include_bytes!("../data/Inter-Bold.ttf")),
        Weight::Narrow => (4, include_bytes!("../data/RobotoCondensed-Regular.ttf")),
        Weight::NarrowMedium => (5, include_bytes!("../data/RobotoCondensed-Medium.ttf")),
        Weight::NarrowBold => (6, include_bytes!("../data/RobotoCondensed-Bold.ttf")),
        Weight::NarrowHeavy => (7, include_bytes!("../data/RobotoCondensed-ExtraBold.ttf")),
    };
    FONTS[i].get_or_init(|| load(data))
}

impl Font {
    fn kerning(&self, a: GlyphId, b: GlyphId) -> i16 {
        for table in &self.kern {
            let Some(i) = table.coverage().get(a) else { continue };
            let pair = match table {
                PairAdjustment::Format1 { sets, .. } => sets.get(i).and_then(|s| s.get(b)),
                PairAdjustment::Format2 { classes, matrix, .. } => matrix.get((classes.0.get(a), classes.1.get(b))),
            };
            if let Some((first, _)) = pair {
                return first.x_advance;
            }
        }
        0
    }

    /// The height of capital letters, as a share of the font size.
    pub fn cap_height(&self) -> f32 {
        self.face.capital_height().unwrap_or(1490) as f32 / self.face.units_per_em() as f32
    }
}

/// Glyphs in a row, in units of the font size: each with its place.
pub struct Line {
    glyphs: Vec<(GlyphId, f32)>,
    /// The width of the whole line.
    pub width: f32,
}

/// Place the glyphs of `text` next to each other. A character the font
/// does not have becomes its nearest Latin letter, or is left out.
/// `spacing` is added between letters (in units of the font size).
pub fn layout(font: &Font, text: &str, tabular: bool, spacing: f32) -> Line {
    let em = font.face.units_per_em() as f32;
    let mut x = 0.0;
    let mut glyphs: Vec<(GlyphId, f32)> = Vec::with_capacity(text.len());
    for c in text.chars() {
        let c = if c == '\u{a0}' || c == '\u{202f}' || c.is_control() { ' ' } else { c };
        let Some(mut g) = font.face.glyph_index(c).or_else(|| font.face.glyph_index(plain(c)?)) else { continue };
        if tabular && let Some(&t) = font.tabular.get(&g) {
            g = t;
        }
        if let Some(&(last, _)) = glyphs.last() {
            if !tabular {
                x += font.kerning(last, g) as f32 / em;
            }
            x += spacing;
        }
        glyphs.push((g, x));
        x += font.face.glyph_hor_advance(g).unwrap_or(0) as f32 / em;
    }
    Line { glyphs, width: x }
}

/// The letter without its accent, for names with letters outside the
/// embedded part of the font (Latin with the accents of Europe's languages
/// is there; this is for the rest).
fn plain(c: char) -> Option<char> {
    Some(match c {
        'ơ' => 'o',
        'ư' => 'u',
        'ǎ' | 'ạ' | 'ả' | 'ấ' | 'ầ' => 'a',
        'ế' | 'ề' | 'ệ' | 'ẽ' => 'e',
        '‐' | '‑' | '‒' => '-',
        'ẞ' => 'ß',
        'ʼ' | '′' | '´' | '`' => '\'',
        '→' => '>',
        _ => return None,
    })
}

struct Pen<'a> {
    out: &'a mut PathBuilder,
    x: f32,
    y: f32,
    k: f32,
}

impl OutlineBuilder for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.out.move_to(self.x + x * self.k, self.y - y * self.k);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.out.line_to(self.x + x * self.k, self.y - y * self.k);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.out.quad_to(self.x + x1 * self.k, self.y - y1 * self.k, self.x + x * self.k, self.y - y * self.k);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.out.cubic_to(
            self.x + x1 * self.k,
            self.y - y1 * self.k,
            self.x + x2 * self.k,
            self.y - y2 * self.k,
            self.x + x * self.k,
            self.y - y * self.k,
        );
    }
    fn close(&mut self) {
        self.out.close();
    }
}

/// Add the outlines of `line` to `out`, at the baseline (`x`, `y`) in the
/// font size `size`.
pub fn outline(font: &Font, line: &Line, x: f32, y: f32, size: f32, out: &mut PathBuilder) {
    let k = size / font.face.units_per_em() as f32;
    for &(g, at) in &line.glyphs {
        font.face.outline_glyph(g, &mut Pen { out, x: x + at * size, y, k });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_have_widths_and_figures_may_be_equally_wide() {
        let f = font(Weight::Regular);
        assert!(layout(f, "Wetter", false, 0.0).width > layout(f, "Wet", false, 0.0).width);
        let w = |t: &str| layout(f, t, true, 0.0).width;
        assert!((w("1111") - w("8888")).abs() < 1e-4, "{} {}", w("1111"), w("8888"));
        let p = |t: &str| layout(f, t, false, 0.0).width;
        assert!((p("1111") - p("8888")).abs() > 0.05);
        // Pairs such as "To" move together.
        assert!(p("To") < p("T") + p("o") - 0.01, "{} {} {}", p("To"), p("T"), p("o"));
    }

    #[test]
    fn letters_of_german_and_neighbouring_names_are_there() {
        let f = font(Weight::SemiBold);
        for c in "äöüÄÖÜßẞéèêçñøåæœłžščřőűțșßµ€°–—„“”‚‘’…·⁹²³½≈→".chars()
        {
            assert!(f.face.glyph_index(c).or_else(|| f.face.glyph_index(plain(c)?)).is_some(), "{c}");
        }
        // Letters the font does not have disappear rather than showing boxes.
        assert_eq!(layout(f, "中文", false, 0.0).width, 0.0);
        let n = font(Weight::Narrow);
        for c in "äöüÄÖÜßẞéèêçñøåæœłžščřőűțș€°–—„“”‚‘’…·".chars() {
            assert!(n.face.glyph_index(c).or_else(|| n.face.glyph_index(plain(c)?)).is_some(), "{c}");
        }
        let w = |f, t| layout(f, t, false, 0.0).width;
        assert!(w(n, "Nachrichten") < 0.85 * w(font(Weight::Regular), "Nachrichten"));
        // Its figures are equally wide as they are.
        assert!((w(n, "1111") - w(n, "8888")).abs() < 1e-4);
        assert!(w(n, "To") < w(n, "T") + w(n, "o") - 0.01);
    }
}
