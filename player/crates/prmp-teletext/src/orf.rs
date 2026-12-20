//! ORF TELETEXT's web pages (`https://text.orf.at/channel/<channel>/page/N/S.html`):
//! rows 1–24 as `<div class='line'>`, each a series of
//! `<div class="run" data-fg="…" data-bg="…" data-length="…">` (colour
//! names; a mosaic run has `data-fg="G<colour>"` and its G1 code in
//! `data-charcode="7Ch"`). A menu links the pages before and after
//! (`class="pp"`, `class="np"`) and the next subpage (`class="ns"`),
//! and names the page shown ("ORF 1: 100.2"). A page that does not exist
//! is a 404.

use crate::page::{COLUMNS, Cell, Row, mosaic};
use crate::web::{WebPage, attribute, colour_name, number, page_number, text};

/// The address of a page of a channel (`orf1`, `orf2`, `orfiii`, `sportplus`).
pub fn url(channel: &str, page: u16, sub: u16) -> String {
    format!("https://text.orf.at/channel/{channel}/page/{page}/{sub}.html")
}

/// Read page `page`; `None` if the HTML shows no page or another one.
pub fn parse(html: &str, page: u16) -> Option<WebPage> {
    let i = html.find("class=\"currentpage\">")? + "class=\"currentpage\">".len();
    let current = text(&html[i..i + html[i..].find('<')?]);
    let (shown, sub) = current.rsplit(' ').next()?.split_once('.')?;
    if number(shown) != Some(page) {
        return None;
    }
    let start = html.find("id=\"pagewrapper\"")?;
    let mut p = WebPage::empty();
    for (row, line) in p.rows.iter_mut().skip(1).zip(html[start..].split("<div class='line'>").skip(1)).take(24) {
        *row = parse_row(line);
    }
    p.sub = number(sub).unwrap_or(1).max(1);
    // The site does not say how many subpages there are: as far as the
    // next one.
    p.subpages = if menu_link(html, "ns").is_some() { p.sub + 1 } else { p.sub };
    p.prev = page_number(menu_link(html, "pp"));
    p.next = page_number(menu_link(html, "np"));
    Some(p)
}

/// The page a menu link goes to (`/channel/…/page/N/S.html`); none for
/// an empty link.
fn menu_link(html: &str, class: &str) -> Option<u16> {
    let at = html.find(&format!("<a class=\"{class}\""))?;
    let tag = &html[at..at + html[at..].find('>')?];
    let href = attribute(tag, "href")?;
    let i = href.find("/page/")?;
    number(&href[i + "/page/".len()..])
}

fn parse_row(line: &str) -> Row {
    let mut row = [Cell::default(); COLUMNS];
    let mut col = 0;
    let mut rest = line;
    while let Some(i) = rest.find("<div class=\"run\"") {
        let Some(gt) = rest[i..].find('>') else { break };
        let tag = &rest[i..i + gt];
        let inner = &rest[i + gt + 1..];
        let end = inner.find("</div>").unwrap_or(inner.len());
        rest = &inner[end..];
        let length: usize = attribute(tag, "data-length").and_then(|l| l.parse().ok()).unwrap_or(0);
        if length == 0 {
            continue;
        }
        let fg_name = attribute(tag, "data-fg").unwrap_or("white");
        let fg = colour_name(fg_name.trim_start_matches('G')).unwrap_or(7);
        let bg = attribute(tag, "data-bg").and_then(colour_name).unwrap_or(0);
        let code = attribute(tag, "data-charcode")
            .and_then(|c| c.get(..2))
            .and_then(|h| u8::from_str_radix(h, 16).ok())
            .filter(|_| fg_name.starts_with('G'));
        let content = &inner[..end];
        // A link's text for screen readers comes with the one shown.
        let content = match content.find("aria-hidden=\"true\"") {
            Some(a) if content.contains("sr-only") => {
                let shown = &content[a..];
                &shown[shown.find('>').map(|g| g + 1).unwrap_or(0)..]
            }
            _ => content,
        };
        let t: Vec<char> = text(content).chars().take(length).collect();
        // Short text is right-aligned in its run.
        let pad = length - t.len();
        for k in 0..length {
            if col >= COLUMNS {
                break;
            }
            let ch = match code {
                Some(code) => mosaic(code, false),
                None if k < pad => ' ',
                None => t[k - pad],
            };
            row[col] = Cell { ch, fg, bg, flags: 0 };
            col += 1;
        }
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::mosaic_cells;

    /// The markup of the web view (December 2026), with text of our own.
    const PAGE: &str = r#"<html><body><div class="menu">
<a class="pp" href="/channel/orf1/page/100/1.html" aria-label="">&lt;&lt;</a>
<a class="ps" href="" aria-label="">&lt;</a>
<span class="currentpage">ORF 1: 101.1</span>
<a class="ns" href="/channel/orf1/page/101/2.html" aria-label="">&gt;</a>
<a class="np" href="/channel/orf1/page/102/1.html" aria-label="">&gt;&gt;</a>
</div>
<div class="teletext"><div id="pagewrapper"><div class='line'><div class="run" data-bg="black" data-fg="white" data-length="0"></div><div class="run" data-bg="black" data-fg="white" data-info="{Red}" data-length="1"> </div><div class="run" data-bg="red" data-length="2" data-fg="Gwhite" data-charcode="7Ch" style='background-image: url("/images/gif/g1w7c.gif");'> </div><div class="run" data-bg="white" data-fg="black" data-length="5">Gr&uuml;&szlig;e</div><div class="run" data-bg="white" data-fg="red" data-length="4" data-link="890"><a href="/channel/orf1/page/890/1.html" aria-label="Zur Seite: 890">890</a></div></div><div class='line'><div class="run" data-bg="black" data-fg="yellow" data-length="3"><span class="sr-only">Seite einhundert</span><span aria-hidden="true">100</span></div></div></div></div>
</body></html>"#;

    #[test]
    fn reads_the_web_view() {
        let p = parse(PAGE, 101).unwrap();
        assert_eq!((p.sub, p.subpages, p.prev, p.next), (1, 2, Some(100), Some(102)));
        let r1 = &p.rows[1];
        assert_eq!(r1[0].ch, ' ');
        assert_eq!(mosaic_cells(r1[1].ch), Some((0x3c, false)));
        assert_eq!((r1[2].fg, r1[2].bg), (7, 1));
        let t: String = r1[3..8].iter().map(|c| c.ch).collect();
        assert_eq!(t, "Grüße");
        assert_eq!((r1[3].fg, r1[3].bg), (0, 7));
        let t2: String = r1[8..12].iter().map(|c| c.ch).collect();
        assert_eq!(t2, " 890");
        let t3: String = p.rows[2][..3].iter().map(|c| c.ch).collect();
        assert_eq!(t3, "100");
        assert_eq!(p.rows[2][0].fg, 3);
        assert!(parse(PAGE, 102).is_none());
        assert!(parse("<html>Fehler 404</html>", 101).is_none());
        assert_eq!(url("orf2", 101, 2), "https://text.orf.at/channel/orf2/page/101/2.html");
    }
}
