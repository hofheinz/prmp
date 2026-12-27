//! The TV programme guide, kept for the player's channels and the coming
//! days; every device reads it from the player. Since 0.6.14 the player
//! fetches it itself (`tv_guide_update.rs`); until then an app downloaded
//! the guide (XMLTV) and sent it here, which is still accepted.

use crate::guide_kind::Kind;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Largest guide upload accepted (bytes).
pub const MAX_GUIDE_BYTES: usize = 48 << 20;
const MAX_CHANNELS: usize = 3000;
const MAX_PER_CHANNEL: usize = 3000;
/// Programmes kept: from this long ago (yesterday evening's, until this
/// evening is over; 0.8.36)...
const KEEP_PAST_S: i64 = 30 * 3600;
/// ...to this far ahead.
const KEEP_AHEAD_S: i64 = 16 * 86400;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Programme {
    /// Unix time, seconds.
    pub start: i64,
    pub stop: i64,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desc: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// Episode as shown, e.g. "S2 E5".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub episode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
    /// Film, series, news…, if known (0.8.51).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<Kind>,
    /// A picture of it (an https address; from the ARD guide, 0.8.29, or
    /// the XMLTV guide, 0.8.51).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// Shown with subtitles; with audio description (ARD guide).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub subtitles: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub audio_description: bool,
    /// Its video in the ARD Mediathek (ARD guide).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mediathek: Option<MediathekRef>,
}

/// A programme's video in the ARD Mediathek: its id there, and when it
/// can be watched (unix seconds; either may be unknown).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediathekRef {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<i64>,
}

/// Two programmes of a fuller guide this far apart still follow each
/// other (else the base guide fills the gap).
const GAP_S: i64 = 1800;

/// A channel's programmes from one guide (`base`) with those of a fuller
/// one (`over`: the ARD guide, the DVB guide) in their place, for each
/// stretch of time `over` covers: a base programme goes if at least half of
/// it lies inside.
pub fn overlay(base: Vec<Programme>, over: Vec<Programme>) -> Vec<Programme> {
    if over.is_empty() {
        return base;
    }
    let mut spans: Vec<(i64, i64)> = Vec::new();
    for p in &over {
        match spans.last_mut() {
            Some(s) if p.start <= s.1 + GAP_S => s.1 = s.1.max(p.stop),
            _ => spans.push((p.start, p.stop)),
        }
    }
    // Kept: base programmes that mostly lie outside them.
    let covered = |p: &Programme| {
        spans.iter().any(|&(a, b)| {
            let overlap = p.stop.min(b) - p.start.max(a);
            overlap > 0 && overlap * 2 >= p.stop - p.start
        })
    };
    let mut out: Vec<Programme> = base.into_iter().filter(|p| !covered(p)).collect();
    out.extend(over);
    out.sort_by_key(|p| p.start);
    out
}

/// Programmes per channel id (as in `/tv/channels`): read from a guide, or
/// sent by an app.
#[derive(Debug, Clone, Deserialize)]
pub struct Upload {
    #[serde(default)]
    pub source: Option<String>,
    pub channels: HashMap<String, Vec<Programme>>,
}

/// What a stored guide holds of each programme: 2 since 0.8.51 (kinds, and
/// pictures from the XMLTV guide). An older one is fetched again soon
/// ([`crate::tv_guide_update::due`]).
pub const GUIDE_FORMAT: u32 = 2;

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Guide {
    /// See [`GUIDE_FORMAT`].
    #[serde(default)]
    pub format: u32,
    /// When it was sent (unix seconds); 0: no guide.
    pub fetched: i64,
    #[serde(default)]
    pub source: Option<String>,
    pub channels: HashMap<i64, Vec<Programme>>,
    /// The channels the guide describes (0.7.17; from a fetched guide),
    /// to pair the player's channels with by hand.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guide_channels: Vec<GuideChannel>,
}

