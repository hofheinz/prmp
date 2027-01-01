//! Search in the public broadcasters' Mediatheken (ARD and its regional
//! channels, ZDF, arte, 3sat, KiKA, phoenix, ORF, SRF and more) through the
//! public API of MediathekViewWeb, which indexes their programmes with
//! direct video addresses. The results are online videos (`online::Item`)
//! that mpv plays from those addresses, without yt-dlp; favourites,
//! playlists, history and resume work as for any other.
//!
//! Pictures: the index has none, so the app asks the player for one per
//! programme (`/online/picture`); it is found on the programme's page
//! (the ARD Mediathek's API, else the page's `og:image`), downloaded,
//! and kept in memory for a while.
//!
//! Swiss television is asked as well (`srg.rs`), and each video found is
//! tried for whether the broadcaster sends it to where the player is
//! (`reach.rs`).
//!
//! Plain blocking HTTPS (ureq); callers run it with `spawn_blocking`.

use crate::net::{Answer, Ask, Net};
use crate::online::{Item, Kind, MAX_QUERY, is_media};
use crate::reach::{Reach, Verdict};
use crate::srg::Srg;
use crate::util::web_url;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// MediathekViewWeb's search.
pub const API: &str = "https://mediathekviewweb.de/api/query";
/// Largest answer read from the search (50 results are about 60 kB).
const MAX_ANSWER: u64 = 4 << 20;
/// Largest page read for its picture, and largest picture.
const MAX_PAGE: u64 = 3 << 20;
const MAX_PICTURE: u64 = 3 << 20;
/// Pictures kept in memory: at most this many, and this many bytes.
const PICTURES_KEPT: usize = 400;
const PICTURE_BYTES_KEPT: usize = 40 << 20;
/// A page without a picture is not asked again for this long.
const NO_PICTURE_FOR: Duration = Duration::from_secs(3600);
/// Words in titles of versions most people do not look for: shown only
/// when the search asks for them.
pub const VERSIONS: [&str; 4] = ["audiodeskription", "gebärdensprache", "hörfassung", "klare sprache"];
/// A search waits this long for what the videos' servers say of them.
const TRIED_WITHIN: Duration = Duration::from_secs(2);

#[derive(Debug, thiserror::Error)]
pub enum MediathekError {
    #[error("{0}")]
    Bad(String),
    #[error("{0}")]
    Failed(String),
}

/// A search as typed, MediathekViewWeb's way: words are looked for in
/// titles and topics; `!ard` limits the channel, `#tatort` the topic,
/// `+word` the title, `*word` the description; `>40` and `<90` the
/// duration in minutes.
#[derive(Debug, Default, PartialEq)]
pub struct Query {
    pub words: Vec<String>,
    pub channel: Vec<String>,
    pub topic: Vec<String>,
    pub title: Vec<String>,
    pub description: Vec<String>,
    pub min_minutes: Option<u32>,
    pub max_minutes: Option<u32>,
}

impl Query {
    pub fn parse(text: &str) -> Result<Query, MediathekError> {
        let t = text.trim();
        if t.is_empty() || t.chars().count() > MAX_QUERY || t.chars().any(char::is_control) {
            return Err(MediathekError::Bad("give a search of 1 to 200 characters".into()));
        }
        let mut q = Query::default();
        for w in t.split_whitespace() {
            let mut chars = w.chars();
            let first = chars.next().unwrap_or(' ');
            let rest: String = chars.as_str().to_string();
            let minutes = || rest.parse::<u32>().ok().filter(|m| *m <= 24 * 60);
            match first {
                '!' if !rest.is_empty() => q.channel.push(rest.clone()),
                '#' if !rest.is_empty() => q.topic.push(rest.clone()),
                '+' if !rest.is_empty() => q.title.push(rest.clone()),
                '*' if !rest.is_empty() => q.description.push(rest.clone()),
                '>' if minutes().is_some() => q.min_minutes = minutes(),
                '<' if minutes().is_some() => q.max_minutes = minutes(),
                _ => q.words.push(w.to_string()),
            }
        }
        let nothing = [&q.words, &q.channel, &q.topic, &q.title, &q.description].iter().all(|w| w.is_empty());
        if nothing {
            return Err(MediathekError::Bad("give a word to look for".into()));
        }
        Ok(q)
    }

