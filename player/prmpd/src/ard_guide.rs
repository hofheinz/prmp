//! The ARD programme guide (0.8.29): the broadcasters' own data for the
//! ARD channels and their regional programmes, and for ONE, ARD alpha,
//! tagesschau24, phoenix, arte, 3sat, KiKA, ZDFinfo and ZDFneo, about a
//! week ahead: long descriptions (with cast and crew), pictures, episode
//! numbers, subtitles and audio description, and the programme's video in
//! the ARD Mediathek. It comes on top of the XMLTV guide: for a channel it
//! knows, its programmes take the XMLTV guide's place for the hours it
//! covers; other channels keep the XMLTV guide's.
//!
//! The data is the public API behind the ARD Mediathek's programme guide
//! (`programm-api.ard.de`, one request per day for all channels needed);
//! a programme's video comes from the Mediathek's own API
//! (`api.ardmediathek.de`). Plain blocking HTTPS through [`Net`].

use crate::net::{Net, NetError};
use crate::online::{Item, Kind};
use crate::tv::Channel;
use crate::tv_guide::{MediathekRef, Programme};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};

/// The programme guide, one day (05:30 to 05:30, German time) per request.
pub const API: &str = "https://programm-api.ard.de/program/api/program";
/// A programme's page in the Mediathek's API, and on the web.
const ITEM_API: &str = "https://api.ardmediathek.de/page-gateway/pages/ard/item/";
const ITEM_PAGE: &str = "https://www.ardmediathek.de/video/";
/// Days asked for, before and after today (the guide has about 8 ahead).
const DAYS_BEFORE: i64 = 1;
const DAYS_AFTER: i64 = 8;
/// Largest answer read (one day of all channels is about 2 MB).
const MAX_DAY: u64 = 24 << 20;
const MAX_ITEM: u64 = 8 << 20;
/// Pictures are asked for at this width.
const PICTURE_WIDTH: &str = "640";
/// Two programmes of the ARD guide this far apart still follow each other
/// (else the XMLTV guide fills the gap).
const GAP_S: i64 = 1800;

/// An ARD channel: its id in the guide and, for a regional programme,
/// the region's id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ard {
    pub main: &'static str,
    pub region: Option<&'static str>,
}

