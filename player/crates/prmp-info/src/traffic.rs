//! Closures, roadworks and reports on German motorways, read from the
//! interface of the Autobahn GmbH's app.

use crate::map::{self, Point};
use crate::text::parse_iso;
use serde_json::Value;

/// What is in the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// The road is closed.
    Closed,
    /// A junction's entry or exit is closed.
    Junction,
    /// Traffic jams, accidents and other reports.
    Report,
    /// Roadworks.
    Works,
}

/// One entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The motorway, "A7".
    pub road: String,
    /// What.
    pub kind: Kind,
    /// Between which junctions.
    pub place: String,
    /// In which direction.
    pub direction: String,
    /// More about it.
    pub text: String,
    /// Where it begins, on the map.
    pub at: Point,
    /// The part of the road, on the map; may be empty.
    pub line: Vec<Point>,
    /// Since or from when.
    pub from: Option<i64>,
    /// Until when.
    pub until: Option<i64>,
    /// The times it applies at, if only at some; they count, not the two
    /// above.
    pub spans: Vec<(i64, i64)>,
    /// It has not begun yet.
    pub future: bool,
    /// For lorries only (a weight limit).
    pub lorries: bool,
}

/// The parts of the service this page uses.
pub const SERVICES: [&str; 3] = ["closure", "warning", "roadworks"];

/// The address of one [`SERVICES`] entry for a motorway ("A7").
pub fn service_url(road: &str, service: &str) -> String {
    format!("https://verkehr.autobahn.de/o/autobahn/{road}/services/{service}")
}

/// Whether a motorway's name can be put into an address.
pub fn is_road(t: &str) -> bool {
    t.len() <= 5 && t.starts_with('A') && t.len() > 1 && t[1..].chars().all(|c| c.is_ascii_alphanumeric())
}

/// Read an answer to [`service_url`]. Times without a zone are German ones,
/// `offset` ahead of UTC.
pub fn parse_service(v: &Value, road: &str, service: &str, offset: impl Fn(i64) -> i32 + Copy) -> Vec<Entry> {
    v[service].as_array().into_iter().flatten().filter_map(|e| entry(e, road, service, offset)).collect()
}