    /// The request: newest first, nothing announced for later, `size`
    /// results from `offset`.
    pub fn body(&self, offset: u32, size: u32) -> Value {
        let mut queries = Vec::new();
        let mut add = |fields: &[&str], words: &[String]| {
            if !words.is_empty() {
                queries.push(json!({"fields": fields, "query": words.join(" ")}));
            }
        };
        add(&["title", "topic"], &self.words);
        add(&["channel"], &self.channel);
        add(&["topic"], &self.topic);
        add(&["title"], &self.title);
        add(&["description"], &self.description);
        let mut b = json!({
            "queries": queries,
            "sortBy": "timestamp",
            "sortOrder": "desc",
            "future": false,
            "offset": offset,
            "size": size,
        });
        if let Some(m) = self.min_minutes {
            b["duration_min"] = json!(m * 60);
        }
        if let Some(m) = self.max_minutes {
            b["duration_max"] = json!(m * 60);
        }
        b
    }

    /// Whether the search names one of [`VERSIONS`] (then they stay).
    pub fn wants_versions(&self) -> bool {
        let all = [&self.words, &self.title, &self.topic, &self.description];
        all.iter().flat_map(|w| w.iter()).any(|w| {
            let w = w.to_lowercase();
            VERSIONS.iter().any(|v| v.starts_with(&w) && w.chars().count() >= 4)
        })
    }
}

/// The videos of an answer, at most `n`: the best quality each has, an
/// item per video address, without [`VERSIONS`] unless `q` asks for them.
pub fn parse_results(v: &Value, q: &Query, n: usize) -> Result<Vec<Item>, MediathekError> {
    if let Some(e) = v.get("err").filter(|e| !e.is_null()) {
        let msg = match e {
            Value::Array(a) => a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("; "),
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        return Err(MediathekError::Failed(msg.chars().take(300).collect()));
    }
    let results = v
        .pointer("/result/results")
        .and_then(Value::as_array)
        .ok_or_else(|| MediathekError::Failed("an answer without results".into()))?;
    let versions = q.wants_versions();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for r in results {
        let s = |k: &str| r.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
        let Some(url) = ["url_video_hd", "url_video", "url_video_low"].iter().find_map(|k| s(k).filter(|u| web_url(u)))
        else {
            continue;
        };
        let title = s("title").unwrap_or_default();
        let lower = title.to_lowercase();
        if !versions && VERSIONS.iter().any(|v| lower.contains(v)) {
            continue;
        }
        if !seen.insert(url.to_string()) {
            continue;
        }
        let topic = s("topic");
        // "ARD · Tatort" for a title that does not say its programme.
        let channel = match (s("channel"), topic) {
            (Some(c), Some(t)) if !lower.contains(&t.to_lowercase()) => Some(format!("{c} · {t}")),
            (c, _) => c.map(str::to_string),
        };
        let item = Item {
            url: url.to_string(),
            title: title.to_string(),
            id: s("id").map(str::to_string),
            channel,
            duration_ms: r.get("duration").and_then(Value::as_u64).filter(|d| *d > 0).map(|d| d * 1000),
            kind: Kind::Video,
            aired: r.get("timestamp").and_then(Value::as_i64).filter(|t| *t > 0),
            description: s("description").map(str::to_string),
            page: s("url_website").map(str::to_string),
            ..Item::default()
        };
        if let Some(i) = item.clean() {
            out.push(i);
        }
        if out.len() >= n {
            break;
        }
    }
    Ok(out)
}

/// The index's videos with Swiss television's, newest first. A programme
/// in both is the index's: mpv plays its address without yt-dlp.
fn merged(index: Vec<Item>, mut swiss: Vec<Item>, n: usize) -> Vec<Item> {
    swiss.retain(|s| {
        !index.iter().any(|i| i.page.as_deref().zip(s.id.as_deref()).is_some_and(|(p, id)| p.contains(id)))
    });
    let newest = |v: &mut Vec<Item>| v.sort_by_key(|i| std::cmp::Reverse(i.aired));
    newest(&mut swiss);
    swiss.truncate(n);
    let mut all = index;
    all.append(&mut swiss);
    newest(&mut all);
    all
}

/// The picture of a programme page: on the ARD Mediathek its API's first
/// picture of the item; elsewhere the page's `og:image`. Smaller sizes
/// where the address says the size.
pub fn picture_source(page: &str) -> Option<PictureSource> {
    let rest = page.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    if host == "www.ardmediathek.de" && path.starts_with("video/") {
        let id = path.split(['?', '#']).next()?.trim_end_matches('/').rsplit('/').next()?;
        if !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            return Some(PictureSource::ArdItem(format!(
                "https://api.ardmediathek.de/page-gateway/pages/ard/item/{id}?embedded=false"
            )));
        }
    }
    Some(PictureSource::Page(page.to_string()))
}

