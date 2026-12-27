//! Reading a TV guide in XMLTV format (as many sources publish them, often
//! gzip-compressed): the programmes of the player's channels within a time
//! window. Guides can be large (tens of MB), so the file is read as a
//! stream, never held whole.

use crate::tv::Channel;
use crate::tv_guide::{GuideChannel, Programme};
use crate::util::clip_text;
use quick_xml::events::Event;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read};

/// Longest text kept of a title, description and the like.
const MAX_TEXT: usize = 2000;

/// Pairs the player's channels with the channels of a guide: by the
/// playlist's tvg-id (or the guide channel chosen in the app), else by
/// name ("SRF 1 HD" is "SRF 1"), else, for a channel paired with none, by
/// the start of its name ("WDR HD Köln" is "WDR", see [`Matcher::pair_all`]).
pub struct Matcher {
    by_epg_id: HashMap<String, Vec<i64>>,
    by_key: HashMap<String, Vec<i64>>,
    /// Per channel, the starts of its name, longest first ("wdr" for
    /// "WDR HD Köln"): regional programmes the guide lists only once.
    starts: Vec<(i64, Vec<String>)>,
}

impl Matcher {
    pub fn new(channels: &[Channel]) -> Matcher {
        let mut by_epg_id: HashMap<String, Vec<i64>> = HashMap::new();
        let mut by_key: HashMap<String, Vec<i64>> = HashMap::new();
        let mut starts = Vec::new();
        for c in channels {
            let epg = c.epg_id.as_deref().map(str::trim).filter(|e| !e.is_empty());
            if let Some(e) = epg {
                by_epg_id.entry(e.to_lowercase()).or_default().push(c.id);
            }
            let mut keys: Vec<String> =
                [key(&c.name), c.epg_id.as_deref().and_then(key)].into_iter().flatten().collect();
            keys.dedup();
            for k in keys {
                by_key.entry(k).or_default().push(c.id);
            }
            let s = name_starts(&c.name);
            if !s.is_empty() {
                starts.push((c.id, s));
            }
        }
        Matcher { by_epg_id, by_key, starts }
    }

    /// All of a guide's channels at once: each guide channel id with the
    /// player's channels it shows. As [`Matcher::find`]; then a channel
    /// paired with none takes the guide channel named as the start of its
    /// name, the longest such ("WDR HD Köln": "WDR Köln", else "WDR"),
    /// 0.8.24.
    pub fn pair_all(&self, guide: &[GuideChannel]) -> HashMap<String, Vec<i64>> {
        let mut out: HashMap<String, Vec<i64>> =
            guide.iter().map(|g| (g.id.clone(), self.find(&g.id, &g.names))).collect();
        let paired: HashSet<i64> = out.values().flatten().copied().collect();
        let mut by_key: HashMap<String, Vec<&str>> = HashMap::new();
        for g in guide {
            for k in g.names.iter().map(String::as_str).chain([g.id.as_str()]).filter_map(key) {
                let ids = by_key.entry(k).or_default();
                if !ids.contains(&g.id.as_str()) {
                    ids.push(&g.id);
                }
            }
        }
        for (channel, starts) in &self.starts {
            if paired.contains(channel) {
                continue;
            }
            if let Some(ids) = starts.iter().find_map(|k| by_key.get(k)) {
                for id in ids {
                    out.entry(id.to_string()).or_default().push(*channel);
                }
            }
        }
        out
    }

    /// The player's channels shown by guide channel `id` with display
    /// names `names`.
    pub fn find(&self, id: &str, names: &[String]) -> Vec<i64> {
        if let Some(ids) = self.by_epg_id.get(&id.trim().to_lowercase()) {
            return ids.clone();
        }
        let mut found = Vec::new();
        for k in names.iter().map(String::as_str).chain([id]).filter_map(key) {
            for &c in self.by_key.get(&k).into_iter().flatten() {
                if !found.contains(&c) {
                    found.push(c);
                }
            }
        }
        found
    }
}

/// The names of the guide channels `channel` is paired with (for the
/// teletext of a channel whose own name says nothing, 0.8.24).
pub fn paired_names(paired: &HashMap<String, Vec<i64>>, guide: &[GuideChannel], channel: i64) -> Vec<String> {
    guide
        .iter()
        .filter(|g| paired.get(&g.id).is_some_and(|ids| ids.contains(&channel)))
        .flat_map(|g| g.names.iter().cloned().chain([g.id.clone()]))
        .collect()
}

/// Words that say only the picture's quality.
const QUALITY: [&str; 5] = ["hd", "uhd", "fhd", "sd", "4k"];

