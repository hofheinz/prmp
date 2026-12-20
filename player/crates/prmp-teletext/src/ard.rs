//! ARD Text's web pages (`https://www.ard-text.de/index.php?page=N&sub=S`,
//! the "classic" view): each row a `<div>` of `<span class='fgX bgY'>`
//! runs, block mosaics as pictures named after their colour and G1 code
//! (`./img/g1w7f.gif`). Rows 1–23 of the page, from column 1 (the web view
//! leaves out column 0, the one a row's first control code takes). A page
//! that does not exist is answered with a redirect to the next one.

use crate::page::{COLUMNS, Cell, ROWS, Row, mosaic};

/// The address of a page.
pub fn url(page: u16, sub: u16) -> String {
    if sub > 1 {
        format!("https://www.ard-text.de/index.php?page={page}&sub={sub}")
    } else {
        format!("https://www.ard-text.de/index.php?page={page}")
    }
}

/// A page read from the web view.
#[derive(Debug, Clone, PartialEq)]
pub struct WebPage {
    /// 25 rows; row 0 (the header) and 24 (Fastext) are left empty.
    pub rows: Vec<Row>,
    /// The subpage shown and how many there are (1/1 for none).
    pub sub: u16,
    pub subpages: u16,
}

/// Read a page; `None` if the HTML has no page in it.
pub fn parse(html: &str) -> Option<WebPage> {
    let start = html.find("<div id='page_1'>").or_else(|| html.find("<div id=\"page_1\">"))?;
    let mut rest = &html[start + "<div id='page_1'>".len()..];
    let mut rows = vec![[Cell::default(); COLUMNS]; ROWS];
    for row in rows.iter_mut().take(24).skip(1) {
        rest = rest.trim_start();
        let Some(body) = rest.strip_prefix("<div>") else { break };
        let end = body.find("</div>")?;
        *row = parse_row(&body[..end]);
        rest = &body[end + "</div>".len()..];
    }
    let (sub, subpages) = html
        .find("subpageCounter\">")
        .and_then(|i| {
            let s = &html[i + "subpageCounter\">".len()..];
            let (a, b) = s[..s.find('<')?].split_once('/')?;
            Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
        })
        .unwrap_or((1, 1));
    Some(WebPage { rows, sub, subpages })
}

/// A colour class's colour: `b` black, `r`, `g`, `y`, `bl` blue, `m`, `c`,
/// `w`.
fn colour(name: &str) -> Option<u8> {
    Some(match name {
        "b" => 0,
        "r" => 1,
        "g" => 2,
        "y" => 3,
        "bl" => 4,
        "m" => 5,
        "c" => 6,
        "w" => 7,
        _ => return None,
    })
}

fn parse_row(html: &str) -> Row {
    let mut cells: Vec<Cell> = Vec::with_capacity(COLUMNS);
    let mut rest = html;
    while let Some(i) = rest.find("<span") {
        let tag_end = match rest[i..].find('>') {
            Some(e) => i + e,
            None => break,
        };
        let tag = &rest[i..tag_end];
        let (mut fg, mut bg) = (7, 0);
        if let Some(classes) = attribute(tag, "class") {
            for c in classes.split_whitespace() {
                if let Some(v) = c.strip_prefix("fg").and_then(colour) {
                    fg = v;
                } else if let Some(v) = c.strip_prefix("bg").and_then(colour) {
                    bg = v;
                }
            }
        }
        let body = &rest[tag_end + 1..];
        let end = body.find("</span>").unwrap_or(body.len());
        content(&body[..end], fg, bg, &mut cells);
        rest = &body[end..];
    }
    let mut row = [Cell::default(); COLUMNS];
    row[0].bg = cells.first().map(|c| c.bg).unwrap_or(0);
    for (r, c) in row.iter_mut().skip(1).zip(cells) {
        *r = c;
    }
    row
}

/// The value of an attribute in a tag (quoted either way).
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    for q in ['\'', '"'] {
        let key = format!("{name}={q}");
        if let Some(i) = tag.find(&key) {
            let v = &tag[i + key.len()..];
            return v.find(q).map(|e| &v[..e]);
        }
    }
    None
}

/// The cells of a run: text, entities and mosaic pictures; other tags
/// (`<nobr>`, links) are passed over.
fn content(html: &str, fg: u8, bg: u8, cells: &mut Vec<Cell>) {
    let mut rest = html;
    while !rest.is_empty() {
        if let Some(tag) = rest.strip_prefix('<') {
            let end = tag.find('>').unwrap_or(tag.len());
            let t = &tag[..end];
            if t.starts_with("img")
                && let Some(src) = attribute(t, "src")
            {
                cells.push(mosaic_picture(src, fg, bg));
            }
            rest = tag.get(end + 1..).unwrap_or("");
        } else if let Some(ent) = rest.strip_prefix('&') {
            match ent.find(';').filter(|e| *e <= 10) {
                Some(e) => {
                    let ch = entity(&ent[..e]).unwrap_or('?');
                    cells.push(Cell { ch, fg, bg, flags: 0 });
                    rest = &ent[e + 1..];
                }
                None => {
                    cells.push(Cell { ch: '&', fg, bg, flags: 0 });
                    rest = ent;
                }
            }
        } else {
            let mut chars = rest.chars();
            let ch = chars.next().unwrap_or(' ');
            if ch != '\n' && ch != '\r' && ch != '\t' {
                cells.push(Cell { ch, fg, bg, flags: 0 });
            }
            rest = chars.as_str();
        }
    }
}

