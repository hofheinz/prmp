//! Swiss television's catch-up TV (SRG SSR: Play SRF, Play RTS, Play RSI
//! and RTR) in the search of the Mediatheken: its public interface, the
//! "integration layer" that SRG's own programs use. MediathekViewWeb's
//! index has only those of its programmes that play everywhere.
//!
//! It looks for the words in everything about a programme, what is said in
//! it included, so its newest answers alone would hold little: it is asked
//! for the best ones, too. The answers depend on where they are asked from:
//! a programme that SRG may not send there carries a block reason
//! ([`Item::blocked`]). What plays is the programme's page, through yt-dlp,
//! which knows it.

use crate::mediathek::{MediathekError, Query, VERSIONS};
use crate::net::{Ask, Net, NetError, encode};
use crate::online::{Item, Kind};
use serde_json::Value;
use std::collections::HashSet;
use std::time::Duration;

/// SRG's units with their own catch-up TV: German, French, Italian,
/// Romansh.
pub const UNITS: [&str; 4] = ["srf", "rts", "rsi", "rtr"];
pub const API: &str = "https://il.srgssr.ch/integrationlayer";
const PICTURES: &str = "https://il.srgssr.ch/images/";
/// So many programmes are asked for at a time, as some are left out.
const PAGE: usize = 50;
/// The header of an answer that says where the question came from:
/// "CH", or "WW" for elsewhere.
const PLACE: &str = "x-location-info";
const MAX_ANSWER: u64 = 6 << 20;
/// What is found goes into a list with the other broadcasters', which does
/// not wait longer.
const WITHIN: Duration = Duration::from_secs(8);

pub struct Srg {
    net: Net,
    api: String,
    units: Vec<String>,
}

/// As compared: lower case, and "ss" for "ß", which Swiss German does
/// without.
fn plain(s: &str) -> String {
    s.to_lowercase().replace('ß', "ss")
}

/// The units a search is for: all, or those its channel names (`!srf`,
/// `!srf1`).
fn units_for<'a>(units: &'a [String], q: &Query) -> Vec<&'a str> {
    let wanted: Vec<String> = q.channel.iter().map(|c| plain(c)).collect();
    units.iter().map(String::as_str).filter(|u| wanted.iter().all(|w| w.starts_with(u) || u.starts_with(w))).collect()
}

/// The question for programmes of `unit`: the `newest` for `q`, or the best.
fn search_url(api: &str, unit: &str, q: &Query, newest: bool) -> Option<String> {
    let words: Vec<String> =
        [&q.words, &q.topic, &q.title, &q.description].into_iter().flatten().map(|w| plain(w)).collect();
    // A channel alone has no words to look for.
    if words.is_empty() {
        return None;
    }
    let mut url = format!(
        "{api}/2.0/{unit}/searchResultMediaList?q={}&mediaType=video&operator=and&enableFuzzySearch=false\
         &includeAggregations=false&pageSize={PAGE}{}",
        encode(&words.join(" ")),
        if newest { "&sortBy=date&sortDir=desc" } else { "" }
    );
    for (k, m) in [("durationFromInMinutes", q.min_minutes), ("durationToInMinutes", q.max_minutes)] {
        if let Some(m) = m {
            url += &format!("&{k}={m}");
        }
    }
    Some(url)
}

/// The programmes of some answers, each once. A broadcast is offered as a
/// whole and in parts (the reports of the news): the parts are left out
/// where the whole is there as well.
fn found(answers: &[Value], q: &Query, swiss: bool) -> Vec<Item> {
    let mut seen = HashSet::new();
    let all = answers.iter().flat_map(|a| a["searchResultMediaList"].as_array().into_iter().flatten());
    let all: Vec<(&str, Item)> = all
        .filter_map(|m| Some((m["episode"]["id"].as_str().unwrap_or_default(), item(m, q, swiss)?)))
        .filter(|(_, i)| seen.insert(i.id.clone()))
        .collect();
    let whole = |of: &str| all.iter().filter(|(e, _)| *e == of).filter_map(|(_, i)| i.duration_ms).max();
    let part = |(e, i): &&(&str, Item)| !e.is_empty() && i.duration_ms < whole(e);
    all.iter().filter(|x| !part(x)).map(|(_, i)| i.clone()).collect()
}