/// The guide's channels and regions, with the names (as [`key`]s) they go
/// by in channel lists (FRITZ!Box, cable and IPTV lists, XMLTV ids).
const CHANNELS: &[(&str, Option<&str>, &[&str])] = &[
    ("daserste", None, &["daserste", "ard", "erste"]),
    ("br", Some("brsued"), &["brsud", "brsued", "bayerischessud", "bayerischesfsud"]),
    ("br", Some("brnord"), &["brnord", "bayerischesnord", "bayerischesfsnord"]),
    ("br", None, &["br", "bayerisches", "bayerischesrundfunk", "bayerischerrundfunk"]),
    ("hr", None, &["hr", "hessischerrundfunk", "hessen"]),
    ("mdr", Some("mdrs"), &["mdrsachsen", "mdrsn", "mdrsac"]),
    ("mdr", Some("mdrsa"), &["mdrsachsenanhalt", "mdrsanhalt", "mdrst", "mdrsaa"]),
    ("mdr", Some("mdrth"), &["mdrthuringen", "mdrthueringen", "mdrth", "mdrthu"]),
    ("mdr", None, &["mdr"]),
    ("ndr", Some("ndrhh"), &["ndrhh", "ndrhamburg"]),
    ("ndr", Some("ndrnds"), &["ndrnds", "ndrniedersachsen", "ndrnieders"]),
    ("ndr", Some("ndrsh"), &["ndrsh", "ndrschleswigholstein"]),
    ("ndr", Some("ndrmvp"), &["ndrmv", "ndrmvp", "ndrmecklenburgvorpommern"]),
    ("ndr", None, &["ndr"]),
    ("radiobremen", None, &["radiobremen", "rb", "rbtv", "bremen"]),
    ("rbb", Some("rbbbe"), &["rbbberlin", "rbbbe", "rbbb"]),
    ("rbb", Some("rbbbr"), &["rbbbrandenburg", "rbbbr", "rbbbrb"]),
    ("rbb", None, &["rbb"]),
    ("sr", None, &["sr", "saarlandischerrundfunk", "srsaarland"]),
    ("swr", Some("swrbw"), &["swrbw", "swrbadenwurttemberg", "swr"]),
    ("swr", Some("swrrp"), &["swrrp", "swrrlp", "swrrheinlandpfalz"]),
    ("wdr", Some("wdrkoel"), &["wdrkoln", "wdrkoeln"]),
    ("wdr", Some("wdrmuen"), &["wdrmunster", "wdrmuenster", "wdrmunsterland"]),
    ("wdr", Some("wdresse"), &["wdressen", "wdrruhr"]),
    ("wdr", Some("wdrsieg"), &["wdrsiegen", "wdrsudwestfalen"]),
    ("wdr", Some("wdrdort"), &["wdrdortmund"]),
    ("wdr", Some("wdraach"), &["wdraachen"]),
    ("wdr", Some("wdrdues"), &["wdrdusseldorf", "wdrduesseldorf"]),
    ("wdr", Some("wdrduis"), &["wdrduisburg"]),
    ("wdr", Some("wdrbiel"), &["wdrbielefeld", "wdrowl"]),
    ("wdr", Some("wdrbonn"), &["wdrbonn"]),
    ("wdr", Some("wdrwupp"), &["wdrwuppertal", "wdrbergischesland"]),
    ("wdr", None, &["wdr"]),
    ("alpha", None, &["ardalpha", "alpha", "bralpha"]),
    ("one", None, &["one", "ardone"]),
    ("tagesschau24", None, &["tagesschau24", "ardtagesschau24", "tagesschau"]),
    ("phoenix", None, &["phoenix"]),
    ("arte", None, &["arte", "artede"]),
    ("3sat", None, &["3sat", "dreisat"]),
    ("kika", None, &["kika", "kikavonardundzdf", "kinderkanal"]),
    ("info", None, &["zdfinfo"]),
    ("neo", None, &["zdfneo"]),
];

/// A channel name as compared: lower case, umlauts as plain letters,
/// without quality words, "Fernsehen" and a country suffix (".de").
pub fn key(name: &str) -> String {
    let lower = name.to_lowercase();
    let lower = lower.strip_suffix(".de").unwrap_or(&lower);
    let mut words: Vec<String> = Vec::new();
    for w in lower.split(|c: char| !c.is_alphanumeric()) {
        let w: String = w
            .chars()
            .map(|c| match c {
                'ä' => 'a',
                'ö' => 'o',
                'ü' => 'u',
                c => c,
            })
            .collect::<String>()
            .replace('ß', "ss");
        if !w.is_empty() && !matches!(w.as_str(), "hd" | "uhd" | "sd" | "fs" | "tv" | "de") {
            words.push(w);
        }
    }
    let mut k = words.concat().replace("fernsehen", "");
    for suffix in ["uhd", "hd"] {
        if k.len() > suffix.len() + 1 && k.ends_with(suffix) {
            k.truncate(k.len() - suffix.len());
        }
    }
    k
}

/// The ARD channel a player channel is, by its name or its guide id; not
/// one whose guide id names another country ("one.ch").
pub fn channel(c: &Channel) -> Option<Ard> {
    if let Some(id) = &c.epg_id {
        let id = id.to_lowercase();
        let b = id.as_bytes();
        if b.len() > 3
            && b[b.len() - 3] == b'.'
            && b[b.len() - 2..].iter().all(u8::is_ascii_lowercase)
            && !id.ends_with(".de")
        {
            return None;
        }
    }
    let keys = [Some(key(&c.name)), c.epg_id.as_deref().map(key)];
    for k in keys.iter().flatten().filter(|k| !k.is_empty()) {
        if let Some((main, region, _)) = CHANNELS.iter().find(|(_, _, names)| names.contains(&k.as_str())) {
            return Some(Ard { main, region: *region });
        }
    }
    None
}