fn entry(e: &Value, road: &str, service: &str, offset: impl Fn(i64) -> i32 + Copy) -> Option<Entry> {
    let number = |v: &Value| v.as_f64().or_else(|| v.as_str()?.trim().parse().ok());
    let c = &e["coordinate"];
    let (lat, lon) = (number(&c["lat"])?, number(&c["long"])?);
    if !(45.0..57.0).contains(&lat) || !(3.0..18.0).contains(&lon) {
        return None;
    }
    let display = e["display_type"].as_str().unwrap_or("");
    let blocked = match &e["isBlocked"] {
        Value::Bool(b) => *b,
        v => v.as_str() == Some("true"),
    };
    let kind = match (service, display) {
        (_, "CLOSURE_ENTRY_EXIT") => Kind::Junction,
        ("closure", _) => Kind::Closed,
        ("roadworks", _) if blocked => Kind::Closed,
        ("roadworks", _) => Kind::Works,
        _ => Kind::Report,
    };
    let title = e["title"].as_str().unwrap_or("").trim();
    let subtitle = e["subtitle"].as_str().unwrap_or("").trim();
    let mut names: Vec<String> = Vec::new();
    // "A7 | AS Eins (1) - AS Zwei (2)" and the direction; or the name of
    // the works, and then where.
    let (mut place, direction) = match title.split_once('|') {
        Some((_, t)) => (tidy(t), tidy(subtitle)),
        None if subtitle.is_empty() => (works(title, road), String::new()),
        None => {
            names.push(works(title, road));
            (tidy(subtitle), subtitle.find("(aus ").map_or("", |i| subtitle[i..].trim_matches(['(', ')'])).to_owned())
        }
    };
    // From a junction to itself: at it.
    if let Some((a, b)) = place.split_once(" – ")
        && a == b
    {
        place = a.to_owned();
    }
    let mut facts: Vec<String> = Vec::new();
    let mut spans: Vec<(i64, i64)> = Vec::new();
    let (mut from, mut until) = (None, None);
    // A list of times until the next empty line: when it is so, and when
    // it is not (left out).
    let mut times: Option<bool> = None;
    let lines =
        e["description"].as_array().into_iter().flatten().filter_map(|l| l.as_str()).flat_map(|l| l.split('\n'));
    for l in lines.map(str::trim) {
        let after = |what: &str| l.strip_prefix(what).map(str::trim);
        if l.is_empty() {
            times = None;
        } else if let Some(t) = after("Beginn:") {
            from = from.or_else(|| german_time(t, offset));
        } else if let Some(t) = after("Ende:") {
            until = until.or_else(|| german_time(t, offset));
        } else if l.contains("zu folgenden Zeiträumen gültig") {
            times = Some(true);
        } else if l.contains("nicht an folgenden Tagen") {
            times = Some(false);
        } else if let Some(good) = times {
            spans.extend(span(l, offset).filter(|_| good));
        } else if let Some(t) = after("Länge:") {
            for t in t.split('|').map(str::trim) {
                if let Some(km) = t.strip_suffix("km").and_then(|n| n.trim().parse::<f32>().ok()) {
                    let m = (km * 20.0).round() * 50.0;
                    facts.push(if m < 1000.0 { format!("{} m", m.max(50.0)) } else { format!("{} km", km.round()) });
                } else if let Some(v) = t.strip_prefix("Max.") {
                    facts.push(format!("max. {}", v.trim()));
                }
            }
        } else if l.contains(" -> ") || l.contains(" --> ") || left_out(l) {
            // Where, once more, and what says nothing on a TV.
        } else if ["Auffahrt auf", "Abfahrt von"].iter().any(|w| l.starts_with(w)) {
            if kind == Kind::Junction {
                names.push(l.split(':').next().unwrap_or(l).to_owned());
            }
        } else {
            let l = after("Art der Maßnahme:").or_else(|| after("Einschränkungen:")).unwrap_or(l);
            names.push(works(l.strip_prefix("- ").unwrap_or(l), road));
        }
    }
    let mut text: Vec<String> = Vec::new();
    for t in names.into_iter().chain(facts) {
        if !t.is_empty() && !text.contains(&t) && t != place {
            text.push(t);
        }
    }
    let line = e["geometry"]["coordinates"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some(map::grid(p[1].as_f64()?, p[0].as_f64()?)))
        .collect::<Vec<_>>();
    Some(Entry {
        road: road.to_owned(),
        kind,
        place,
        direction,
        text: text.join(" · "),
        at: map::grid(lat, lon),
        line: if line.len() > 1 { line } else { Vec::new() },
        from: from.or_else(|| e["startTimestamp"].as_str().and_then(|t| parse_iso(t, offset))),
        until,
        spans,
        future: e["future"].as_bool() == Some(true),
        lorries: display == "WEIGHT_LIMIT_35",
    })
}

/// Lines of a description that say nothing on a TV.
fn left_out(l: &str) -> bool {
    ["Zeitraum dieser Bauphase", "(Ende der Gesamtmaßnahme", "Ereignismeldung:", "Ereignisnummer:"]
        .iter()
        .any(|w| l.starts_with(w))
        // The office's own names: "04 VST_Betriebsdienst_2025Q01".
        || (l.contains('_') && l.contains(|c: char| c.is_ascii_digit()))
}

