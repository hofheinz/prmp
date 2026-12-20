//! Teletext on broadcasters' web sites, for channels whose stream does not
//! carry it (or carries it only at the cost of a second stream): which
//! channel has which site, the address of a page, and reading a page
//! into the same rows a decoded page has.
//!
//! Each site has its own markup ([`crate::ard`], [`crate::wdr`],
//! [`crate::ndr`], [`crate::swr`], [`crate::sr`], [`crate::orf`]). Sites that are gone:
//! ZDF (since 2025 a redirect to heute.de), 3sat (a redirect to the home
//! page), n-tv (since November 2025).

use crate::page::{COLUMNS, Cell, ROWS, Row};
use serde::Serialize;

/// A page read from a web site.
#[derive(Debug, Clone, PartialEq)]
pub struct WebPage {
    /// 25 rows; row 0 (the header) is left to the caller.
    pub rows: Vec<Row>,
    /// The subpage shown and how many there are (1/1 for none).
    pub sub: u16,
    pub subpages: u16,
    /// The pages after and before, where the site says.
    pub next: Option<u16>,
    pub prev: Option<u16>,
}

impl WebPage {
    pub(crate) fn empty() -> WebPage {
        WebPage { rows: vec![[Cell::default(); COLUMNS]; ROWS], sub: 1, subpages: 1, next: None, prev: None }
    }
}

/// A web site with a channel's teletext.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Site {
    /// ARD Text (Das Erste).
    Ard,
    /// WDR Text.
    Wdr,
    /// NDR Text (no longer linked from ndr.de, but still served).
    Ndr,
    /// SWR Text, Baden-Württemberg and Rheinland-Pfalz.
    SwrBw,
    SwrRp,
    /// SAARTEXT (SR Fernsehen): text only, no colours.
    Sr,
    /// ORF TELETEXT of ORF 1, ORF 2, ORF III and ORF Sport +.
    Orf1,
    Orf2,
    Orf3,
    OrfSport,
}

impl Site {
    /// The site with the teletext of the channel called `name` (as in a
    /// channel list: "WDR HD Köln", "NDR FS HH", "ORF2E", "Das Erste HD").
    pub fn for_channel(name: &str) -> Option<Site> {
        let lower = name.to_lowercase().replace(['-', '_', '.', ','], " ");
        let words: Vec<&str> = lower
            .split_whitespace()
            .filter(|w| !matches!(*w, "hd" | "sd" | "uhd" | "fhd" | "tv" | "fs" | "fernsehen" | "de"))
            .collect();
        let first = *words.first()?;
        let joined: String = words.concat();
        Some(match first {
            "das" if words.get(1) == Some(&"erste") => Site::Ard,
            "ard" if words.len() == 1 => Site::Ard,
            "wdr" => Site::Wdr,
            "ndr" => Site::Ndr,
            "swr" if words.iter().any(|w| matches!(*w, "rp" | "rlp" | "rheinland")) => Site::SwrRp,
            "swr" => Site::SwrBw,
            "sr" | "saartext" => Site::Sr,
            _ if joined.starts_with("orf") => {
                let rest = &joined[3..];
                if rest.starts_with('1') || rest.starts_with("eins") {
                    Site::Orf1
                } else if rest.starts_with('2') {
                    Site::Orf2
                } else if rest.starts_with("iii") || rest.starts_with('3') || rest.starts_with("drei") {
                    Site::Orf3
                } else if rest.starts_with("sport") {
                    Site::OrfSport
                } else {
                    return None;
                }
            }
            _ => return None,
        })
    }

    /// The service's name, for the header row.
    pub fn name(self) -> &'static str {
        match self {
            Site::Ard => "ARD Text",
            Site::Wdr => "WDR Text",
            Site::Ndr => "NDR Text",
            Site::SwrBw | Site::SwrRp => "SWR Text",
            Site::Sr => "SAARTEXT",
            Site::Orf1 | Site::Orf2 | Site::Orf3 | Site::OrfSport => "ORF TEXT",
        }
    }

    /// The address of a page.
    pub fn url(self, page: u16, sub: u16) -> String {
        let sub = sub.max(1);
        match self {
            Site::Ard => crate::ard::url(page, sub),
            Site::Wdr => crate::wdr::url(page),
            Site::Ndr => crate::ndr::url(page, sub),
            Site::SwrBw => crate::swr::url("bw", page, sub),
            Site::SwrRp => crate::swr::url("rp", page, sub),
            Site::Sr => crate::sr::url(page, sub),
            Site::Orf1 => crate::orf::url("orf1", page, sub),
            Site::Orf2 => crate::orf::url("orf2", page, sub),
            Site::Orf3 => crate::orf::url("orfiii", page, sub),
            Site::OrfSport => crate::orf::url("sportplus", page, sub),
        }
    }

    /// Read page `page`; `None` if the HTML has no page in it or shows
    /// another page (WDR and SAARTEXT answer a missing page with page
    /// 100 or an empty one).
    pub fn parse(self, html: &str, page: u16) -> Option<WebPage> {
        match self {
            Site::Ard => crate::ard::parse(html),
            Site::Wdr => crate::wdr::parse(html, page),
            Site::Ndr => crate::ndr::parse(html),
            Site::SwrBw | Site::SwrRp => crate::swr::parse(html, page),
            Site::Sr => crate::sr::parse(html, page),
            Site::Orf1 | Site::Orf2 | Site::Orf3 | Site::OrfSport => crate::orf::parse(html, page),
        }
    }

    /// Whether the site answers a missing page with a redirect to the
    /// next page there is (`page=N` in the address).
    pub fn redirects_missing(self) -> bool {
        self == Site::Ard
    }
}