/// "2026-12-22T20:15:00+01:00" (also with fractions or "Z") as unix seconds.
pub fn time(v: &str) -> Option<i64> {
    let (date, rest) = v.split_at_checked(19)?;
    let digits: String = date.chars().filter(char::is_ascii_digit).collect();
    if digits.len() != 14 {
        return None;
    }
    let rest = rest.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let zone = if rest.eq_ignore_ascii_case("z") { "+0000" } else { rest };
    crate::xmltv::time(&format!("{digits} {zone}"))
}

/// One programme of the guide, with the channel (or region) it is on.
#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    pub channel: String,
    pub programme: Programme,
}

fn text(v: &Value, path: &[&str]) -> Option<String> {
    let mut v = v;
    for p in path {
        v = v.get(p)?;
    }
    v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from)
}

/// A programme's kind and year from the first line of its description
/// ("Fernsehfilm Deutschland 2018"), and the description without it.
fn kind_and_year(desc: &str) -> Option<(String, i32, String)> {
    let (first, rest) = desc.split_once('\n').unwrap_or((desc, ""));
    let first = first.trim();
    if first.chars().count() > 60 {
        return None;
    }
    let (head, year) = first.rsplit_once(' ')?;
    let year: i32 = year.parse().ok().filter(|y| (1900..=2100).contains(y))?;
    let kind = head.split_whitespace().next()?;
    // "Spielfilm", "Fernsehserie", "Dokumentation"...: one word, a capital.
    if !kind.chars().next()?.is_uppercase() || kind.chars().any(|c| !c.is_alphabetic() && c != '-') {
        return None;
    }
    Some((kind.to_string(), year, rest.trim().to_string()))
}

