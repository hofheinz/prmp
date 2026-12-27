//! Where the player gets its TV guide (since 0.6.14): an XMLTV address
//! that an admin device sets. The player fetches it when asked ("update
//! now") and, only if switched on, again whenever the guide is older than
//! the chosen interval. Without an address, with automatic updates off or
//! with `[downloads] enabled = false` it fetches nothing by itself. Until
//! 0.6.13 the apps fetched the guide and sent it (`PUT /tv/guide`, still
//! accepted).

use crate::net::{Net, NetError};
use crate::tv::Channels;
use crate::tv_guide::{Stats, Upload, now};
use crate::xmltv::{self, Limited, Matcher};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const DEFAULT_EVERY_HOURS: u32 = 12;
pub const MIN_EVERY_HOURS: u32 = 3;
pub const MAX_EVERY_HOURS: u32 = 168;
/// Largest download (compressed, as sent) and XML read.
const MAX_DOWNLOAD: u64 = 64 << 20;
const MAX_XML: u64 = 768 << 20;
/// Programmes kept from this long ago...
const PAST_S: i64 = 3 * 3600;
/// ...to this far ahead.
const AHEAD_S: i64 = 7 * 86400;
/// How often the schedule is looked at.
const CHECK: Duration = Duration::from_secs(600);
/// After a failed attempt, wait this long (doubled with each further
/// failure, at most the interval) before trying again by schedule.
const RETRY_S: i64 = 1800;
/// Format of the stored file.
const FILE_VERSION: u32 = 1;
/// The channel list unchanged for this long before the guide is read again
/// for it.
const RELIST_S: i64 = 120;
/// So long after a change of the list, new channels get the ARD guide's
/// programmes.
const SOON: Duration = Duration::from_secs(3);
/// While the cable signal's guide waits for the box, look this often
/// whether it is free; read once it was free [`FREE_LOOKS`] times in a row.
const LOOK: Duration = Duration::from_secs(30);
const FREE_LOOKS: u32 = 2;
const MAX_URL: usize = 2048;

/// Of so many channels the pictures are made ready ahead of time: a list of
/// a hundred would take several times the traffic, for channels hardly
/// anyone looks at.
pub const DEFAULT_SMALL_IMAGES_CHANNELS: u32 = 30;

/// The guide's address and schedule, as set by an admin device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Source {
    /// An XMLTV file (http or https, plain or gzip-compressed); none: no
    /// guide is fetched.
    pub url: Option<String>,
    /// Fetch again by itself when the guide is older than `every_hours`.
    pub auto: bool,
    pub every_hours: u32,
    /// The ARD programme guide on top (`ard_guide.rs`, 0.8.29; default on).
    pub ard: bool,
    /// The guide in the cable signal for FRITZ!Box channels
    /// (`dvb_guide.rs`, 0.8.30; default on).
    pub dvb: bool,
    /// The player makes the guide's pictures small for the apps, ahead of
    /// time (`guide_images.rs`, 0.8.52; default off).
    pub small_images: bool,
    /// Ahead of time only for the first so many visible channels of the
    /// list (0.8.53), 0: for all of them.
    pub small_images_channels: u32,
}

impl Default for Source {
    fn default() -> Self {
        Source {
            url: None,
            auto: false,
            every_hours: DEFAULT_EVERY_HOURS,
            ard: true,
            dvb: true,
            small_images: false,
            small_images_channels: DEFAULT_SMALL_IMAGES_CHANNELS,
        }
    }
}

/// The last attempt to fetch the guide.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attempt {
    /// Unix seconds.
    pub at: i64,
    pub url: String,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// So many of the player's channels got so many programmes...
    #[serde(default)]
    pub channels: usize,
    #[serde(default)]
    pub programmes: usize,
    /// ...of so many channels in the guide.
    #[serde(default)]
    pub guide_channels: usize,
    /// Failed attempts in a row.
    #[serde(default)]
    pub failures: u32,
    /// Of the player's channels, so many got programmes from the ARD
    /// guide; why it failed (the XMLTV guide is kept then).
    #[serde(default)]
    pub ard_channels: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ard_error: Option<String>,
    /// Of the player's channels, so many got programmes from the cable
    /// signal; what failed (some transponders, or all).
    #[serde(default)]
    pub dvb_channels: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dvb_error: Option<String>,
    /// Channels whose signal is still to be read: the box was needed for
    /// live TV or a recording (0.8.43).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dvb_left: Vec<i64>,
}

/// A change of the [`Source`] (`PUT /tv/guide/source`); what is left out
/// stays. An empty or null `url` removes the address.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Change {
    #[serde(deserialize_with = "present")]
    pub url: Option<Option<String>>,
    pub auto: Option<bool>,
    pub every_hours: Option<u32>,
    pub ard: Option<bool>,
    pub dvb: Option<bool>,
    pub small_images: Option<bool>,
    pub small_images_channels: Option<u32>,
}

/// A field that is there, even as null, is `Some`.
fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

/// Guide addresses the player fetches: http(s), without spaces.
pub fn valid_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let rest = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://"));
    rest.is_some_and(|r| !r.is_empty() && !r.starts_with('/'))
        && url.len() <= MAX_URL
        && !url.chars().any(|c| c.is_control() || c.is_whitespace())
}

impl Source {
    /// This source with `c` applied, or why it cannot be.
    pub fn changed(&self, c: Change) -> Result<Source, String> {
        let mut s = self.clone();
        if let Some(url) = c.url {
            let url = url.map(|u| u.trim().to_string()).filter(|u| !u.is_empty());
            if let Some(u) = &url
                && !valid_url(u)
            {
                return Err("the guide address must be an http or https address".into());
            }
            s.url = url;
        }
        if let Some(a) = c.auto {
            s.auto = a;
        }
        if let Some(d) = c.dvb {
            s.dvb = d;
        }
        if let Some(a) = c.ard {
            s.ard = a;
        }
        if let Some(i) = c.small_images {
            s.small_images = i;
        }
        if let Some(n) = c.small_images_channels {
            s.small_images_channels = n;
        }
        if let Some(h) = c.every_hours {
            if !(MIN_EVERY_HOURS..=MAX_EVERY_HOURS).contains(&h) {
                return Err(format!("every_hours must be {MIN_EVERY_HOURS} to {MAX_EVERY_HOURS}"));
            }
            s.every_hours = h;
        }
        Ok(s)
    }
}

