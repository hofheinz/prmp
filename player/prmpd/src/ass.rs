//! Drawing with ASS events for mpv's `osd-overlay`: rectangles and lines of
//! text on a canvas that mpv scales to the screen. The TV guide as a list
//! ([`crate::screen_guide`]), the cards ([`crate::video::card`]) and teletext
//! are drawn so; whole pages have a canvas of their own (`prmp-info`).

/// The canvas of the guide and the cards.
pub const WIDTH: i32 = 1920;
pub const HEIGHT: i32 = 1080;

// Colours, as ASS has them: blue, green, red.
pub const WHITE: &str = "FFFFFF";
pub const LIGHT: &str = "D8D8D8";
pub const GREY: &str = "A0A0A0";
pub const ACCENT: &str = "00C8FF";
pub const PANEL: &str = "100C0A";
pub const PANEL_ALPHA: &str = "0C";
/// The remote's colour keys.
pub const GREEN: &str = "50BE3C";
pub const YELLOW: &str = "28C8F0";
pub const BLUE: &str = "FF8C50";
pub const RED: &str = "4D48E5";

#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Text at (`x`, `y`) (vertically centred there), in colour `c` (BGR),
/// clipped to the columns `clip` if given.
#[allow(clippy::too_many_arguments)]
pub fn text(x: i32, y: i32, align: Align, size: u32, c: &str, s: &str, clip: Option<(i32, i32)>, bold: bool) -> String {
    runs(x, y, align, size, &[(c, bold, s)], clip)
}

/// The same with several parts, each in its colour, bold or not.
pub fn runs(x: i32, y: i32, align: Align, size: u32, parts: &[(&str, bool, &str)], clip: Option<(i32, i32)>) -> String {
    let an = match align {
        Align::Left => 4,
        Align::Center => 5,
        Align::Right => 6,
    };
    let clip = clip.map(|(a, b)| format!("\\clip({a},{},{b},{})", y - 40, y + 40)).unwrap_or_default();
    let mut out = String::new();
    for (i, (c, bold, s)) in parts.iter().enumerate() {
        let b = u8::from(*bold);
        if i == 0 {
            out = format!(
                "{{\\an{an}\\pos({x},{y}){clip}\\fs{size}\\b{b}\\q2\\bord1.5\\shad0\\3c&H000000&\\1c&H{c}&\\1a&H00&}}"
            );
        } else if !s.is_empty() {
            out.push_str(&format!("{{\\b{b}\\1c&H{c}&}}"));
        }
        out.push_str(&esc(s));
    }
    out
}

/// A filled rectangle; `alpha` 00 is opaque, FF invisible.
pub fn rect(x0: i32, y0: i32, x1: i32, y1: i32, c: &str, alpha: &str) -> String {
    format!(
        "{{\\an7\\pos(0,0)\\bord0\\shad0\\1c&H{c}&\\1a&H{alpha}&\\p1}}m {x0} {y0} l {x1} {y0} l {x1} {y1} l {x0} {y1}{{\\p0}}"
    )
}

/// Text for an ASS event: no override blocks or line breaks from outside.
pub fn esc(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '{' => '(',
            '}' => ')',
            '\\' => '/',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect()
}

/// At most `n` characters, else cut with "…".
pub fn cut(s: &str, n: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= n {
        return s.to_string();
    }
    let mut t: String = s.chars().take(n.saturating_sub(1)).collect();
    t = t.trim_end().to_string();
    t.push('…');
    t
}