/// `g1<colour><hex code>.gif`: a contiguous mosaic in that colour. The
/// pictures' colour letters are those of the classes but for blue, which
/// is `b` (black mosaics, which would not show, do not occur); an unknown
/// letter takes the run's colour. The picture's colour counts: a held
/// mosaic keeps the colour before.
fn mosaic_picture(src: &str, fg: u8, bg: u8) -> Cell {
    let name = src.rsplit('/').next().unwrap_or(src);
    let name = name.strip_suffix(".gif").unwrap_or(name);
    let parsed = name.strip_prefix("g1").and_then(|n| {
        let (c, code) = n.split_at(n.len().checked_sub(2)?);
        let c = match c {
            "b" | "bl" => Some(4),
            c => colour(c),
        };
        Some((c, u8::from_str_radix(code, 16).ok()?))
    });
    match parsed {
        Some((c, code)) => Cell { ch: mosaic(code, false), fg: c.unwrap_or(fg), bg, flags: 0 },
        None => Cell { ch: ' ', fg, bg, flags: 0 },
    }
}

fn entity(name: &str) -> Option<char> {
    if let Some(n) = name.strip_prefix('#') {
        let v = match n.strip_prefix(['x', 'X']) {
            Some(h) => u32::from_str_radix(h, 16).ok()?,
            None => n.parse().ok()?,
        };
        return char::from_u32(v).map(|c| if c == '\u{a0}' { ' ' } else { c });
    }
    Some(match name {
        "nbsp" => ' ',
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "auml" => 'ä',
        "ouml" => 'ö',
        "uuml" => 'ü',
        "Auml" => 'Ä',
        "Ouml" => 'Ö',
        "Uuml" => 'Ü',
        "szlig" => 'ß',
        "deg" => '°',
        "sect" => '§',
        "euro" => '€',
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::mosaic_cells;

    /// The markup of the web view (December 2026), with text of our own.
    const PAGE: &str = "<html><body><div id=\"ardtext_classic\">
<div id='page_1'><div><span class='fgw bgb' style='width:0px;'><nobr></nobr></span><span class='fgbl bgbl' style='width:10px;'><nobr>&nbsp;</nobr></span><span class='fgw bgbl' style='width:60px;'><nobr>&nbsp;<img src='./img/g1w70.gif'><img src='./img/g1b2c.gif'>AB&amp;</nobr></span></div>
<div><span class='fgy bgb' style='width:390px;'><nobr>&nbsp;&nbsp;Grüße&nbsp;aus&nbsp;<a onclick='x' class='fgy' href='/index.php?page=104'>104</a></nobr></span></div>
<div><span class='fgc bgb' style='width:20px;'><nobr>&#252;&#x00DF;</nobr></span></div>
</div></div>
<div class=\"x\"><div id=\"output_unterseite\" class=\"subpageCounter\">2/3</div></div></body></html>";

    #[test]
    fn reads_the_web_view() {
        let p = parse(PAGE).unwrap();
        assert_eq!((p.sub, p.subpages), (2, 3));
        let r1 = &p.rows[1];
        assert_eq!(r1[0].bg, 4);
        assert_eq!((r1[1].ch, r1[1].bg), (' ', 4));
        assert_eq!(mosaic_cells(r1[3].ch), Some((0x30, false)));
        assert_eq!(mosaic_cells(r1[4].ch), Some((0x0c, false)));
        assert_eq!((r1[3].fg, r1[3].bg), (7, 4));
        assert_eq!(r1[4].fg, 4, "b is blue in the pictures' names");
        let t1: String = r1[5..8].iter().map(|c| c.ch).collect();
        assert_eq!(t1, "AB&");
        let t2: String = p.rows[2].iter().map(|c| c.ch).collect();
        assert_eq!(t2.trim_end(), "   Grüße aus 104");
        assert_eq!(p.rows[2][3].fg, 3);
        let t3: String = p.rows[3][1..3].iter().map(|c| c.ch).collect();
        assert_eq!(t3, "üß");
        assert!(p.rows[4].iter().all(|c| c.ch == ' '));
        assert!(parse("<html>no page</html>").is_none());
        assert_eq!(url(100, 1), "https://www.ard-text.de/index.php?page=100");
        assert_eq!(url(300, 2), "https://www.ard-text.de/index.php?page=300&sub=2");
    }
}