/// When the schedule fetches the guide next (unix seconds; at or before
/// `now`: due), or never: no address or automatic updates off. A guide
/// from this address (or a successful attempt) counts for `every_hours`;
/// after failures it waits a while before trying again.
pub fn next_due(
    src: &Source,
    last: Option<&Attempt>,
    fetched: i64,
    fetched_from: Option<&str>,
    now: i64,
) -> Option<i64> {
    let url = src.url.as_deref()?;
    if !src.auto {
        return None;
    }
    let every = src.every_hours.clamp(MIN_EVERY_HOURS, MAX_EVERY_HOURS) as i64 * 3600;
    let mut at = if fetched > 0 && fetched_from == Some(url) { fetched + every } else { now };
    if let Some(a) = last.filter(|a| a.url == url) {
        let wait = if a.ok { every } else { (RETRY_S << a.failures.saturating_sub(1).min(8)).min(every) };
        at = at.max(a.at + wait);
    }
    Some(at)
}

pub fn due(src: &Source, last: Option<&Attempt>, fetched: i64, fetched_from: Option<&str>, now: i64) -> bool {
    next_due(src, last, fetched, fetched_from, now).is_some_and(|t| t <= now)
}

/// The date of the stored guide and the last attempt as the schedule counts
/// them: a guide of an older format is as good as none, and the attempt
/// that fetched it no reason to wait (0.8.51).
fn counted<'a>(g: &crate::tv_guide::Guide, last: Option<&'a Attempt>) -> (i64, Option<&'a Attempt>) {
    if g.fetched > 0 && g.format < crate::tv_guide::GUIDE_FORMAT {
        (0, last.filter(|a| !a.ok))
    } else {
        (g.fetched, last)
    }
}

/// After channels were added, renamed or given another guide id (at
/// `changed`), the guide is read again for them (0.7.17): with automatic
/// updates on, once the list has been left alone for [`RELIST_S`], and
/// only if no attempt was made since the change.
pub fn relist_due(src: &Source, last: Option<&Attempt>, fetched: i64, changed: i64, now: i64) -> bool {
    src.auto
        && src.url.is_some()
        && fetched > 0
        && changed > fetched
        && now >= changed + RELIST_S
        && last.is_none_or(|a| a.at < changed)
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    version: u32,
    #[serde(flatten)]
    source: Source,
    #[serde(default)]
    last: Option<Attempt>,
}

/// The source and the last attempt, kept in the state directory
/// (`tv-guide-source.json`).
pub struct SourceStore {
    path: PathBuf,
    saved: Mutex<Saved>,
    /// The update under way: 0 none, else [`DOWNLOAD`] or [`SIGNAL`].
    running: AtomicU8,
    /// Look at the schedule now (the source or the channel list changed).
    pub wake: tokio::sync::Notify,
}

impl SourceStore {
    pub fn open(state_dir: &Path) -> SourceStore {
        let path = state_dir.join("tv-guide-source.json");
        let saved = match std::fs::read(&path) {
            Ok(b) => serde_json::from_slice::<Saved>(&b).unwrap_or_else(|e| {
                tracing::warn!("{}: {e}; ignored", path.display());
                Saved::default()
            }),
            Err(_) => Saved::default(),
        };
        SourceStore { path, saved: Mutex::new(saved), running: AtomicU8::new(0), wake: Default::default() }
    }

    pub fn get(&self) -> (Source, Option<Attempt>) {
        let s = self.saved.lock().unwrap();
        (s.source.clone(), s.last.clone())
    }

    fn save(&self, f: impl FnOnce(&mut Saved)) -> anyhow::Result<()> {
        let mut s = self.saved.lock().unwrap();
        f(&mut s);
        s.version = FILE_VERSION;
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&*s)?)?;
        std::fs::rename(&tmp, &self.path)?;
        Ok(())
    }

    pub fn set(&self, src: Source) -> anyhow::Result<()> {
        self.save(|s| s.source = src)?;
        self.wake.notify_one();
        Ok(())
    }

    fn record(&self, a: Attempt) {
        if let Err(e) = self.save(|s| s.last = Some(a)) {
            tracing::warn!("{}: {e}", self.path.display());
        }
    }

    /// The rest of the cable signal's guide: `n` more channels have it,
    /// `left` still wait.
    fn rest_read(&self, n: usize, error: Option<String>, left: Vec<i64>) {
        let r = self.save(|s| {
            if let Some(a) = &mut s.last {
                a.dvb_channels += n;
                a.dvb_error = error.or(a.dvb_error.take());
                a.dvb_left = left;
            }
        });
        if let Err(e) = r {
            tracing::warn!("{}: {e}", self.path.display());
        }
    }

    /// Look at the schedule: the channel list changed.
    pub fn list_changed(&self) {
        self.wake.notify_one();
    }

    pub fn running(&self) -> bool {
        self.running.load(Ordering::SeqCst) != 0
    }

    /// What the update under way does, for the status.
    pub fn stage(&self) -> Option<&'static str> {
        match self.running.load(Ordering::SeqCst) {
            DOWNLOAD => Some("download"),
            SIGNAL => Some("signal"),
            _ => None,
        }
    }
}

/// What the apps show: the source, the stored guide, the last attempt.
pub fn status(ch: &Channels, downloads: bool) -> Value {
    let (src, last) = ch.source.get();
    let g = ch.guide.get();
    let at = now();
    let next = downloads
        .then(|| {
            let (fetched, last) = counted(&g, last.as_ref());
            next_due(&src, last, fetched, g.source.as_deref(), at)
        })
        .flatten()
        .map(|t| t.max(at));
    let waiting = last.as_ref().map_or(0, |a| a.dvb_left.len());
    json!({
        "url": src.url,
        "auto": src.auto,
        "every_hours": src.every_hours,
        "ard": src.ard,
        "dvb": src.dvb,
        "dvb_waiting": if src.dvb { waiting } else { 0 },
        "small_images": src.small_images,
        "small_images_channels": src.small_images_channels,
        "downloads": downloads,
        "running": ch.source.running(),
        "stage": ch.source.stage(),
        "fetched": g.fetched,
        "source": g.source,
        "last": last,
        "next": next,
    })
}

