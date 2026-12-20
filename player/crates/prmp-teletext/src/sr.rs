//! SAARTEXT's web pages (`https://www.saartext.de/N/SS`): rows 0–23 as
//! lines of a `<pre class="saartext_page">`, text only (no colours, no
//! mosaics), links as `<a href="/N">`; "Unterseite 2/3" for subpages and
//! `<a id="nextButton" href="/N/SS">` to the next page or subpage. A page
//! that does not exist comes empty.

use crate::page::{COLUMNS, Cell};
use crate::web::{WebPage, attribute, fraction, number, page_number, text};

/// The address of a page.
pub fn url(page: u16, sub: u16) -> String {
    if sub > 1 { format!("https://www.saartext.de/{page}/{sub:02}") } else { format!("https://www.saartext.de/{page}") }
}

/// Read page `page`; `None` if the HTML shows no page or another one.
pub fn parse(html: &str, page: u16) -> Option<WebPage> {
    let marker = "<pre class=\"saartext_page\">";
    let start = html.find(marker)? + marker.len();
    let end = start + html[start..].find("</pre>")?;
    let lines: Vec<String> = html[start..end].split('\n').map(text).collect();
    // The first line is the header, which starts with the page's number.
    if number(lines.first()?) != Some(page) {
        return None;
    }
    let mut p = WebPage::empty();
    for (row, line) in p.rows.iter_mut().skip(1).zip(lines.iter().skip(1)).take(23) {
        for (cell, ch) in row.iter_mut().zip(line.chars()).take(COLUMNS) {
            *cell = Cell { ch, ..Cell::default() };
        }
    }
    if let Some(i) = html.find("Unterseite ")
        && let Some((a, b)) = fraction(&html[i + "Unterseite ".len()..])
    {
        (p.sub, p.subpages) = (a.max(1), b.max(1));
    }
    if let Some(i) = html.find("id=\"nextButton\"")
        && let Some(s) = html[..i].rfind('<')
        && let Some(e) = html[s..].find('>')
        && let Some(href) = attribute(&html[s..s + e], "href")
    {
        // Past the last page it goes back to 100.
        p.next = page_number(number(href.trim_start_matches('/'))).filter(|n| *n > page);
    }
    Some(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The markup of the web view (December 2026), with text of our own.
    const PAGE: &str = "<html><body>
<a id=\"nextButton\" href=\"/100/02\"><div class=\"btn\">Weiter</div></a>
<pre class=\"saartext_page\"> 100      SAARTEXT    Mo.01.01. 12:00:00
                         Gr&uuml;&szlig;e
 Ein Test...... <a href=\"/110\">110</a>
</pre>
<span class=\"saartext_pagenumber_unterseite\">Unterseite 1/2</span>
<a id=\"nextButton\" href=\"/101\"><div class=\"btn\">Weiter</div></a>
</body></html>";

    #[test]
    fn reads_the_web_view() {
        let p = parse(PAGE, 100).unwrap();
        let t: String = p.rows[1].iter().map(|c| c.ch).collect();
        assert_eq!(t.trim(), "Grüße");
        let t2: String = p.rows[2].iter().map(|c| c.ch).collect();
        assert_eq!(t2.trim_end(), " Ein Test...... 110");
        assert_eq!((p.sub, p.subpages), (1, 2));
        assert_eq!(p.next, None, "the first next button goes to a subpage");
        assert!(p.rows[0].iter().all(|c| c.ch == ' '), "the header is left to the caller");
        assert!(parse(PAGE, 101).is_none());
        let missing = "<pre class=\"saartext_page\"></pre><a id=\"nextButton\" href=\"/100\">";
        assert!(parse(missing, 999).is_none());
        assert_eq!(url(100, 2), "https://www.saartext.de/100/02");
        assert_eq!(url(110, 1), "https://www.saartext.de/110");
    }
}
