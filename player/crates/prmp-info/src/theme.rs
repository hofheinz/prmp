//! Colours, text sizes and the small marks all views share.

use crate::canvas::{Canvas, Color, Rect, Style};
use crate::font::Weight;

/// Behind everything: dark blue, nearly black.
pub const NIGHT: Color = Color::hex(0x0b1220);
/// Lower end of the backdrop.
pub const DEEP: Color = Color::hex(0x070c16);
/// Cards on the backdrop.
pub const CARD: Color = Color::hex(0x161f30);
/// A surface on a card (chips, tracks).
pub const RAISED: Color = Color::hex(0x243048);
/// Hairlines.
pub const LINE: Color = Color::hex(0x2c3950);
/// Text that matters.
pub const INK: Color = Color::hex(0xf1f5fb);
/// Labels.
pub const SOFT: Color = Color::hex(0xb0bccf);
/// Side notes.
pub const FAINT: Color = Color::hex(0x8492a8);
/// The selected card, links between a list and its map.
pub const ACCENT: Color = Color::hex(0x5aa9f8);
/// Rain.
pub const RAIN: Color = Color::hex(0x3d97f2);
/// Snow.
pub const SNOW: Color = Color::hex(0xc3d9f5);
/// Sunshine.
pub const SUN: Color = Color::hex(0xffc53d);
/// Good: open, cheapest.
pub const GOOD: Color = Color::hex(0x35b86b);
/// Take care: roadworks.
pub const WARN: Color = Color::hex(0xf29a2e);
/// Serious: closed, live.
pub const BAD: Color = Color::hex(0xe5484d);

/// Running text.
pub const fn regular(size: f32) -> Style {
    Style::new(size, Weight::Regular, INK)
}
/// Labels.
pub const fn medium(size: f32) -> Style {
    Style::new(size, Weight::Medium, INK)
}
/// Titles, values.
pub const fn semi(size: f32) -> Style {
    Style::new(size, Weight::SemiBold, INK)
}
/// Large figures.
pub const fn bold(size: f32) -> Style {
    Style::new(size, Weight::Bold, INK)
}

/// The colour of a temperature in °C: cold blue, mild green-blue, warm
/// yellow, hot red.
pub fn temperature(t: f32) -> Color {
    const RAMP: [(f32, u32); 8] = [
        (-15.0, 0x8b7cf6),
        (-5.0, 0x5b8df8),
        (3.0, 0x4cb8f0),
        (10.0, 0x5fd3b5),
        (17.0, 0xc9d65b),
        (23.0, 0xffc53d),
        (29.0, 0xff8a3d),
        (36.0, 0xee4a4a),
    ];
    ramp(&RAMP, t)
}

/// The colour for `v` between the steps of `ramp` (ordered by value).
pub fn ramp(ramp: &[(f32, u32)], v: f32) -> Color {
    let (first, last) = (ramp[0], ramp[ramp.len() - 1]);
    if v <= first.0 {
        return Color::hex(first.1);
    }
    for w in ramp.windows(2) {
        if v <= w[1].0 {
            return Color::hex(w[0].1).mix(Color::hex(w[1].1), (v - w[0].0) / (w[1].0 - w[0].0));
        }
    }
    Color::hex(last.1)
}

/// The steps of the radar's colours: rain in mm/h, colour, opacity.
pub const RADAR: [(f32, u32, f32); 8] = [
    (0.06, 0x7cc4fb, 0.0),
    (0.2, 0x7cc4fb, 0.55),
    (1.0, 0x3d97f2, 0.85),
    (2.5, 0x2a63d8, 0.92),
    (5.0, 0xf6d743, 0.95),
    (15.0, 0xf5902a, 0.97),
    (40.0, 0xe0393e, 0.98),
    (100.0, 0xb43bd0, 1.0),
];

/// The radar's colour for rain of `v` mm/h.
pub fn radar(v: f32) -> Color {
    if v <= RADAR[0].0 {
        return Color::hex(RADAR[0].1).alpha(0.0);
    }
    for w in RADAR.windows(2) {
        if v <= w[1].0 {
            // Even steps of a scale that covers four powers of ten.
            let t = (v / w[0].0).ln() / (w[1].0 / w[0].0).ln();
            return Color::hex(w[0].1).alpha(w[0].2).mix(Color::hex(w[1].1).alpha(w[1].2), t);
        }
    }
    Color::hex(RADAR[RADAR.len() - 1].1)
}

/// The corners of a card.
pub const RADIUS: f32 = 22.0;

/// A card's surface; with a ring if it is the selected one.
pub fn card(c: &mut Canvas, r: Rect, selected: bool) {
    c.rrect(r, RADIUS, CARD.alpha(0.94));
    if selected {
        c.frame(r.inset(-1.5), RADIUS + 1.5, 5.0, ACCENT);
    }
}

/// A small label on a coloured or raised ground; its width.
pub fn chip(c: &mut Canvas, x: f32, cy: f32, text: &str, size: f32, ground: Color, ink: Color) -> f32 {
    let s = semi(size).color(ink);
    let w = s.width(text) + size * 1.1;
    let h = size * 1.6;
    c.rrect(Rect::new(x, cy - h / 2.0, w, h), h / 2.0, ground);
    c.text_mid(x + w / 2.0, cy, text, &s.center());
    w
}

/// Black or white, whichever reads better on `ground`.
pub fn ink_on(ground: Color) -> Color {
    if ground.luminance() > 0.36 { Color::hex(0x10151f) } else { Color::hex(0xffffff) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_follow_the_value() {
        assert_eq!(temperature(-40.0), Color::hex(0x8b7cf6));
        assert_eq!(temperature(50.0), Color::hex(0xee4a4a));
        assert_eq!(temperature(23.0), Color::hex(0xffc53d));
        assert_eq!(radar(0.0).a, 0);
        assert!(radar(0.1).a > 0 && radar(0.1).a < radar(0.2).a);
        assert_eq!(radar(1.0), Color::hex(0x3d97f2).alpha(0.85));
        assert_eq!(radar(500.0), Color::hex(0xb43bd0));
        assert_eq!(ink_on(SUN), Color::hex(0x10151f));
        assert_eq!(ink_on(BAD), Color::hex(0xffffff));
    }
}