/// What an update does now, for the apps (`stage` in the status):
/// downloading, or reading the cable signal, which takes a minute or so
/// per transponder (the rest of the guide is there by then).
const DOWNLOAD: u8 = 1;
const SIGNAL: u8 = 2;

/// Fetch and read the guide at `url`: the programmes of `channels` for
/// the coming days, and how many channels the guide has.
pub fn fetch(
    net: &Net,
    url: &str,
    channels: &[crate::tv::Channel],
    at: i64,
) -> anyhow::Result<(Upload, usize, Vec<crate::tv_guide::GuideChannel>)> {
    anyhow::ensure!(!channels.is_empty(), "no channels");
    let body = net.open(url).map_err(|e| match e {
        NetError::NotFound => anyhow::anyhow!("not found (HTTP 404)"),
        e => anyhow::anyhow!("{e}"),
    })?;
    let raw = Limited::new(body, MAX_DOWNLOAD, "the guide is larger than 64 MB");
    let xml = Limited::new(xmltv::unpack(raw)?, MAX_XML, "the guide is larger than 768 MB unpacked");
    let found = xmltv::read(xml, &Matcher::new(channels), at - PAST_S, at + AHEAD_S)?;
    anyhow::ensure!(found.guide_channels > 0 || !found.programmes.is_empty(), "not an XMLTV guide");
    anyhow::ensure!(!found.programmes.is_empty(), "no programmes for the player's channels in the guide");
    let channels = found.programmes.into_iter().map(|(id, l)| (id.to_string(), l)).collect();
    Ok((Upload { source: Some(url.to_string()), channels }, found.guide_channels, found.listed))
}

/// What an update got: from the XMLTV guide (how many channels it has, or
/// why it failed), from the ARD guide (how many channels, or why not) and
/// from the cable signal (how many channels, what failed, and which
/// channels had to wait).
struct Got {
    stats: Stats,
    xmltv: Result<usize, String>,
    ard: Result<usize, String>,
    dvb: (usize, Option<String>, Vec<i64>),
}

/// What failed at the cable signal, for the status.
fn problem(d: &crate::dvb_guide::Details) -> Option<String> {
    d.problems.first().map(|e| e.chars().take(300).collect())
}

/// The XMLTV guide and the ARD guide, stored (and `stored` called) before
/// the cable signal's guide (`dvb`: what tells whether the box is needed)
/// is read for the channels the ARD guide does not cover: that takes
/// minutes (0.8.34; before, all was stored at the end).
///
/// Without the XMLTV guide (its server does not answer) the ARD guide goes
/// on top of the stored one, which keeps its date, so that the schedule
/// tries again (0.8.34; before, neither was used).
fn update_blocking(
    ch: &Channels,
    net: &Net,
    url: &str,
    ard: bool,
    dvb: Option<&crate::dvb_guide::Busy>,
    at: i64,
    stored: &dyn Fn(),
) -> anyhow::Result<Got> {
    let channels = ch.list()?;
    let known: Vec<i64> = channels.iter().map(|c| c.id).collect();
    let old = ch.guide.get();
    let of_old = |id: i64| old.channels.get(&id).cloned();
    let (mut up, xmltv, listed) = match fetch(net, url, &channels, at) {
        Ok((up, n, listed)) => (up, Ok(n), listed),
        Err(e) if !ard => return Err(e),
        Err(e) => {
            let channels = known.iter().filter_map(|&id| Some((id.to_string(), of_old(id)?))).collect();
            (Upload { source: old.source.clone(), channels }, Err(e), old.guide_channels.clone())
        }
    };
    let mut covered = std::collections::HashSet::new();
    let ard = if ard {
        match crate::ard_guide::fetch(net, &channels, at) {
            Ok(d) => {
                let n = d.channels.len();
                for (id, mut list) in d.channels {
                    covered.insert(id);
                    let xmltv = up.channels.remove(&id.to_string()).unwrap_or_default();
                    crate::dvb_guide::fill(&xmltv, &mut list);
                    up.channels.insert(id.to_string(), crate::tv_guide::overlay(xmltv, list));
                }
                tracing::debug!("ARD guide: {n} of the player's {} ARD channels, {} days", d.known, d.days);
                Ok(n)
            }
            Err(e) => Err(format!("{e:#}").chars().take(300).collect()),
        }
    } else {
        Ok(0)
    };
    // After a change of the list a channel may be paired anew: then what the
    // guide until now has for it may be another channel's.
    let changed = ch.changed() > old.fetched;
    // The guide with `up`'s programmes; its date stays the stored one's
    // if the XMLTV guide failed.
    let (failed, fetched) = (xmltv.is_err(), if xmltv.is_err() && old.fetched > 0 { old.fetched } else { at });
    let store = |up: Upload| -> anyhow::Result<Stats> {
        let mut g = crate::tv_guide::clean(up, &known, at)?;
        g.guide_channels = listed.clone();
        g.fetched = fetched;
        if failed && old.fetched > 0 {
            g.format = old.format;
        }
        anyhow::ensure!(!g.channels.is_empty(), "no programmes for the player's channels in the guide");
        ch.guide.put_update(g, &known, (!changed).then_some(at))
    };
    let xmltv = match xmltv {
        Ok(n) => Ok(n),
        Err(e) if covered.is_empty() => return Err(e),
        Err(e) => Err(format!("{e:#}").chars().take(500).collect()),
    };
    // Not the cable signal after a failure: the next try is soon.
    let dvb = dvb.filter(|_| !failed);
    let muxes = if dvb.is_some() { crate::dvb_guide::muxes(&channels, &covered) } else { Vec::new() };
    let Some(busy) = dvb.filter(|_| !muxes.is_empty()) else {
        return Ok(Got { stats: store(up)?, xmltv, ard, dvb: (0, None, Vec::new()) });
    };
    // Until the signal is read, what it gave the last time; and after, if
    // it gives nothing now and the XMLTV guide does not know the channel.
    // After a change of the list only until then, and only for channels the
    // XMLTV guide does not know.
    let mut first = up.clone();
    for (id, l) in muxes.iter().flat_map(|m| &m.channels).filter_map(|c| Some((c.0.to_string(), of_old(c.0)?))) {
        if changed {
            first.channels.entry(id).or_insert(l);
        } else {
            up.channels.entry(id.clone()).or_insert_with(|| l.clone());
            first.channels.insert(id, l);
        }
    }
    // If the box is needed now, there is nothing to wait for.
    if busy().is_none() {
        if let Err(e) = store(first) {
            tracing::debug!("tv guide: before the cable signal: {e:#}");
        }
        stored();
    }
    let d = crate::dvb_guide::fetch(&channels, &covered, busy, &ch.tuner);
    let dvb = (d.channels.len(), problem(&d), d.left);
    tracing::debug!("DVB guide: {} channels from {} of {} transponders", dvb.0, d.tuned, d.muxes);
    for (id, mut list) in d.channels {
        let base = up.channels.remove(&id.to_string()).unwrap_or_default();
        crate::dvb_guide::fill(&base, &mut list);
        up.channels.insert(id.to_string(), crate::tv_guide::overlay(base, list));
    }
    // The others keep the details they had, until their turn.
    for id in dvb.2.iter().filter(|_| !changed) {
        if let (Some(new), Some(old)) = (up.channels.get_mut(&id.to_string()), of_old(*id)) {
            crate::dvb_guide::keep(new, &old);
        }
    }
    Ok(Got { stats: store(up)?, xmltv, ard, dvb })
}

