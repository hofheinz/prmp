//! WDR Text's web pages (`https://www1.wdr.de/wdrtext/externvtx100~_eap__page__num-N.html`):
//! each row a `<div class="vt_row vt_row_N">` of runs
//! `<div class="bg_<colour> <colour> vt_col col<width>">`, a block mosaic
//! run's colour class naming its G1 code instead (`gblue_7Fh`, the code
//! repeated over the run). Rows 1–24 from column 0; text for screen
//! readers is in `<span class="invisible">`. A page that does not exist
//! is answered with page 100.

use crate::page::{COLUMNS, Cell, Row, mosaic};
use crate::web::{WebPage, colour_name, number, page_number, text, without_spans};

/// The address of a page (the site shows no subpages).
pub fn url(page: u16) -> String {
    format!("https://www1.wdr.de/wdrtext/externvtx100~_eap__page__num-{page}.html")
}

/// Read page `page`; `None` if the HTML shows no page or another one.
pub fn parse(html: &str, page: u16) -> Option<WebPage> {
    let shown = html.find("<div class=\"count\">").and_then(|i| number(&html[i + "<div class=\"count\">".len()..]));
    if shown != Some(page) {
        return None;
    }
    let mut p = WebPage::empty();
    let mut found = false;
    let marker = "<div class=\"vt_row vt_row_";
    let mut rest = html;
    while let Some(i) = rest.find(marker) {
        let after = &rest[i + marker.len()..];
        let end = after[1..].find(marker).map(|e| e + 1).unwrap_or(after.len());
        if let Some(n) = number(after).map(usize::from).filter(|n| (1..=24).contains(n)) {
            // The rows' container ends with the last row.
            let body = &after[..end];
            let body = &body[..body.find("id=\"wdrtext_navigation\"").unwrap_or(body.len())];
            p.rows[n] = parse_row(body);
            found = true;
        }
        rest = &after[end..];
    }
    if !found {
        return None;
    }
    if let Some(i) = html.find("<div id=\"subpage_count\">")
        && let Some((a, b)) = crate::web::fraction(&html[i + "<div id=\"subpage_count\">".len()..])
    {
        (p.sub, p.subpages) = (a.max(1), b.max(1));
    }
    p.prev = page_number(form_target(html, "vt_navigation_prev"));
    p.next = page_number(form_target(html, "vt_navigation_next"));
    Some(p)
}

/// The page a navigation form goes to (`…page__num-N.jsp`); none where
/// the button has no form (the first page).
fn form_target(html: &str, id: &str) -> Option<u16> {
    let at = html.find(&format!("id=\"{id}\""))?;
    let start = html[..at].rfind('<')?;
    let tag = &html[start..start + html[start..].find('>')?];
    if !tag.starts_with("<form") {
        return None;
    }
    let i = tag.find("page__num-")?;
    number(&tag[i + "page__num-".len()..])
}

fn parse_row(html: &str) -> Row {
    let mut row = [Cell::default(); COLUMNS];
    let mut col = 0;
    let mut rest = html;
    while let Some(i) = rest.find("<div class=\"") {
        let tag_body = &rest[i + "<div class=\"".len()..];
        let Some(q) = tag_body.find('"') else { break };
        let classes = &tag_body[..q];
        let Some(gt) = tag_body.find('>') else { break };
        let inner = &tag_body[gt + 1..];
        let end = inner.find("</div>").unwrap_or(inner.len());
        rest = &inner[end..];
        if !classes.split_whitespace().any(|c| c == "vt_col") {
            continue;
        }
        let (mut fg, mut bg, mut width, mut code) = (7, 0, 0usize, None);
        for c in classes.split_whitespace() {
            if let Some(v) = c.strip_prefix("bg_").and_then(colour_name) {
                bg = v;
            } else if let Some(w) = c.strip_prefix("col").and_then(|w| w.parse().ok()) {
                width = w;
            } else if let Some(v) = colour_name(c) {
                fg = v;
            } else if let Some((name, hex)) = c.strip_prefix('g').and_then(|g| g.split_once('_'))
                && let Some(v) = colour_name(name)
            {
                fg = v;
                code = hex.strip_suffix('h').and_then(|h| u8::from_str_radix(h, 16).ok());
            }
        }
        let t = text(&without_spans(&inner[..end], "invisible"));
        let mut chars = t.chars();
        for _ in 0..width {
            if col >= COLUMNS {
                break;
            }
            let ch = match code {
                Some(code) => mosaic(code, false),
                None => chars.next().unwrap_or(' '),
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
    const PAGE: &str = r#"<html><body><div id="VideoText">
<div class="vt_row bg_black white " id="vt_row_info"><div class="bg_black white vt_col col4"><span class="vt_span style1">&nbsp;211&nbsp;</span></div></div>
<div id="wdrtext_inner"><div class="vt_container bg_black" id="seite_1"><div class="vt_table typeface-js">
<div class="vt_row vt_row_1">
<div class="bg_white gblue_7Fh vt_col col2">
<span class="style1">&nbsp;&nbsp;</span>
</div>
<div class="bg_blue yellow vt_col col6">
<h2>
<span class="style1">Gr&uuml;&szlig;e</span>
</h2>
</div>
</div>
<div class="vt_row vt_row_2">
<div class="bg_black white vt_col col37">
<h3><span class="style1">&nbsp;Ein&nbsp;Test&nbsp;</span></h3>
</div>
<div class="bg_black yellow vt_col col3">
<span class="style1">
<a href="/wdrtext/externvtx100~_eap__page__num-112.html">
<span class="invisible">zur Seite </span>112</a>
</span>
</div>
</div>
<div class="vt_row vt_row_25"><div class="bg_green white vt_col col6"><span class="style1">xx</span></div></div>
</div></div></div>
<div id="wdrtext_navigation">
<form action="/wdrtext/externvtx100~_eam-1_eap__page__num-.jsp" id="vt_navigation_page" method="post"></form>
<form action="/wdrtext/externvtx100~_eam-2_eap__page__num-210.jsp" id="vt_navigation_prev" method="post"></form>
<div class="countfloat">Seite<div class="count">211</div></div>
<form action="/wdrtext/externvtx100~_eam-3_eap__page__num-212.jsp" id="vt_navigation_next" method="post"></form>
<div class="countfloat">Unterseite<div id="subpage_count">1/1</div></div>
</div></div></body></html>"#;

    #[test]
    fn reads_the_web_view() {
        let p = parse(PAGE, 211).unwrap();
        let r1 = &p.rows[1];
        assert_eq!(mosaic_cells(r1[0].ch), Some((0x3f, false)));
        assert_eq!((r1[1].fg, r1[1].bg), (4, 7));
        let t: String = r1[2..7].iter().map(|c| c.ch).collect();
        assert_eq!(t, "Grüße");
        assert_eq!((r1[2].fg, r1[2].bg), (3, 4));
        assert_eq!(r1[8].ch, ' ');
        let t2: String = p.rows[2].iter().map(|c| c.ch).collect();
        assert_eq!(t2, format!("{:<37}112", " Ein Test"));
        assert_eq!(p.rows[2][37].fg, 3);
        assert!(p.rows[24].iter().all(|c| c.ch == ' '), "the site's own navigation row is left out");
        assert_eq!((p.prev, p.next, p.sub, p.subpages), (Some(210), Some(212), 1, 1));
        assert!(parse(PAGE, 299).is_none(), "another page shown: a missing one");
        assert!(parse("<html></html>", 100).is_none());
        assert_eq!(url(111), "https://www1.wdr.de/wdrtext/externvtx100~_eap__page__num-111.html");
    }
}