/// A programme as an online video; `None`: nothing that can be played
/// (any more, or yet), or not what `q` asks for. `swiss`: the player is in
/// Switzerland.
fn item(m: &Value, q: &Query, swiss: bool) -> Option<Item> {
    let s = |v: &Value| v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from);
    let urn = s(&m["urn"]).filter(|u| u.chars().all(|c| c.is_ascii_alphanumeric() || ":-_".contains(c)))?;
    let title = s(&m["title"])?;
    if m["mediaType"].as_str().is_some_and(|t| t != "VIDEO") {
        return None;
    }
    let blocked = match m["blockReason"].as_str() {
        None => false,
        Some("GEOBLOCK") => !swiss,
        Some("VPNORPROXYDETECTED") => true,
        // Shown in the evening only: it says so when played.
        Some("AGERATING12" | "AGERATING18") => false,
        // Not yet, no longer, or not allowed to anyone.
        Some(_) => return None,
    };
    let unit = m["vendor"].as_str().unwrap_or_default().to_lowercase();
    if !UNITS.contains(&unit.as_str()) {
        return None;
    }
    let show = s(&m["show"]["title"]);
    let about = s(&m["description"]).or_else(|| s(&m["lead"]));
    let (t, p) = (plain(&title), plain(show.as_deref().unwrap_or_default()));
    let d = plain(&format!("{} {}", s(&m["lead"]).unwrap_or_default(), about.as_deref().unwrap_or_default()));
    let all = |words: &[String], of: &[&str]| words.iter().all(|w| of.iter().any(|o| o.contains(&plain(w))));
    // As in the index: words are looked for in the title and the series.
    if !(all(&q.words, &[&t, &p]) && all(&q.title, &[&t]) && all(&q.topic, &[&p]) && all(&q.description, &[&d])) {
        return None;
    }
    if !q.wants_versions() && VERSIONS.iter().any(|v| t.contains(v) || p.contains(v)) {
        return None;
    }
    let vendor = unit.to_uppercase();
    let i = Item {
        url: format!("https://www.{unit}.ch/play/tv/-/video/-?urn={urn}"),
        title,
        id: Some(urn),
        channel: Some(match show {
            Some(show) if !t.contains(&p) => format!("{vendor} · {show}"),
            _ => vendor,
        }),
        duration_ms: m["duration"].as_u64().filter(|d| *d > 0),
        thumbnail: s(&m["imageUrl"]).map(|u| format!("{PICTURES}?imageUrl={}&format=jpg&width=480", encode(&u))),
        kind: Kind::Video,
        aired: m["date"].as_str().and_then(crate::ard_guide::time),
        description: about,
        ..Item::default()
    };
    i.clean().map(|i| Item { blocked, ..i })
}

impl Srg {
    /// `None`: no unit is asked.
    pub fn new(units: &[String]) -> Option<Srg> {
        Srg::with_api(API, units)
    }

    pub fn with_api(api: &str, units: &[String]) -> Option<Srg> {
        let net = Net::new(&crate::config::DownloadsConfig::default());
        (!units.is_empty()).then(|| Srg { net, api: api.to_string(), units: units.to_vec() })
    }

    /// An answer, and whether it was given to Switzerland.
    fn get(&self, url: &str) -> Result<(Value, bool), MediathekError> {
        let failed = |e: NetError| MediathekError::Failed(format!("Swiss television: {e}"));
        let ask = Ask { max: MAX_ANSWER, timeout: WITHIN, ..Ask::default() };
        let a = self.net.ask(url, &ask).map_err(failed)?;
        let swiss = a.headers.get(PLACE).is_some_and(|p| p == "CH");
        let v = serde_json::from_slice(&a.good(url).map_err(failed)?);
        Ok((v.map_err(|e| MediathekError::Failed(format!("Swiss television: {e}")))?, swiss))
    }