/// The cable signal's guide for the channels the last update had to leave
/// out (0.8.43), on top of the stored guide; it goes on in the background.
/// `None`: nothing to do, or an update runs.
pub fn start_rest(
    ch: &Arc<Channels>,
    emit: &Emit,
    busy: &crate::dvb_guide::Busy,
) -> Option<tokio::task::JoinHandle<()>> {
    let (src, last) = ch.source.get();
    let left = last.filter(|_| src.dvb)?.dvb_left;
    if left.is_empty() || ch.source.running.compare_exchange(0, SIGNAL, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return None;
    }
    emit(json!({"type": "tv_guide", "running": true}));
    let (ch, emit, busy) = (ch.clone(), emit.clone(), busy.clone());
    Some(tokio::spawn(async move {
        let c = ch.clone();
        let res = tokio::task::spawn_blocking(move || -> anyhow::Result<_> {
            let list = c.list()?;
            let skip = list.iter().map(|c| c.id).filter(|id| !left.contains(id)).collect();
            let mut d = crate::dvb_guide::fetch(&list, &skip, &busy, &c.tuner);
            let got = std::mem::take(&mut d.channels);
            let n = got.len();
            if n > 0 {
                c.guide.put_over(got, now())?;
            }
            Ok((n, problem(&d), d.left))
        })
        .await
        .unwrap_or_else(|e| Err(anyhow::anyhow!("{e}")));
        let (n, error, left) = res.unwrap_or_else(|e| (0, Some(format!("{e:#}")), Vec::new()));
        match &error {
            Some(e) => tracing::warn!("tv guide: from the cable signal for {n} more channels; {e}"),
            None if n > 0 => tracing::info!("tv guide: details for {n} more channels from the cable signal"),
            None => {}
        }
        ch.source.rest_read(n, error, left);
        ch.source.running.store(0, Ordering::SeqCst);
        if n > 0 {
            emit(json!({"type": "tv"}));
        }
        emit(json!({"type": "tv_guide", "running": false}));
    }))
}

/// Programmes from the ARD guide for channels that have none yet (just
/// added, or renamed to a name it knows): how many got some (0.8.34).
fn fill_blocking(ch: &Channels, net: &Net, at: i64) -> anyhow::Result<usize> {
    let guide = ch.guide.get();
    let new: Vec<_> = ch
        .list()?
        .into_iter()
        .filter(|c| !guide.channels.contains_key(&c.id) && crate::ard_guide::channel(c).is_some())
        .collect();
    if new.is_empty() {
        return Ok(0);
    }
    let got = crate::ard_guide::fetch(net, &new, at)?;
    let up = Upload { source: None, channels: got.channels.into_iter().map(|(id, l)| (id.to_string(), l)).collect() };
    let ids: Vec<i64> = new.iter().map(|c| c.id).collect();
    ch.guide.add_missing(crate::tv_guide::clean(up, &ids, at)?.channels)
}

/// Sends an event to the apps.
pub type Emit = Arc<dyn Fn(Value) + Send + Sync>;

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("no guide address set")]
    NoSource,
    #[error("the guide is being updated")]
    Busy,
    #[error(transparent)]
    Net(#[from] NetError),
}