/// The words of a name, as [`key`] compares them, without the quality.
fn words(name: &str) -> Vec<String> {
    name.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !QUALITY.contains(w))
        .map(str::to_string)
        .collect()
}

/// The starts of a name as keys, longest first, without the whole name:
/// "WDR HD Köln" gives "wdr", "NDR FS NDS HD" "ndrfs" and "ndr". Not a
/// lone article ("Das Erste" is not "Das").
fn name_starts(name: &str) -> Vec<String> {
    let w = words(name);
    (1..w.len())
        .rev()
        .map(|n| w[..n].concat())
        .filter(|k| k.chars().count() >= 2 && !matches!(k.as_str(), "das" | "der" | "die" | "the" | "tv" | "la" | "le"))
        .collect()
}

/// A channel name to compare: lowercase letters and digits, without a
/// trailing "hd"/"uhd"/"4k", without an "@SD"-like variant and without a
/// ".ch"-like country (iptv-org ids: "ProSieben.ch").
pub fn key(name: &str) -> Option<String> {
    let lower = name.to_lowercase();
    let mut k = lower.split('@').next().unwrap_or("");
    let b = k.as_bytes();
    if b.len() >= 3 && b[b.len() - 3] == b'.' && b[b.len() - 2..].iter().all(u8::is_ascii_lowercase) {
        k = &k[..k.len() - 3];
    }
    // Quality words anywhere ("WDR HD Köln"), unless that is all.
    let w = words(k);
    let mut k: String = if w.is_empty() { k.chars().filter(|c| c.is_alphanumeric()).collect() } else { w.concat() };
    for suffix in ["uhd", "hd", "4k"] {
        if k.chars().count() > suffix.len() + 1 && k.ends_with(suffix) {
            k.truncate(k.len() - suffix.len());
        }
    }
    (!k.is_empty()).then_some(k)
}

/// "20261208203000 +0100" (or shorter; without a zone: UTC) as unix seconds.
pub fn time(v: &str) -> Option<i64> {
    let s = v.trim();
    let n = s.bytes().take_while(u8::is_ascii_digit).count();
    let digits = &s[..n];
    if n < 8 {
        return None;
    }
    let f = |a: usize, b: usize| -> i64 { digits.get(a.min(n)..b.min(n)).and_then(|x| x.parse().ok()).unwrap_or(0) };
    let (y, mo, d) = (f(0, 4), f(4, 6), f(6, 8));
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return None;
    }
    let secs = days(y, mo, d) * 86400 + f(8, 10) * 3600 + f(10, 12) * 60 + f(12, 14);
    let zone = s[n..].trim().as_bytes();
    let offset = match zone {
        [sign @ (b'+' | b'-'), h1, h2, rest @ ..] if h1.is_ascii_digit() && h2.is_ascii_digit() => {
            let rest = rest.strip_prefix(b":").unwrap_or(rest);
            match rest {
                [m1, m2, ..] if m1.is_ascii_digit() && m2.is_ascii_digit() => {
                    let o = ((h1 - b'0') as i64 * 10 + (h2 - b'0') as i64) * 3600
                        + ((m1 - b'0') as i64 * 10 + (m2 - b'0') as i64) * 60;
                    if *sign == b'-' { -o } else { o }
                }
                _ => 0,
            }
        }
        _ => 0,
    };
    Some(secs - offset)
}

/// Days since 1970-01-01 (proleptic Gregorian).
fn days(y0: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y0 - 1 } else { y0 };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// "1.4." (xmltv_ns, counting from 0) is "S2 E5"; other systems
/// ("onscreen") as they are.
pub fn episode_num(system: Option<&str>, v: &str) -> Option<String> {
    let s = v.trim();
    if s.is_empty() {
        return None;
    }
    // A date is no number of an episode.
    if system == Some("original-air-date") {
        return None;
    }
    if system != Some("xmltv_ns") {
        return Some(s.chars().take(40).collect());
    }
    let parts: Vec<&str> = s.split('.').collect();
    let num = |i: usize| -> Option<i64> {
        parts.get(i).and_then(|p| p.split('/').next()).and_then(|p| p.trim().parse::<i64>().ok()).map(|n| n + 1)
    };
    let out: Vec<String> =
        [num(0).map(|n| format!("S{n}")), num(1).map(|n| format!("E{n}"))].into_iter().flatten().collect();
    (!out.is_empty()).then(|| out.join(" "))
}

