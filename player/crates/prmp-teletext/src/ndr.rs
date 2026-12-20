//! NDR Text's web pages (`https://www.ndr.de/public/teletext/N_SS.htm`,
//! no longer linked from ndr.de but still served): a `<pre class="hdr">`
//! with the links to the pages before and after (`kbd_left`,
//! `kbd_right`) and the subpage ("2/4"), then rows 1–24 as lines of a
//! `<pre class="txt">`, runs as `<b class="f<fg> b<bg>">` (colour numbers;
//! no class: white on black). Block mosaics are characters of the site's
//! font: U+E000 plus the six cells, U+E040 plus them for separated ones,
//! the same order as ours. A page that does not exist is a 404.

use crate::page::{COLUMNS, Cell, MOSAIC, Row, SEPARATED};
use crate::web::{WebPage, attribute, fraction, number, page_number, text};

/// The address of a page.
pub fn url(page: u16, sub: u16) -> String {
    format!("https://www.ndr.de/public/teletext/{page}_{sub:02}.htm")
}

/// Read a page; `None` if the HTML has none.
pub fn parse(html: &str) -> Option<WebPage> {
    let start = html.find("<pre class=\"txt\">")? + "<pre class=\"txt\">".len();
    let end = start + html[start..].find("</pre>")?;
    let mut p = WebPage::empty();
    for (i, line) in html[start..end].split('\n').take(24).enumerate() {
        p.rows[i + 1] = parse_row(line);
    }
    if let Some(h) = html.find("<pre class=\"hdr\">") {
        let hdr = &html[h..h + html[h..].find("</pre>").unwrap_or(0)];
        p.prev = page_number(link(hdr, "kbd_left"));
        p.next = page_number(link(hdr, "kbd_right"));
        let plain = text(hdr);
        if let Some((a, b)) = plain.char_indices().find_map(|(i, c)| {
            if c.is_ascii_digit()
                && plain[i..].split_once('/').is_some_and(|(a, _)| a.chars().all(|c| c.is_ascii_digit()))
            {
                fraction(&plain[i..])
            } else {
                None
            }
        }) {
            (p.sub, p.subpages) = (a.max(1), b.max(1));
        }
    }
    Some(p)
}

/// The page an `<a id="…" href="N_SS.htm">` goes to.
fn link(hdr: &str, id: &str) -> Option<u16> {
    let at = hdr.find(&format!("id=\"{id}\""))?;
    let start = hdr[..at].rfind('<')?;
    let tag = &hdr[start..start + hdr[start..].find('>')?];
    number(attribute(tag, "href")?)
}

fn parse_row(line: &str) -> Row {
    let mut row = [Cell::default(); COLUMNS];
    let mut col = 0;
    let mut rest = line;
    while let Some(i) = rest.find("<b") {
        let Some(gt) = rest[i..].find('>') else { break };
        let tag = &rest[i..i + gt];
        if !(tag == "<b" || tag.starts_with("<b ")) {
            rest = &rest[i + gt + 1..];
            continue;
        }
        let (mut fg, mut bg) = (7, 0);
        for c in attribute(tag, "class").unwrap_or("").split_whitespace() {
            let digit = |s: &str| s.parse::<u8>().ok().filter(|v| *v < 8);
            if let Some(v) = c.strip_prefix('f').and_then(digit) {
                fg = v;
            } else if let Some(v) = c.strip_prefix('b').and_then(digit) {
                bg = v;
            }
        }
        let inner = &rest[i + gt + 1..];
        let end = inner.find("</b>").unwrap_or(inner.len());
        for ch in text(&inner[..end]).chars() {
            if col >= COLUMNS {
                break;
            }
            row[col] = Cell { ch: font_char(ch), fg, bg, flags: 0 };
            col += 1;
        }
        rest = &inner[end..];
    }
    row
}

/// A character of the site's font as ours.
fn font_char(ch: char) -> char {
    let c = u32::from(ch);
    let m = match c {
        0xe000..=0xe03f => MOSAIC + (c - 0xe000),
        0xe040..=0xe07f => SEPARATED + (c - 0xe040),
        _ => return ch,
    };
    char::from_u32(m).unwrap_or(' ')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::mosaic_cells;

    /// The markup of the web view (December 2026), with text of our own.
    const PAGE: &str = "<!DOCTYPE html>\n<html><body><div class=\"ttx\">
<pre class=\"hdr\"> <a id=\"kbd_left\" href=\"240_01.htm\">&#8592;</a><span id=\"pg\">241</span><a id=\"kbd_right\" href=\"242_01.htm\">&#8594;</a> <a id=\"kbd_minus\" href=\"241_01.htm\">-</a>2/4<a id=\"kbd_plus\" href=\"241_03.htm\">+</a>   NDR Text  <span id=\"date\"></span></pre>
<pre class=\"txt\"><b> </b><b class=\"f4 b7\">\u{e03f}\u{e041}</b>
<b class=\"f6\"> Ein Test &amp; mehr ... <a href=\"183_01.htm\">183</a></b>
<b> </b><b class=\"b4\">  Gr\u{fc}\u{df}e  </b>
</pre></div></body></html>";

    #[test]
    fn reads_the_web_view() {
        let p = parse(PAGE).unwrap();
        assert_eq!((p.sub, p.subpages, p.prev, p.next), (2, 4, Some(240), Some(242)));
        let r1 = &p.rows[1];
        assert_eq!((r1[0].ch, r1[0].bg), (' ', 0));
        assert_eq!(mosaic_cells(r1[1].ch), Some((0x3f, false)));
        assert_eq!(mosaic_cells(r1[2].ch), Some((0x01, true)));
        assert_eq!((r1[1].fg, r1[1].bg), (4, 7));
        let t: String = p.rows[2].iter().map(|c| c.ch).collect();
        assert_eq!(t.trim_end(), " Ein Test & mehr ... 183");
        assert_eq!(p.rows[2][1].fg, 6);
        let t3: String = p.rows[3][3..8].iter().map(|c| c.ch).collect();
        assert_eq!(t3, "Grüße");
        assert_eq!((p.rows[3][3].fg, p.rows[3][3].bg), (7, 4));
        assert!(p.rows[4].iter().all(|c| c.ch == ' '));
        assert!(parse("<html>Not found</html>").is_none());
        assert_eq!(url(100, 1), "https://www.ndr.de/public/teletext/100_01.htm");
    }
}
