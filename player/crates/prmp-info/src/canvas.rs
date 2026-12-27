//! Drawing on a picture: shapes, colour runs and text.
//!
//! Coordinates are those of a 1920×1080 picture, whatever the real size
//! ([`Canvas::new`]'s `scale`): the pages are laid out once and drawn as
//! sharply as the picture allows.

use crate::font::{self, Weight};
use tiny_skia::{
    BlendMode, Color as SkColor, FillRule, GradientStop, IntSize, LineCap, LineJoin, LinearGradient, Paint, Path,
    PathBuilder, Pixmap, PixmapPaint, Point, RadialGradient, Rect as SkRect, Shader, SpreadMode, Stroke, StrokeDash,
    Transform,
};

/// A colour with transparency.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
    /// 255 is opaque.
    pub a: u8,
}

impl Color {
    /// `0xRRGGBB`, opaque.
    pub const fn hex(v: u32) -> Color {
        Color { r: (v >> 16) as u8, g: (v >> 8) as u8, b: v as u8, a: 255 }
    }

    /// The same colour with this share (0 to 1) of its opacity.
    pub fn alpha(self, a: f32) -> Color {
        Color { a: (self.a as f32 * a.clamp(0.0, 1.0)).round() as u8, ..self }
    }

    /// Between this colour (0) and `to` (1).
    pub fn mix(self, to: Color, t: f32) -> Color {
        let t = t.clamp(0.0, 1.0);
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Color { r: m(self.r, to.r), g: m(self.g, to.g), b: m(self.b, to.b), a: m(self.a, to.a) }
    }

    /// How bright it looks, 0 to 1.
    pub fn luminance(self) -> f32 {
        let l = |c: u8| {
            let c = c as f32 / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * l(self.r) + 0.7152 * l(self.g) + 0.0722 * l(self.b)
    }

    fn sk(self) -> SkColor {
        SkColor::from_rgba8(self.r, self.g, self.b, self.a)
    }
}

/// A rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub w: f32,
    /// Height.
    pub h: f32,
}

impl Rect {
    /// From the left and top edges, width and height.
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }
    /// The right edge.
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    /// The bottom edge.
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    /// The middle, from left to right.
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    /// The middle, from top to bottom.
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    /// Smaller by `d` on each side.
    pub fn inset(&self, d: f32) -> Rect {
        Rect::new(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d)
    }
    /// The upper `h`, and what is left below a gap.
    pub fn split_top(&self, h: f32, gap: f32) -> (Rect, Rect) {
        (Rect::new(self.x, self.y, self.w, h), Rect::new(self.x, self.y + h + gap, self.w, self.h - h - gap))
    }
    /// The left `w`, and what is left after a gap.
    pub fn split_left(&self, w: f32, gap: f32) -> (Rect, Rect) {
        (Rect::new(self.x, self.y, w, self.h), Rect::new(self.x + w + gap, self.y, self.w - w - gap, self.h))
    }
    /// `n` columns of equal width with a gap between them.
    pub fn columns(&self, n: usize, gap: f32) -> Vec<Rect> {
        let w = (self.w - gap * (n.max(1) - 1) as f32) / n.max(1) as f32;
        (0..n).map(|i| Rect::new(self.x + i as f32 * (w + gap), self.y, w, self.h)).collect()
    }
}

/// Which point of a text its place names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    /// Its left end.
    Left,
    /// Its middle.
    Center,
    /// Its right end.
    Right,
}

/// How a text looks.
#[derive(Debug, Clone, Copy)]
pub struct Style {
    /// Font size.
    pub size: f32,
    /// How heavy.
    pub weight: Weight,
    /// Colour.
    pub color: Color,
    /// Figures of equal width, for columns and clocks.
    pub tabular: bool,
    /// Where it stands.
    pub align: Align,
    /// Extra space between letters, in units of the size.
    pub spacing: f32,
}

impl Style {
    /// Left-aligned text.
    pub const fn new(size: f32, weight: Weight, color: Color) -> Style {
        Style { size, weight, color, tabular: false, align: Align::Left, spacing: 0.0 }
    }
    /// Centred on its place.
    pub const fn center(mut self) -> Style {
        self.align = Align::Center;
        self
    }
    /// Ending at its place.
    pub const fn right(mut self) -> Style {
        self.align = Align::Right;
        self
    }
    /// With figures of equal width.
    pub const fn tabular(mut self) -> Style {
        self.tabular = true;
        self
    }
    /// In another colour.
    pub const fn color(mut self, c: Color) -> Style {
        self.color = c;
        self
    }
    /// In another size.
    pub const fn size(mut self, s: f32) -> Style {
        self.size = s;
        self
    }
    /// In another weight.
    pub const fn weight(mut self, w: Weight) -> Style {
        self.weight = w;
        self
    }