#[derive(Debug)]
pub struct Found {
    /// Programmes per player channel id, sorted, with their stops filled in.
    pub programmes: HashMap<i64, Vec<Programme>>,
    /// Channels the guide describes.
    pub guide_channels: usize,
    /// The first [`MAX_LISTED`] of them, with up to three names each.
    pub listed: Vec<GuideChannel>,
}

/// Guide channels kept in the list of them.
pub const MAX_LISTED: usize = 10_000;

/// A start tag (an empty element is a start tag followed by its end).
struct Start {
    name: Vec<u8>,
    attrs: Vec<(Vec<u8>, String)>,
}

impl Start {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == name.as_bytes()).map(|(_, v)| v.as_str())
    }
}

enum Ev {
    Start(Start),
    End,
    Text(String),
    Eof,
}

fn decode(latin1: bool, b: &[u8]) -> String {
    if latin1 { b.iter().map(|&c| c as char).collect() } else { String::from_utf8_lossy(b).into_owned() }
}

fn start_tag(latin1: bool, e: &quick_xml::events::BytesStart) -> Start {
    let name = e.local_name().as_ref().to_vec();
    let attrs = e
        .attributes()
        .with_checks(false)
        .flatten()
        .map(|a| {
            let raw = decode(latin1, &a.value);
            let v = quick_xml::escape::unescape(&raw).map(|c| c.into_owned()).unwrap_or(raw);
            (a.key.local_name().as_ref().to_vec(), v)
        })
        .collect();
    Start { name, attrs }
}

/// The XML as a stream of the few events we need (like a pull parser).
struct Pull<R: BufRead> {
    r: quick_xml::Reader<R>,
    buf: Vec<u8>,
    /// The end of an empty element, still to report.
    pending_end: bool,
    /// Declared as ISO-8859-1 (or windows-1252): bytes are characters.
    latin1: bool,
}

impl<R: BufRead> Pull<R> {
    fn new(r: R) -> Self {
        let mut r = quick_xml::Reader::from_reader(r);
        let c = r.config_mut();
        c.check_end_names = false;
        c.allow_unmatched_ends = true;
        c.allow_dangling_amp = true;
        Pull { r, buf: Vec::new(), pending_end: false, latin1: false }
    }

    fn next(&mut self) -> anyhow::Result<Ev> {
        if self.pending_end {
            self.pending_end = false;
            return Ok(Ev::End);
        }
        loop {
            self.buf.clear();
            let latin1 = self.latin1;
            let ev = self.r.read_event_into(&mut self.buf).map_err(|e| match e {
                quick_xml::Error::Io(e) => anyhow::anyhow!("reading the guide: {e}"),
                e => anyhow::anyhow!("not valid XML (at byte {}): {e}", self.r.error_position()),
            })?;
            return Ok(match ev {
                Event::Start(e) => Ev::Start(start_tag(latin1, &e)),
                Event::Empty(e) => {
                    let s = start_tag(latin1, &e);
                    self.pending_end = true;
                    Ev::Start(s)
                }
                Event::End(_) => Ev::End,
                Event::Text(t) => Ev::Text(decode(latin1, &t)),
                Event::CData(t) => Ev::Text(decode(latin1, &t)),
                Event::GeneralRef(r) => {
                    let name = decode(latin1, &r);
                    let s = match r.resolve_char_ref() {
                        Ok(Some(c)) => c.to_string(),
                        _ => quick_xml::escape::resolve_predefined_entity(&name)
                            .map(str::to_string)
                            .unwrap_or_else(|| format!("&{name};")),
                    };
                    Ev::Text(s)
                }
                Event::Decl(d) => {
                    if let Some(Ok(enc)) = d.encoding() {
                        let enc = String::from_utf8_lossy(&enc).to_ascii_lowercase();
                        self.latin1 = matches!(
                            enc.as_str(),
                            "iso-8859-1" | "iso8859-1" | "latin1" | "latin-1" | "iso-8859-15" | "windows-1252"
                        );
                    }
                    continue;
                }
                Event::Eof => Ev::Eof,
                _ => continue,
            });
        }
    }

    /// Skip the rest of the element just started.
    fn skip(&mut self) -> anyhow::Result<()> {
        let mut depth = 1;
        while depth > 0 {
            match self.next()? {
                Ev::Start(_) => depth += 1,
                Ev::End => depth -= 1,
                Ev::Eof => break,
                Ev::Text(_) => {}
            }
        }
        Ok(())
    }

