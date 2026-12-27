//! SWR Text's web pages (`https://wraps.swr.de/videotext/?page=N&sub=S&stream=bw`,
//! `stream=rp` for Rheinland-Pfalz): rows 0–24 as `<pre class="ttxRow" id="rowN">`
//! of nested `<span class="bg<n> fg<n>">` (colour numbers; an inner span
//! keeps what it does not say), a block mosaic as
//! `<span class="g1c<colour><code>">` (`g1s…` separated) around one
//! character. The page's numbers come in `<pre id="ttx…">` elements: the
//! page shown, its subpage and how many there are (0: no such page), the
//! pages before and after.

use crate::page::{COLUMNS, Cell, Row, mosaic};
use crate::web::{WebPage, attribute, entity, number, page_number};

/// The address of a page of a region (`bw`, `rp`).
pub fn url(region: &str, page: u16, sub: u16) -> String {
    if sub > 1 {
        format!("https://wraps.swr.de/videotext/?page={page}&sub={sub}&stream={region}")
    } else {
        format!("https://wraps.swr.de/videotext/?page={page}&stream={region}")
    }
}

/// Read page `page`; `None` if the HTML shows no page or another one.
pub fn parse(html: &str, page: u16) -> Option<WebPage> {
    let value = |id: &str| {
        let key = format!("<pre id=\"{id}\">");
        html.find(&key).and_then(|i| number(&html[i + key.len()..]))
    };
    if value("ttxPageNum") != Some(page) || value("ttxNumSubpages").unwrap_or(0) == 0 {
        return None;
    }
    let mut p = WebPage::empty();
    let mut found = false;
    let mut rest = html;
    while let Some(i) = rest.find("<pre class=\"ttxRow\"") {
        let tag_end = i + rest[i..].find('>')?;
        let n = attribute(&rest[i..tag_end], "id").and_then(|id| number(id.strip_prefix("row")?));
        let body = &rest[tag_end + 1..];
        let end = body.find("</pre>").unwrap_or(body.len());
        if let Some(n) = n.map(usize::from).filter(|n| (1..=24).contains(n)) {
            p.rows[n] = parse_row(&body[..end]);
            found = true;
        }
        rest = &body[end..];
    }
    if !found {
        return None;
    }
    p.sub = value("ttxSubpageNum").unwrap_or(1).max(1);
    p.subpages = value("ttxNumSubpages").unwrap_or(1).max(p.sub);
    // Past the ends they go round (899 before 100).
    p.prev = page_number(value("ttxPrevPageNum")).filter(|n| *n < page);
    p.next = page_number(value("ttxNextPageNum")).filter(|n| *n > page);
    Some(p)
}

/// What a span says: colours, and a mosaic for the characters in it.
#[derive(Clone, Copy)]
struct Style {
    fg: u8,
    bg: u8,
    mosaic: Option<char>,
}