/// The value of an attribute in a tag (quoted either way).
pub(crate) fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    for q in ['\'', '"'] {
        let key = format!("{name}={q}");
        let mut from = 0;
        while let Some(i) = tag[from..].find(&key) {
            let at = from + i;
            // A whole attribute name, not the end of a longer one.
            let whole = at == 0 || tag[..at].ends_with([' ', '\t', '\n', '\r']);
            let v = &tag[at + key.len()..];
            if whole {
                return v.find(q).map(|e| &v[..e]);
            }
            from = at + key.len();
        }
    }
    None
}

/// A colour by its English name (as in class names): 0–7.
pub(crate) fn colour_name(name: &str) -> Option<u8> {
    Some(match name {
        "black" => 0,
        "red" => 1,
        "green" => 2,
        "yellow" => 3,
        "blue" => 4,
        "magenta" => 5,
        "cyan" => 6,
        "white" => 7,
        _ => return None,
    })
}

/// HTML as text: tags left out, entities decoded, line breaks and tabs
/// dropped; a no-break space is a space.
pub(crate) fn text(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while !rest.is_empty() {
        if let Some(tag) = rest.strip_prefix('<') {
            let end = tag.find('>').map(|e| e + 1).unwrap_or(tag.len());
            rest = &tag[end..];
        } else if let Some(ent) = rest.strip_prefix('&') {
            match ent.find(';').filter(|e| *e <= 10) {
                Some(e) => {
                    out.push(entity(&ent[..e]).unwrap_or('?'));
                    rest = &ent[e + 1..];
                }
                None => {
                    out.push('&');
                    rest = ent;
                }
            }
        } else {
            let mut chars = rest.chars();
            let ch = chars.next().unwrap_or(' ');
            match ch {
                '\n' | '\r' | '\t' => {}
                '\u{a0}' => out.push(' '),
                c => out.push(c),
            }
            rest = chars.as_str();
        }
    }
    out
}

/// `html` with the elements `<span class="…">…</span>` of a class left
/// out (text for screen readers only).
pub(crate) fn without_spans(html: &str, class: &str) -> String {
    let open = format!("<span class=\"{class}\"");
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(i) = rest.find(&open) {
        out.push_str(&rest[..i]);
        match rest[i..].find("</span>") {
            Some(e) => rest = &rest[i + e + "</span>".len()..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The number at the start of `s` (after leading spaces).
pub(crate) fn number(s: &str) -> Option<u16> {
    let s = s.trim_start();
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    s[..end].parse().ok()
}

/// "a/b" at the start of `s`.
pub(crate) fn fraction(s: &str) -> Option<(u16, u16)> {
    let (a, b) = s.trim_start().split_once('/')?;
    Some((number(a)?, number(b)?))
}

/// A page number (100–899).
pub(crate) fn page_number(n: Option<u16>) -> Option<u16> {
    n.filter(|n| (100..=899).contains(n))
}

pub(crate) fn entity(name: &str) -> Option<char> {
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
        "eacute" => 'é',
        "Eacute" => 'É',
        "egrave" => 'è',
        "agrave" => 'à',
        "aacute" => 'á',
        "ccedil" => 'ç',
        "ntilde" => 'ñ',
        "oslash" => 'ø',
        "aring" => 'å',
        "deg" => '°',
        "sect" => '§',
        "euro" => '€',
        "pound" => '£',
        "middot" => '·',
        "laquo" => '«',
        "raquo" => '»',
        "larr" => '←',
        "rarr" => '→',
        "uarr" => '↑',
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels() {
        let cases = [
            ("Das Erste HD", Some(Site::Ard)),
            ("ARD", Some(Site::Ard)),
            ("ARD-alpha", None),
            ("WDR HD Köln", Some(Site::Wdr)),
            ("WDR Fernsehen", Some(Site::Wdr)),
            ("NDR FS NDS HD", Some(Site::Ndr)),
            ("SR Fernsehen HD", Some(Site::Sr)),
            ("SWR BW HD", Some(Site::SwrBw)),
            ("SWR Fernsehen RP", Some(Site::SwrRp)),
            ("SWR", Some(Site::SwrBw)),
            ("SRF 1 HD", None),
            ("ORF1 HD", Some(Site::Orf1)),
            ("ORF eins", Some(Site::Orf1)),
            ("ORF 2", Some(Site::Orf2)),
            ("ORF2E", Some(Site::Orf2)),
            ("ORF III HD", Some(Site::Orf3)),
            ("ORF Sport +", Some(Site::OrfSport)),
            ("ZDF HD", None),
            ("3sat", None),
            ("", None),
        ];
        for (name, site) in cases {
            assert_eq!(Site::for_channel(name), site, "{name}");
        }
    }

    #[test]
    fn helpers() {
        assert_eq!(text("<b class='x'>a&nbsp;b&auml;</b>\n&amp;&zz;"), "a bä&?");
        assert_eq!(without_spans("<span class=\"invisible\">zur Seite </span>111", "invisible"), "111");
        assert_eq!(attribute("<div class=\"run\" data-fg=\"red\">", "data-fg"), Some("red"));
        assert_eq!(attribute("<a data-href='x' href='y'>", "href"), Some("y"));
        assert_eq!(fraction(" 2/4+"), Some((2, 4)));
        assert_eq!(page_number(number("101_01.htm")), Some(101));
        assert_eq!(page_number(Some(99)), None);
        assert_eq!(Site::Orf3.url(100, 1), "https://text.orf.at/channel/orfiii/page/100/1.html");
    }
}
