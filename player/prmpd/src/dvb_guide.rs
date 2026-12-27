//! The broadcasters' own guide from the cable signal: the DVB event
//! information table (EIT) that comes with every DVB-C channel, for
//! channels a FRITZ!Box Cable (or another SAT>IP server) streams.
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
//! [`RECORDING_MARGIN_S`], nor while live TV shows a channel from the box:
//! there the picture stood still while the guide was read (see
//! [`alongside`]). A channel or a recording that starts meanwhile ends the
//! reading at once; what is left is read once the box is free again
//! (`tv_guide_update::start_rest`).

use crate::tv::Channel;
use crate::tv_guide::Programme;
use prmp_dvb::Collector;
use prmp_dvb::rtsp::{self, Flow};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::watch;

/// At most this long per transponder.
pub const MAX_TUNE: Duration = Duration::from_secs(75);
/// Done when no section came that was not seen before for this long...
const QUIET: Duration = Duration::from_secs(15);
/// ...but not before this.
const MIN_TUNE: Duration = Duration::from_secs(10);
/// No tuning while a recording runs or starts within this.
pub const RECORDING_MARGIN_S: i64 = 600;
/// At most so many transponders per update: as many as the cable has room
/// for (47 to 862 MHz, 8 MHz each).
const MAX_MUXES: usize = 102;

/// While a transponder is read, how often to ask whether the box is needed.
const ASK_EVERY: Duration = Duration::from_millis(200);
/// The list of recordings is looked at this often at most.
const RECORDINGS_EVERY: Duration = Duration::from_secs(2);
/// Live TV waits this long at most for the guide to leave the box.
const LEAVE: Duration = Duration::from_secs(2);

/// What the box is needed for now, if anything: the guide waits.
pub type Busy = Arc<dyn Fn() -> Option<&'static str> + Send + Sync>;

/// `tv`: whether live TV shows a channel from the box; and a recording
/// that runs or is due soon.
pub fn busy(rec: Option<Arc<crate::recordings::Recorder>>, tv: impl Fn() -> bool + Send + Sync + 'static) -> Busy {
    let seen: Mutex<Option<(Instant, bool)>> = Mutex::default();
    let recording = move || {
        let Some(r) = &rec else { return false };
        let mut seen = seen.lock().unwrap();
        if let Some((at, b)) = *seen
            && at.elapsed() < RECORDINGS_EVERY
        {
            return b;
        }
        let now = crate::clock::now();
        let b = r.list().is_ok_and(|l| {
            l.iter().any(|x| {
                x.state == "recording"
                    || (x.state == "scheduled" && x.start - RECORDING_MARGIN_S <= now && x.stop > now)
            })
        });
        *seen = Some((Instant::now(), b));
        b
    };
    Arc::new(move || {
        if tv() {
            Some("live TV is on")
        } else if recording() {
            Some("a recording runs or is due soon")
        } else {
            None
        }
    })
}

/// A channel that comes from a box with tuners.
pub fn from_box(url: &str) -> bool {
    url.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("rtsp://"))
}

/// The address for a stream next to the channel on TV. The addresses in a
/// FRITZ!Box's playlists have `avm=1`: such a stream takes the tuner of the
/// last one that had it too, which gets nothing any more (its session stays
/// open). That suits changing channels, so the TV keeps it. A stream without
/// it leaves the others alone: it shares the tuner of a stream on the same
/// frequency or takes a free one (measured: HISTORY.md, 0.8.50).
pub fn alongside(url: &str) -> String {
    match url.split_once('?') {
        Some((base, query)) if from_box(url) => {
            format!("{base}?{}", query.split('&').filter(|kv| *kv != "avm=1").collect::<Vec<_>>().join("&"))
        }
        _ => url.to_string(),
    }
}

/// Who uses the box: channels about to open, and the guide.
#[derive(Debug)]
pub struct Tuner {
    opening: AtomicUsize,
    reading: watch::Sender<usize>,
}

impl Default for Tuner {
    fn default() -> Self {
        Tuner { opening: AtomicUsize::new(0), reading: watch::Sender::new(0) }
    }
}