fn parse_row(html: &str) -> Row {
    let mut row = [Cell::default(); COLUMNS];
    let mut col = 0;
    let mut stack = vec![Style { fg: 7, bg: 0, mosaic: None }];
    let mut put = |ch: char, st: &Style| {
        if col < COLUMNS {
            row[col] = Cell { ch: st.mosaic.unwrap_or(ch), fg: st.fg, bg: st.bg, flags: 0 };
            col += 1;
        }
    };
    let mut rest = html;
    while !rest.is_empty() {
        let top = *stack.last().unwrap_or(&Style { fg: 7, bg: 0, mosaic: None });
        if let Some(tag) = rest.strip_prefix('<') {
            let end = tag.find('>').unwrap_or(tag.len());
            let t = &tag[..end];
            rest = tag.get(end + 1..).unwrap_or("");
            if t.starts_with("/span") {
                if stack.len() > 1 {
                    stack.pop();
                }
            } else if t == "span" || t.starts_with("span ") {
                let mut st = Style { mosaic: None, ..top };
                for c in attribute(t, "class").unwrap_or("").split_whitespace() {
                    let digit = |s: &str| s.parse::<u8>().ok().filter(|v| *v < 8);
                    if let Some(v) = c.strip_prefix("bg").and_then(digit) {
                        st.bg = v;
                    } else if let Some(v) = c.strip_prefix("fg").and_then(digit) {
                        st.fg = v;
                    } else if let Some((separated, m)) =
                        c.strip_prefix("g1c").map(|m| (false, m)).or_else(|| c.strip_prefix("g1s").map(|m| (true, m)))
                        && let Some((c, code)) = m.split_at_checked(1).filter(|(_, code)| code.len() == 2)
                        && let (Some(fg), Ok(code)) = (digit(c), u8::from_str_radix(code, 16))
                    {
                        st.fg = fg;
                        st.mosaic = Some(mosaic(code, separated));
                    }
                }
                stack.push(st);
            }
        } else if let Some(ent) = rest.strip_prefix('&') {
            match ent.find(';').filter(|e| *e <= 10) {
                Some(e) => {
                    put(entity(&ent[..e]).unwrap_or('?'), &top);
                    rest = &ent[e + 1..];
                }
                None => {
                    put('&', &top);
                    rest = ent;
                }
            }
        } else {
            let mut chars = rest.chars();
            let ch = chars.next().unwrap_or(' ');
            if !matches!(ch, '\n' | '\r' | '\t') {
                put(if ch == '\u{a0}' { ' ' } else { ch }, &top);
            }
            rest = chars.as_str();
        }
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::mosaic_cells;

    /// The markup of the web view (December 2026), with text of our own.
    const PAGE: &str = r#"<html><body><div id="ttxEnv" style="display: none;">
  <pre id="ttxPageNum">101</pre>
  <pre id="ttxPrevPageNum">100</pre>
  <pre id="ttxNextPageNum">102</pre>
  <pre id="ttxSubpageNum">2</pre>
  <pre id="ttxNumSubpages">4</pre>
 </div>
<div id="ttxPage">
<pre class="ttxRow" id="row0"><span class="bg0 fg7"> 101.02   SWR BW</span></pre>
<pre class="ttxRow" id="row1"><span class="bg0"><span class="bg0 fg7"> </span></span><span class="bg4 z100"><span class="bg4 fg4"><span class="g1c37F">&nbsp;</span><span class="g1c035">&nbsp;</span></span></span><span class="bg4 z100"><span class="bg4 fg7">Gr&uuml;&szlig;e &gt;&gt;</span></span></pre>
<pre class="ttxRow" id="row2"><span class="bg0 fg3"> Ein Test <a href="?page=110&amp;stream=bw">110</a></span></pre>
</div></body></html>"#;

    #[test]
    fn reads_the_web_view() {
        let p = parse(PAGE, 101).unwrap();
        assert_eq!((p.sub, p.subpages, p.prev, p.next), (2, 4, Some(100), Some(102)));
        let r1 = &p.rows[1];
        assert_eq!((r1[0].ch, r1[0].bg), (' ', 0));
        assert_eq!(mosaic_cells(r1[1].ch), Some((0x3f, false)));
        assert_eq!((r1[1].fg, r1[1].bg), (3, 4));
        assert_eq!(mosaic_cells(r1[2].ch), Some((0x15, false)));
        assert_eq!(r1[2].fg, 0);
        let t: String = r1[3..11].iter().map(|c| c.ch).collect();
        assert_eq!(t, "Grüße >>");
        assert_eq!((r1[3].fg, r1[3].bg), (7, 4));
        let t2: String = p.rows[2].iter().map(|c| c.ch).collect();
        assert_eq!(t2.trim_end(), " Ein Test 110");
        assert_eq!(p.rows[2][10].fg, 3);
        assert!(p.rows[0].iter().all(|c| c.ch == ' '), "the header is left to the caller");
        assert!(parse(PAGE, 102).is_none());
        let missing = PAGE.replace("<pre id=\"ttxNumSubpages\">4", "<pre id=\"ttxNumSubpages\">0");
        assert!(parse(&missing, 101).is_none());
        assert_eq!(url("rp", 100, 1), "https://wraps.swr.de/videotext/?page=100&stream=rp");
        assert_eq!(url("bw", 100, 3), "https://wraps.swr.de/videotext/?page=100&sub=3&stream=bw");
    }
}