    fn of_unit(&self, unit: &str, q: &Query, n: usize) -> Result<Vec<Item>, MediathekError> {
        let urls = [true, false].map(|newest| search_url(&self.api, unit, q, newest));
        let [Some(newest), Some(best)] = urls else { return Ok(vec![]) };
        let (newest, best) = std::thread::scope(|s| {
            let best = s.spawn(|| self.get(&best));
            (self.get(&newest), best.join())
        });
        // One of the two is enough.
        let (answers, swiss): (Vec<Value>, Vec<bool>) = match (newest, best) {
            (Err(e), Ok(Err(_)) | Err(_)) => return Err(e),
            (a, b) => a.into_iter().chain(b.into_iter().flatten()).unzip(),
        };
        let mut all = found(&answers, q, swiss.contains(&true));
        all.sort_by_key(|i| std::cmp::Reverse(i.aired));
        all.truncate(n);
        Ok(all)
    }

    /// Programmes for `q`, up to `n` of each unit.
    pub fn search(&self, q: &Query, n: usize) -> Result<Vec<Item>, MediathekError> {
        let units = units_for(&self.units, q);
        let answers: Vec<_> = std::thread::scope(|s| {
            let asked: Vec<_> = units.iter().map(|u| s.spawn(|| self.of_unit(u, q, n))).collect();
            asked.into_iter().filter_map(|h| h.join().ok()).collect()
        });
        let (mut out, mut error) = (Vec::new(), None);
        for a in answers {
            match a {
                Ok(items) => out.extend(items),
                Err(e) => error = Some(e),
            }
        }
        // One that does not answer takes nothing away from the others.
        match error {
            Some(e) if out.is_empty() => Err(e),
            Some(e) => {
                tracing::info!("{e}");
                Ok(out)
            }
            None => Ok(out),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn q(s: &str) -> Query {
        Query::parse(s).unwrap()
    }

    #[test]
    fn questions() {
        let all = UNITS.map(String::from);
        assert_eq!(units_for(&all, &q("berge")), UNITS);
        assert_eq!(units_for(&all, &q("berge !SRF1")), ["srf"]);
        assert_eq!(units_for(&all, &q("berge !r")), ["rts", "rsi", "rtr"]);
        assert!(units_for(&all, &q("berge !ard")).is_empty());
        assert_eq!(
            search_url("http://x", "srf", &q("große Berge >20 <60"), true).unwrap(),
            "http://x/2.0/srf/searchResultMediaList?q=grosse%20berge&mediaType=video&operator=and\
             &enableFuzzySearch=false&includeAggregations=false&pageSize=50&sortBy=date&sortDir=desc\
             &durationFromInMinutes=20&durationToInMinutes=60"
        );
        assert!(search_url("http://x", "srf", &q("pass"), false).unwrap().ends_with("&pageSize=50"));
        assert_eq!(search_url("http://x", "srf", &q("!srf"), true), None);
    }

    /// A programme as the interface describes it (made up).
    fn programme() -> Value {
        json!({"id": "0a-1", "mediaType": "VIDEO", "vendor": "SRF", "urn": "urn:srf:video:0a-1",
            "title": "Über den grossen Pass", "lead": "Vier Tage zu Fuss.", "description": "Eine Wanderung.",
            "imageUrl": "https://img.example.ch/p/1.jpg", "type": "EPISODE", "date": "2026-12-20T20:05:00+01:00",
            "duration": 3_000_000, "show": {"title": "Berge und Täler"}})
    }

    #[test]
    fn programmes() {
        let item = |m: &Value, q: &Query| super::item(m, q, false);
        let i = item(&programme(), &q("großen täler")).unwrap();
        assert_eq!(i.url, "https://www.srf.ch/play/tv/-/video/-?urn=urn:srf:video:0a-1");
        assert_eq!(i.channel.as_deref(), Some("SRF · Berge und Täler"));
        assert_eq!((i.duration_ms, i.aired, i.blocked), (Some(3_000_000), Some(1_797_793_500), false));
        assert_eq!(
            i.thumbnail.as_deref(),
            Some("https://il.srgssr.ch/images/?imageUrl=https%3A%2F%2Fimg.example.ch%2Fp%2F1.jpg&format=jpg&width=480")
        );
        assert_eq!(i.description.as_deref(), Some("Eine Wanderung."));
        // Words of the description alone are not enough, unless asked for.
        assert!(item(&programme(), &q("wanderung")).is_none());
        assert!(item(&programme(), &q("*wanderung")).is_some());
        assert!(item(&programme(), &q("#berge +pass")).is_some());
        assert!(item(&programme(), &q("#pass")).is_none());
        // What plays in Switzerland only is marked; what nobody can play is
        // left out.
        let with = |k: &str, v: &str| {
            let mut p = programme();
            p[k] = json!(v);
            item(&p, &q("pass"))
        };
        assert!(with("blockReason", "GEOBLOCK").unwrap().blocked);
        assert!(!with("blockReason", "AGERATING12").unwrap().blocked);
        assert!(with("blockReason", "ENDDATE").is_none());
        assert!(with("mediaType", "AUDIO").is_none());
        assert!(with("vendor", "TVO").is_none());
        assert!(with("urn", "urn:srf:video:x&y=1").is_none());
        // In Switzerland, nothing is blocked for being Swiss only.
        let mut p = programme();
        p["blockReason"] = json!("GEOBLOCK");
        assert!(!super::item(&p, &q("pass"), true).unwrap().blocked);
        // With sign language only if asked for.
        p["show"]["title"] = json!("Berge und Täler in Gebärdensprache");
        assert!(item(&p, &q("pass")).is_none());
        assert!(item(&p, &q("pass gebärdensprache")).is_some());
    }

    #[test]
    fn a_broadcast_and_its_parts() {
        let part = |id: &str, title: &str, minutes: u64, episode: &str| {
            let mut p = programme();
            p["urn"] = json!(format!("urn:srf:video:{id}"));
            p["title"] = json!(title);
            p["duration"] = json!(minutes * 60_000);
            p["episode"] = json!({"id": episode});
            p
        };
        let news = [
            part("1", "Der neue Pass", 3, "e1"),
            part("2", "Berge und Täler vom 20.12.", 28, "e1"),
            part("3", "Ein anderer Pass", 4, "e2"),
        ];
        // The second answer has one of them again.
        let answers = [json!({"searchResultMediaList": news}), json!({"searchResultMediaList": [news[2]]}), json!({})];
        let ids = |s: &str| found(&answers, &q(s), false).into_iter().map(|i| i.id.unwrap()).collect::<Vec<_>>();
        assert_eq!(ids("berge"), ["urn:srf:video:2", "urn:srf:video:3"]);
        // The whole is not what is looked for here.
        assert_eq!(ids("pass"), ["urn:srf:video:1", "urn:srf:video:3"]);
    }
}

/// Against the real interface:
/// `cargo test -p prmpd live_srg -- --ignored --nocapture`.
#[cfg(test)]
mod live {
    use super::*;

    #[test]
    #[ignore]
    fn live_srg() {
        let s = Srg::new(&UNITS.map(String::from)).unwrap();
        for q in ["tagesschau", "berge >20", "#dok !srf", "montagne", "matterhorn"] {
            let t = std::time::Instant::now();
            let items = s.search(&Query::parse(q).unwrap(), 5).unwrap();
            println!("{q}: {} in {:?}", items.len(), t.elapsed());
            assert!(!items.is_empty(), "{q}");
            for i in &items {
                println!(
                    "  {} | {:?} | {:?} | {:?} | blocked {}",
                    i.title, i.channel, i.duration_ms, i.aired, i.blocked
                );
            }
        }
    }
}