/// While this is held, a channel from the box is about to open.
pub struct Opening(Option<Arc<Tuner>>);

impl Drop for Opening {
    fn drop(&mut self) {
        if let Some(t) = &self.0 {
            t.opening.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

/// While this is held, the guide reads a transponder.
struct Reading<'a>(&'a Tuner);

impl Drop for Reading<'_> {
    fn drop(&mut self) {
        self.0.reading.send_modify(|n| *n -= 1);
    }
}

impl Tuner {
    /// The channel at `url` is to open: the guide leaves the box.
    pub fn opening(self: &Arc<Self>, url: &str) -> Opening {
        let from_box = from_box(url);
        if from_box {
            self.opening.fetch_add(1, Ordering::SeqCst);
        }
        Opening(from_box.then(|| self.clone()))
    }

    /// Whether a channel from the box is about to open.
    pub fn wanted(&self) -> bool {
        self.opening.load(Ordering::SeqCst) > 0
    }

    /// Whether the guide reads a transponder now.
    pub fn read_now(&self) -> bool {
        *self.reading.borrow() > 0
    }

    /// Wait until the guide has left the box, for [`LEAVE`] at most.
    pub async fn left(&self) {
        if !self.read_now() {
            return;
        }
        let begun = Instant::now();
        let mut rx = self.reading.subscribe();
        let left = tokio::time::timeout(LEAVE, rx.wait_for(|n| *n == 0)).await.is_ok();
        tracing::info!(
            "DVB guide: {} for live TV after {:.1} s",
            if left { "left the box" } else { "still at the box" },
            begun.elapsed().as_secs_f64()
        );
    }

    fn reading(&self) -> Reading<'_> {
        self.reading.send_modify(|n| *n += 1);
        Reading(self)
    }
}

/// A channel's address split: the transponder (the address without
/// `pids=`, to be read [`alongside`] others) and the PIDs it names. `None`
/// unless `rtsp://` with a list.
fn transponder(url: &str) -> Option<(String, Vec<u16>)> {
    if !from_box(url) {
        return None;
    }
    let url = alongside(url);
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
    let mut l: Vec<Mux> = by.into_iter().filter(|(k, _)| wanted.contains(k)).map(|(_, m)| m).collect();
    if l.len() > MAX_MUXES {
        tracing::warn!("DVB guide: {} frequencies in the channel list, only {MAX_MUXES} are read", l.len());
        l.truncate(MAX_MUXES);
    }
    l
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
    /// Ended early: the box is needed.
    pub interrupted: bool,
    /// Channel id to service id.
    pub services: Vec<(i64, u16)>,
}