/// A channel of the guide: its id and display names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuideChannel {
    pub id: String,
    #[serde(default)]
    pub names: Vec<String>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Stats {
    pub channels: usize,
    pub programmes: usize,
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn clip(s: Option<String>, max: usize) -> Option<String> {
    let s: String = s?.chars().filter(|c| !c.is_control() || *c == '\n').take(max).collect();
    let s = s.trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Check and trim an upload: known channels only, sane times and lengths,
/// sorted, without overlaps from duplicates.
pub fn clean(up: Upload, known: &[i64], at: i64) -> anyhow::Result<Guide> {
    anyhow::ensure!(up.channels.len() <= MAX_CHANNELS, "too many channels");
    let mut channels = HashMap::new();
    for (id, list) in up.channels {
        let Ok(id) = id.parse::<i64>() else { continue };
        if !known.contains(&id) {
            continue;
        }
        let mut out: Vec<Programme> = list
            .into_iter()
            .filter(|p| p.stop > p.start && p.stop - p.start <= 86400)
            .filter(|p| p.stop > at - KEEP_PAST_S && p.start < at + KEEP_AHEAD_S)
            .filter_map(|p| {
                Some(Programme {
                    title: clip(Some(p.title), 300)?,
                    subtitle: clip(p.subtitle, 300),
                    desc: clip(p.desc, 4000),
                    category: clip(p.category, 100),
                    episode: clip(p.episode, 50),
                    year: p.year.filter(|y| (1880..=2200).contains(y)),
                    image: clip(p.image, 1000)
                        .filter(|u| u.starts_with("https://") && !u.contains(char::is_whitespace)),
                    mediathek: p.mediathek.filter(|m| crate::ard_guide::valid_id(&m.id)),
                    ..p
                })
            })
            .collect();
        out.sort_by_key(|p| p.start);
        // The same programme twice (also moved by a few minutes in one of
        // two sources): only the first.
        out.dedup_by(|b, a| b.start < a.stop && (b.start == a.start || b.title == a.title));
        out.truncate(MAX_PER_CHANNEL);
        if !out.is_empty() {
            channels.insert(id, out);
        }
    }
    Ok(Guide { format: GUIDE_FORMAT, fetched: at, source: clip(up.source, 500), channels, guide_channels: Vec::new() })
}

pub struct GuideStore {
    path: PathBuf,
    guide: Mutex<Arc<Guide>>,
    /// Held from reading the guide to replacing it.
    writing: Mutex<()>,
}

impl GuideStore {
    /// The guide in `dir` (the metadata folder's `tv`); one kept in the
    /// state directory before 0.6.0 moves there.
    pub fn open(dir: &Path, state_dir: &Path) -> Self {
        let path = dir.join("guide.json");
        let legacy = state_dir.join("tv-guide.json");
        if !path.exists() && legacy.exists() {
            let moved =
                std::fs::read(&legacy).map_err(anyhow::Error::from).and_then(|b| crate::metadata::write(&path, &b));
            if moved.is_ok() {
                let _ = std::fs::remove_file(&legacy);
            }
        }
        let guide = std::fs::read(&path)
            .ok()
            .and_then(|b| match serde_json::from_slice::<Guide>(&b) {
                Ok(g) => Some(g),
                Err(e) => {
                    tracing::warn!("{}: {e}; ignored", path.display());
                    None
                }
            })
            .unwrap_or_default();
        GuideStore { path, guide: Mutex::new(Arc::new(guide)), writing: Mutex::default() }
    }

    pub fn get(&self) -> Arc<Guide> {
        self.guide.lock().unwrap().clone()
    }

    /// Replace the guide (and save it).
    pub fn put(&self, g: Guide) -> anyhow::Result<Stats> {
        let _w = self.writing.lock().unwrap();
        self.save(g)
    }

    /// Replace the guide with an update made for the channels `known` (and
    /// save it): what [`GuideStore::add_missing`] added meanwhile for
    /// others of the list as it is now (`listed`) stays. With `past`, what the guide until now knows from before
    /// the new one begins stays too, for [`KEEP_PAST_S`] before that time:
    /// guides begin today (0.8.36).
    pub fn put_update(&self, mut g: Guide, known: &[i64], listed: &[i64], past: Option<i64>) -> anyhow::Result<Stats> {
        let _w = self.writing.lock().unwrap();
        let old = self.get();
        if let Some(at) = past {
            for (id, l) in g.channels.iter_mut() {
                let (Some(old), Some(from)) = (old.channels.get(id), l.first().map(|p| p.start)) else { continue };
                let keep = old.iter().filter(|p| p.stop <= from && p.stop > at - KEEP_PAST_S);
                l.splice(0..0, keep.cloned().collect::<Vec<_>>());
            }
        }
        for (id, l) in old.channels.iter().filter(|(id, _)| !known.contains(id)) {
            g.channels.entry(*id).or_insert_with(|| l.clone());
        }
        g.channels.retain(|id, _| listed.contains(id));
        self.save(g)
    }

    /// Forget the programmes of channels that are not in the list any more.
    pub fn keep_only(&self, listed: &[i64]) -> anyhow::Result<()> {
        let _w = self.writing.lock().unwrap();
        let now = self.get();
        if now.channels.keys().any(|id| !listed.contains(id)) {
            let mut g = Guide::clone(&now);
            g.channels.retain(|id, _| listed.contains(id));
            self.save(g)?;
        }
        Ok(())
    }

    /// Programmes for channels that have none (new ones): how many
    /// channels got some.
    pub fn add_missing(&self, channels: HashMap<i64, Vec<Programme>>) -> anyhow::Result<usize> {
        let _w = self.writing.lock().unwrap();
        let now = self.get();
        let new: Vec<_> = channels.into_iter().filter(|(id, _)| !now.channels.contains_key(id)).collect();
        let n = new.len();
        if n > 0 {
            let mut g = Guide::clone(&now);
            g.channels.extend(new);
            self.save(g)?;
        }
        Ok(n)
    }

    /// The programmes of a fuller guide on top of what the guide has for
    /// these channels (the cable signal's, read later than the rest).
    pub fn put_over(&self, channels: HashMap<i64, Vec<Programme>>, at: i64) -> anyhow::Result<Stats> {
        let _w = self.writing.lock().unwrap();
        let mut g = Guide::clone(&self.get());
        let known: Vec<i64> = channels.keys().copied().collect();
        let mut up = HashMap::new();
        for (id, mut list) in channels {
            let base = g.channels.get(&id).cloned().unwrap_or_default();
            crate::dvb_guide::fill(&base, &mut list);
            up.insert(id.to_string(), overlay(base, list));
        }
        g.channels.extend(clean(Upload { source: None, channels: up }, &known, at)?.channels);
        self.save(g)
    }

    /// With `writing` held. Whoever reads the guide does not wait for the
    /// disk.
    fn save(&self, g: Guide) -> anyhow::Result<Stats> {
        let stats = Stats { channels: g.channels.len(), programmes: g.channels.values().map(Vec::len).sum() };
        crate::metadata::write(&self.path, &serde_json::to_vec(&g)?)?;
        *self.guide.lock().unwrap() = Arc::new(g);
        Ok(stats)
    }

    pub fn clear(&self) -> anyhow::Result<()> {
        let _w = self.writing.lock().unwrap();
        if self.path.exists() {
            std::fs::remove_file(&self.path)?;
        }
        *self.guide.lock().unwrap() = Arc::new(Guide::default());
        Ok(())
    }
}

impl Guide {
    /// The channel's programmes that end after `from` and start before `to`.
    pub fn programmes(&self, channel: i64, from: i64, to: i64) -> Vec<Programme> {
        self.channels
            .get(&channel)
            .map(|l| l.iter().filter(|p| p.stop > from && p.start < to).cloned().collect())
            .unwrap_or_default()
    }

    /// The latest time the guide knows anything about.
    pub fn until(&self) -> i64 {
        self.channels.values().filter_map(|l| l.last()).map(|p| p.stop).max().unwrap_or(0)
    }

    /// The programmes of `channels` that end after `from` with every word of
    /// `query`, up to `max`, ignoring case and accents: by time those with
    /// all words in title, subtitle, episode, category or year, then by time
    /// those that need their description for it ([`Hit::in_text`]). Of too
    /// many, the ones with a word in the title stay before the others.
    pub fn search(&self, channels: &[i64], query: &str, from: i64, max: usize) -> Vec<Hit<'_>> {
        let words: Vec<String> = fold(query).split_whitespace().take(10).map(str::to_string).collect();
        if words.is_empty() {
            return Vec::new();
        }
        // With how well it fits (0: best) and the channel's place.
        let mut found: Vec<(u8, usize, Hit)> = Vec::new();
        for (place, id) in channels.iter().enumerate() {
            for p in self.channels.get(id).into_iter().flatten().filter(|p| p.stop > from) {
                let title = fold(&p.title);
                let mut rest = String::new();
                for s in [&p.subtitle, &p.episode, &p.category].into_iter().flatten() {
                    rest.push('\n');
                    rest.push_str(&fold(s));
                }
                if let Some(y) = p.year {
                    rest.push_str(&format!("\n{y}"));
                }
                let missing: Vec<&String> =
                    words.iter().filter(|w| !title.contains(*w) && !rest.contains(*w)).collect();
                let rank = if missing.is_empty() {
                    u8::from(!words.iter().any(|w| title.contains(w)))
                } else {
                    let Some(desc) = p.desc.as_deref().map(fold) else { continue };
                    if !missing.into_iter().all(|w| desc.contains(w)) {
                        continue;
                    }
                    2
                };
                found.push((rank, place, Hit { channel: *id, programme: p, in_text: rank == 2 }));
            }
        }
        found.sort_by_key(|(rank, place, h)| (*rank, h.programme.start, *place));
        found.truncate(max);
        found.sort_by_key(|(_, place, h)| (h.in_text, h.programme.start, *place));
        found.into_iter().map(|(_, _, h)| h).collect()
    }

    /// What runs at `at` and the following programmes (up to `n` in all).
    pub fn upcoming(&self, channel: i64, at: i64, n: usize) -> Vec<Programme> {
        self.channels
            .get(&channel)
            .map(|l| l.iter().filter(|p| p.stop > at).take(n).cloned().collect())
            .unwrap_or_default()
    }
}

/// What [`Guide::search`] found.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit<'a> {
    pub channel: i64,
    pub programme: &'a Programme,
    /// Only the description has all words.
    pub in_text: bool,
}