/// The name of roadworks without the road before it and the office's
/// number after it: "A45 - Ersatzneubau Talbrücke - AlD 4491".
fn works(t: &str, road: &str) -> String {
    let t = t.trim();
    let t = t.strip_prefix(road).filter(|r| !r.starts_with(|c: char| c.is_alphanumeric())).unwrap_or(t);
    let t = t.trim_start_matches([' ', '-', '–', ',', ':', '/']);
    let t = t.rfind(" AlD ").map_or(t, |i| t[..i].trim_end_matches([' ', '-', '–']));
    t.split_whitespace().collect::<Vec<_>>().join(" ").replace(" - ", " – ")
}

/// When an entry applies, from its first to its last date and time:
/// "04.01.27 von 09:00 bis 15:00 Uhr", "05.01.27 20:00 bis zum 06.01.27
/// 05:00 Uhr." or "Jeden Montag zwischen dem 04.01.27 und dem 25.01.27 von
/// 06:00 bis 10:00 Uhr."
fn span(l: &str, offset: impl Fn(i64) -> i32 + Copy) -> Option<(i64, i64)> {
    let word = |w: &str, sep: char, n: usize| {
        let mut parts = w.trim_end_matches('.').split(sep);
        let good = parts.by_ref().take(n).filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())).count();
        good == n && parts.next().is_none()
    };
    let dates: Vec<&str> = l.split_whitespace().filter(|w| word(w, '.', 3)).collect();
    let times: Vec<&str> = l.split_whitespace().filter(|w| word(w, ':', 2)).collect();
    let at = |d: Option<&&str>, t: Option<&&str>, or: &str| {
        german_time(&format!("{} {}", d?, t.map_or(or, |t| t).trim_end_matches('.')), offset)
    };
    Some((
        at(dates.first(), times.first(), "0:00")?,
        at(dates.last(), times.last().filter(|_| times.len() > 1), "24:00")?,
    ))
}

/// "AS Eins (1) - AS Zwei (2)" with a proper dash and without the numbers.
fn tidy(t: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in t.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = (depth - 1).max(0),
            _ if depth > 0 => {}
            c => out.push(c),
        }
    }
    let t = out.split_whitespace().collect::<Vec<_>>().join(" ");
    t.replace(" - ", " – ").replace(" -> ", " → ")
}

/// "29.06.2021 09:00", "29.06.21 um 09:00 Uhr" or "29.06.2021".
fn german_time(t: &str, offset: impl Fn(i64) -> i32) -> Option<i64> {
    let mut words = t.split_whitespace();
    let mut date = words.next()?.split('.');
    let (d, m, y) = (date.next()?, date.next()?, date.next()?);
    let year: i64 = y.trim_end_matches(',').parse().ok()?;
    let year = if year < 100 { year + 2000 } else { year };
    let time = words.find(|w| w.contains(':')).unwrap_or("0:00");
    let (h, min) = time.split_once(':')?;
    let iso = format!(
        "{year:04}-{:02}-{:02}T{:02}:{:02}",
        m.parse::<u32>().ok()?,
        d.parse::<u32>().ok()?,
        h.parse::<u32>().ok()?,
        min.get(..2)?.parse::<u32>().ok()?
    );
    parse_iso(&iso, offset)
}