    /// How wide `text` is.
    pub fn width(&self, text: &str) -> f32 {
        font::layout(font::font(self.weight), text, self.tabular, self.spacing).width * self.size
    }

    /// `text`, cut with an ellipsis if it is wider than `max`.
    pub fn fit(&self, text: &str, max: f32) -> String {
        if self.width(text) <= max {
            return text.to_owned();
        }
        let chars: Vec<char> = text.chars().collect();
        let (mut lo, mut hi) = (0, chars.len());
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            let t: String = chars[..mid].iter().collect::<String>().trim_end().to_owned() + "…";
            if self.width(&t) <= max { lo = mid } else { hi = mid - 1 }
        }
        if lo == 0 {
            return String::new();
        }
        let t: String = chars[..lo].iter().collect();
        t.trim_end_matches([' ', ',', '-', '–', '(', '/']).to_owned() + "…"
    }

    /// `text` in lines no wider than `max`, at most `lines` of them; what
    /// does not fit is cut with an ellipsis.
    pub fn wrap(&self, text: &str, max: f32, lines: usize) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for para in text.lines() {
            let mut line = String::new();
            for word in para.split_whitespace() {
                let longer = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
                if line.is_empty() || self.width(&longer) <= max {
                    line = longer;
                } else {
                    out.push(std::mem::replace(&mut line, word.to_owned()));
                }
            }
            if !line.is_empty() {
                out.push(line);
            }
        }
        if out.len() > lines {
            let rest = out[lines.saturating_sub(1)..].join(" ");
            out.truncate(lines.saturating_sub(1));
            if lines > 0 {
                out.push(rest);
            }
        }
        out.iter().map(|l| self.fit(l, max)).collect()
    }
}

/// A picture being drawn.
#[derive(Clone)]
pub struct Canvas {
    pm: Pixmap,
    scale: f32,
}