/// Read a transponder's guide, unless and until `needed` says that the box
/// is needed.
pub fn tune(mux: &Mux, max: Duration, needed: &dyn Fn() -> bool) -> Result<Tuned, String> {
    let mut c = Collector::new();
    let started = Instant::now();
    let mut last_new = Instant::now();
    let (mut complete, mut interrupted) = (false, false);
    let mut asked: Option<Instant> = None;
    let summary = rtsp::receive(&mux.url, max, &mut |d| {
        if asked.is_none_or(|t| t.elapsed() >= ASK_EVERY) {
            asked = Some(Instant::now());
            if needed() {
                interrupted = true;
                return Flow::Stop;
            }
        }
        if c.push(d) {
            last_new = Instant::now();
        }
        let sids: Vec<u16> = services(&c, mux).into_iter().map(|(_, s)| s).collect();
        complete = !sids.is_empty() && sids.len() == mux.channels.len() && c.complete(&sids);
        if complete || (started.elapsed() >= MIN_TUNE && last_new.elapsed() >= QUIET) { Flow::Stop } else { Flow::More }
    })
    .map_err(|e| e.to_string())?;
    let services = services(&c, mux);
    Ok(Tuned { summary, seconds: started.elapsed().as_secs_f64(), complete, interrupted, services, collector: c })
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
    p.kind = crate::guide_kind::of(&crate::guide_kind::Facts {
        title: &p.title,
        subtitle: p.subtitle.as_deref(),
        categories: p.category.as_slice(),
        year: p.year,
        start: p.start,
        stop: p.stop,
        ..Default::default()
    });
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

/// Whether two sources mean the same programme by these titles: alike but
/// for punctuation, one within the other ("newstime", "SAT.1 :newstime"), or
/// with at least half of the longer words in common.
fn same_title(a: &str, b: &str) -> bool {
    let words = |s: &str| -> Vec<String> {
        s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
    };
    let (a, b) = (words(a), words(b));
    let (x, y) = (a.concat(), b.concat());
    if x == y {
        return true;
    }
    if x.is_empty() || y.is_empty() {
        return false;
    }
    let (short, long) = if x.len() < y.len() { (&x, &y) } else { (&y, &x) };
    if short.chars().count() >= 4 && long.contains(short.as_str()) {
        return true;
    }
    let longer = |l: &[String]| l.iter().filter(|w| w.chars().count() >= 4).cloned().collect::<HashSet<_>>();
    let (a, b) = (longer(&a), longer(&b));
    let n = a.len().min(b.len());
    n > 0 && a.intersection(&b).count() * 2 >= n
}

/// What the base guide knows and the event does not (the episode, the
/// picture…), from the base programme it mostly overlaps, if that is the
/// same one.
pub fn fill(base: &[Programme], list: &mut [Programme]) {
    for p in list {
        let len = p.stop - p.start;
        let best = base
            .iter()
            .map(|q| (q.stop.min(p.stop) - q.start.max(p.start), q))
            .filter(|(o, q)| *o * 2 >= len && *o > 0 && same_title(&p.title, &q.title))
            .max_by_key(|(o, _)| *o)
            .map(|(_, q)| q);
        let Some(q) = best else { continue };
        p.subtitle = p.subtitle.take().or_else(|| q.subtitle.clone());
        p.desc = p.desc.take().or_else(|| q.desc.clone());
        p.category = p.category.take().or_else(|| q.category.clone());
        p.episode = p.episode.take().or_else(|| q.episode.clone());
        p.year = p.year.or(q.year);
        p.kind = p.kind.or(q.kind);
        p.image = p.image.take().or_else(|| q.image.clone());
        p.subtitles |= q.subtitles;
        p.audio_description |= q.audio_description;
    }
}

/// The programmes of an update (`new`) for a channel whose signal could
/// not be read this time, with the details that the guide until now (`old`)
/// has of the same ones.
pub fn keep(new: &mut [Programme], old: &[Programme]) {
    let key = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    for p in new {
        let same = |q: &&Programme| (q.start - p.start).abs() <= 300 && key(&q.title) == key(&p.title);
        let Some(q) = old.iter().find(same) else { continue };
        let len = |d: &Option<String>| d.as_ref().map_or(0, String::len);
        if len(&q.desc) > len(&p.desc) {
            p.desc = q.desc.clone();
        }
        p.subtitle = p.subtitle.take().or_else(|| q.subtitle.clone());
        p.category = p.category.take().or_else(|| q.category.clone());
        p.episode = p.episode.take().or_else(|| q.episode.clone());
        p.year = p.year.or(q.year);
        p.kind = p.kind.or(q.kind);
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
    /// Transponders that failed, and why.
    pub problems: Vec<String>,
    /// Channels still to be read: the box was needed for something else.
    pub left: Vec<i64>,
}

/// Read the guide of every transponder with a channel not in `skip`, until
/// the box is needed for something else (`busy`).
pub fn fetch(channels: &[Channel], skip: &HashSet<i64>, busy: &Busy, tuner: &Tuner) -> Details {
    let list = muxes(channels, skip);
    let mut d = Details { muxes: list.len(), ..Default::default() };
    for (i, m) in list.iter().enumerate() {
        let what = m.channels.iter().map(|c| c.1.as_str()).take(3).collect::<Vec<_>>().join(", ");
        // First said, then asked: whoever opens a channel does it the other
        // way round.
        let _reading = tuner.reading();
        let mut why = busy();
        let mut result = None;
        if why.is_none() {
            let r = tune(m, MAX_TUNE, &|| busy().is_some());
            // Needed meanwhile: that ended it, or took the last tuner.
            if r.as_ref().map_or(true, |t| t.interrupted) {
                why = busy();
            }
            if why.is_none() {
                result = Some(r);
            }
        }
        let Some(result) = result else {
            d.left = list[i..].iter().flat_map(|m| m.channels.iter().map(|c| c.0)).collect();
            tracing::info!(
                "DVB guide: {}; {} of {} frequencies wait until the box is free",
                why.unwrap_or_default(),
                list.len() - i,
                list.len()
            );
            break;
        };
        match result {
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
    d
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
pub fn test(ch: &Channel, all: &[Channel], tuner: &Tuner) -> Result<Value, String> {
    let (key, _) =
        transponder(&ch.url).ok_or("the channel's address is not a FRITZ!Box (SAT>IP) address with pids=")?;
    let mux = muxes(all, &HashSet::new()).into_iter().find(|m| m.channels.iter().any(|c| c.0 == ch.id)).unwrap_or_else(
        || {
            let sep = if key.ends_with('?') { "" } else { "&" };
            Mux { url: format!("{key}{sep}pids=0,17,18"), channels: vec![(ch.id, ch.name.clone(), Vec::new())] }
        },
    );
    let t = {
        let _reading = tuner.reading();
        tune(&mux, MAX_TUNE, &|| false)?
    };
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
    let now = crate::clock::now();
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
    fn next_to_another_stream() {
        assert_eq!(alongside("rtsp://box:554/?avm=1&freq=450&pids=0,1"), "rtsp://box:554/?freq=450&pids=0,1");
        assert_eq!(alongside("RTSP://box/?freq=450&avm=1"), "RTSP://box/?freq=450");
        for same in
            ["rtsp://box/?freq=450&pids=0", "rtsp://box/", "https://example.org/?avm=1&x=2", "udp://@239.1.1.1:5"]
        {
            assert_eq!(alongside(same), same);
        }
    }

    #[test]
    fn groups_channels_by_transponder() {
        let own = A.replace("avm=1&", "");
        assert_eq!(
            transponder(&format!("{A}&pids=0,16,17,18,20,6100,6110")).unwrap(),
            (own.clone(), vec![0, 16, 17, 18, 20, 6100, 6110])
        );
        assert_eq!(transponder("rtsp://box/?freq=1&pids=all"), None);
        assert_eq!(transponder("https://example.org/a.m3u8"), None);
        assert_eq!(transponder("rtsp://box/?freq=1"), None);
        let list = vec![
            ch(1, "Kanal Eins HD", &format!("{A}&pids=0,16,17,18,20,6100,6110")),
            ch(2, "Kanal Zwei HD", &format!("{own}&pids=0,16,17,18,20,6200,6210")),
            ch(3, "Anderswo", "rtsp://192.168.178.1:554/?avm=1&freq=114&pids=0,100,101"),
            ch(4, "Internet", "https://example.org/live.m3u8"),
        ];
        let m = muxes(&list, &HashSet::new());
        assert_eq!(m.len(), 2);
        assert_eq!(m[1].url, format!("{own}&pids=0,17,18"));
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
            // At the same time on another region's channel.
            Programme { start: 1000, stop: 4600, title: "Z".into(), ..Default::default() },
        ];
        fill(&base, &mut list);
        assert_eq!(list[2].image, None, "not another programme's picture");
        assert_eq!(list[0].episode.as_deref(), Some("S2 E5"));
        assert_eq!(list[0].category.as_deref(), Some("Krimi"), "its own stays");
        assert!(list[0].image.is_some());
        assert_eq!(list[1].episode, None);
    }

    #[test]
    fn same_titles() {
        for (a, b) in [
            ("heute journal", "ZDF heute journal"),
            (":newstime", "SAT.1 :newstime"),
            ("Tatort: Der Fall", "Tatort - Der Fall"),
            ("Die Sendung mit der Maus Spezial", "Sendung mit der Maus"),
        ] {
            assert!(same_title(a, b) && same_title(b, a), "{a} / {b}");
        }
        for (a, b) in [("Lokalzeit", "Tagesschau"), ("Das Magazin", "Der Krimi"), ("", "Film"), ("X", "Y")] {
            assert!(!same_title(a, b), "{a} / {b}");
        }
    }

    /// A whole round with a fake box: two channels on one transponder.
    #[test]
    fn reads_the_guide_from_a_box() {
        use prmp_dvb::section::tests::packets;
        use prmp_dvb::tables::tests::*;
        let at = crate::clock::now() / 3600 * 3600;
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
        let never: Busy = Arc::new(|| None);
        let tuner = Tuner::default();
        let d = fetch(&list, &HashSet::new(), &never, &tuner);
        assert_eq!((d.muxes, d.tuned, d.left.len()), (1, 1, 0));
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
        // With a recording due, nothing is tuned: later.
        let soon: Busy = Arc::new(|| Some("a recording runs or is due soon"));
        let d = fetch(&list, &HashSet::new(), &soon, &tuner);
        assert_eq!((d.tuned, d.left, d.problems.len()), (0, vec![1, 2], 0));
        assert!(!tuner.read_now());
    }

    /// Live TV is switched on while the guide is read: it leaves the box at
    /// once, and the channel waits for that.
    #[tokio::test]
    async fn live_tv_comes_first() {
        // A box that sends the PAT only, so that reading would go on.
        let ts = prmp_dvb::section::tests::packets(0, &[prmp_dvb::tables::tests::pat_section(1, &[(7, 100)])], &mut 0);
        let f = prmp_dvb::rtsp::tests::fake(vec![ts], false);
        let url = f.url.replace("0,17,18", "0,100");
        let list = vec![ch(1, "Kanal Eins", &url), ch(2, "Anderswo", &url.replace("450", "474"))];
        let tuner = Arc::new(Tuner::default());
        let t = tuner.clone();
        let busy = busy(None, move || t.wanted());
        let t = tuner.clone();
        let reader = tokio::task::spawn_blocking(move || fetch(&list, &HashSet::new(), &busy, &t));
        while !f.requests.lock().unwrap().iter().any(|r| r.starts_with("PLAY")) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(tuner.read_now());
        // A channel from the internet does not need the box.
        let web = tuner.opening("https://example.org/a.m3u8");
        assert!(!tuner.wanted());
        drop(web);
        let begun = Instant::now();
        let opening = tuner.opening(&url);
        tuner.left().await;
        assert!(begun.elapsed() < LEAVE && !tuner.read_now(), "{:?}", begun.elapsed());
        assert!(f.requests.lock().unwrap().iter().any(|r| r.starts_with("TEARDOWN")));
        let d = reader.await.unwrap();
        assert_eq!((d.tuned, d.left, d.channels.len()), (0, vec![1, 2], 0));
        drop(opening);
        assert!(!tuner.wanted());
    }

    #[test]
    fn details_are_kept_until_the_signal_is_read() {
        let p = |start, title: &str, desc: Option<&str>| Programme {
            start,
            stop: start + 3600,
            title: title.into(),
            desc: desc.map(Into::into),
            ..Default::default()
        };
        let old = [
            Programme { category: Some("Magazin".into()), ..p(0, "Kanal-Journal", Some("Lang und breit.")) },
            p(3600, "Ein Film", Some("Der Film.")),
            p(7200, "Kurz", Some("Alt.")),
        ];
        let mut new = [
            p(60, "Kanal Journal", Some("Kurz.")),
            p(3600, "Sondersendung", None),
            p(7200, "Kurz", Some("Neu und länger.")),
        ];
        keep(&mut new, &old);
        assert_eq!((new[0].start, new[0].desc.as_deref()), (60, Some("Lang und breit.")));
        assert_eq!(new[0].category.as_deref(), Some("Magazin"));
        assert_eq!(new[1].desc, None, "another programme");
        assert_eq!(new[2].desc.as_deref(), Some("Neu und länger."));
    }
}