    /// The text of the element just started (of nested ones too), trimmed.
    fn text_content(&mut self) -> anyhow::Result<String> {
        let mut s = String::new();
        let mut depth = 1;
        while depth > 0 {
            match self.next()? {
                Ev::Start(_) => depth += 1,
                Ev::End => depth -= 1,
                Ev::Eof => break,
                Ev::Text(t) => {
                    if s.len() < MAX_TEXT * 2 {
                        s.push_str(&t);
                    }
                }
            }
        }
        Ok(s.trim().to_string())
    }

    /// The next child element of the element just started; None at its end.
    fn child(&mut self) -> anyhow::Result<Option<Start>> {
        loop {
            match self.next()? {
                Ev::Start(s) => return Ok(Some(s)),
                Ev::End | Ev::Eof => return Ok(None),
                Ev::Text(_) => {}
            }
        }
    }
}

/// Reads XMLTV, keeping the programmes of matched channels between `from`
/// and `to` (unix seconds).
pub fn read(input: impl Read, matcher: &Matcher, from: i64, to: i64) -> anyhow::Result<Found> {
    let mut p = Pull::new(BufReader::with_capacity(64 * 1024, input));
    let mut matched: HashMap<String, Vec<i64>> = HashMap::new();
    // The guide's channels (they come before its programmes): paired all
    // at once at the first programme.
    let mut all: Vec<GuideChannel> = Vec::new();
    let mut resolved = false;
    // Per channel of the player, per guide channel: several guide channels
    // can match one channel by name ("SRF 1" and "SRF 1 HD"), each with
    // its own, slightly different times; only one of them is taken.
    let mut out: HashMap<i64, Vec<(String, Programme)>> = HashMap::new();
    let mut guide_channels = 0;
    let mut listed = Vec::new();
    let mut depth = 0;
    loop {
        match p.next()? {
            Ev::Eof => break,
            Ev::End => depth = (depth - 1).max(0),
            Ev::Text(_) => {}
            Ev::Start(_) if depth != 1 => depth += 1,
            Ev::Start(s) => match s.name.as_slice() {
                b"channel" => {
                    let id = s.attr("id").unwrap_or("").to_string();
                    let mut names = Vec::new();
                    while let Some(c) = p.child()? {
                        if c.name == b"display-name" {
                            names.push(p.text_content()?);
                        } else {
                            p.skip()?;
                        }
                    }
                    if !id.is_empty() {
                        guide_channels += 1;
                        if listed.len() < MAX_LISTED {
                            let names = names
                                .iter()
                                .filter_map(|n| clip_text(Some(n), MAX_TEXT))
                                .map(|n| n.chars().take(200).collect())
                                .take(3)
                                .collect();
                            listed.push(GuideChannel { id: id.chars().take(200).collect(), names });
                        }
                        if all.len() < MAX_LISTED {
                            all.push(GuideChannel { id: id.clone(), names: names.clone() });
                        }
                        let ids = matcher.find(&id, &names);
                        matched.insert(id, ids);
                    }
                }
                b"programme" => {
                    if !resolved {
                        resolved = true;
                        matched.extend(matcher.pair_all(&all));
                    }
                    let ch = s.attr("channel").unwrap_or("");
                    let ids = matched.entry(ch.to_string()).or_insert_with(|| matcher.find(ch, &[])).clone();
                    let start = s.attr("start").and_then(time);
                    let stop = s.attr("stop").and_then(time);
                    match start {
                        Some(start) if !ids.is_empty() && start < to && stop.unwrap_or(start) >= from => {
                            if let Some(pr) = programme(&mut p, start, stop, crate::guide_kind::documentaries(ch))? {
                                for id in &ids {
                                    out.entry(*id).or_default().push((ch.to_string(), pr.clone()));
                                }
                            }
                        }
                        _ => p.skip()?,
                    }
                }
                _ => p.skip()?,
            },
        }
    }
    // A missing stop: until the next programme starts.
    let programmes = out
        .into_iter()
        .map(|(id, list)| {
            let mut list = one_source(list);
            list.sort_by_key(|p| p.start);
            let starts: Vec<i64> = list.iter().map(|p| p.start).collect();
            let mut seen = HashSet::new();
            let list: Vec<Programme> = list
                .into_iter()
                .enumerate()
                .filter_map(|(i, mut pr)| {
                    if pr.stop <= pr.start {
                        pr.stop = *starts.get(i + 1)?;
                    }
                    (pr.stop >= from).then_some(pr)
                })
                .filter(|pr| seen.insert(pr.start))
                .collect();
            (id, list)
        })
        .collect();
    Ok(Found { programmes, guide_channels, listed })
}

