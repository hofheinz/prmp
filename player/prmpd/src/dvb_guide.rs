//! The broadcasters' own guide from the cable signal (0.8.30): the DVB
//! event information table (EIT) that comes with every DVB-C channel,
//! for channels a FRITZ!Box Cable (or another SAT>IP server) streams.
//!
//! The channels are grouped by transponder (their `rtsp://` address
//! without `pids=`). For each transponder that has a channel the ARD guide
//! does not cover, the box is asked for the PAT, the SDT and the EIT only
//! (`pids=0,17,18`, a few hundred kbit/s) until the schedules of its
//! channels came whole, or nothing new came for a while (at most
//! [`MAX_TUNE`]). The box's own playlists name each channel's program map
//! PID in `pids=`, which the PAT ties to a service; else the SDT's name.
//!
//! Each transponder takes a tuner of the box for up to a minute and a
//! quarter, so none is tuned while a recording runs or is due within
//! [`RECORDING_MARGIN_S`].

use crate::tv::Channel;
use crate::tv_guide::Programme;
use prmp_dvb::Collector;
use prmp_dvb::rtsp::{self, Flow};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// At most this long per transponder.
pub const MAX_TUNE: Duration = Duration::from_secs(75);
/// Done when no section came that was not seen before for this long...
const QUIET: Duration = Duration::from_secs(15);
/// ...but not before this.
const MIN_TUNE: Duration = Duration::from_secs(10);
/// No tuning while a recording runs or starts within this.
pub const RECORDING_MARGIN_S: i64 = 600;
/// At most so many transponders per update.
const MAX_MUXES: usize = 24;

/// Whether a tuner of the box may be needed now (a recording).
pub type Busy = Arc<dyn Fn() -> bool + Send + Sync>;

/// A recorder's view: a recording runs or is due soon.
pub fn busy(rec: Option<Arc<crate::recordings::Recorder>>) -> Busy {
    Arc::new(move || {
        let Some(r) = &rec else { return false };
        let now = crate::tv_guide::now();
        r.list().is_ok_and(|l| {
            l.iter().any(|x| {
                x.state == "recording"
                    || (x.state == "scheduled" && x.start - RECORDING_MARGIN_S <= now && x.stop > now)
            })
        })
    })
}

/// A channel's address split: the transponder (the address without
/// `pids=`) and the PIDs it names. `None` unless `rtsp://` with a list.
fn transponder(url: &str) -> Option<(String, Vec<u16>)> {
    if !url.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("rtsp://")) {
        return None;
    }
    let (base, query) = url.split_once('?')?;
    let mut pids = None;
    let mut rest = Vec::new();
    for kv in query.split('&') {
        match kv.strip_prefix("pids=") {
            Some(list) if !list.eq_ignore_ascii_case("all") => {
                pids = Some(list.split(',').filter_map(|p| p.trim().parse().ok()).collect::<Vec<u16>>());
            }
            Some(_) => return None,
            None => rest.push(kv),
        }
    }
    Some((format!("{base}?{}", rest.join("&")), pids?))
}

/// A transponder and the player's channels on it.
#[derive(Debug, Clone, PartialEq)]
pub struct Mux {
    /// The address asking for the guide's PIDs only.
    pub url: String,
    /// Channel id, name, the PIDs its address names.
    pub channels: Vec<(i64, String, Vec<u16>)>,
}

/// The transponders of `channels`; those with no channel left once
/// `skip` is left out are not listed.
pub fn muxes(channels: &[Channel], skip: &HashSet<i64>) -> Vec<Mux> {
    let mut by: BTreeMap<String, Mux> = BTreeMap::new();
    let mut wanted: HashSet<String> = HashSet::new();
    for c in channels {
        let Some((key, pids)) = transponder(&c.url) else { continue };
        if skip.contains(&c.id) {
            continue;
        }
        if !c.hidden {
            wanted.insert(key.clone());
        }
        let sep = if key.ends_with('?') { "" } else { "&" };
        let url = format!("{key}{sep}pids={}", prmp_dvb::collect::PIDS.map(|p| p.to_string()).join(","));
        by.entry(key).or_insert_with(|| Mux { url, channels: Vec::new() }).channels.push((c.id, c.name.clone(), pids));
    }
    by.into_iter().filter(|(k, _)| wanted.contains(k)).map(|(_, m)| m).take(MAX_MUXES).collect()
}