/// Entries within `km` of a place and going on (or beginning within half a
/// day): the gravest first, then the nearest. The same stretch reported
/// twice appears once.
pub fn relevant(all: &[Entry], lat: f64, lon: f64, km: f32, now: i64) -> Vec<Entry> {
    let p = map::grid(lat, lon);
    let far = |e: &Entry| {
        let d = |q: &Point| (q.0 - p.0).hypot(q.1 - p.1);
        e.line.iter().map(d).fold(d(&e.at), f32::min)
    };
    let soon: Vec<Entry> = all
        .iter()
        .filter_map(|e| {
            let mut e = e.clone();
            if !e.spans.is_empty() {
                let next = e.spans.iter().filter(|s| s.1 > now).min()?;
                (e.from, e.until, e.future) = (Some(next.0), Some(next.1), false);
            }
            Some(e)
        })
        .collect();
    let mut l: Vec<(f32, &Entry)> = soon
        .iter()
        .map(|e| (far(e), e))
        .filter(|(d, e)| *d <= km && e.until.is_none_or(|u| u > now) && e.from.is_none_or(|f| f < now + 43_200))
        .filter(|(_, e)| !(e.future && e.from.is_none()))
        .collect();
    l.sort_by(|a, b| (a.1.kind, a.1.lorries).cmp(&(b.1.kind, b.1.lorries)).then(a.0.total_cmp(&b.0)));
    let mut out: Vec<Entry> = Vec::new();
    for (_, e) in l {
        let same = |o: &Entry| o.road == e.road && o.kind == e.kind && o.place == e.place && o.direction == e.direction;
        if !out.iter().any(same) {
            out.push(e.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn works(until: &str) -> Value {
        json!({"roadworks": [{
            "coordinate": {"lat": "50.500000", "long": "9.500000"}, "isBlocked": "false", "display_type": "ROADWORKS",
            "description": ["Beginn: 01.02.2026 09:00", format!("Ende: {until}"), "", "Art der Maßnahme:Brückenbau",
                            "Einschränkungen:Es steht nur 1 Fahrstreifen zur Verfügung.\n\n"],
            "title": "A7 | AS Eins (12) - AS Zwei (13)", "future": false, "subtitle": " Nordstadt Richtung Südstadt",
            "startTimestamp": "2026-02-01T09:00:00.000+0100",
            "geometry": {"type": "LineString", "coordinates": [[9.5, 50.5], [9.6, 50.4]]}
        }]})
    }

    #[test]
    fn entries_are_read() {
        let l = parse_service(&works("28.03.26 um 17:00 Uhr"), "A7", "roadworks", |_| 3600);
        let e = &l[0];
        assert_eq!((e.kind, e.place.as_str()), (Kind::Works, "AS Eins – AS Zwei"));
        assert_eq!(e.direction, "Nordstadt Richtung Südstadt");
        assert_eq!(e.text, "Brückenbau · Es steht nur 1 Fahrstreifen zur Verfügung.");
        assert_eq!(
            (e.from, e.until),
            (parse_iso("2026-02-01T08:00:00Z", |_| 0), parse_iso("2026-03-28T16:00:00Z", |_| 0))
        );
        assert_eq!(e.line.len(), 2);
        assert!(parse_service(&json!({}), "A7", "closure", |_| 0).is_empty());
        let read = |title: &str, sub: &str, kind: &str, text: &str| {
            let mut v = works("28.03.2026");
            let e = &mut v["roadworks"][0];
            (e["title"], e["subtitle"], e["display_type"]) = (json!(title), json!(sub), json!(kind));
            e["description"] = json!(text.lines().collect::<Vec<_>>());
            parse_service(&v, "A7", "roadworks", |_| 3600).remove(0)
        };
        let e = read(
            "A7 | Eins - Zwei",
            " Nord -> Süd",
            "SHORT_TERM_ROADWORKS",
            "Die Baustelle ist zu folgenden Zeiträumen gültig:\n04.03.26 von 09:00 bis 15:00 Uhr\n\
             05.03.26 20:00 bis zum 06.03.26 05:00 Uhr.\nDie Baustelle gilt nicht an folgenden Tagen:\n01.03.26\n\n\
             A7: Nord -> Süd, zwischen 0.1 km hinter Eins und 0.8 km vor Zwei\n\n\
             Länge: 0.87 km | Max. 80 km/h | Maximale Durchfahrtsbreite: 3.75 m\n\n\
             A7 - Ersatzneubau Talbrücke - AlD 4491\n04 VST_Betrieb_2025Q01",
        );
        assert_eq!((e.place.as_str(), e.direction.as_str()), ("Eins – Zwei", "Nord → Süd"));
        assert_eq!(e.text, "Ersatzneubau Talbrücke · 850 m · max. 80 km/h");
        let at = |t: &str| parse_iso(t, |_| 3600).unwrap();
        assert_eq!(
            e.spans,
            [
                (at("2026-03-04T09:00:00"), at("2026-03-04T15:00:00")),
                (at("2026-03-05T20:00:00"), at("2026-03-06T05:00:00"))
            ]
        );
        assert_eq!(
            span("Jeden Montag und Dienstag zwischen dem 02.03.26 und dem 31.03.26 von 06:00 bis 10:00 Uhr.", |_| 3600),
            Some((at("2026-03-02T06:00:00"), at("2026-03-31T10:00:00")))
        );
        assert_eq!(
            span("14.05.26 00:00 Uhr bis zum 25.05.26 24:00 Uhr.", |_| 3600).unwrap().1,
            at("2026-05-26T00:00:00")
        );
        // The name of the works as the title: the place is below.
        let e = read(
            "A7 Umbau Dreieck Eins - AlD 1",
            " AS Eins (aus Richtung Zwei)",
            "CLOSURE_ENTRY_EXIT",
            "Zeitraum dieser Bauphase:\nBeginn: 01.09.25 um 00:00 Uhr\nEnde: 28.03.26 um 17:00 Uhr\n\
             (Ende der Gesamtmaßnahme: 01.09.29)\n\nAuffahrt auf die A7: AS Eins (aus Richtung Zwei)\n\n\
             Länge: konnte nicht ermittelt werden\n\nA7 Umbau Dreieck Eins - AlD 1",
        );
        assert_eq!((e.place.as_str(), e.direction.as_str()), ("AS Eins", "aus Richtung Zwei"));
        assert_eq!((e.kind, e.text.as_str()), (Kind::Junction, "Umbau Dreieck Eins · Auffahrt auf die A7"));
        let e = read("A7 | Dreieck Eins (3) - Dreieck Eins (3)", "", "WARNING", "Ereignismeldung:\n- Fahrbahnschäden");
        assert_eq!((e.place.as_str(), e.text.as_str()), ("Dreieck Eins", "Fahrbahnschäden"));
        assert_eq!(read("A71 Sperrung", "", "ROADWORKS", "").place, "A71 Sperrung");
        assert!(
            is_road("A7") && is_road("A995") && is_road("A64a") && !is_road("A7/B") && !is_road("B1") && !is_road("A")
        );
    }

    #[test]
    fn only_what_is_near_and_now_is_shown_once_and_the_gravest_first() {
        let now = 1_772_285_400; // 28 February 2026
        let read = |until: &str| parse_service(&works(until), "A7", "roadworks", |_| 3600).remove(0);
        let mut all = vec![read("28.03.2026 17:00"), read("28.03.2026 17:00"), read("20.02.2026 17:00")];
        all[2].place = "over".into();
        let mut closed = read("28.03.2026 17:00");
        closed.kind = Kind::Closed;
        all.push(closed.clone());
        closed.from = Some(now + 100_000);
        closed.place = "next week".into();
        all.push(closed);
        let l = relevant(&all, 50.5, 9.5, 30.0, now);
        assert_eq!(l.iter().map(|e| e.kind).collect::<Vec<_>>(), [Kind::Closed, Kind::Works]);
        assert!(relevant(&all, 52.5, 13.4, 30.0, now).is_empty());
        // Only at some times: the next one counts.
        let mut nights = read("");
        nights.spans = vec![(now + 100_000, now + 120_000), (now - 9_000, now - 1), (now + 7_200, now + 20_000)];
        let l = relevant(&[nights.clone()], 50.5, 9.5, 30.0, now);
        assert_eq!((l[0].from, l[0].until), (Some(now + 7_200), Some(now + 20_000)));
        assert!(relevant(&[nights], 50.5, 9.5, 30.0, now - 90_000).is_empty(), "days ahead");
    }
}