/// Start fetching the guide (unless that already runs); it goes on in
/// the background. Events: `{"type": "tv_guide", "running": …}` at the
/// start and end, `{"type": "tv"}` when the guide changed. `busy` says
/// whether the box is needed: then the cable signal's guide is read later
/// ([`start_rest`]).
pub fn start(
    ch: &Arc<Channels>,
    net: &Net,
    emit: &Emit,
    busy: &crate::dvb_guide::Busy,
) -> Result<tokio::task::JoinHandle<()>, StartError> {
    let src = ch.source.get().0;
    let url = src.url.ok_or(StartError::NoSource)?;
    let ard = src.ard;
    let dvb = src.dvb.then(|| busy.clone());
    if !net.enabled() {
        return Err(NetError::Disabled.into());
    }
    if ch.source.running.compare_exchange(0, DOWNLOAD, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return Err(StartError::Busy);
    }
    emit(json!({"type": "tv_guide", "running": true}));
    let (ch, net, emit) = (ch.clone(), net.clone(), emit.clone());
    Ok(tokio::spawn(async move {
        let at = now();
        let res = {
            let (ch, url, emit) = (ch.clone(), url.clone(), emit.clone());
            let stored = move |ch: &Channels| {
                ch.source.running.store(SIGNAL, Ordering::SeqCst);
                emit(json!({"type": "tv"}));
                emit(json!({"type": "tv_guide", "running": true}));
            };
            tokio::task::spawn_blocking(move || {
                update_blocking(&ch, &net, &url, ard, dvb.as_ref(), at, &|| stored(&ch))
            })
            .await
            .unwrap_or_else(|e| Err(anyhow::anyhow!("{e}")))
        };
        let failures = ch.source.get().1.filter(|a| a.url == url && !a.ok).map_or(0, |a| a.failures);
        let attempt = match res {
            Ok(Got { stats, xmltv, ard, dvb }) => {
                match &xmltv {
                    Ok(n) => tracing::info!(
                        "tv guide from {url}: {} programmes for {} channels ({n} in the guide)",
                        stats.programmes,
                        stats.channels
                    ),
                    Err(e) => {
                        tracing::warn!("tv guide from {url}: {e}; the ARD guide goes on top of the one from before")
                    }
                }
                match &ard {
                    Ok(0) => {}
                    Ok(n) => tracing::info!("tv guide: details for {n} channels from the ARD guide"),
                    Err(e) => tracing::warn!("tv guide: the ARD guide: {e}"),
                }
                match &dvb {
                    (0, None, _) => {}
                    (n, None, _) => tracing::info!("tv guide: details for {n} channels from the cable signal"),
                    (n, Some(e), _) => tracing::warn!("tv guide: from the cable signal for {n} channels; {e}"),
                }
                Attempt {
                    at,
                    url,
                    ok: xmltv.is_ok(),
                    channels: stats.channels,
                    programmes: stats.programmes,
                    guide_channels: *xmltv.as_ref().unwrap_or(&0),
                    failures: if xmltv.is_ok() { 0 } else { failures + 1 },
                    error: xmltv.err(),
                    ard_channels: *ard.as_ref().unwrap_or(&0),
                    ard_error: ard.err(),
                    dvb_channels: dvb.0,
                    dvb_error: dvb.1,
                    dvb_left: dvb.2,
                }
            }
            Err(e) => {
                tracing::warn!("tv guide from {url}: {e:#}");
                let error: String = format!("{e:#}").chars().take(500).collect();
                Attempt {
                    at,
                    url,
                    ok: false,
                    error: Some(error),
                    channels: 0,
                    programmes: 0,
                    guide_channels: 0,
                    failures: failures + 1,
                    ard_channels: 0,
                    ard_error: None,
                    dvb_channels: 0,
                    dvb_error: None,
                    dvb_left: Vec::new(),
                }
            }
        };
        let ok = attempt.ok || attempt.ard_channels > 0;
        let left = !attempt.dvb_left.is_empty();
        ch.source.record(attempt);
        ch.source.running.store(0, Ordering::SeqCst);
        if left {
            ch.source.wake.notify_one();
        }
        if ok {
            emit(json!({"type": "tv"}));
        }
        emit(json!({"type": "tv_guide", "running": false}));
    }))
}