/// The service of each channel of `mux` (by its program map PID, else
/// by name).
fn services(c: &Collector, mux: &Mux) -> Vec<(i64, u16)> {
    mux.channels
        .iter()
        .filter_map(|(id, name, pids)| {
            let own: Vec<u16> = pids.iter().copied().filter(|&p| p >= 0x20).collect();
            c.service_by_pids(&own).or_else(|| c.service_by_name(name)).map(|s| (*id, s))
        })
        .collect()
}

/// What one transponder gave.
pub struct Tuned {
    pub collector: Collector,
    pub summary: rtsp::Summary,
    pub seconds: f64,
    pub complete: bool,
    /// Channel id to service id.
    pub services: Vec<(i64, u16)>,
}

/// Read a transponder's guide.
pub fn tune(mux: &Mux, max: Duration) -> Result<Tuned, String> {
    let mut c = Collector::new();
    let started = Instant::now();
    let mut last_new = Instant::now();
    let mut complete = false;
    let summary = rtsp::receive(&mux.url, max, &mut |d| {
        if c.push(d) {
            last_new = Instant::now();
        }
        let sids: Vec<u16> = services(&c, mux).into_iter().map(|(_, s)| s).collect();
        complete = !sids.is_empty() && sids.len() == mux.channels.len() && c.complete(&sids);
        if complete || (started.elapsed() >= MIN_TUNE && last_new.elapsed() >= QUIET) { Flow::Stop } else { Flow::More }
    })
    .map_err(|e| e.to_string())?;
    let services = services(&c, mux);
    Ok(Tuned { summary, seconds: started.elapsed().as_secs_f64(), complete, services, collector: c })
}

/// Genre (EN 300 468 content nibbles) in German or English.
fn genre(content: &[u8], german: bool) -> Option<String> {
    let c = *content.first()?;
    let (de, en) = match c {
        0x11 => ("Krimi", "Crime"),
        0x12 => ("Abenteuer", "Adventure"),
        0x13 => ("Science-Fiction", "Science fiction"),
        0x14 => ("Komödie", "Comedy"),
        0x15 => ("Serie", "Soap"),
        0x16 => ("Romanze", "Romance"),
        0x17 => ("Drama", "Drama"),
        0x10..=0x1f => ("Film", "Film"),
        0x22 => ("Magazin", "Magazine"),
        0x23 => ("Dokumentation", "Documentary"),
        0x24 => ("Diskussion", "Discussion"),
        0x20..=0x2f => ("Nachrichten", "News"),
        0x31 => ("Quiz", "Quiz"),
        0x33 => ("Talkshow", "Talk show"),
        0x30..=0x3f => ("Show", "Show"),
        0x40..=0x4f => ("Sport", "Sports"),
        0x50..=0x5f => ("Kinder", "Children"),
        0x60..=0x6f => ("Musik", "Music"),
        0x70..=0x7f => ("Kultur", "Arts"),
        0x80..=0x8f => ("Gesellschaft", "Society"),
        0x90..=0x9f => ("Wissen", "Factual"),
        0xa0..=0xaf => ("Freizeit", "Leisure"),
        _ => return None,
    };
    Some(if german { de } else { en }.to_string())
}