/// The programmes in one day's answer of the guide.
pub fn parse(v: &Value) -> Vec<Slot> {
    let mut out = Vec::new();
    let slots =
        v["channels"].as_array().into_iter().flatten().flat_map(|c| {
            c["timeSlots"].as_array().into_iter().flatten().flat_map(|t| t.as_array().into_iter().flatten())
        });
    for s in slots {
        let (Some(start), Some(stop)) = (
            text(s, &["broadcastedOn"]).as_deref().and_then(time),
            text(s, &["broadcastEnd"]).as_deref().and_then(time),
        ) else {
            continue;
        };
        let (Some(channel), Some(title)) = (text(s, &["channel", "id"]), text(s, &["title"])) else { continue };
        let video = s.get("video").filter(|v| v.is_object());
        let mut desc = text(s, &["synopsis"]).or_else(|| video.and_then(|v| text(v, &["text", "short"])));
        let (mut category, mut year) = (None, None);
        if let Some((k, y, rest)) = desc.as_deref().and_then(kind_and_year) {
            category = Some(k);
            year = Some(y);
            desc = (!rest.is_empty()).then_some(rest);
        }
        let episode = video.and_then(|v| {
            let n = |k: &str| v.get(k).and_then(Value::as_u64).filter(|n| *n > 0);
            match (n("seasonNumber"), n("episodeNumber")) {
                (Some(s), Some(e)) => Some(format!("S{s} E{e}")),
                (None, Some(e)) => Some(format!("E{e}")),
                _ => None,
            }
        });
        let features: Vec<&str> =
            s["binaryFeatures"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let image = text(s, &["images", "aspect16x9", "src"])
            .or_else(|| video.and_then(|v| text(v, &["imageUrl"])))
            .map(|u| u.replace("{width}", PICTURE_WIDTH))
            .filter(|u| u.starts_with("https://"));
        // The Mediathek's page of it: with its dates when the answer has
        // them (one channel asked for), else only its id.
        let at = |k: &str| video.and_then(|v| text(v, &[k])).as_deref().and_then(time);
        let mediathek = video
            .and_then(|v| text(v, &["sourceId"]))
            .or_else(|| text(s, &["links", "target", "urlId"]))
            .filter(|id| valid_id(id))
            .map(|id| MediathekRef { id, from: at("availableFrom"), to: at("availableTo") });
        let programme = Programme {
            start,
            stop,
            title,
            subtitle: text(s, &["subline"]),
            desc,
            category,
            episode,
            year,
            image,
            subtitles: features.contains(&"UT"),
            audio_description: features.contains(&"AD"),
            mediathek,
        };
        out.push(Slot { channel, programme });
    }
    out
}

/// The programmes of `ard` among `slots`: at each start time the region's
/// own one if there is one, else the channel's, else the first region's.
pub fn pick(slots: &[Slot], ard: Ard) -> Vec<Programme> {
    let rank = |s: &Slot| {
        if Some(s.channel.as_str()) == ard.region {
            0
        } else if s.channel == ard.main {
            1
        } else {
            2
        }
    };
    let mut best: HashMap<i64, &Slot> = HashMap::new();
    for s in slots.iter().filter(|s| s.channel == ard.main || s.channel.starts_with(ard.main)) {
        match best.get(&s.programme.start) {
            Some(b) if rank(b) <= rank(s) => {}
            _ => {
                best.insert(s.programme.start, s);
            }
        }
    }
    let mut out: Vec<Programme> = best.into_values().map(|s| s.programme.clone()).collect();
    out.sort_by_key(|p| p.start);
    // A regional programme inside a longer one: the longer one ends there.
    for i in 1..out.len() {
        if out[i - 1].stop > out[i].start {
            out[i - 1].stop = out[i].start;
        }
    }
    out.retain(|p| p.stop > p.start);
    out
}

/// The XMLTV guide's programmes of a channel with the ARD guide's in their
/// place, for each stretch of time the ARD guide covers.
pub fn merge(xmltv: Vec<Programme>, ard: Vec<Programme>) -> Vec<Programme> {
    if ard.is_empty() {
        return xmltv;
    }
    let mut spans: Vec<(i64, i64)> = Vec::new();
    for p in &ard {
        match spans.last_mut() {
            Some(s) if p.start <= s.1 + GAP_S => s.1 = s.1.max(p.stop),
            _ => spans.push((p.start, p.stop)),
        }
    }
    // Kept: XMLTV programmes that mostly lie outside them.
    let covered = |p: &Programme| {
        spans.iter().any(|&(a, b)| {
            let overlap = p.stop.min(b) - p.start.max(a);
            overlap > 0 && overlap * 2 >= p.stop - p.start
        })
    };
    let mut out: Vec<Programme> = xmltv.into_iter().filter(|p| !covered(p)).collect();
    out.extend(ard);
    out.sort_by_key(|p| p.start);
    out
}

/// A day as the guide names it, `days` after 1970-01-01.
fn day(days: i64) -> String {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

/// What the ARD guide added: programmes per player channel, and how many
/// of the player's channels it knows.
#[derive(Debug, Default)]
pub struct Details {
    pub channels: HashMap<i64, Vec<Programme>>,
    pub known: usize,
    pub days: usize,
}

/// Fetch the ARD guide for those of `channels` it knows, from yesterday
/// (German time) to about a week ahead. A day it does not have (yet) is
/// left out; none at all is an error.
pub fn fetch(net: &Net, channels: &[Channel], at: i64) -> anyhow::Result<Details> {
    let ours: Vec<(i64, Ard)> = channels.iter().filter_map(|c| channel(c).map(|a| (c.id, a))).collect();
    if ours.is_empty() {
        return Ok(Details::default());
    }
    let mains: BTreeSet<&str> = ours.iter().map(|(_, a)| a.main).collect();
    let ids = mains.into_iter().collect::<Vec<_>>().join(",");
    // German time is an hour or two ahead of UTC.
    let today = (at + 3600).div_euclid(86400);
    let mut slots = Vec::new();
    let mut days = 0;
    let mut failed = None;
    for d in today - DAYS_BEFORE..=today + DAYS_AFTER {
        let url = format!("{API}?day={}&channelIds={ids}&mode=channel", day(d));
        match net
            .get(&url, MAX_DAY)
            .and_then(|b| serde_json::from_slice::<Value>(&b).map_err(|e| NetError::Failed(format!("{API}: {e}"))))
        {
            Ok(v) => {
                days += 1;
                slots.extend(parse(&v));
            }
            // Beyond what it has.
            Err(NetError::NotFound) => {}
            Err(e) => failed = Some(e),
        }
    }
    if days == 0 {
        anyhow::bail!("{}", failed.map_or("no days".to_string(), |e| e.to_string()));
    }
    let mut out = HashMap::new();
    for (id, ard) in &ours {
        let list = pick(&slots, *ard);
        if !list.is_empty() {
            out.insert(*id, list);
        }
    }
    Ok(Details { known: ours.len(), channels: out, days })
}

/// A Mediathek id: what the guide gives (base64url), nothing else.
pub fn valid_id(id: &str) -> bool {
    (8..=300).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// A programme's video in the ARD Mediathek as an online video that mpv
/// plays from its address: the original sound (with `accessible`, the
/// audio description if there is one), HLS if offered, else the largest
/// MP4.
pub fn video(net: &Net, id: &str, accessible: bool) -> Result<Item, NetError> {
    if !valid_id(id) {
        return Err(NetError::Failed("not a Mediathek programme".into()));
    }
    let b = net.get(&format!("{ITEM_API}{id}?embedded=false"), MAX_ITEM)?;
    let v: Value = serde_json::from_slice(&b).map_err(|e| NetError::Failed(format!("Mediathek: {e}")))?;
    item(&v, id, accessible).ok_or_else(|| NetError::Failed("the Mediathek has no video for it (any more)".into()))
}

/// [`video`] from the Mediathek's answer.
pub fn item(v: &Value, id: &str, accessible: bool) -> Option<Item> {
    let w = v["widgets"].as_array()?.iter().find(|w| w["mediaCollection"]["embedded"]["streams"].is_array())?;
    let e = &w["mediaCollection"]["embedded"];
    let media: Vec<&Value> = e["streams"]
        .as_array()?
        .iter()
        .filter(|s| s["kind"].as_str().is_none_or(|k| k == "main"))
        .flat_map(|s| s["media"].as_array().into_iter().flatten())
        .collect();
    let sound = |m: &Value| m["audios"][0]["kind"].as_str().unwrap_or("standard").to_string();
    let wanted = if accessible { "audio-description" } else { "standard" };
    let pool: Vec<&Value> = {
        let w: Vec<&Value> = media.iter().copied().filter(|m| sound(m) == wanted).collect();
        if w.is_empty() { media.iter().copied().filter(|m| sound(m) == "standard").collect() } else { w }
    };
    let pool = if pool.is_empty() { media } else { pool };
    let url_of = |m: &Value| m["url"].as_str().filter(|u| u.starts_with("https://")).map(String::from);
    let hls = pool.iter().find(|m| m["mimeType"].as_str().is_some_and(|t| t.contains("mpegurl")));
    let url = hls.and_then(|m| url_of(m)).or_else(|| {
        pool.iter()
            .filter(|m| m["mimeType"].as_str().is_some_and(|t| t.contains("mp4")))
            .max_by_key(|m| m["maxHResolutionPx"].as_u64().unwrap_or(0))
            .and_then(|m| url_of(m))
    })?;
    let meta = &e["meta"];
    Item {
        url,
        title: text(meta, &["title"]).or_else(|| text(w, &["title"])).unwrap_or_default(),
        id: Some(id.to_string()),
        channel: text(meta, &["publicationService", "name"]).or_else(|| text(meta, &["clipSourceName"])),
        duration_ms: meta["durationSeconds"].as_u64().map(|s| s * 1000),
        thumbnail: None,
        kind: Kind::Video,
        live: false,
        resume_ms: None,
        aired: text(meta, &["broadcastedOnDateTime"]).as_deref().and_then(time),
        description: text(meta, &["synopsis"]).or_else(|| text(w, &["synopsis"])),
        page: Some(format!("{ITEM_PAGE}{id}")),
    }
    .clean()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ch(name: &str, epg: Option<&str>) -> Channel {
        crate::xmltv::tests::channel(1, name, epg)
    }

    #[test]
    fn channels() {
        let a = |main, region| Some(Ard { main, region });
        for (name, want) in [
            ("Das Erste HD", a("daserste", None)),
            ("BR Fernsehen Süd HD", a("br", Some("brsued"))),
            ("BR Süd HD", a("br", Some("brsued"))),
            ("hr-fernsehen HD", a("hr", None)),
            ("MDR Sachsen HD", a("mdr", Some("mdrs"))),
            ("MDR S-Anhalt HD", a("mdr", Some("mdrsa"))),
            ("NDR FS HH HD", a("ndr", Some("ndrhh"))),
            ("NDR Fernsehen Niedersachsen", a("ndr", Some("ndrnds"))),
            ("Radio Bremen HD", a("radiobremen", None)),
            ("rbb Berlin HD", a("rbb", Some("rbbbe"))),
            ("SR Fernsehen HD", a("sr", None)),
            ("SWR BW HD", a("swr", Some("swrbw"))),
            ("SWR RP HD", a("swr", Some("swrrp"))),
            ("WDR HD Köln", a("wdr", Some("wdrkoel"))),
            ("WDR HD Münster", a("wdr", Some("wdrmuen"))),
            ("ARD-alpha HD", a("alpha", None)),
            ("tagesschau24 HD", a("tagesschau24", None)),
            ("ONE HD", a("one", None)),
            ("phoenix HD", a("phoenix", None)),
            ("KiKA HD", a("kika", None)),
            ("ZDFinfo HD", a("info", None)),
            ("zdf_neo HD", a("neo", None)),
            ("3sat HD", a("3sat", None)),
            ("arte HD", a("arte", None)),
            ("ZDF HD", None),
            ("RTL", None),
            ("SRF 1", None),
        ] {
            assert_eq!(channel(&ch(name, None)), want, "{name}");
        }
        // By its guide id when the name says nothing.
        assert_eq!(channel(&ch("Kanal 7", Some("BRFernsehenSüd.de"))), a("br", Some("brsued")));
        // Not another country's channel of the same name.
        assert_eq!(channel(&ch("One", Some("one.ch"))), None);
        assert_eq!(channel(&ch("ONE HD", Some("ONE.de"))), a("one", None));
    }

    #[test]
    fn times() {
        assert_eq!(time("2026-12-22T20:15:00+01:00"), Some(1_797_966_900));
        assert_eq!(time("2026-12-22T19:15:00Z"), time("2026-12-22T20:15:00+01:00"));
        assert_eq!(time("2026-12-22T19:06:12.108Z"), Some(time("2026-12-22T19:06:00Z").unwrap() + 12));
        assert_eq!(time("2026-12-22"), None);
        assert_eq!(day(time("2026-12-22T12:00:00Z").unwrap().div_euclid(86400)), "2026-12-22");
        assert_eq!(day(0), "1970-01-01");
    }

    /// One slot as the guide sends it (made up).
    fn slot(channel: &str, start: &str, end: &str, title: &str) -> Value {
        json!({
            "title": title,
            "channel": {"id": channel},
            "broadcastedOn": start,
            "broadcastEnd": end,
            "subline": "Folge eins",
            "synopsis": "Fernsehserie Deutschland 2026\n\nEine Geschichte.\n\nMit A, B u.a. | Regie: C",
            "binaryFeatures": ["AD", "UT"],
            "images": {"aspect16x9": {"src": "https://img.example/x?w={width}"}},
            "video": {
                "sourceId": "Y3JpZDovL2V4YW1wbGU",
                "seasonNumber": 5,
                "episodeNumber": 1,
                "availableFrom": "2026-12-18T05:30:00+01:00",
                "availableTo": "2027-12-18T05:30:00+01:00"
            }
        })
    }

    #[test]
    fn reads_the_guide() {
        let v = json!({"channels": [{"id": "daserste", "timeSlots": [[
            slot("daserste", "2026-12-22T20:15:00+01:00", "2026-12-22T21:00:00+01:00", "Serie"),
            {"title": "Ohne Zeit", "channel": {"id": "daserste"}},
            {"title": "Kurz", "channel": {"id": "daserste"},
             "broadcastedOn": "2026-12-22T21:00:00+01:00", "broadcastEnd": "2026-12-22T21:15:00+01:00",
             "links": {"target": {"urlId": "Y3JpZDovL2t1cno"}}},
        ]]}]});
        let s = parse(&v);
        assert_eq!(s.len(), 2);
        // Without the video's part (several channels asked for): the id.
        let k = &s[1].programme;
        assert_eq!(k.mediathek, Some(MediathekRef { id: "Y3JpZDovL2t1cno".into(), from: None, to: None }));
        assert_eq!((k.desc.as_deref(), k.episode.as_deref()), (None, None));
        let p = &s[0].programme;
        assert_eq!((p.title.as_str(), p.subtitle.as_deref()), ("Serie", Some("Folge eins")));
        assert_eq!(
            (p.category.as_deref(), p.year, p.episode.as_deref()),
            (Some("Fernsehserie"), Some(2026), Some("S5 E1"))
        );
        assert_eq!(p.desc.as_deref(), Some("Eine Geschichte.\n\nMit A, B u.a. | Regie: C"));
        assert!(p.subtitles && p.audio_description);
        assert_eq!(p.image.as_deref(), Some("https://img.example/x?w=640"));
        let m = p.mediathek.as_ref().unwrap();
        assert_eq!(m.id, "Y3JpZDovL2V4YW1wbGU");
        assert!(m.from.unwrap() < p.start && m.to.unwrap() > p.stop);
        assert_eq!(p.stop - p.start, 45 * 60);
    }

    fn p(start: i64, stop: i64, title: &str) -> Programme {
        Programme { start, stop, title: title.into(), ..Default::default() }
    }

    fn s(channel: &str, start: i64, stop: i64, title: &str) -> Slot {
        Slot { channel: channel.into(), programme: p(start, stop, title) }
    }

    #[test]
    fn regions() {
        let slots = [
            s("wdr", 0, 100, "Morgen"),
            s("wdrkoel", 100, 130, "Lokalzeit Köln"),
            s("wdrbonn", 100, 130, "Lokalzeit Bonn"),
            s("wdr", 130, 200, "Mittag"),
            s("swrbw", 0, 100, "BW"),
            s("swrrp", 0, 100, "RP"),
            s("swrbw", 100, 200, "Beide"),
            s("br", 0, 200, "Lang"),
            s("brsued", 100, 150, "Süd"),
        ];
        let titles = |l: Vec<Programme>| l.into_iter().map(|p| (p.title, p.start, p.stop)).collect::<Vec<_>>();
        let wdr = |region| pick(&slots, Ard { main: "wdr", region });
        assert_eq!(
            titles(wdr(Some("wdrbonn"))),
            [("Morgen".into(), 0, 100), ("Lokalzeit Bonn".into(), 100, 130), ("Mittag".into(), 130, 200)]
        );
        // Without a region: the first.
        assert_eq!(titles(wdr(None))[1].0, "Lokalzeit Köln");
        let rp = pick(&slots, Ard { main: "swr", region: Some("swrrp") });
        assert_eq!(titles(rp), [("RP".into(), 0, 100), ("Beide".into(), 100, 200)]);
        // A window inside a longer programme ends it there.
        let br = pick(&slots, Ard { main: "br", region: Some("brsued") });
        assert_eq!(titles(br), [("Lang".into(), 0, 100), ("Süd".into(), 100, 150)]);
    }

    #[test]
    fn merges() {
        let xmltv =
            vec![p(0, 100, "x1"), p(100, 200, "x2"), p(200, 300, "x3"), p(5000, 5100, "x4"), p(9000, 9100, "x5")];
        let ard = vec![p(95, 205, "a1"), p(205, 290, "a2"), p(5000, 5100, "a3")];
        let got: Vec<String> = merge(xmltv, ard).into_iter().map(|p| p.title).collect();
        assert_eq!(got, ["x1", "a1", "a2", "a3", "x5"]);
        assert_eq!(merge(vec![p(0, 1, "x")], vec![]).len(), 1);
    }

    /// The real guide and Mediathek (network; `cargo test -- --ignored`).
    #[test]
    #[ignore]
    fn live() {
        let net = Net::new(&crate::config::DownloadsConfig::default());
        let names = ["Das Erste HD", "WDR HD Köln", "SWR BW HD", "BR Süd HD", "3sat HD", "ZDF HD"];
        let channels: Vec<Channel> =
            names.iter().enumerate().map(|(i, n)| crate::xmltv::tests::channel(i as i64, n, None)).collect();
        let at = crate::tv_guide::now();
        let d = fetch(&net, &channels, at).unwrap();
        println!("{} known, {} days, {} channels", d.known, d.days, d.channels.len());
        assert_eq!(d.known, 5);
        assert!(d.days >= 7, "{} days", d.days);
        for (id, list) in &d.channels {
            let long = list.iter().filter(|p| p.desc.as_ref().is_some_and(|t| t.len() > 200)).count();
            let last = list.last().unwrap().stop;
            println!(
                "{}: {} programmes, {long} long texts, until +{} h",
                names[*id as usize],
                list.len(),
                (last - at) / 3600
            );
            assert!(list.windows(2).all(|w| w[0].stop <= w[1].start), "overlaps");
        }
        let with = d.channels.values().flatten().filter(|p| p.mediathek.is_some()).count();
        println!("{with} with a Mediathek page");
        let p = d.channels[&0].iter().rev().find(|p| p.mediathek.is_some() && p.stop < at - 3600).unwrap();
        println!("{} | {:?} | {:?} | {:?}", p.title, p.episode, p.category, p.image);
        let it = video(&net, &p.mediathek.as_ref().unwrap().id, false).unwrap();
        println!("{} {} {:?}", it.title, it.url, it.duration_ms);
    }

    #[test]
    fn videos() {
        let media = |kind: &str, mime: &str, px: u64, url: &str| json!({"mimeType": mime, "maxHResolutionPx": px, "audios": [{"kind": kind}], "url": url});
        let v = json!({"widgets": [{
            "title": "Widget",
            "mediaCollection": {"embedded": {
                "meta": {"title": "Folge 1", "durationSeconds": 2673, "synopsis": "Text",
                         "publicationService": {"name": "Das Erste"},
                         "broadcastedOnDateTime": "2026-12-22T19:15:00Z"},
                "streams": [{"kind": "main", "media": [
                    media("audio-description", "video/mp4", 1920, "https://v.example/ad.mp4"),
                    media("standard", "video/mp4", 960, "https://v.example/960.mp4"),
                    media("standard", "video/mp4", 1920, "https://v.example/1920.mp4"),
                ]}]
            }}
        }]});
        let it = item(&v, "Y3JpZDovL2V4YW1wbGU", false).unwrap();
        assert_eq!(it.url, "https://v.example/1920.mp4");
        assert_eq!((it.title.as_str(), it.channel.as_deref()), ("Folge 1", Some("Das Erste")));
        assert_eq!(it.duration_ms, Some(2_673_000));
        assert_eq!(it.page.as_deref(), Some("https://www.ardmediathek.de/video/Y3JpZDovL2V4YW1wbGU"));
        assert_eq!(item(&v, "Y3JpZDovL2V4YW1wbGU", true).unwrap().url, "https://v.example/ad.mp4");
        // HLS first.
        let mut h = v.clone();
        h["widgets"][0]["mediaCollection"]["embedded"]["streams"][0]["media"].as_array_mut().unwrap().push(media(
            "standard",
            "application/vnd.apple.mpegurl",
            1920,
            "https://v.example/m.m3u8",
        ));
        assert_eq!(item(&h, "Y3JpZDovL2V4YW1wbGU", false).unwrap().url, "https://v.example/m.m3u8");
        assert!(item(&json!({"widgets": []}), "Y3JpZDovL2V4YW1wbGU", false).is_none());
        assert!(!valid_id("../etc") && !valid_id("short"));
    }
}