#[derive(Debug, PartialEq)]
pub enum PictureSource {
    /// The ARD Mediathek's description of an item (JSON).
    ArdItem(String),
    /// A web page with `og:image`.
    Page(String),
}

/// The first picture address in the ARD Mediathek's item description,
/// at 480 pixels wide.
pub fn ard_picture(text: &str) -> Option<String> {
    const P: &str = "https://api.ardmediathek.de/image-service/images/";
    let at = text.find(P)?;
    let end = text[at..].find(['"', '\\', ' ']).map(|e| at + e)?;
    let url = &text[at..end];
    let base = url.split('?').next()?;
    let ch = url.split(['?', '&']).find_map(|p| p.strip_prefix("ch="));
    Some(match ch {
        Some(ch) => format!("{base}?w=480&ch={ch}"),
        None => format!("{base}?w=480"),
    })
}

/// A page's `og:image` (HTML-escaped ampersands undone), smaller where the
/// address names its layout (ZDF's `layout=1920x1080`).
pub fn og_image(html: &str) -> Option<String> {
    let mut rest = html;
    while let Some(at) = rest.find("<meta") {
        rest = &rest[at + 5..];
        let tag = &rest[..rest.find('>').unwrap_or(rest.len())];
        if !(tag.contains("\"og:image\"") || tag.contains("'og:image'")) {
            continue;
        }
        let c = tag.find("content=")?;
        let v = &tag[c + 8..];
        let q = v.chars().next()?;
        if q != '"' && q != '\'' {
            continue;
        }
        let v = &v[1..];
        let url = v[..v.find(q)?].replace("&amp;", "&");
        if !web_url(&url) || !url.starts_with("https://") {
            return None;
        }
        return Some(match url.split_once("layout=") {
            Some((a, b)) if b.split('&').next().is_some_and(|l| l.contains('x')) => {
                let after = b.find('&').map(|i| &b[i..]).unwrap_or("");
                format!("{a}layout=384x216{after}")
            }
            _ => url,
        });
    }
    None
}