/// An event as a programme: the short event's text is a subtitle when
/// short, else part of the description; "Fernsehfilm Deutschland 2024"
/// gives kind and year; the extended event's items ("Regie: …") end the
/// description.
pub fn programme(ev: &prmp_dvb::Event) -> Option<Programme> {
    if ev.title.is_empty() || ev.duration == 0 {
        return None;
    }
    let short = ev.short.trim();
    let ext = ev.extended.trim();
    let is_subtitle = |s: &str| s.chars().count() <= 100 && !s.contains(". ");
    let (mut subtitle, mut desc) = (None, None);
    if ext.is_empty() {
        if is_subtitle(short) {
            subtitle = Some(short.to_string());
        } else {
            desc = Some(short.to_string());
        }
    } else {
        desc = Some(ext.to_string());
        if !short.is_empty() && !ext.starts_with(short) {
            if is_subtitle(short) {
                subtitle = Some(short.to_string());
            } else {
                desc = Some(format!("{short}\n\n{ext}"));
            }
        }
    }
    let mut p = Programme {
        start: ev.start,
        stop: ev.start + i64::from(ev.duration),
        title: ev.title.clone(),
        subtitles: ev.subtitles,
        audio_description: ev.audio_description,
        category: genre(&ev.content, matches!(ev.language.as_str(), "deu" | "ger")),
        ..Default::default()
    };
    if let Some(s) = subtitle.as_deref()
        && let Some((kind, year, rest)) = crate::ard_guide::kind_and_year(s)
        && rest.is_empty()
    {
        p.category = Some(kind);
        p.year = Some(year);
        subtitle = None;
    }
    if let Some(d) = desc.as_deref()
        && let Some((kind, year, rest)) = crate::ard_guide::kind_and_year(d)
    {
        p.category = Some(kind);
        p.year = Some(year);
        desc = Some(rest);
    }
    let items: Vec<String> =
        ev.items.iter().map(|(k, v)| if k.is_empty() { v.clone() } else { format!("{k}: {v}") }).collect();
    if !items.is_empty() {
        let d = desc.unwrap_or_default();
        desc = Some(if d.is_empty() { items.join("\n") } else { format!("{d}\n\n{}", items.join("\n")) });
    }
    p.subtitle = subtitle.filter(|s| !s.is_empty() && *s != p.title);
    p.desc = desc.filter(|d| !d.is_empty());
    Some(p)
}

/// The programmes of a service, by start.
pub fn programmes(c: &Collector, sid: u16) -> Vec<Programme> {
    let mut out: Vec<Programme> =
        c.events.get(&sid).into_iter().flat_map(|m| m.values()).filter_map(programme).collect();
    out.sort_by_key(|p| p.start);
    out.dedup_by_key(|p| p.start);
    out
}

/// What the base guide knows and the event does not (the episode, the
/// picture…), from the base programme it mostly overlaps.
pub fn fill(base: &[Programme], list: &mut [Programme]) {
    for p in list {
        let len = p.stop - p.start;
        let best = base
            .iter()
            .map(|q| (q.stop.min(p.stop) - q.start.max(p.start), q))
            .filter(|(o, _)| *o * 2 >= len && *o > 0)
            .max_by_key(|(o, _)| *o)
            .map(|(_, q)| q);
        let Some(q) = best else { continue };
        p.subtitle = p.subtitle.take().or_else(|| q.subtitle.clone());
        p.desc = p.desc.take().or_else(|| q.desc.clone());
        p.category = p.category.take().or_else(|| q.category.clone());
        p.episode = p.episode.take().or_else(|| q.episode.clone());
        p.year = p.year.or(q.year);
        p.image = p.image.take().or_else(|| q.image.clone());
        p.subtitles |= q.subtitles;
        p.audio_description |= q.audio_description;
    }
}

/// What the DVB guide gave in an update.
#[derive(Debug, Default)]
pub struct Details {
    pub channels: HashMap<i64, Vec<Programme>>,
    pub muxes: usize,
    pub tuned: usize,
    /// Transponders that failed or were left out, and why.
    pub problems: Vec<String>,
}