/// The programmes of one guide channel: the one with the most (the first
/// of those in the file).
fn one_source(list: Vec<(String, Programme)>) -> Vec<Programme> {
    let mut order: Vec<&str> = Vec::new();
    let mut count: HashMap<&str, usize> = HashMap::new();
    for (ch, _) in &list {
        if !count.contains_key(ch.as_str()) {
            order.push(ch);
        }
        *count.entry(ch).or_default() += 1;
    }
    let best = order
        .iter()
        .copied()
        .max_by_key(|c| (count[c], std::cmp::Reverse(order.iter().position(|o| o == c))))
        .map(str::to_string);
    list.into_iter().filter(|(ch, _)| Some(ch) == best.as_ref()).map(|(_, p)| p).collect()
}

/// Categories of a programme that are looked at.
const MAX_CATEGORIES: usize = 20;

/// The programme just started; `documentaries`: on a channel that shows
/// nothing else.
fn programme<R: BufRead>(
    p: &mut Pull<R>,
    start: i64,
    stop: Option<i64>,
    documentaries: bool,
) -> anyhow::Result<Option<Programme>> {
    let (mut title, mut subtitle, mut desc, mut episode, mut year, mut image) =
        (None, None, None, None::<String>, None, None);
    let mut categories: Vec<String> = Vec::new();
    while let Some(c) = p.child()? {
        match c.name.as_slice() {
            b"title" => {
                let t = p.text_content()?;
                title.get_or_insert(t);
            }
            b"sub-title" => {
                let t = p.text_content()?;
                subtitle.get_or_insert(t);
            }
            b"desc" => {
                let t = p.text_content()?;
                desc.get_or_insert(t);
            }
            b"category" => {
                let t = p.text_content()?;
                if categories.len() < MAX_CATEGORIES
                    && let Some(c) = clip_text(Some(&t), MAX_TEXT)
                {
                    categories.push(c);
                }
            }
            // The first is the main one.
            b"icon" => {
                if let Some(u) = c.attr("src").map(str::trim).filter(|u| u.starts_with("https://")) {
                    image.get_or_insert(u.to_string());
                }
                p.skip()?;
            }
            b"date" => {
                let t = p.text_content()?;
                if let Some(y) = t.get(..4).and_then(|y| y.parse::<i32>().ok()) {
                    year.get_or_insert(y);
                }
            }
            b"episode-num" => {
                let system = c.attr("system").map(str::to_string);
                let t = p.text_content()?;
                if let Some(e) = episode_num(system.as_deref(), &t)
                    && (episode.is_none() || system.as_deref() == Some("onscreen"))
                {
                    episode = Some(e);
                }
            }
            _ => p.skip()?,
        }
    }
    let Some(title) = title.as_deref().and_then(|t| clip_text(Some(t), MAX_TEXT)) else { return Ok(None) };
    // Some sources repeat the title there.
    let subtitle = subtitle.as_deref().and_then(|t| clip_text(Some(t), MAX_TEXT)).filter(|s| *s != title);
    let kind = crate::guide_kind::of(&crate::guide_kind::Facts {
        title: &title,
        subtitle: subtitle.as_deref(),
        categories: &categories,
        episode: episode.as_deref(),
        year,
        start,
        stop: stop.unwrap_or(0),
        documentaries,
    });
    Ok(Some(Programme {
        start,
        stop: stop.unwrap_or(0),
        title,
        subtitle,
        desc: desc.as_deref().and_then(|t| clip_text(Some(t), MAX_TEXT)),
        category: categories.into_iter().next(),
        episode,
        year,
        kind,
        image,
        ..Default::default()
    }))
}

/// Fails once more than `max` bytes were read (a guide too large).
pub struct Limited<R> {
    inner: R,
    left: u64,
    what: &'static str,
}

impl<R: Read> Limited<R> {
    pub fn new(inner: R, max: u64, what: &'static str) -> Self {
        Limited { inner, left: max, what }
    }
}

impl<R: Read> Read for Limited<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n as u64 > self.left {
            return Err(std::io::Error::other(self.what));
        }
        self.left -= n as u64;
        Ok(n)
    }
}

/// Plain or gzip-compressed (by its first bytes).
pub fn unpack<'a>(input: impl Read + 'a) -> std::io::Result<Box<dyn Read + 'a>> {
    let mut b = BufReader::with_capacity(64 * 1024, input);
    let gz = b.fill_buf()?.starts_with(&[0x1f, 0x8b]);
    Ok(if gz { Box::new(flate2::read::MultiGzDecoder::new(b)) } else { Box::new(b) })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub const GUIDE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE tv SYSTEM "xmltv.dtd">
