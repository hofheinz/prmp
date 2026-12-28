//! What is written over a photo of a slideshow.

use super::toast_at;
use crate::canvas::{Canvas, Color, Rect, round_rect};
use crate::theme;

/// The strip at the lower edge that [`words`] fills, in units.
const STRIP: f32 = 340.0;
/// Free at the edges.
const EDGE: f32 = 64.0;

/// A message on a photo: its label, its text and a level for a bar.
pub type Toast<'a> = (&'a str, &'a str, Option<u8>);

/// Words for the lower edge of a screen of `w` × `h` pixels: a photo's
/// caption, a line with its details in small letters, and a message above
/// them. The strip of pixels they are in, else empty, as wide as the screen;
/// `None`: there is nothing to say.
pub fn words(w: u32, h: u32, caption: &str, details: &str, message: Option<Toast>) -> Option<Canvas> {
    if caption.is_empty() && details.is_empty() && message.is_none() {
        return None;
    }
    let k = h as f32 / super::HEIGHT;
    let mut c = Canvas::new(w, (STRIP * k).round() as u32, k);
    let width = w as f32 / k;
    let (large, small) = (theme::semi(38.0).center(), theme::medium(24.0).center().color(Color::hex(0xe3e8f0)));
    let lines = large.wrap(caption, width - 4.0 * EDGE, 2);
    let lines: &[String] = if caption.is_empty() { &[] } else { &lines };
    let mut y = STRIP - EDGE;
    let high = lines.len() as f32 * 50.0 + if details.is_empty() { 0.0 } else { 40.0 };
    if high > 0.0 {
        // Darker towards the edge, so that the words stand out from a
        // bright picture.
        let r = Rect::new(0.0, STRIP - EDGE - high - 70.0, width, EDGE + high + 70.0);
        if let Some(p) = round_rect(r, 0.0, 0.0) {
            let dark = [(0.0, Color::hex(0).alpha(0.0)), (1.0, Color::hex(0).alpha(0.72))];
            c.fill_gradient(&p, (0.0, r.y), (0.0, r.bottom()), &dark);
        }
    }
    if !details.is_empty() {
        c.text(width / 2.0, y, &small.fit(details, width - 2.0 * EDGE), &small);
        y -= 46.0;
    }
    for l in lines.iter().rev() {
        c.text(width / 2.0, y, l, &large);
        y -= 50.0;
    }
    if let Some((label, text, level)) = message {
        toast_at(&mut c, 8.0, label, text, level);
    }
    Some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_at_the_lower_edge() {
        assert!(words(1920, 1080, "", "", None).is_none());
        let bright = |c: &Canvas, from: f32, to: f32| {
            let (w, h) = c.size();
            let rows = c.data()[..].chunks(w as usize * 4).enumerate();
            let rows = rows.filter(|(y, _)| (from..to).contains(&(*y as f32 / h as f32)));
            rows.flat_map(|r| r.1.chunks(4)).filter(|p| p[0] > 180).count()
        };
        let c = words(3840, 2160, "On the way to the beach", "12 / 48", None).unwrap();
        assert_eq!(c.size(), (3840, 680));
        assert!(bright(&c, 0.6, 1.0) > 1000 && bright(&c, 0.0, 0.5) == 0);
        // The lowest rows stay free of words.
        assert_eq!(bright(&c, 0.85, 1.0), 0);
        let c = words(1920, 1080, "", "", Some(("VOLUME", "40 %", Some(40)))).unwrap();
        assert!(bright(&c, 0.0, 0.4) > 500 && bright(&c, 0.45, 1.0) == 0);
        // A long caption takes two lines, no more.
        words(1280, 720, &"long words ".repeat(60), "x", None).unwrap();
    }
}