/// Read the guide of every transponder with a channel not in `skip`.
/// An error only if transponders were tried and none gave anything.
pub fn fetch(channels: &[Channel], skip: &HashSet<i64>, busy: &Busy) -> Result<Details, String> {
    let list = muxes(channels, skip);
    let mut d = Details { muxes: list.len(), ..Default::default() };
    for m in &list {
        let what = m.channels.iter().map(|c| c.1.as_str()).take(3).collect::<Vec<_>>().join(", ");
        if busy() {
            d.problems.push(format!("{what}: left out, a recording needs the tuner"));
            continue;
        }
        match tune(m, MAX_TUNE) {
            Ok(t) => {
                d.tuned += 1;
                let mut got = 0;
                for (id, sid) in &t.services {
                    let list = programmes(&t.collector, *sid);
                    if !list.is_empty() && !skip.contains(id) {
                        got += 1;
                        d.channels.insert(*id, list);
                    }
                }
                tracing::info!(
                    "DVB guide: {what}: {got} of {} channels, {} events, {:.0} s{}",
                    m.channels.len(),
                    t.collector.events.values().map(BTreeMap::len).sum::<usize>(),
                    t.seconds,
                    if t.complete { "" } else { " (not complete)" }
                );
                if got == 0 {
                    d.problems.push(format!("{what}: no programmes in the signal ({})", report_line(&t)));
                }
            }
            Err(e) => {
                tracing::warn!("DVB guide: {what}: {e}");
                d.problems.push(format!("{what}: {e}"));
            }
        }
    }
    if d.channels.is_empty() && !d.problems.is_empty() {
        return Err(d.problems[0].clone());
    }
    Ok(d)
}

fn report_line(t: &Tuned) -> String {
    let s = &t.collector.stats;
    format!(
        "{} packets, {} EIT sections of this transponder, {} of others",
        s.packets,
        s.present_following + s.schedule,
        s.other
    )
}