/// A page address the player fetches a picture for: https, a name (not
/// an address or the player's own network).
pub fn fetchable(page: &str) -> bool {
    let Some(rest) = page.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("").to_ascii_lowercase();
    let host = host.rsplit_once('@').map(|(_, h)| h.to_string()).unwrap_or(host);
    web_url(page)
        && host.contains('.')
        && !host.contains(':')
        && !host.ends_with(".local")
        && !host.ends_with(".lan")
        && !host.ends_with(".internal")
        && !host.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// A picture as served: its type and bytes.
#[derive(Clone)]
pub struct Picture {
    pub mime: String,
    pub bytes: Vec<u8>,
}

#[derive(Default)]
struct Kept {
    pictures: HashMap<String, Picture>,
    order: VecDeque<String>,
    bytes: usize,
    none: HashMap<String, Instant>,
}

pub struct Mediathek {
    net: Net,
    api: String,
    srg: Option<Srg>,
    reach: Reach,
    kept: Mutex<Kept>,
}

impl Mediathek {
    /// With Swiss television's `units` (`[online_video] mediathek_srg`).
    pub fn new(units: &[String]) -> Mediathek {
        Mediathek::with_apis(API, Srg::new(units))
    }

    pub fn with_apis(api: &str, srg: Option<Srg>) -> Mediathek {
        // Switched on with the online videos, not with the downloads.
        let net = Net::new(&crate::config::DownloadsConfig::default());
        Mediathek { net, api: api.to_string(), srg, reach: Reach::new(), kept: Mutex::default() }
    }

    fn ask(&self, url: &str, what: &str, ask: Ask) -> Result<Answer, MediathekError> {
        let ask = Ask { timeout: Duration::from_secs(20), ..ask };
        let a = self.net.ask(url, &ask).map_err(|e| MediathekError::Failed(format!("{what}: {e}")))?;
        if !(200..300).contains(&a.status) {
            return Err(MediathekError::Failed(format!("{what}: HTTP {}", a.status)));
        }
        Ok(a)
    }

    /// Videos for `text`, newest first: up to `n` from MediathekViewWeb,
    /// and up to `n` from Swiss television, which the others' would else
    /// crowd out.
    pub fn search(&self, text: &str, n: usize) -> Result<Vec<Item>, MediathekError> {
        let q = Query::parse(text)?;
        let (index, swiss) = std::thread::scope(|s| {
            let swiss = self.srg.as_ref().map(|srg| s.spawn(|| srg.search(&q, n)));
            let index = self.search_index(&q, n).map(|items| self.tried(items));
            (index, swiss.and_then(|h| h.join().ok()))
        });
        match (index, swiss) {
            (Ok(index), Some(Ok(swiss))) => Ok(merged(index, swiss, n)),
            (Ok(items), None) => Ok(items),
            (Ok(items), Some(Err(e))) => {
                tracing::info!("{e}");
                Ok(items)
            }
            (Err(e), Some(Ok(swiss))) if !swiss.is_empty() => {
                tracing::info!("{e}");
                Ok(merged(vec![], swiss, n))
            }
            (Err(e), _) => Err(e),
        }
    }

    /// `items` marked as the broadcasters' servers answer the player
    /// ([`Item::blocked`]), without those that are gone.
    pub fn tried(&self, items: Vec<Item>) -> Vec<Item> {
        // A page, which yt-dlp reads, says nothing of its video.
        let urls: Vec<&str> = items.iter().map(|i| if is_media(&i.url) { i.url.as_str() } else { "" }).collect();
        let said = self.reach.of(&urls, TRIED_WITHIN);
        items
            .into_iter()
            .zip(said)
            .filter(|(_, v)| *v != Some(Verdict::Gone))
            .map(|(i, v)| Item { blocked: v == Some(Verdict::NotHere), ..i })
            .collect()
    }

    /// What the server of the video at `url` says of it.
    pub fn reach(&self, url: &str) -> Option<Verdict> {
        self.reach.of(&[url], TRIED_WITHIN)[0]
    }

    fn search_index(&self, q: &Query, n: usize) -> Result<Vec<Item>, MediathekError> {
        // More than asked: some are other versions or the same video.
        let size = (n * 2).clamp(10, 100) as u32;
        // MediathekViewWeb takes the JSON as text/plain.
        let body = q.body(0, size).to_string();
        let ask = Ask { max: MAX_ANSWER, post: Some(("text/plain", &body)), ..Ask::default() };
        let body = self.ask(&self.api, "the Mediathek search", ask)?.body;
        let v: Value = serde_json::from_slice(&body)
            .map_err(|e| MediathekError::Failed(format!("the Mediathek search answered no JSON: {e}")))?;
        parse_results(&v, q, n).map_err(|e| match e {
            MediathekError::Failed(m) => MediathekError::Failed(format!("the Mediathek search failed: {m}")),
            other => other,
        })
    }

    /// The picture of programme page `page`, fetched once and kept.
    pub fn picture(&self, page: &str) -> Result<Option<Picture>, MediathekError> {
        if !fetchable(page) {
            return Err(MediathekError::Bad("not a programme page".into()));
        }
        {
            let mut k = self.kept.lock().unwrap();
            if let Some(p) = k.pictures.get(page) {
                return Ok(Some(p.clone()));
            }
            if k.none.get(page).is_some_and(|t| t.elapsed() < NO_PICTURE_FOR) {
                return Ok(None);
            }
            k.none.retain(|_, t| t.elapsed() < NO_PICTURE_FOR);
        }
        let found = self.fetch_picture(page);
        let mut k = self.kept.lock().unwrap();
        match found {
            Ok(Some(p)) => {
                // (Two may have asked for it at the same time.)
                if k.pictures.insert(page.to_string(), p.clone()).is_none() {
                    k.bytes += p.bytes.len();
                    k.order.push_back(page.to_string());
                }
                while k.order.len() > PICTURES_KEPT || k.bytes > PICTURE_BYTES_KEPT {
                    let Some(old) = k.order.pop_front() else { break };
                    if let Some(o) = k.pictures.remove(&old) {
                        k.bytes -= o.bytes.len();
                    }
                }
                Ok(Some(p))
            }
            Ok(None) => {
                k.none.insert(page.to_string(), Instant::now());
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    fn fetch_picture(&self, page: &str) -> Result<Option<Picture>, MediathekError> {
        let get = |url: &str, max: u64| self.ask(url, "picture", Ask { max, ..Ask::default() });
        let url = match picture_source(page) {
            Some(PictureSource::ArdItem(api)) => ard_picture(&String::from_utf8_lossy(&get(&api, MAX_PAGE)?.body)),
            Some(PictureSource::Page(p)) => og_image(&String::from_utf8_lossy(&get(&p, MAX_PAGE)?.body)),
            None => None,
        };
        let Some(url) = url.filter(|u| fetchable(u)) else { return Ok(None) };
        let Answer { mime, body: bytes, .. } = get(&url, MAX_PICTURE)?;
        let mime = mime.unwrap_or_default();
        if !matches!(mime.as_str(), "image/jpeg" | "image/png" | "image/webp") {
            return Ok(None);
        }
        Ok(Some(Picture { mime, bytes }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_syntax() {
        let q = Query::parse(" krimi !ard #Abend >80 <100 +nacht *see  ").unwrap();
        assert_eq!(q.words, ["krimi"]);
        assert_eq!(q.channel, ["ard"]);
        assert_eq!(q.topic, ["Abend"]);
        assert_eq!(q.title, ["nacht"]);
        assert_eq!(q.description, ["see"]);
        assert_eq!((q.min_minutes, q.max_minutes), (Some(80), Some(100)));
        let b = q.body(0, 20);
        assert_eq!(b["queries"][0], json!({"fields": ["title", "topic"], "query": "krimi"}));
        assert_eq!(b["queries"][1], json!({"fields": ["channel"], "query": "ard"}));
        assert_eq!(b["duration_min"], 4800);
        assert_eq!(b["duration_max"], 6000);
        assert_eq!((b["sortBy"].as_str(), b["future"].as_bool()), (Some("timestamp"), Some(false)));
        // A lone sign is a word; a channel alone lists its newest.
        assert_eq!(Query::parse("! >x").unwrap().words, ["!", ">x"]);
        assert!(Query::parse("!zdf").is_ok());
        assert!(Query::parse(" ").is_err());
        assert!(Query::parse(">10").is_err());
        assert!(Query::parse(&"x".repeat(201)).is_err());
    }

    /// An answer as MediathekViewWeb gives it (made-up programmes).
    fn answer() -> Value {
        let r = |ch: &str, topic: &str, title: &str, hd: &str, sd: &str| {
            json!({"channel": ch, "topic": topic, "title": title, "description": "Worum es geht.",
                   "timestamp": 1_797_900_000, "duration": 5400, "size": 1, "id": "x1",
                   "url_website": "https://www.example.org/sendung", "url_subtitle": "",
                   "url_video": sd, "url_video_low": "", "url_video_hd": hd})
        };
        json!({"result": {"results": [
            r("ARD", "Krimi am Abend", "Die stille See", "https://cdn.example.org/a_hd.mp4", "https://cdn.example.org/a.mp4"),
            r("ARD", "Krimi am Abend", "Die stille See (Audiodeskription)", "https://cdn.example.org/b_hd.mp4", ""),
            r("ZDF", "Nachrichten", "Nachrichten vom Abend", "", "https://cdn.example.org/c.mp4"),
            r("ZDF", "Nachrichten", "Nachrichten vom Abend", "", "https://cdn.example.org/c.mp4"),
            r("3Sat", "Kultur", "Ohne Video", "", "rtmp://old.example.org/x"),
        ], "queryInfo": {}}, "err": null})
    }

    #[test]
    fn results() {
        let q = Query::parse("abend").unwrap();
        let items = parse_results(&answer(), &q, 10).unwrap();
        assert_eq!(items.len(), 2, "no other version, no duplicate, no video without http(s)");
        assert_eq!(items[0].url, "https://cdn.example.org/a_hd.mp4");
        assert_eq!(items[0].channel.as_deref(), Some("ARD · Krimi am Abend"));
        assert_eq!(items[0].duration_ms, Some(5_400_000));
        assert_eq!(items[0].aired, Some(1_797_900_000));
        assert_eq!(items[0].page.as_deref(), Some("https://www.example.org/sendung"));
        assert_eq!(items[0].description.as_deref(), Some("Worum es geht."));
        // The title says its programme: the channel alone.
        assert_eq!(items[1].channel.as_deref(), Some("ZDF"));
        assert_eq!(items[1].url, "https://cdn.example.org/c.mp4");
        // Asked for: the other versions stay.
        let q = Query::parse("see audiodeskription").unwrap();
        assert_eq!(parse_results(&answer(), &q, 10).unwrap().len(), 3);
        assert_eq!(parse_results(&answer(), &q, 1).unwrap().len(), 1);
        let err = json!({"err": ["query failed"], "result": null});
        assert!(matches!(parse_results(&err, &q, 10), Err(MediathekError::Failed(m)) if m == "query failed"));
    }

    #[test]
    fn swiss_television_beside_the_index() {
        let i = |id: &str, page: Option<&str>, aired: i64| Item {
            id: Some(id.into()),
            page: page.map(String::from),
            aired: Some(aired),
            ..Item::default()
        };
        let index = vec![
            i("a", Some("https://www.zdf.de/a"), 50),
            i("b", Some("https://www.srf.ch/play/tv/x/video/y?urn=urn:srf:video:7"), 40),
            i("c", None, 30),
        ];
        let swiss =
            vec![i("urn:srf:video:7", None, 40), i("urn:rts:video:1", None, 10), i("urn:srf:video:8", None, 45)];
        let ids = |n| merged(index.clone(), swiss.clone(), n).into_iter().map(|i| i.id.unwrap()).collect::<Vec<_>>();
        assert_eq!(ids(5), ["a", "urn:srf:video:8", "b", "c", "urn:rts:video:1"]);
        assert_eq!(ids(1), ["a", "urn:srf:video:8", "b", "c"]);
    }

    #[test]
    fn pictures() {
        assert_eq!(
            picture_source("https://www.ardmediathek.de/video/krimi/die-stille-see/das-erste/Y3JpZDovL2V4YW1wbGU"),
            Some(PictureSource::ArdItem(
                "https://api.ardmediathek.de/page-gateway/pages/ard/item/Y3JpZDovL2V4YW1wbGU?embedded=false".into()
            ))
        );
        assert_eq!(
            picture_source("https://www.zdf.de/video/x-100"),
            Some(PictureSource::Page("https://www.zdf.de/video/x-100".into()))
        );
        assert_eq!(picture_source("http://www.zdf.de/x"), None);
        let ard = r#"{"image":{"src":"https://api.ardmediathek.de/image-service/images/urn:ard:image:abc?w={width}&ch=12ab","alt":"x"}}"#;
        assert_eq!(
            ard_picture(ard).as_deref(),
            Some("https://api.ardmediathek.de/image-service/images/urn:ard:image:abc?w=480&ch=12ab")
        );
        assert_eq!(ard_picture("{}"), None);
        let html = r#"<head><meta name="x" content="y"><meta property="og:image" content="https://img.example.org/p?id=1&amp;layout=1920x1080"/></head>"#;
        assert_eq!(og_image(html).as_deref(), Some("https://img.example.org/p?id=1&layout=384x216"));
        let plain = r#"<meta content='https://img.example.org/b.jpg' property='og:image'>"#;
        assert_eq!(og_image(plain).as_deref(), Some("https://img.example.org/b.jpg"));
        let plain = r#"<meta property='og:image' content='https://img.example.org/a.jpg'>"#;
        assert_eq!(og_image(plain).as_deref(), Some("https://img.example.org/a.jpg"));
        assert_eq!(og_image(r#"<meta property="og:image" content="http://img.example.org/a.jpg">"#), None);
        assert!(fetchable("https://www.zdf.de/video/x"));
        for bad in [
            "http://www.zdf.de/x",
            "https://192.168.1.1/x",
            "https://localhost/x",
            "https://box.local/x",
            "https://www.zdf.de:8443/x",
            "https://user@10.0.0.1/x",
        ] {
            assert!(!fetchable(bad), "{bad}");
        }
    }
}

/// Against the real MediathekViewWeb and broadcasters' sites:
/// `cargo test -p prmpd live_mediathek -- --ignored --nocapture`.
#[cfg(test)]
mod live {
    use super::*;

    #[test]
    #[ignore]
    fn live_mediathek() {
        let m = Mediathek::new(&crate::srg::UNITS.map(String::from));
        for q in ["tagesschau", "!zdf heute journal", "#tatort >80"] {
            let items = m.search(q, 5).unwrap();
            assert!(!items.is_empty(), "{q}");
            for i in &items {
                println!(
                    "{q}: {} | {:?} | {:?} | blocked {} | {}",
                    i.title, i.channel, i.duration_ms, i.blocked, i.url
                );
                if let Some(p) = i.page.as_deref().filter(|p| p.contains("ardmediathek.de") || p.contains("zdf.de")) {
                    match m.picture(p) {
                        Ok(Some(pic)) => println!("  picture {} {} bytes", pic.mime, pic.bytes.len()),
                        other => println!(
                            "  picture: {:?}",
                            other.map(|p| p.map(|p| p.bytes.len())).map_err(|e| e.to_string())
                        ),
                    }
                }
            }
        }
    }
}