<tv generator-info-name="test">
  <channel id="srf1"><display-name>SRF 1</display-name><icon src="x.png"/></channel>
  <channel id="zdf"><display-name lang="de">ZDF</display-name></channel>
  <channel id="other"><display-name>Elsewhere TV</display-name></channel>
  <programme start="20261208190000 +0100" stop="20261208193000 +0100" channel="srf1">
    <title lang="de">Tagesschau</title><desc lang="de">Nachrichten &amp; Wetter &#x263A;</desc>
    <category>News</category><category>Weather</category><icon src="http://example.org/plain.jpg"/>
    <icon src="https://example.org/a.jpg" width="640"/><icon src="https://example.org/b.jpg"/>
    <episode-num system="original-air-date">2026-12-08 19:00:00</episode-num>
    <episode-num system="xmltv_ns">1.4.</episode-num><date>2026</date>
  </programme>
  <programme start="20261208193000 +0100" channel="srf1"><title>Meteo</title><sub-title>Meteo</sub-title></programme>
  <programme start="20261208200000 +0100" stop="20261208213000 +0100" channel="srf1">
    <title>Film</title><sub-title>Teil 1</sub-title><icon/><credits><actor>A</actor></credits>
    <episode-num system="xmltv_ns">0.2.</episode-num><episode-num system="onscreen">Folge 3</episode-num>
  </programme>
  <programme start="20261230200000 +0100" stop="20261230213000 +0100" channel="srf1"><title>Too late</title></programme>
  <programme start="20261208200000 +0100" stop="20261208210000 +0100" channel="zdf"><title>heute</title></programme>
  <programme start="20261208200000 +0100" stop="20261208210000 +0100" channel="other"><title>Nobody</title></programme>
  <programme start="20261208210000 +0100" stop="20261208220000 +0100" channel="zdf"><title><![CDATA[Krimi <live>]]></title></programme>
  <programme start="20261208220000 +0100" stop="20261208230000 +0100" channel="zdf"><desc>No title</desc></programme>
  <programme start="20261208230000 +0100" stop="20261208233000 +0100" channel="zdf"/>