fn paint(shader: Shader<'_>) -> Paint<'_> {
    Paint { shader, anti_alias: true, ..Paint::default() }
}

fn stops(s: &[(f32, Color)]) -> Vec<GradientStop> {
    s.iter().map(|(p, c)| GradientStop::new(*p, c.sk())).collect()
}

/// A path of straight lines.
pub fn polyline(points: &[(f32, f32)], close: bool) -> Option<Path> {
    let mut p = PathBuilder::new();
    let (first, rest) = points.split_first()?;
    p.move_to(first.0, first.1);
    for q in rest {
        p.line_to(q.0, q.1);
    }
    if close {
        p.close();
    }
    p.finish()
}

/// A smooth curve through the points that does not overshoot between them
/// (monotone cubic interpolation): the maximum drawn is the maximum of the
/// data. The points' `x` must increase.
pub fn curve(points: &[(f32, f32)], out: &mut PathBuilder, connect: bool) {
    let n = points.len();
    let Some(&(x0, y0)) = points.first() else { return };
    if connect {
        out.line_to(x0, y0)
    } else {
        out.move_to(x0, y0)
    }
    if n == 2 {
        out.line_to(points[1].0, points[1].1);
    }
    if n < 3 {
        return;
    }
    let slope: Vec<f32> = points.windows(2).map(|w| (w[1].1 - w[0].1) / (w[1].0 - w[0].0).max(1e-3)).collect();
    let mut m = vec![0.0f32; n];
    m[0] = slope[0];
    m[n - 1] = slope[n - 2];
    for i in 1..n - 1 {
        let (a, b) = (slope[i - 1], slope[i]);
        m[i] = if a * b <= 0.0 { 0.0 } else { 2.0 * a * b / (a + b) };
    }
    for i in 0..n - 1 {
        let (p, q) = (points[i], points[i + 1]);
        let h = (q.0 - p.0) / 3.0;
        out.cubic_to(p.0 + h, p.1 + m[i] * h, q.0 - h, q.1 - m[i + 1] * h, q.0, q.1);
    }
}

/// The outline of a rectangle with round corners (`r` may differ between
/// the upper and the lower ones).
pub fn round_rect(r: Rect, top: f32, bottom: f32) -> Option<Path> {
    let max = (r.w.min(r.h) / 2.0).max(0.0);
    let (t, b) = (top.min(max), bottom.min(max));
    let mut p = PathBuilder::new();
    const K: f32 = 0.552_284_8;
    p.move_to(r.x + t, r.y);
    p.line_to(r.right() - t, r.y);
    let k = t * (1.0 - K);
    p.cubic_to(r.right() - k, r.y, r.right(), r.y + k, r.right(), r.y + t);
    p.line_to(r.right(), r.bottom() - b);
    let k = b * (1.0 - K);
    p.cubic_to(r.right(), r.bottom() - k, r.right() - k, r.bottom(), r.right() - b, r.bottom());
    p.line_to(r.x + b, r.bottom());
    p.cubic_to(r.x + k, r.bottom(), r.x, r.bottom() - k, r.x, r.bottom() - b);
    p.line_to(r.x, r.y + t);
    let k = t * (1.0 - K);
    p.cubic_to(r.x, r.y + k, r.x + k, r.y, r.x + t, r.y);
    p.close();
    p.finish()
}

impl Canvas {
    /// An empty (transparent) picture of `width`×`height` pixels, in which
    /// one unit is `scale` pixels.
    pub fn new(width: u32, height: u32, scale: f32) -> Canvas {
        Canvas { pm: Pixmap::new(width.max(1), height.max(1)).expect("the size is not zero"), scale }
    }

    /// Pixels per unit.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Size in pixels.
    pub fn size(&self) -> (u32, u32) {
        (self.pm.width(), self.pm.height())
    }

    fn at(&self) -> Transform {
        Transform::from_scale(self.scale, self.scale)
    }

    /// Fill a path.
    pub fn fill(&mut self, path: &Path, c: Color) {
        let t = self.at();
        self.pm.fill_path(path, &paint(Shader::SolidColor(c.sk())), FillRule::Winding, t, None);
    }

    /// Fill a path with colours running from `from` to `to`.
    pub fn fill_gradient(&mut self, path: &Path, from: (f32, f32), to: (f32, f32), colors: &[(f32, Color)]) {
        let shader = LinearGradient::new(
            Point::from_xy(from.0, from.1),
            Point::from_xy(to.0, to.1),
            stops(colors),
            SpreadMode::Pad,
            Transform::identity(),
        );
        let t = self.at();
        if let Some(s) = shader {
            self.pm.fill_path(path, &paint(s), FillRule::Winding, t, None);
        }
    }

    /// Fill a path with colours running outwards from `center`.
    pub fn fill_radial(&mut self, path: &Path, center: (f32, f32), radius: f32, colors: &[(f32, Color)]) {
        let c = Point::from_xy(center.0, center.1);
        let shader = RadialGradient::new(c, 0.0, c, radius, stops(colors), SpreadMode::Pad, Transform::identity());
        let t = self.at();
        if let Some(s) = shader {
            self.pm.fill_path(path, &paint(s), FillRule::Winding, t, None);
        }
    }

    /// Draw along a path, with round ends.
    pub fn stroke(&mut self, path: &Path, width: f32, c: Color) {
        self.stroke_with(path, width, Shader::SolidColor(c.sk()), None);
    }

    /// Draw along a path in dashes (`on`, `off`).
    pub fn stroke_dashed(&mut self, path: &Path, width: f32, c: Color, on: f32, off: f32) {
        self.stroke_with(path, width, Shader::SolidColor(c.sk()), StrokeDash::new(vec![on, off], 0.0));
    }

    /// Draw along a path with colours running from `from` to `to`.
    pub fn stroke_gradient(
        &mut self,
        path: &Path,
        width: f32,
        from: (f32, f32),
        to: (f32, f32),
        colors: &[(f32, Color)],
    ) {
        let shader = LinearGradient::new(
            Point::from_xy(from.0, from.1),
            Point::from_xy(to.0, to.1),
            stops(colors),
            SpreadMode::Pad,
            Transform::identity(),
        );
        if let Some(s) = shader {
            self.stroke_with(path, width, s, None);
        }
    }

    fn stroke_with(&mut self, path: &Path, width: f32, shader: Shader<'_>, dash: Option<StrokeDash>) {
        let line_cap = if dash.is_some() { LineCap::Butt } else { LineCap::Round };
        let stroke = Stroke { width, line_cap, line_join: LineJoin::Round, dash, ..Stroke::default() };
        let t = self.at();
        self.pm.stroke_path(path, &paint(shader), &stroke, t, None);
    }

    /// A filled rectangle.
    pub fn rect(&mut self, r: Rect, c: Color) {
        let t = self.at();
        if let Some(q) = SkRect::from_xywh(r.x, r.y, r.w, r.h) {
            self.pm.fill_rect(q, &paint(Shader::SolidColor(c.sk())), t, None);
        }
    }

    /// A filled rectangle with round corners.
    pub fn rrect(&mut self, r: Rect, radius: f32, c: Color) {
        if let Some(p) = round_rect(r, radius, radius) {
            self.fill(&p, c);
        }
    }

    /// The outline of a rectangle with round corners.
    pub fn frame(&mut self, r: Rect, radius: f32, width: f32, c: Color) {
        if let Some(p) = round_rect(r, radius, radius) {
            self.stroke(&p, width, c);
        }
    }

    /// A filled circle.
    pub fn circle(&mut self, x: f32, y: f32, r: f32, c: Color) {
        if let Some(p) = PathBuilder::from_circle(x, y, r) {
            self.fill(&p, c);
        }
    }

    /// The outline of a circle.
    pub fn ring(&mut self, x: f32, y: f32, r: f32, width: f32, c: Color) {
        if let Some(p) = PathBuilder::from_circle(x, y, r) {
            self.stroke(&p, width, c);
        }
    }

    /// A straight line.
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), width: f32, c: Color) {
        if let Some(p) = polyline(&[a, b], false) {
            self.stroke(&p, width, c);
        }
    }

    /// Text at the baseline (`x`, `y`); the width drawn.
    pub fn text(&mut self, x: f32, y: f32, text: &str, s: &Style) -> f32 {
        let f = font::font(s.weight);
        let line = font::layout(f, text, s.tabular, s.spacing);
        let w = line.width * s.size;
        let x = match s.align {
            Align::Left => x,
            Align::Center => x - w / 2.0,
            Align::Right => x - w,
        };
        let mut p = PathBuilder::new();
        font::outline(f, &line, x, y, s.size, &mut p);
        if let Some(p) = p.finish() {
            self.fill(&p, s.color);
        }
        w
    }

    /// Text whose capital letters stand in the middle of `y`.
    pub fn text_mid(&mut self, x: f32, y: f32, text: &str, s: &Style) -> f32 {
        self.text(x, y + s.size * font::font(s.weight).cap_height() / 2.0, text, s)
    }

    /// Text with an outline in `halo` around it, readable on a map.
    pub fn text_halo(&mut self, x: f32, y: f32, text: &str, s: &Style, halo: Color, width: f32) {
        let f = font::font(s.weight);
        let line = font::layout(f, text, s.tabular, s.spacing);
        let w = line.width * s.size;
        let x = match s.align {
            Align::Left => x,
            Align::Center => x - w / 2.0,
            Align::Right => x - w,
        };
        let mut p = PathBuilder::new();
        font::outline(f, &line, x, y, s.size, &mut p);
        if let Some(p) = p.finish() {
            self.stroke(&p, width * 2.0, halo);
            self.fill(&p, s.color);
        }
    }

    /// Several lines of text, `leading` apart; the `y` below the last.
    pub fn lines(&mut self, x: f32, y: f32, lines: &[String], s: &Style, leading: f32) -> f32 {
        let mut y = y;
        for l in lines {
            self.text(x, y, l, s);
            y += leading;
        }
        y
    }

    /// Put another picture (of the same scale) with its corner at (`x`, `y`)
    /// units.
    pub fn draw(&mut self, other: &Canvas, x: f32, y: f32) {
        let (px, py) = ((x * self.scale).round() as i32, (y * self.scale).round() as i32);
        self.pm.draw_pixmap(px, py, other.pm.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }

    /// Make the corners of the whole picture round (radius in units).
    pub fn round_corners(&mut self, radius: f32) {
        let (w, h) = self.size();
        let r = Rect::new(0.0, 0.0, w as f32 / self.scale, h as f32 / self.scale);
        let Some(p) = round_rect(r, radius, radius) else { return };
        let mut mask = Pixmap::new(w, h).expect("the size is not zero");
        let white = paint(Shader::SolidColor(SkColor::WHITE));
        mask.fill_path(&p, &white, FillRule::Winding, self.at(), None);
        let pp = PixmapPaint { blend_mode: BlendMode::DestinationIn, ..PixmapPaint::default() };
        self.pm.draw_pixmap(0, 0, mask.as_ref(), &pp, Transform::identity(), None);
    }

    /// The pixels, for writing them directly: red, green, blue, opacity;
    /// the colours already multiplied by the opacity.
    pub fn pixels(&mut self) -> &mut [u8] {
        self.pm.data_mut()
    }

    /// The pixels as [`Canvas::pixels`] gives them.
    pub fn data(&self) -> &[u8] {
        self.pm.data()
    }

    /// The picture as a PNG file.
    pub fn png(&self) -> Vec<u8> {
        self.pm.encode_png().unwrap_or_default()
    }

    /// The pixels as mpv's `overlay-add` takes them (`bgra`): blue, green,
    /// red, opacity, the colours multiplied by the opacity.
    pub fn bgra(&self) -> Vec<u8> {
        let mut out = self.pm.data().to_vec();
        for p in out.as_chunks_mut::<4>().0 {
            p.swap(0, 2);
        }
        out
    }

    /// An opaque picture from its colours (red, green and blue of each
    /// pixel); `None` if they are not `width` × `height`.
    pub fn from_rgb(rgb: &[u8], width: u32, height: u32) -> Option<Canvas> {
        let data: Vec<u8> = rgb.as_chunks::<3>().0.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
        Canvas::from_pixels(data, width, height, 1.0)
    }

    /// A picture from pixels as [`Canvas::pixels`] gives them.
    pub fn from_pixels(data: Vec<u8>, width: u32, height: u32, scale: f32) -> Option<Canvas> {
        Some(Canvas { pm: Pixmap::from_vec(data, IntSize::from_wh(width, height)?)?, scale })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Style = Style::new(30.0, Weight::Regular, Color::hex(0xffffff));

    #[test]
    fn text_is_cut_and_wrapped_to_a_width() {
        assert_eq!(S.fit("kurz", 500.0), "kurz");
        let t = S.fit("ein ziemlich langer Text", 200.0);
        assert!(t.ends_with('…') && S.width(&t) <= 200.0, "{t}");
        assert_eq!(S.fit("Text", 3.0), "");
        let l = S.wrap("eins zwei drei vier fünf sechs sieben", 200.0, 2);
        assert_eq!(l.len(), 2);
        assert!(l.iter().all(|t| S.width(t) <= 200.0) && l[1].ends_with('…'), "{l:?}");
        assert_eq!(S.wrap("a\n\nb", 200.0, 5), ["a", "b"]);
    }

    #[test]
    fn a_curve_stays_within_its_points() {
        let pts = [(0.0, 10.0), (10.0, 50.0), (20.0, 50.0), (30.0, 5.0), (40.0, 5.0)];
        let mut p = PathBuilder::new();
        curve(&pts, &mut p, false);
        let b = p.finish().unwrap().bounds();
        assert!(b.top() >= 4.9 && b.bottom() <= 50.1, "{b:?}");
    }

    #[test]
    fn pixels_have_the_scale_and_the_order_mpv_wants() {
        let mut c = Canvas::new(20, 10, 0.5);
        c.rect(Rect::new(0.0, 0.0, 20.0, 20.0), Color::hex(0xff0000).alpha(0.5));
        let d = c.bgra();
        // Half red over nothing: blue 0, green 0, red as strong as opacity.
        assert_eq!((d[0], d[1]), (0, 0));
        assert!((126..=129).contains(&d[2]) && d[2] == d[3], "{:?}", &d[..4]);
        // The right half is empty.
        assert_eq!(&d[15 * 4..16 * 4], [0, 0, 0, 0]);
        assert!(c.png().starts_with(b"\x89PNG"));
        // A photo with round corners.
        let mut p = Canvas::from_rgb(&[10, 20, 30].repeat(8 * 4), 8, 4).unwrap();
        p.round_corners(3.0);
        // Its corner is nearly gone, the middle of the edge as it was.
        assert!(p.data()[3] < 80, "{:?}", &p.data()[..4]);
        assert_eq!(p.data()[4 * 4..5 * 4], [10, 20, 30, 255]);
        assert!(Canvas::from_rgb(&[1, 2, 3], 2, 1).is_none());
    }
}