/// Fetch the guide whenever the schedule says so; never without an
/// address, with automatic updates off or with downloads switched off. What
/// an update (also one asked for) left out of the cable signal is read as
/// soon as the box is free.
pub async fn schedule(ch: Arc<Channels>, net: Net, emit: Emit, busy: crate::dvb_guide::Busy) {
    if !net.enabled() {
        return;
    }
    // Not in the middle of starting up.
    let mut wait = Duration::from_secs(60);
    let mut filled = now();
    let mut free = 0;
    loop {
        tokio::select! {
            _ = tokio::time::sleep(wait) => {}
            // Several changes in a row: once.
            _ = ch.source.wake.notified() => tokio::time::sleep(SOON).await,
        }
        wait = CHECK;
        let (src, last) = ch.source.get();
        let g = ch.guide.get();
        let c = ch.clone();
        let changed = tokio::task::spawn_blocking(move || c.changed()).await.unwrap_or(0);
        // A new channel need not wait for the whole guide (0.8.34).
        if src.auto && src.ard && src.url.is_some() && g.fetched > 0 && changed >= filled {
            filled = now();
            let (c, n) = (ch.clone(), net.clone());
            match tokio::task::spawn_blocking(move || fill_blocking(&c, &n, now())).await {
                Ok(Ok(0)) | Err(_) => {}
                Ok(Ok(n)) => {
                    tracing::info!("tv guide: {n} new channels from the ARD guide");
                    emit(json!({"type": "tv"}));
                }
                Ok(Err(e)) => tracing::warn!("tv guide: new channels from the ARD guide: {e:#}"),
            }
        }
        let (counts, attempt) = counted(&g, last.as_ref());
        if !due(&src, attempt, counts, g.source.as_deref(), now())
            && !relist_due(&src, last.as_ref(), g.fetched, changed, now())
        {
            // Changed lately: look again once it is quiet.
            if changed + RELIST_S > now() {
                wait = Duration::from_secs((changed + RELIST_S - now()).clamp(1, CHECK.as_secs() as i64) as u64);
            }
            if src.dvb && last.is_some_and(|a| !a.dvb_left.is_empty()) && !ch.source.running() {
                wait = wait.min(LOOK);
                let b = busy.clone();
                let needed = tokio::task::spawn_blocking(move || b().is_some()).await.unwrap_or(true);
                free = if needed { 0 } else { free + 1 };
                if free >= FREE_LOOKS {
                    free = 0;
                    let _ = start_rest(&ch, &emit, &busy);
                }
            }
            continue;
        }
        let c = ch.clone();
        let has_channels = tokio::task::spawn_blocking(move || c.list().map(|l| !l.is_empty()).unwrap_or(false))
            .await
            .unwrap_or(false);
        if !has_channels {
            continue;
        }
        // Not awaited: channels added meanwhile are to get their guide.
        let _ = start(&ch, &net, &emit, &busy);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::DownloadsConfig;
    use crate::tv_guide::{Guide, Programme};

    fn src(url: Option<&str>, auto: bool, every_hours: u32) -> Source {
        // Not the ARD guide: no network in tests.
        Source { url: url.map(Into::into), auto, every_hours, ard: false, dvb: false, ..Default::default() }
    }

    fn failed(at: i64, url: &str, failures: u32) -> Attempt {
        Attempt {
            at,
            url: url.into(),
            ok: false,
            error: Some("x".into()),
            channels: 0,
            programmes: 0,
            guide_channels: 0,
            failures,
            ard_channels: 0,
            ard_error: None,
            dvb_channels: 0,
            dvb_error: None,
            dvb_left: Vec::new(),
        }
    }

    #[test]
    fn schedule_decisions() {
        let u = "https://example.org/guide.xml.gz";
        let now = 1_000_000;
        // Never without an address or with automatic updates off.
        assert!(!due(&Source::default(), None, 0, None, now));
        assert!(!due(&src(None, true, 12), None, 0, None, now));
        assert!(!due(&src(Some(u), false, 12), None, 0, None, now));
        assert_eq!(next_due(&src(Some(u), false, 12), None, 0, None, now), None);
        // No guide yet, or one from elsewhere: now.
        assert!(due(&src(Some(u), true, 12), None, 0, None, now));
        assert!(due(&src(Some(u), true, 12), None, now - 60, Some("https://other.example/"), now));
        // A guide from this address: once it is older than the interval.
        let s = src(Some(u), true, 12);
        assert!(!due(&s, None, now - 11 * 3600, Some(u), now));
        assert_eq!(next_due(&s, None, now - 11 * 3600, Some(u), now), Some(now + 3600));
        assert!(due(&s, None, now - 12 * 3600, Some(u), now));
        // A successful attempt counts as well (the guide removed since).
        let ok = Attempt { ok: true, error: None, failures: 0, ..failed(now - 3600, u, 0) };
        assert!(!due(&s, Some(&ok), 0, None, now));
        // After failures: half an hour, then longer, at most the interval.
        assert!(!due(&s, Some(&failed(now - 1700, u, 1)), 0, None, now));
        assert!(due(&s, Some(&failed(now - 1800, u, 1)), 0, None, now));
        assert!(!due(&s, Some(&failed(now - 3500, u, 2)), 0, None, now));
        assert!(due(&s, Some(&failed(now - 3600, u, 2)), 0, None, now));
        assert_eq!(next_due(&s, Some(&failed(now, u, 30)), 0, None, now), Some(now + 12 * 3600));
        // One stored by an older version, without kinds and pictures: at
        // once; but after a failure as above.
        let g = |format| Guide { format, fetched: now - 60, source: Some(u.into()), ..Default::default() };
        let due_with = |g: &Guide, last: Option<&Attempt>| {
            let (fetched, last) = counted(g, last);
            due(&s, last, fetched, g.source.as_deref(), now)
        };
        assert!(due_with(&g(0), Some(&ok)) && !due_with(&g(crate::tv_guide::GUIDE_FORMAT), Some(&ok)));
        assert!(!due_with(&g(0), Some(&failed(now - 60, u, 1))));
        // A failure with another address does not hold a new one back.
        assert!(due(&s, Some(&failed(now - 60, "https://other.example/", 3)), 0, None, now));
        // Channels changed after the guide was fetched: read again, once
        // the list has been quiet for a while, and once.
        let fetched = now - 3600;
        assert!(relist_due(&s, Some(&ok), fetched, now - 300, now));
        assert!(!relist_due(&s, Some(&ok), fetched, now - 60, now), "still being edited");
        assert!(!relist_due(&s, Some(&ok), fetched, fetched - 1, now), "not changed since");
        assert!(!relist_due(&s, Some(&failed(now - 100, u, 1)), fetched, now - 300, now), "tried since");
        assert!(!relist_due(&src(Some(u), false, 12), None, fetched, now - 300, now), "automatic updates off");
        assert!(!relist_due(&s, None, 0, now - 300, now), "no guide yet: the schedule fetches one anyway");
    }

    #[test]
    fn changes() {
        let s = Source::default();
        assert!(s.ard && s.dvb, "the ARD and cable guides are on by default");
        let c: Change =
            serde_json::from_str(r#"{"url": " https://example.org/g.xml ", "auto": true, "ard": false, "dvb": false}"#)
                .unwrap();
        let s = s.changed(c).unwrap();
        assert_eq!(s, src(Some("https://example.org/g.xml"), true, 12));
        let c: Change = serde_json::from_str(r#"{"every_hours": 24}"#).unwrap();
        let s = s.changed(c).unwrap();
        assert_eq!(s, src(Some("https://example.org/g.xml"), true, 24));
        let s = s.changed(serde_json::from_str(r#"{"ard": true, "dvb": false}"#).unwrap()).unwrap();
        assert!(s.ard && !s.dvb && !s.small_images);
        assert!(s.changed(serde_json::from_str(r#"{"small_images": true}"#).unwrap()).unwrap().small_images);
        assert_eq!(s.small_images_channels, DEFAULT_SMALL_IMAGES_CHANNELS);
        let all = s.changed(serde_json::from_str(r#"{"small_images_channels": 0}"#).unwrap()).unwrap();
        assert_eq!((all.small_images_channels, all.small_images), (0, false));
        // A file from before 0.8.29: on; small pictures (0.8.52) are off.
        let old: Source = serde_json::from_str(r#"{"url": null, "auto": false, "every_hours": 12}"#).unwrap();
        assert!(old.ard && old.dvb && !old.small_images);
        for bad in [
            r#"{"every_hours": 2}"#,
            r#"{"every_hours": 169}"#,
            r#"{"url": "ftp://x/"}"#,
            r#"{"url": "https://"}"#,
            r#"{"url": "https://a b/"}"#,
        ] {
            assert!(s.changed(serde_json::from_str(bad).unwrap()).is_err(), "{bad}");
        }
        assert!(serde_json::from_str::<Change>(r#"{"address": "x"}"#).is_err());
        for none in [r#"{"url": null}"#, r#"{"url": ""}"#] {
            assert_eq!(s.changed(serde_json::from_str(none).unwrap()).unwrap().url, None);
        }
        assert!(valid_url("HTTP://127.0.0.1:17880/epg/guide.xml.gz"));
    }

    #[test]
    fn store_keeps_source_and_attempt() {
        let dir = tempfile::tempdir().unwrap();
        let st = SourceStore::open(dir.path());
        assert_eq!(st.get(), (Source::default(), None));
        st.set(src(Some("https://example.org/"), true, 6)).unwrap();
        st.record(failed(5, "https://example.org/", 1));
        let again = SourceStore::open(dir.path());
        assert_eq!(
            again.get(),
            (src(Some("https://example.org/"), true, 6), Some(failed(5, "https://example.org/", 1)))
        );
        let v: Value =
            serde_json::from_slice(&std::fs::read(dir.path().join("tv-guide-source.json")).unwrap()).unwrap();
        assert_eq!(v["version"], FILE_VERSION);
        std::fs::write(dir.path().join("tv-guide-source.json"), "nonsense").unwrap();
        assert_eq!(SourceStore::open(dir.path()).get(), (Source::default(), None));
    }

    /// A local HTTP server that answers each request with the next body
    /// (404 for None).
    fn serve(bodies: Vec<Option<Vec<u8>>>) -> String {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for (s, body) in l.incoming().zip(bodies) {
                let mut s = s.unwrap();
                let mut buf = [0u8; 2048];
                let _ = s.read(&mut buf);
                let head = match &body {
                    Some(b) => format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", b.len()),
                    None => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
                };
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(body.as_deref().unwrap_or_default());
            }
        });
        format!("http://127.0.0.1:{port}/guide.xml.gz")
    }

    fn guide_now(at: i64) -> String {
        let t = |s: i64| {
            let d = s.div_euclid(86400);
            // Back from days to a date (civil_from_days).
            let z = d + 719468;
            let era = z.div_euclid(146097);
            let doe = z - era * 146097;
            let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
            let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
            let mp = (5 * doy + 2) / 153;
            let day = doy - (153 * mp + 2) / 5 + 1;
            let m = if mp < 10 { mp + 3 } else { mp - 9 };
            let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
            let r = s.rem_euclid(86400);
            format!("{y:04}{m:02}{day:02}{:02}{:02}{:02} +0000", r / 3600, r / 60 % 60, r % 60)
        };
        format!(
            r#"<tv><channel id="one.ch"><display-name>One</display-name></channel>
            <programme start="{}" stop="{}" channel="one.ch"><title>Now</title></programme>
            <programme start="{}" stop="{}" channel="one.ch"><title>Next</title></programme></tv>"#,
            t(at - 600),
            t(at + 600),
            t(at + 600),
            t(at + 3600)
        )
    }

    #[test]
    fn fetch_from_local_server() {
        use std::io::Write;
        let at = now();
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(guide_now(at).as_bytes()).unwrap();
        let url = serve(vec![Some(gz.finish().unwrap()), None, Some(b"<html>no</html>".to_vec())]);
        let net = Net::new(&DownloadsConfig::default());
        let chans = [crate::xmltv::tests::channel(7, "One HD", Some("one.ch"))];
        let (up, n, listed) = fetch(&net, &url, &chans, at).unwrap();
        assert_eq!(n, 1);
        assert_eq!(listed, [crate::tv_guide::GuideChannel { id: "one.ch".into(), names: vec!["One".into()] }]);
        assert_eq!(up.channels["7"].iter().map(|p| p.title.as_str()).collect::<Vec<_>>(), ["Now", "Next"]);
        assert_eq!(up.source.as_deref(), Some(url.as_str()));
        assert!(fetch(&net, &url, &chans, at).unwrap_err().to_string().contains("not found"));
        assert_eq!(fetch(&net, &url, &chans, at).unwrap_err().to_string(), "not an XMLTV guide");
        let off = Net::new(&DownloadsConfig { enabled: false, ..Default::default() });
        assert!(fetch(&off, &url, &chans, at).is_err());
    }

    #[tokio::test]
    async fn update_stores_guide_and_attempt() {
        let at = now();
        let dir = tempfile::tempdir().unwrap();
        let ch = Arc::new(Channels::open(dir.path(), dir.path()).unwrap());
        let (entries, _) = crate::tv::parse_m3u("#EXTINF:-1 tvg-id=\"one.ch\",One\nhttp://example.org/one\n");
        ch.import(&entries, 0, crate::tv::ImportMode::Replace).unwrap();
        let id = ch.list().unwrap()[0].id;
        let events = Arc::new(Mutex::new(Vec::new()));
        let ev = events.clone();
        let emit: Emit = Arc::new(move |v| ev.lock().unwrap().push(v));
        let net = Net::new(&DownloadsConfig::default());
        let never: crate::dvb_guide::Busy = Arc::new(|| None);
        assert!(matches!(start(&ch, &net, &emit, &never), Err(StartError::NoSource)));

        let body = || Some(guide_now(at).into_bytes());
        let url = serve(vec![None, body(), body(), body()]);
        ch.source.set(src(Some(&url), true, 12)).unwrap();
        // First a failure...
        start(&ch, &net, &emit, &never).unwrap().await.unwrap();
        let last = ch.source.get().1.unwrap();
        assert_eq!((last.ok, last.failures), (false, 1));
        assert!(!due(&ch.source.get().0, Some(&last), 0, None, now()));
        assert_eq!(ch.guide.get().fetched, 0);
        // ...then the guide.
        let job = start(&ch, &net, &emit, &never).unwrap();
        assert!(matches!(start(&ch, &net, &emit, &never), Err(StartError::Busy)));
        job.await.unwrap();
        let last = ch.source.get().1.unwrap();
        assert_eq!((last.ok, last.channels, last.programmes, last.guide_channels), (true, 1, 2, 1));
        let g = ch.guide.get();
        assert_eq!(g.source.as_deref(), Some(url.as_str()));
        assert_eq!(g.upcoming(id, at, 5).len(), 2);
        assert_eq!(g.guide_channels.len(), 1, "kept to pair channels by hand");
        let st = status(&ch, true);
        assert_eq!((st["running"].clone(), st["last"]["ok"].clone()), (json!(false), json!(true)));
        assert!(st["next"].as_i64().unwrap() >= at + 12 * 3600);
        let types: Vec<String> =
            events.lock().unwrap().iter().map(|e| format!("{}{}", e["type"], e["running"])).collect();
        assert_eq!(
            types,
            ["\"tv_guide\"true", "\"tv_guide\"false", "\"tv_guide\"true", "\"tv\"null", "\"tv_guide\"false"]
        );
        // Yesterday's programme stays through an update (0.8.36), but not
        // once the list has changed.
        let yesterday = |fetched| {
            let mut g = Guide::clone(&ch.guide.get());
            g.fetched = fetched;
            let p =
                Programme { start: at - 90_000, stop: at - 86_400, title: "Yesterday".into(), ..Default::default() };
            g.channels.get_mut(&id).unwrap().insert(0, p);
            ch.guide.put(g).unwrap();
        };
        for (fetched, n) in [(now() + 1, 3), (0, 2)] {
            yesterday(fetched);
            start(&ch, &net, &emit, &never).unwrap().await.unwrap();
            assert_eq!(ch.guide.get().channels[&id].len(), n);
        }
        // Switched off: no downloads at all.
        let off = Net::new(&DownloadsConfig { enabled: false, ..Default::default() });
        assert!(matches!(start(&ch, &off, &emit, &never), Err(StartError::Net(NetError::Disabled))));
        assert_eq!(status(&ch, false)["next"], Value::Null);
    }

    /// Live TV is on during an update: the cable signal waits, its details
    /// from before stay, and it is read afterwards.
    #[tokio::test]
    async fn the_cable_signal_waits_for_live_tv() {
        use prmp_dvb::tables::tests::*;
        let at = now();
        let dir = tempfile::tempdir().unwrap();
        let ch = Arc::new(Channels::open(dir.path(), dir.path()).unwrap());
        let mut cc = [0u8; 2];
        let mut ts = prmp_dvb::section::tests::packets(0, &[pat_section(9, &[(7, 100)])], &mut cc[0]);
        let ev = event(1, at - 600, 1200, &[short(b"Now", b""), extended(0, 0, &[], b"From the signal.")].concat());
        let eit = eit_section(0x50, 7, 9, 0, 0, 0, 0x50, &[ev]);
        ts.extend(prmp_dvb::section::tests::packets(0x12, &[eit], &mut cc[1]));
        let f = prmp_dvb::rtsp::tests::fake(vec![ts], false);
        let cable = f.url.replace("0,17,18", "0,100");
        ch.import(
            &crate::tv::parse_m3u(&format!("#EXTINF:-1 tvg-id=\"one.ch\",One\n{cable}\n")).0,
            0,
            crate::tv::ImportMode::Replace,
        )
        .unwrap();
        let id = ch.list().unwrap()[0].id;
        let desc = || ch.guide.get().channels[&id][0].desc.clone();
        let p = Programme {
            start: at - 600,
            stop: at + 600,
            title: "now".into(),
            desc: Some("Before.".into()),
            ..Default::default()
        };
        ch.guide.put(Guide { fetched: now() + 1, channels: [(id, vec![p])].into(), ..Default::default() }).unwrap();
        let url = serve(vec![Some(guide_now(at).into_bytes())]);
        ch.source.set(Source { dvb: true, ..src(Some(&url), true, 12) }).unwrap();
        let on = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let tv = on.clone();
        let busy = crate::dvb_guide::busy(None, move || tv.load(Ordering::SeqCst));
        let emit: Emit = Arc::new(|_| {});
        start(&ch, &Net::new(&DownloadsConfig::default()), &emit, &busy).unwrap().await.unwrap();
        assert!(f.requests.lock().unwrap().is_empty(), "the box is left alone");
        assert_eq!(desc().as_deref(), Some("Before."), "the details stay");
        let st = status(&ch, true);
        assert_eq!((st["dvb_waiting"].clone(), st["last"]["dvb_left"].clone()), (json!(1), json!([id])));
        // Still on: nothing is read, and it still waits.
        start_rest(&ch, &emit, &busy).unwrap().await.unwrap();
        assert_eq!(status(&ch, true)["dvb_waiting"], 1);
        on.store(false, Ordering::SeqCst);
        start_rest(&ch, &emit, &busy).unwrap().await.unwrap();
        assert_eq!(desc().as_deref(), Some("From the signal."));
        let st = status(&ch, true);
        assert_eq!((st["dvb_waiting"].clone(), st["last"]["dvb_channels"].clone()), (json!(0), json!(1)));
        assert!(start_rest(&ch, &emit, &busy).is_none(), "nothing left");
        assert!(!ch.source.running());
    }

    #[test]
    fn guide_is_there_before_the_cable_signal() {
        let at = now();
        let dir = tempfile::tempdir().unwrap();
        let ch = Channels::open(dir.path(), dir.path()).unwrap();
        // A closed port instead of the cable box.
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let list = format!(
            "#EXTINF:-1 tvg-id=\"one.ch\",One\nhttp://example.org/one\n\
             #EXTINF:-1,Cable\nrtsp://127.0.0.1:{port}/?freq=450&pids=0,17,18,100,101\n"
        );
        ch.import(&crate::tv::parse_m3u(&list).0, 0, crate::tv::ImportMode::Replace).unwrap();
        let ids: Vec<i64> = ch.list().unwrap().iter().map(|c| c.id).collect();
        // The guide from before has the cable channel's programmes.
        let p = Programme { start: at, stop: at + 600, title: "Signal".into(), ..Default::default() };
        let old = Guide { fetched: at + 1, channels: [(ids[1], vec![p])].into(), ..Default::default() };
        ch.guide.put(old).unwrap();
        let url = serve(vec![Some(guide_now(at).into_bytes())]);
        let net = Net::new(&DownloadsConfig::default());
        let never: crate::dvb_guide::Busy = Arc::new(|| None);
        let titles = |i: usize| ch.guide.get().upcoming(ids[i], at, 5).into_iter().map(|p| p.title).collect::<Vec<_>>();
        let seen = Mutex::new(Vec::new());
        let stored = || seen.lock().unwrap().push((titles(0), titles(1)));
        let got = update_blocking(&ch, &net, &url, false, Some(&never), at, &stored).unwrap();
        assert!(got.xmltv.is_ok() && got.dvb.0 == 0 && got.dvb.1.is_some());
        let both = (vec!["Now".to_string(), "Next".into()], vec!["Signal".to_string()]);
        assert_eq!(seen.lock().unwrap()[..], *std::slice::from_ref(&both), "before the signal is read");
        assert_eq!((titles(0), titles(1)), both, "no signal: what it gave before stays");
    }
}