/// What the signal of `ch`'s transponder carries (`prmpctl live-tv guide
/// dvb`): to see whether the box passes the guide on, and how full it is.
pub fn test(ch: &Channel, all: &[Channel]) -> Result<Value, String> {
    let (key, _) =
        transponder(&ch.url).ok_or("the channel's address is not a FRITZ!Box (SAT>IP) address with pids=")?;
    let mux = muxes(all, &HashSet::new()).into_iter().find(|m| m.channels.iter().any(|c| c.0 == ch.id)).unwrap_or_else(
        || {
            let sep = if key.ends_with('?') { "" } else { "&" };
            Mux { url: format!("{key}{sep}pids=0,17,18"), channels: vec![(ch.id, ch.name.clone(), Vec::new())] }
        },
    );
    let t = tune(&mux, MAX_TUNE)?;
    let c = &t.collector;
    let names: HashMap<i64, &str> = mux.channels.iter().map(|(id, n, _)| (*id, n.as_str())).collect();
    let by_service: HashMap<u16, i64> = t.services.iter().map(|&(id, s)| (s, id)).collect();
    let mut sids: Vec<u16> = c.programs.keys().copied().collect();
    sids.extend(c.services.keys());
    sids.extend(c.events.keys());
    sids.sort_unstable();
    sids.dedup();
    let services: Vec<Value> = sids
        .iter()
        .map(|sid| {
            let events = c.events.get(sid);
            let n = events.map_or(0, BTreeMap::len);
            let long = events.map_or(0, |e| e.values().filter(|e| e.extended.chars().count() > 200).count());
            let (first, last) = events
                .map(|e| (e.values().map(|e| e.start).min(), e.values().map(|e| e.start).max()))
                .unwrap_or((None, None));
            let sv = c.services.get(sid);
            json!({
                "service": sid,
                "name": sv.map(|s| s.name.clone()),
                "schedule_flag": sv.map(|s| s.schedule),
                "events": n,
                "long_texts": long,
                "first": first,
                "last": last,
                "channel": by_service.get(sid).and_then(|id| names.get(id)),
            })
        })
        .collect();
    let own = t.services.iter().find(|(id, _)| *id == ch.id).map(|&(_, s)| s);
    let now = crate::tv_guide::now();
    let sample = own.and_then(|sid| {
        let list = programmes(c, sid);
        list.into_iter().find(|p| p.stop > now)
    });
    let s = &c.stats;
    Ok(json!({
        "channel": ch.name,
        "url": mux.url,
        "seconds": (t.seconds * 10.0).round() / 10.0,
        "complete": t.complete,
        "datagrams": t.summary.datagrams,
        "bytes": t.summary.bytes,
        "packets": s.packets,
        "sections": s.sections,
        "crc_errors": s.crc_errors,
        "present_following": s.present_following,
        "schedule": s.schedule,
        "other": s.other,
        "transport_stream": c.tsid,
        "service": own,
        "services": services,
        "sample": sample,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xmltv::tests::channel;

    fn ch(id: i64, name: &str, url: &str) -> Channel {
        Channel { url: url.into(), ..channel(id, name, None) }
    }

    const A: &str = "rtsp://192.168.178.1:554/?avm=1&freq=450&bw=8&msys=dvbc&mtype=256qam&sr=6900&specinv=1";

    #[test]
    fn groups_channels_by_transponder() {
        assert_eq!(
            transponder(&format!("{A}&pids=0,16,17,18,20,6100,6110")).unwrap(),
            (A.to_string(), vec![0, 16, 17, 18, 20, 6100, 6110])
        );
        assert_eq!(transponder("rtsp://box/?freq=1&pids=all"), None);
        assert_eq!(transponder("https://example.org/a.m3u8"), None);
        assert_eq!(transponder("rtsp://box/?freq=1"), None);
        let list = vec![
            ch(1, "Kanal Eins HD", &format!("{A}&pids=0,16,17,18,20,6100,6110")),
            ch(2, "Kanal Zwei HD", &format!("{A}&pids=0,16,17,18,20,6200,6210")),
            ch(3, "Anderswo", "rtsp://192.168.178.1:554/?avm=1&freq=114&pids=0,100,101"),
            ch(4, "Internet", "https://example.org/live.m3u8"),
        ];
        let m = muxes(&list, &HashSet::new());
        assert_eq!(m.len(), 2);
        assert_eq!(m[1].url, format!("{A}&pids=0,17,18"));
        assert_eq!(m[1].channels.iter().map(|c| c.0).collect::<Vec<_>>(), [1, 2]);
        // A transponder whose channels all have the ARD guide is left out;
        // one with a channel left keeps them all.
        let m = muxes(&list, &HashSet::from([3, 1]));
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].channels.len(), 1);
        // Hidden channels alone do not make a transponder worth tuning.
        let mut hidden = list.clone();
        hidden[2].hidden = true;
        assert_eq!(muxes(&hidden, &HashSet::new()).len(), 1);
    }

    fn ev(title: &str, short: &str, extended: &str) -> prmp_dvb::Event {
        prmp_dvb::Event {
            id: 1,
            start: 1_797_966_900,
            duration: 5400,
            language: "deu".into(),
            title: title.into(),
            short: short.into(),
            extended: extended.into(),
            ..Default::default()
        }
    }

    #[test]
    fn events_to_programmes() {
        let p = programme(&ev("Ein Krimi", "Fernsehfilm Deutschland 2024", "Lange Beschreibung.")).unwrap();
        assert_eq!((p.category.as_deref(), p.year, p.subtitle.as_deref()), (Some("Fernsehfilm"), Some(2024), None));
        assert_eq!((p.stop - p.start, p.desc.as_deref()), (5400, Some("Lange Beschreibung.")));
        // A short text that is a description.
        let long = "Ein Satz. Und noch einer, der die Sendung beschreibt.";
        let p = programme(&ev("Magazin", long, "")).unwrap();
        assert_eq!((p.subtitle, p.desc.as_deref()), (None, Some(long)));
        // A subtitle and a longer text with items; the genre from the content.
        let mut e = ev("Serie", "Folge 3: Der Fall", "Was geschieht.");
        e.items = vec![("Regie".into(), "A. B.".into()), ("Darsteller".into(), "C. D., E. F.".into())];
        e.content = vec![0x11];
        let p = programme(&e).unwrap();
        assert_eq!(p.subtitle.as_deref(), Some("Folge 3: Der Fall"));
        assert_eq!(p.desc.as_deref(), Some("Was geschieht.\n\nRegie: A. B.\nDarsteller: C. D., E. F."));
        assert_eq!(p.category.as_deref(), Some("Krimi"));
        // The short text repeated at the start of the long one.
        let p = programme(&ev("Doku", "Über Wale", "Über Wale und Delfine.")).unwrap();
        assert_eq!((p.subtitle, p.desc.as_deref()), (None, Some("Über Wale und Delfine.")));
        // The kind and year on the first line of the long text.
        let p = programme(&ev("Film", "", "Spielfilm USA 1999\nWorum es geht.")).unwrap();
        assert_eq!(
            (p.category.as_deref(), p.year, p.desc.as_deref()),
            (Some("Spielfilm"), Some(1999), Some("Worum es geht."))
        );
        assert!(programme(&ev("", "x", "y")).is_none());
        let mut en = ev("News", "", "");
        en.language = "eng".into();
        en.content = vec![0x23];
        assert_eq!(programme(&en).unwrap().category.as_deref(), Some("Documentary"));
    }

    #[test]
    fn fills_from_the_base_guide() {
        let base = vec![Programme {
            start: 1000,
            stop: 4600,
            title: "X".into(),
            episode: Some("S2 E5".into()),
            image: Some("https://example.org/x.jpg".into()),
            category: Some("Serie".into()),
            ..Default::default()
        }];
        let mut list = vec![
            Programme {
                start: 1060,
                stop: 4660,
                title: "X".into(),
                category: Some("Krimi".into()),
                ..Default::default()
            },
            Programme { start: 9000, stop: 9600, title: "Y".into(), ..Default::default() },
        ];
        fill(&base, &mut list);
        assert_eq!(list[0].episode.as_deref(), Some("S2 E5"));
        assert_eq!(list[0].category.as_deref(), Some("Krimi"), "its own stays");
        assert!(list[0].image.is_some());
        assert_eq!(list[1].episode, None);
    }

    /// A whole round with a fake box: two channels on one transponder.
    #[test]
    fn reads_the_guide_from_a_box() {
        use prmp_dvb::section::tests::packets;
        use prmp_dvb::tables::tests::*;
        let at = crate::tv_guide::now() / 3600 * 3600;
        let mut cc = [0u8; 3];
        let mut ts = packets(0, &[pat_section(1079, &[(28006, 6100), (28011, 6200)])], &mut cc[0]);
        ts.extend(packets(
            0x11,
            &[sdt_section(1079, &[(28006, "Kanal Eins HD"), (28011, "Kanal Zwei HD")])],
            &mut cc[1],
        ));
        let e1 = event(1, at, 3600, &[short(b"Erste Sendung", b"Untertitel"), extended(0, 0, &[], b"Lang.")].concat());
        let e2 = event(2, at + 3600, 1800, &short(b"Zweite Sendung", b""));
        let s1 = eit_section(0x50, 28006, 1079, 0, 0, 0, 0x50, &[e1, e2]);
        let s2 = eit_section(0x50, 28011, 1079, 0, 0, 0, 0x50, &[event(5, at, 600, &short(b"Kurz", b""))]);
        ts.extend(packets(0x12, &[s1, s2], &mut cc[2]));
        let datagrams: Vec<Vec<u8>> = ts.chunks(188 * 7).map(<[u8]>::to_vec).collect();
        let f = prmp_dvb::rtsp::tests::fake(datagrams, false);
        let base = f.url.replace("&pids=0,17,18", "");
        let list = vec![
            ch(1, "Kanal Eins HD", &format!("{base}&pids=0,16,17,18,20,6100,6110")),
            ch(2, "Kanal Zwei", &format!("{base}&pids=0,16,17,18,20,6999")),
        ];
        let never: Busy = Arc::new(|| false);
        let d = fetch(&list, &HashSet::new(), &never).unwrap();
        assert_eq!((d.muxes, d.tuned), (1, 1));
        let one = &d.channels[&1];
        assert_eq!(one.len(), 2);
        assert_eq!(
            (one[0].title.as_str(), one[0].subtitle.as_deref(), one[0].desc.as_deref()),
            ("Erste Sendung", Some("Untertitel"), Some("Lang."))
        );
        // Found by its name: its program map PID is not in the address.
        assert_eq!(d.channels[&2][0].title, "Kurz");
        let reqs = f.requests.lock().unwrap().clone();
        assert!(reqs.iter().any(|r| r.starts_with("TEARDOWN")));
        // With a recording due, nothing is tuned.
        let soon: Busy = Arc::new(|| true);
        let e = fetch(&list, &HashSet::new(), &soon).unwrap_err();
        assert!(e.contains("a recording needs the tuner"), "{e}");
    }
}