/// `s` for a search: lower case, and the letters of Europe's languages
/// without their accents (as `searchFold` in the app).
fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        let plain = match c {
            'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
            'ď' => 'd',
            'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
            'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
            'ĥ' => 'h',
            'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' => 'i',
            'ĵ' => 'j',
            'ķ' => 'k',
            'ĺ' | 'ļ' | 'ľ' => 'l',
            'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
            'ò'..='ö' | 'ō' | 'ŏ' | 'ő' => 'o',
            'ŕ' | 'ŗ' | 'ř' => 'r',
            'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => 's',
            'ţ' | 'ť' | 'ț' => 't',
            'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
            'ŵ' => 'w',
            'ý' | 'ÿ' | 'ŷ' => 'y',
            'ź' | 'ż' | 'ž' => 'z',
            'ß' => {
                out.push_str("ss");
                continue;
            }
            // Combining marks: accents after their letter.
            '\u{300}'..='\u{36f}' => continue,
            c => c,
        };
        out.push(plain);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(start: i64, stop: i64, title: &str) -> Programme {
        Programme { start, stop, title: title.into(), ..Default::default() }
    }

    #[test]
    fn overlays() {
        let xmltv =
            vec![p(0, 100, "x1"), p(100, 200, "x2"), p(200, 300, "x3"), p(5000, 5100, "x4"), p(9000, 9100, "x5")];
        let ard = vec![p(95, 205, "a1"), p(205, 290, "a2"), p(5000, 5100, "a3")];
        let got: Vec<String> = overlay(xmltv, ard).into_iter().map(|p| p.title).collect();
        assert_eq!(got, ["x1", "a1", "a2", "a3", "x5"]);
        assert_eq!(overlay(vec![p(0, 1, "x")], vec![]).len(), 1);
    }

    #[test]
    fn updates_and_new_channels() {
        let dir = tempfile::tempdir().unwrap();
        let st = GuideStore::open(dir.path(), dir.path());
        let g = |ids: &[i64], t: &str| Guide {
            fetched: 5,
            channels: ids.iter().map(|&i| (i, vec![p(0, 100, t)])).collect(),
            ..Default::default()
        };
        st.put(g(&[1, 2], "old")).unwrap();
        // A new channel gets its programmes; one that has some keeps them.
        assert_eq!(st.add_missing(g(&[2, 3], "new").channels).unwrap(), 1);
        assert_eq!(st.add_missing(g(&[2, 3], "newer").channels).unwrap(), 0);
        // An update that began before channel 3 was there: it stays, and
        // channel 2, for which the update has nothing, does not.
        assert_eq!(st.put_update(g(&[1], "update"), &[1, 2], &[1, 2, 3], None).unwrap().channels, 2);
        for st in [&st, &GuideStore::open(dir.path(), dir.path())] {
            let g = st.get();
            let title = |id: i64| g.channels.get(&id).map(|l| l[0].title.clone());
            assert_eq!((title(1).as_deref(), title(2), title(3).as_deref()), (Some("update"), None, Some("new")));
        }
        // Channel 3 is removed: its programmes go, at once and with the
        // next update.
        st.keep_only(&[1, 2]).unwrap();
        assert_eq!(st.get().channels.len(), 1);
        st.add_missing(g(&[3], "new").channels).unwrap();
        assert_eq!(st.put_update(g(&[1], "update"), &[1, 2], &[1, 2], None).unwrap().channels, 1);
    }

    #[test]
    fn the_past_stays() {
        let dir = tempfile::tempdir().unwrap();
        let st = GuideStore::open(dir.path(), dir.path());
        let h = |n: i64| 1_000_000 + n * 3600;
        let g = |l: Vec<Programme>| Guide { fetched: 5, channels: [(1, l)].into(), ..Default::default() };
        st.put(g(vec![p(h(-40), h(-39), "old"), p(h(-20), h(-19), "a"), p(h(-2), h(-1), "b"), p(h(1), h(2), "c")]))
            .unwrap();
        let titles = || st.get().channels[&1].iter().map(|p| p.title.clone()).collect::<Vec<_>>();
        // The new guide's own times win, also over what only began before.
        let new = || g(vec![p(h(-1) - 60, h(1), "b2"), p(h(1), h(2), "c2")]);
        st.put_update(new(), &[1], &[1], Some(h(0))).unwrap();
        assert_eq!(titles(), ["a", "b2", "c2"]);
        st.put_update(new(), &[1], &[1], Some(h(0))).unwrap();
        assert_eq!(titles(), ["a", "b2", "c2"], "an update stores twice");
        st.put_update(new(), &[1], &[1], None).unwrap();
        assert_eq!(titles(), ["b2", "c2"]);
    }

    #[test]
    fn clean_store_query() {
        let at = 1_000_000;
        let up: Upload = serde_json::from_value(serde_json::json!({
            "source": "https://example.org/guide.xml.gz",
            "channels": {
                "1": [
                    {"start": at + 3600, "stop": at + 7200, "title": "Next", "desc": "Later\u{0007}on"},
                    {"start": at - 600, "stop": at + 3600, "title": "  Now  ", "year": 1981, "episode": "S1 E2"},
                    {"start": at - 120_000, "stop": at - 119_000, "title": "Long gone"},
                    {"start": at + 7200, "stop": at + 7000, "title": "Backwards"},
                    {"start": at + 7200, "stop": at + 9000, "title": ""}
                ],
                "2": [{"start": at, "stop": at + 60, "title": "Unknown channel"}],
                "x": []
            }
        }))
        .unwrap();
        let g = clean(up, &[1], at).unwrap();
        assert_eq!(g.channels.len(), 1);
        let l = &g.channels[&1];
        assert_eq!(l.iter().map(|p| p.title.as_str()).collect::<Vec<_>>(), ["Now", "Next"]);
        assert_eq!(l[1].desc.as_deref(), Some("Lateron"));
        assert_eq!((l[0].year, l[0].episode.as_deref()), (Some(1981), Some("S1 E2")));
        assert_eq!(g.upcoming(1, at, 1)[0].title, "Now");
        assert_eq!(g.programmes(1, at + 3600, at + 3700)[0].title, "Next");

        let dir = tempfile::tempdir().unwrap();
        let store = GuideStore::open(dir.path(), dir.path());
        assert_eq!(store.get().fetched, 0);
        assert_eq!(store.put(g).unwrap(), Stats { channels: 1, programmes: 2 });
        let again = GuideStore::open(dir.path(), dir.path());
        assert_eq!(
            again.get().channels[&1][0],
            p(at - 600, at + 3600, "Now").with(|x| {
                x.year = Some(1981);
                x.episode = Some("S1 E2".into());
            })
        );
        again.clear().unwrap();
        assert!(GuideStore::open(dir.path(), dir.path()).get().channels.is_empty());
    }

    #[test]
    fn searches() {
        let g = Guide {
            channels: [
                (1, vec![p(0, 100, "Der alte Hafen"), p(100, 200, "Hafenrundfahrt"), p(200, 300, "Nachrichten")]),
                (2, vec![p(100, 200, "Magazin").with(|x| x.subtitle = Some("Alte Schiffe im Hafen".into()))]),
                (3, vec![p(100, 200, "Hafen")]),
            ]
            .into(),
            ..Default::default()
        };
        let find = |q: &str, from, max| -> Vec<(i64, String)> {
            g.search(&[2, 1], q, from, max).into_iter().map(|h| (h.channel, h.programme.title.clone())).collect()
        };
        let all = [(1, "Der alte Hafen".to_string()), (2, "Magazin".into()), (1, "Hafenrundfahrt".into())];
        assert_eq!(find("hafen", 0, 10), all, "by time, then as in the channel list; not the hidden channel");
        assert_eq!(find("HAFEN alte", 0, 10), all[..2]);
        assert_eq!(find("hafen", 100, 10), all[1..]);
        assert_eq!(find("hafen", 0, 2), [all[0].clone(), all[2].clone()], "titles first");
        assert_eq!((find(" ", 0, 10).len(), g.until()), (0, 300));
    }

    #[test]
    fn searches_descriptions_and_without_accents() {
        let g = Guide {
            channels: [(
                1,
                vec![
                    p(0, 100, "Ein Café in Köln").with(|x| x.desc = Some("Mit Zoë Muster.".into())),
                    p(100, 200, "Zoë und die Straße"),
                    p(200, 300, "Nachrichten"),
                ],
            )]
            .into(),
            ..Default::default()
        };
        let find = |q: &str, max| -> Vec<(i64, bool)> {
            g.search(&[1], q, 0, max).into_iter().map(|h| (h.programme.start, h.in_text)).collect()
        };
        assert_eq!(find("zoe", 10), [(100, false), (0, true)], "by the description: last");
        assert_eq!(find("zoe", 1), [(100, false)]);
        assert_eq!(find("CAFE koln", 10), [(0, false)]);
        assert_eq!(find("köln muster", 10), [(0, true)], "title and description together");
        assert_eq!(find("strasse", 10), [(100, false)]);
        assert_eq!(find("Zoe\u{308} Straße", 10), [(100, false)]);
        assert!(find("köln wetter", 10).is_empty());
    }

    trait With: Sized {
        fn with(mut self, f: impl FnOnce(&mut Self)) -> Self {
            f(&mut self);
            self
        }
    }
    impl With for Programme {}
}