</tv>"#;

    pub fn channel(id: i64, name: &str, epg_id: Option<&str>) -> Channel {
        Channel {
            id,
            number: id as u32,
            name: name.into(),
            url: format!("http://example.org/{id}"),
            logo: None,
            group: None,
            epg_id: epg_id.map(Into::into),
            hidden: false,
        }
    }

    fn channels() -> Vec<Channel> {
        vec![
            channel(1, "SRF 1 HD", None),
            channel(2, "Zweites", Some("ZDF")),
            channel(3, "SRF 1", None),
            channel(4, "Unmatched", None),
        ]
    }

    #[test]
    fn times() {
        assert_eq!(time("20261208190000 +0100"), Some(1_796_752_800));
        assert_eq!(time("20261208190000"), Some(1_796_756_400));
        assert_eq!(time("20261208200000 +01:00"), Some(1_796_756_400));
        assert_eq!(time("20261208140000 -0500"), Some(1_796_756_400));
        assert_eq!(time("202612081900"), Some(1_796_756_400));
        assert_eq!(time("20261208"), Some(1_796_688_000));
        assert_eq!(time("19700101000000 +0000"), Some(0));
        assert_eq!(time("2026"), None);
        assert_eq!(time("20261308190000"), None);
        assert_eq!(time(""), None);
    }

    #[test]
    fn episodes() {
        assert_eq!(episode_num(Some("xmltv_ns"), "1.4."), Some("S2 E5".into()));
        assert_eq!(episode_num(Some("xmltv_ns"), ".2/10."), Some("E3".into()));
        assert_eq!(episode_num(Some("xmltv_ns"), " 0 . 0 . 0/1"), Some("S1 E1".into()));
        assert_eq!(episode_num(Some("xmltv_ns"), ".."), None);
        assert_eq!(episode_num(Some("onscreen"), "S01E05"), Some("S01E05".into()));
        assert_eq!(episode_num(None, " "), None);
        assert_eq!(episode_num(None, &"x".repeat(100)).unwrap().len(), 40);
    }

    #[test]
    fn names() {
        assert_eq!(key("SRF 1 HD").as_deref(), Some("srf1"));
        assert_eq!(key("srf1").as_deref(), Some("srf1"));
        assert_eq!(key("ProSieben.ch@SD").as_deref(), Some("prosieben"));
        assert_eq!(key("Das Erste UHD").as_deref(), Some("daserste"));
        assert_eq!(key("Arte 4K").as_deref(), Some("arte"));
        assert_eq!(key("HD").as_deref(), Some("hd"));
        assert_eq!(key("3sat").as_deref(), Some("3sat"));
        assert_eq!(key(" - "), None);
        // Quality anywhere (0.8.24).
        assert_eq!(key("WDR HD Köln").as_deref(), Some("wdrköln"));
        assert_eq!(name_starts("WDR HD Köln"), ["wdr"]);
        assert_eq!(name_starts("NDR FS NDS HD"), ["ndrfs", "ndr"]);
        assert!(name_starts("Das Erste HD").is_empty());
        assert!(name_starts("ZDF").is_empty());
        let m = Matcher::new(&channels());
        // tvg-id first (any case), else names and the id as names.
        assert_eq!(m.find("zdf", &[]), [2]);
        assert_eq!(m.find("srf1", &["SRF 1".into()]), [1, 3]);
        assert_eq!(m.find("x", &["Zweites HD".into()]), [2]);
        assert!(m.find("other", &["Elsewhere".into()]).is_empty());
    }

    #[test]
    fn regional_names() {
        // "WDR HD Köln" (a FRITZ!Box's name) has the guide's "WDR"; "WDR
        // HD Aachen" the guide's own "WDR Aachen"; a channel paired by
        // name keeps its own; "Das Erste HD" never becomes "Das …".
        let player = [
            channel(1, "WDR HD Köln", None),
            channel(2, "WDR HD Aachen", None),
            channel(3, "ZDF HD", None),
            channel(4, "Das Erste HD", None),
        ];
        let xml = r#"<tv>
<channel id="WDR.de"><display-name>WDR</display-name></channel>
<channel id="WDRAachen.de"><display-name>WDR Aachen</display-name></channel>
<channel id="ZDF.de"><display-name>ZDF</display-name></channel>
<channel id="Das.de"><display-name>Das</display-name></channel>
<programme start="20261208180000 +0100" stop="20261208190000 +0100" channel="WDR.de"><title>Lokalzeit</title></programme>
<programme start="20261208180000 +0100" stop="20261208190000 +0100" channel="WDRAachen.de"><title>Lokalzeit Aachen</title></programme>
<programme start="20261208180000 +0100" stop="20261208190000 +0100" channel="ZDF.de"><title>heute</title></programme>
<programme start="20261208180000 +0100" stop="20261208190000 +0100" channel="Das.de"><title>No</title></programme>
</tv>"#;
        let m = Matcher::new(&player);
        let f = read(xml.as_bytes(), &m, 0, i64::MAX).unwrap();
        let title = |id: i64| f.programmes.get(&id).map(|l| l[0].title.clone());
        assert_eq!(title(1).as_deref(), Some("Lokalzeit"));
        assert_eq!(title(2).as_deref(), Some("Lokalzeit Aachen"));
        assert_eq!(title(3).as_deref(), Some("heute"));
        assert_eq!(title(4), None);
        // The guide's names of a channel (for its teletext).
        let guide: Vec<GuideChannel> = f.listed.clone();
        let paired = m.pair_all(&guide);
        assert_eq!(paired_names(&paired, &guide, 1), ["WDR", "WDR.de"]);
    }

    #[test]
    fn one_guide_channel_per_channel() {
        // "SRF 1" and "SRF 1 HD" both match the player's SRF 1 by name; the
        // HD feed has the same programmes two minutes later, and fewer.
        let xml = r#"<tv>
<channel id="SRF1.ch"><display-name>SRF 1</display-name></channel>
<channel id="SRF1HD.ch"><display-name>SRF 1 HD</display-name></channel>
<programme start="20261208180200 +0100" stop="20261208190200 +0100" channel="SRF1HD.ch"><title>A</title></programme>
<programme start="20261208180000 +0100" stop="20261208190000 +0100" channel="SRF1.ch"><title>A</title></programme>
<programme start="20261208190000 +0100" stop="20261208200000 +0100" channel="SRF1.ch"><title>B</title></programme>
<programme start="20261208190200 +0100" stop="20261208200200 +0100" channel="SRF1HD.ch"><title>B</title></programme>
<programme start="20261208200000 +0100" stop="20261208210000 +0100" channel="SRF1.ch"><title>C</title></programme>
</tv>"#;
        let m = Matcher::new(&[channel(1, "SRF 1", None)]);
        let from = time("20261208170000 +0100").unwrap();
        let r = read(xml.as_bytes(), &m, from, from + 86400).unwrap();
        let list = &r.programmes[&1];
        assert_eq!(list.iter().map(|p| p.title.as_str()).collect::<Vec<_>>(), ["A", "B", "C"]);
        assert_eq!(list[0].start, time("20261208180000 +0100").unwrap());
    }

    fn check(r: &Found) {
        assert_eq!(r.guide_channels, 3);
        let mut ids: Vec<_> = r.programmes.keys().copied().collect();
        ids.sort();
        assert_eq!(ids, [1, 2, 3]);
        let srf = &r.programmes[&1];
        assert_eq!(srf.iter().map(|p| p.title.as_str()).collect::<Vec<_>>(), ["Tagesschau", "Meteo", "Film"]);
        assert_eq!(srf[0].desc.as_deref(), Some("Nachrichten & Wetter \u{263A}"));
        assert_eq!(srf[0].episode.as_deref(), Some("S2 E5"));
        assert_eq!(srf[0].year, Some(2026));
        assert_eq!(srf[0].category.as_deref(), Some("News"));
        assert_eq!(srf[0].kind, Some(crate::guide_kind::Kind::News));
        assert_eq!(srf[0].image.as_deref(), Some("https://example.org/a.jpg"), "the first over https");
        assert_eq!((srf[1].subtitle.as_deref(), srf[2].image.as_deref()), (None, None));
        // Without a stop: until the next one.
        assert_eq!(srf[1].stop, srf[2].start);
        assert_eq!(srf[2].subtitle.as_deref(), Some("Teil 1"));
        // As shown on screen wins.
        assert_eq!(srf[2].episode.as_deref(), Some("Folge 3"));
        assert_eq!(srf, &r.programmes[&3]);
        assert_eq!(r.programmes[&2].iter().map(|p| p.title.as_str()).collect::<Vec<_>>(), ["heute", "Krimi <live>"]);
    }

    #[test]
    fn read_plain_and_gzip() {
        use std::io::Write;
        let from = time("20261208180000 +0100").unwrap();
        let m = Matcher::new(&channels());
        check(&read(unpack(GUIDE.as_bytes()).unwrap(), &m, from, from + 7 * 86400).unwrap());
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(GUIDE.as_bytes()).unwrap();
        let gz = gz.finish().unwrap();
        check(&read(unpack(&gz[..]).unwrap(), &m, from, from + 7 * 86400).unwrap());
        // The window: what ended before `from` (or, without a stop,
        // started before it) is left out.
        let r = read(GUIDE.as_bytes(), &m, time("20261208193000 +0100").unwrap(), from + 86400).unwrap();
        assert_eq!(
            r.programmes[&1].iter().map(|p| p.title.as_str()).collect::<Vec<_>>(),
            ["Tagesschau", "Meteo", "Film"]
        );
        let r = read(GUIDE.as_bytes(), &m, time("20261208193001 +0100").unwrap(), from + 86400).unwrap();
        assert_eq!(r.programmes[&1].iter().map(|p| p.title.as_str()).collect::<Vec<_>>(), ["Film"]);
        let r = read(GUIDE.as_bytes(), &m, from, time("20261208200000 +0100").unwrap()).unwrap();
        assert_eq!(r.programmes[&1].iter().map(|p| p.title.as_str()).collect::<Vec<_>>(), ["Tagesschau"]);
        // Limits.
        let e = read(Limited::new(GUIDE.as_bytes(), 100, "too large"), &m, from, from + 86400).unwrap_err();
        assert!(e.to_string().contains("too large"), "{e}");
    }

    #[test]
    fn latin1_and_bad_xml() {
        let xml = b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><tv><channel id=\"zdf\"/>\
            <programme start=\"20261208200000\" stop=\"20261208210000\" channel=\"zdf\"><title>K\xf6nig</title></programme></tv>";
        let m = Matcher::new(&channels());
        let r = read(&xml[..], &m, 0, i64::MAX).unwrap();
        assert_eq!(r.programmes[&2][0].title, "K\u{f6}nig");
        assert_eq!(r.guide_channels, 1);
        let e = read(&b"<tv><channel id=\"a\"></tv"[..], &m, 0, i64::MAX).unwrap_err();
        assert!(e.to_string().starts_with("not valid XML"), "{e}");
        let r = read(&b"<html><body>Not a guide</body></html>"[..], &m, 0, i64::MAX).unwrap();
        assert_eq!((r.guide_channels, r.programmes.len()), (0, 0));
    }
}
