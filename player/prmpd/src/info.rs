//! Information pages (0.8.40, `[info_pages]`): what they show and where it
//! comes from. The pages are drawn by the crate `prmp-info`; this module
//! keeps their settings and fetches and caches the providers' answers.
//! [`crate::player::info_ctl`] shows them on the TV.
//!
//! - **Settings** ([`Settings`]) are in `state.db` under `info`, the key
//!   for the fuel prices by itself under `info_fuel_key`: it is never
//!   given back, only whether there is one.
//! - **Fetching** happens while a page is on the TV or its picture is asked
//!   for, never otherwise. [`Info::data`] answers at once with what is
//!   known and starts what is due in the background; [`Info::changes`]
//!   tells when something came. Each provider is asked no more often than
//!   it wants, however many pages show the same.
//! - **What the providers learn**: the player's address, places rounded to
//!   about 100 m, leagues and motorways. Weather and warnings: Open-Meteo,
//!   the Deutscher Wetterdienst through Bright Sky; football: OpenLigaDB,
//!   for two leagues the teletext of SWR and WDR; fuel: Tankerkönig; motorways: the Autobahn GmbH.

use crate::clock::now;
use crate::net::Ask;
use crate::net::{Net, NetError, encode};
use crate::state::StateDb;
use crate::words::Lang;
use prmp_info::football::{self, Known, League, Match, Round};
use prmp_info::fuel::{self, Station};
use prmp_info::page::{Data, Fetched, Item, Page, Place, Spot, Trouble};
use prmp_info::teletext::{self, Source};
use prmp_info::traffic::{self, Entry};
use prmp_info::weather::{self, Radar, Warning, Weather};
use prmp_info::{map, text};
use prmp_teletext::web::Site;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::watch;

/// Where the settings are kept in `state.db`.
const SETTINGS: &str = "info";
/// Where Tankerkönig's key is.
const FUEL_KEY: &str = "info_fuel_key";

/// The rain radar reaches this far to each side of the place (km) …
const RADAR: u32 = 300;
/// … and this far when the map shows the whole country: the grid's edges.
const RADAR_WIDE: u32 = 900;
/// Motorways looked at for a page: the nearest.
const ROADS: usize = 24;
/// Requests to the Autobahn GmbH at a time.
const ROADS_AT_ONCE: usize = 4;

/// What the pages show, as set up in the app.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// The pages, in order.
    pub pages: Vec<Page>,
    /// A page closes by itself after this many minutes without a key; 0:
    /// it stays.
    #[serde(default = "ten")]
    pub close_after: u32,
}

fn ten() -> u32 {
    10
}

impl Default for Settings {
    fn default() -> Self {
        Settings { pages: Vec::new(), close_after: ten() }
    }
}

/// An answer, and when to ask again.
struct Answer<T> {
    value: T,
    /// Seconds from now.
    again: i64,
}

/// Something asked for: what is known, and when it is due again.
struct Slot<T> {
    known: Fetched<T>,
    due: i64,
    busy: bool,
    failed: usize,
    used: i64,
}

/// The answers of one kind, by what was asked for.
struct Store<T> {
    /// What it holds, for the log.
    what: &'static str,
    slots: Mutex<HashMap<String, Slot<T>>>,
    /// Older than this many seconds, an answer is not shown any more.
    oldest: i64,
    /// Not asked again sooner than this after a failure.
    patience: i64,
}

impl<T> Store<T> {
    fn new(what: &'static str, oldest: i64, patience: i64) -> Self {
        Store { what, slots: Mutex::default(), oldest, patience }
    }
}

/// How long to wait after the first, second, … failure in a row.
const RETRY: [i64; 5] = [30, 60, 120, 300, 600];
/// More answers than this are not kept once no one asks for them.
const KEPT: usize = 24;

/// What the last answer about a league was about.
#[derive(Clone, Default)]
struct Seen {
    round: Round,
    /// The provider's time of the last change; empty: not asked yet.
    changed: String,
    /// The table was fetched then.
    table: i64,
    /// The page with the goals was fetched then (a league from teletext).
    details: i64,
}

/// The reports for a motorway of one kind, and when they came.
type Roads = HashMap<(String, &'static str), (i64, Arc<Vec<Entry>>)>;

pub struct Info {
    db: Arc<StateDb>,
    net: Net,
    settings: Mutex<Arc<Settings>>,
    key: Mutex<Option<String>>,
    forecasts: Store<Weather>,
    warnings: Store<Vec<Warning>>,
    radars: Store<Radar>,
    leagues: Store<League>,
    stations: Store<Vec<Station>>,
    traffic: Store<Vec<Entry>>,
    seen: Mutex<HashMap<String, Seen>>,
    roads: Mutex<Roads>,
    known: Mutex<Option<(i64, Arc<Vec<Known>>)>>,
    /// The teams of the leagues asked for, by the league's key, and when.
    teams: Mutex<HashMap<String, (i64, Vec<String>)>>,
    changed: watch::Sender<u64>,
}

/// A place found by its name.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Found {
    pub name: String,
    /// The state and country, to tell places of the same name apart.
    pub region: String,
    pub lat: f64,
    pub lon: f64,
}

/// The place in the cache's keys and the addresses.
fn at(p: &Place) -> String {
    format!("{:.3},{:.3}", p.lat, p.lon)
}

impl Info {
    pub fn open(db: Arc<StateDb>, net: Net) -> Info {
        let settings: Settings = db.get(SETTINGS).unwrap_or_default();
        let key: Option<String> = db.get(FUEL_KEY).unwrap_or_default();
        Info {
            db,
            net,
            settings: Mutex::new(Arc::new(settings)),
            key: Mutex::new(key.filter(|k| fuel::is_key(k))),
            forecasts: Store::new("weather", 12 * 3600, 30),
            warnings: Store::new("weather warnings", 3 * 3600, 30),
            radars: Store::new("rain radar", 1800, 60),
            leagues: Store::new("football", 24 * 3600, 30),
            // The provider asks for five minutes between requests.
            stations: Store::new("fuel prices", 3 * 3600, 300),
            traffic: Store::new("motorways", 3 * 3600, 60),
            seen: Mutex::default(),
            roads: Mutex::default(),
            known: Mutex::default(),
            teams: Mutex::default(),
            changed: watch::Sender::new(0),
        }
    }

    pub fn settings(&self) -> Arc<Settings> {
        self.settings.lock().unwrap().clone()
    }

    /// Keep new settings, and a new key for the fuel prices if one is given
    /// (an empty one removes it): both, or with an error (what is wrong
    /// with them) neither.
    pub fn set(&self, mut s: Settings, key: Option<&str>) -> Result<(), String> {
        s.pages = prmp_info::page::checked(s.pages)?;
        s.close_after = s.close_after.min(24 * 60);
        if let Some(k) = key {
            self.set_fuel_key(k)?;
        }
        self.db.put(SETTINGS, &s).map_err(|e| e.to_string())?;
        *self.settings.lock().unwrap() = Arc::new(s);
        self.tell();
        Ok(())
    }

    /// Whether there is a key for the fuel prices.
    pub fn has_fuel_key(&self) -> bool {
        self.key.lock().unwrap().is_some()
    }

    /// Keep the key for the fuel prices; an empty one removes it.
    fn set_fuel_key(&self, key: &str) -> Result<(), String> {
        let key = key.trim();
        if !key.is_empty() && !fuel::is_key(key) {
            return Err("a key from Tankerkönig has 36 characters: 00000000-0000-0000-0000-000000000000".into());
        }
        let key = (!key.is_empty()).then(|| key.to_lowercase());
        self.db.put(FUEL_KEY, &key).map_err(|e| e.to_string())?;
        *self.key.lock().unwrap() = key;
        // Prices are asked for anew: the old answer was about the old key.
        self.stations.slots.lock().unwrap().clear();
        self.tell();
        Ok(())
    }

    /// Changes when the settings do, or an answer came.
    pub fn changes(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    fn tell(&self) {
        self.changed.send_modify(|n| *n += 1);
    }

    /// What is known for a page, in the order of its items; what is due is
    /// asked for in the background. `spot` (on this page) says which part
    /// is looked at.
    pub fn data(self: &Arc<Self>, page: &Page, spot: &Spot) -> Vec<Data> {
        let look = |i: usize| (spot.open == Some(i)).then_some((spot.view, spot.step));
        page.items.iter().enumerate().map(|(i, item)| self.item(item, look(i))).collect()
    }

    /// [`Info::data`], waiting up to `limit` for what is not known yet.
    pub async fn data_soon(self: &Arc<Self>, page: &Page, spot: &Spot, limit: Duration) -> Vec<Data> {
        let mut changes = self.changes();
        let end = tokio::time::Instant::now() + limit;
        loop {
            changes.borrow_and_update();
            let data = self.data(page, spot);
            if data.iter().all(complete) {
                return data;
            }
            if !matches!(tokio::time::timeout_at(end, changes.changed()).await, Ok(Ok(()))) {
                return data;
            }
        }
    }

    fn item(self: &Arc<Self>, item: &Item, look: Option<(usize, usize)>) -> Data {
        match item {
            Item::Weather { place, days, hours, radar, warnings } => {
                let p = place.clone();
                // The hours reach into the days after today.
                let days = (*days).max(hours.div_ceil(24) + 1);
                let german = map::covers(place.lat, place.lon);
                let weather = self.want(
                    |i| &i.forecasts,
                    format!("{} {days}", at(&p)),
                    move |i, _| {
                        let value = i.json(&weather::forecast_url(p.lat, p.lon, days));
                        let value = value.and_then(|v| Ok(weather::parse_forecast(&v)?)).or_else(|e| {
                            // Open-Meteo counts its answers per address,
                            // which others may share; in Germany there is
                            // the weather service's own forecast.
                            let v =
                                if german { i.json(&weather::dwd_url(p.lat, p.lon, days, now())).ok() } else { None };
                            v.and_then(|v| weather::parse_dwd(&v, p.lat, p.lon, now()).ok()).ok_or(e)
                        })?;
                        Ok(Answer { value, again: 900 })
                    },
                );
                let radar = (*radar && german).then(|| {
                    let near = self.radar(place, RADAR);
                    // The map of the whole country is the radar's second
                    // step.
                    match look {
                        Some((2, 1)) => Some(self.radar(place, RADAR_WIDE)).filter(|w| w.value.is_some()),
                        _ => None,
                    }
                    .unwrap_or(near)
                });
                let warnings = if *warnings && german { self.warnings(place) } else { Fetched::new(vec![], now()) };
                Data::Weather { weather, radar, warnings }
            }
            Item::Football { leagues, .. } => Data::Football(
                leagues
                    .iter()
                    .map(|l| {
                        let key = l.key.clone();
                        self.want(|i| &i.leagues, key.clone(), move |i, old| i.football(&key, old))
                    })
                    .collect(),
            ),
            Item::Fuel { place, km, .. } => {
                let Some(key) = self.key.lock().unwrap().clone() else {
                    return Data::Fuel(Fetched { value: None, at: 0, trouble: Some(Trouble::NoKey) });
                };
                let (p, km) = (place.clone(), *km);
                Data::Fuel(self.want(
                    |i| &i.stations,
                    format!("{} {km}", at(&p)),
                    move |i, _| {
                        let v = i.json(&fuel::stations_url(p.lat, p.lon, km, &key))?;
                        Ok(Answer { value: fuel::parse_stations(&v)?, again: 300 })
                    },
                ))
            }
            Item::Traffic { place, km, works, reports } => {
                let (p, km, works, reports) = (place.clone(), *km, *works, *reports);
                let key = format!("{} {km} {works} {reports}", at(&p));
                Data::Traffic(self.want(|i| &i.traffic, key, move |i, _| i.motorways(&p, km, works, reports)))
            }
        }
    }

    fn radar(self: &Arc<Self>, place: &Place, km: u32) -> Fetched<Radar> {
        let p = place.clone();
        self.want(
            |i| &i.radars,
            format!("{} {km}", at(&p)),
            move |i, _| {
                let v = i.json(&weather::radar_url(p.lat, p.lon, km, now()))?;
                Ok(Answer { value: weather::parse_radar(&v)?, again: 300 })
            },
        )
    }

    fn warnings(self: &Arc<Self>, place: &Place) -> Fetched<Vec<Warning>> {
        let p = place.clone();
        self.want(
            |i| &i.warnings,
            at(&p),
            move |i, _| match i.net.get_json(&weather::warnings_url(p.lat, p.lon)) {
                Ok(v) => Ok(Answer { value: weather::parse_warnings(&v), again: 600 }),
                // A place the service has no warnings for.
                Err(NetError::NotFound) => Ok(Answer { value: vec![], again: 3600 }),
                Err(e) => Err(trouble(&e)),
            },
        )
    }

    /// What is known of `key`; asked for anew if it is due.
    fn want<T: Send + Sync + 'static>(
        self: &Arc<Self>,
        store: fn(&Info) -> &Store<T>,
        key: String,
        ask: impl FnOnce(&Info, Option<Arc<T>>) -> Result<Answer<T>, Trouble> + Send + 'static,
    ) -> Fetched<T> {
        let s = store(self);
        let t = now();
        let mut slots = s.slots.lock().unwrap();
        if slots.len() > KEPT {
            slots.retain(|_, e| e.busy || e.used > t - 600);
        }
        let e = slots.entry(key.clone()).or_insert_with(|| Slot {
            known: Fetched::default(),
            due: 0,
            busy: false,
            failed: 0,
            used: t,
        });
        e.used = t;
        if e.known.value.is_some() && e.known.at < t - s.oldest {
            e.known = Fetched::default();
        }
        // (A clock set back would keep it from being due.)
        if !e.busy && (t >= e.due || e.due > t + 86_400) {
            e.busy = true;
            let (i, old) = (self.clone(), e.known.value.clone());
            tokio::task::spawn_blocking(move || {
                // An answer that brings its reader down counts as none: the
                // item must not stay asked for (0.8.57).
                let r = std::panic::catch_unwind(AssertUnwindSafe(|| ask(&i, old)))
                    .unwrap_or_else(|_| Err(Trouble::Says("the answer could not be read".into())));
                let s = store(&i);
                let t = now();
                if let Some(e) = s.slots.lock().unwrap().get_mut(&key) {
                    e.busy = false;
                    match r {
                        Ok(a) => {
                            e.known = Fetched::new(a.value, t);
                            (e.failed, e.due) = (0, t + a.again.max(10));
                        }
                        Err(why) => {
                            if e.failed == 0 {
                                let why = match &why {
                                    Trouble::Says(t) => t.as_str(),
                                    Trouble::NoKey => "no key",
                                    Trouble::Unreachable => "no answer from the provider",
                                };
                                tracing::info!("information page, {}: {why}", s.what);
                            }
                            e.due = t + RETRY[e.failed.min(RETRY.len() - 1)].max(s.patience);
                            e.failed += 1;
                            e.known.trouble = Some(why);
                        }
                    }
                }
                i.tell();
            });
        }
        e.known.clone()
    }

    fn json(&self, url: &str) -> Result<Value, Trouble> {
        self.net.get_json(url).map_err(|e| trouble(&e))
    }

    /// A league: its matchday, and the table if it has one. While nothing
    /// changed (the provider tells when), only that is asked.
    fn football(&self, key: &str, old: Option<Arc<League>>) -> Result<Answer<League>, Trouble> {
        if let Some(s) = teletext::source(key) {
            return self.league_in_teletext(s, old);
        }
        let t = now();
        let mut seen = self.seen.lock().unwrap().get(key).cloned().unwrap_or_default();
        // The matchday moves on by itself, so a whole answer now and then.
        let fresh = t - seen.table < 1800;
        let mut changed = String::new();
        if let Some(old) = old.as_ref().filter(|_| seen.round.season > 0 && fresh) {
            let c = self.json(&football::changed_url(key, seen.round.season, seen.round.number))?;
            changed = c.as_str().unwrap_or("").to_owned();
            if !changed.is_empty() && changed == seen.changed {
                return Ok(Answer { again: next_look(old, t), value: (**old).clone() });
            }
        }
        let v = self.net.get_json(&football::current_url(key));
        let v = match v {
            Ok(v) => v,
            Err(NetError::NotFound) => Value::Null,
            Err(e) => return Err(trouble(&e)),
        };
        let mut league = League { matches: football::parse_matches(&v), ..Default::default() };
        if let Some(round) = football::parse_round(&v) {
            (league.round, league.season) = (round.name.clone(), round.season);
            if round.counted() {
                match self.json(&football::table_url(key, round.season)) {
                    Ok(v) => league.table = football::parse_table(&v),
                    // The matches are what matters.
                    Err(_) => league.table = old.map(|o| o.table.clone()).unwrap_or_default(),
                }
            }
            seen = Seen { round, changed, table: if fresh { seen.table } else { t }, ..seen };
        }
        self.seen.lock().unwrap().insert(key.to_owned(), seen);
        Ok(Answer { again: next_look(&league, t), value: league })
    }

    /// A league from teletext. The page with the matches is asked for each
    /// time, the table after a change and now and then, the goals (several
    /// pages) after a change, but not often.
    fn league_in_teletext(&self, s: &Source, old: Option<Arc<League>>) -> Result<Answer<League>, Trouble> {
        let t = now();
        let mut seen = self.seen.lock().unwrap().get(s.key).cloned().unwrap_or_default();
        let (lines, _) = self.text_page(s, s.matches, 1)?;
        let (matches, round) = teletext::parse_matches(&lines, t);
        let scores = |l: &[Match]| l.iter().map(|m| (m.kickoff / 86_400, m.score)).collect::<Vec<_>>();
        let changed = old.as_ref().is_none_or(|o| scores(&o.matches) != scores(&matches));
        let mut table = old.as_ref().map(|o| o.table.clone()).unwrap_or_default();
        if changed || table.is_empty() || t - seen.table >= 1800 {
            // The matches are what matters: without the table they stay.
            if let Ok((lines, _)) = self.text_page(s, s.table, 1) {
                table = teletext::parse_table(&lines);
                seen.table = t;
            }
        }
        let mut league = teletext::league(matches, round, table, t);
        if let Some(old) = &old {
            teletext::complete(&mut league.matches, &old.matches, t);
        }
        let played = |m: &Match| m.score.is_some_and(|s| m.untimed || (s != (0, 0) && m.goals.is_empty()));
        if let Some(page) = s.details
            && league.matches.iter().any(played)
            && (t - seen.details >= if changed { 240 } else { 1800 })
        {
            seen.details = t;
            let mut details = Vec::new();
            let mut n = 1;
            let mut last = 1;
            while n <= last {
                let Ok((lines, of)) = self.text_page(s, page, n) else { break };
                details.extend(teletext::parse_matches(&lines, t).0);
                last = of.min(12);
                n += 1;
            }
            // With the same names as the matches have by now.
            let details = teletext::league(details, String::new(), league.table.clone(), t).matches;
            teletext::complete(&mut league.matches, &details, t);
        }
        self.seen.lock().unwrap().insert(s.key.to_owned(), seen);
        // The pages are made for people: once a minute is enough.
        Ok(Answer { again: next_look(&league, t).max(60), value: league })
    }

    /// The lines of a teletext page and how many subpages there are.
    fn text_page(&self, s: &Source, page: u16, sub: u16) -> Result<(Vec<String>, u16), Trouble> {
        let site = Site::for_channel(s.channel).ok_or(Trouble::Unreachable)?;
        // Without following a redirect: where a page is missing, sites lead
        // to another one.
        let ask = Ask { max: 512 * 1024, follow: false, ..Ask::default() };
        let html = self.net.ask(&site.url(page, sub), &ask).map_err(|e| trouble(&e))?;
        if html.status != 200 {
            return Err(Trouble::Unreachable);
        }
        let p = site.parse(&String::from_utf8_lossy(&html.body), page).ok_or(Trouble::Unreachable)?;
        Ok((p.rows.iter().map(|r| r.iter().map(|c| c.ch).collect()).collect(), p.subpages))
    }

    /// Closures and so on around a place. The answers are kept for each
    /// motorway: two pages may show the same ones.
    fn motorways(&self, place: &Place, km: f32, works: bool, reports: bool) -> Result<Answer<Vec<Entry>>, Trouble> {
        let t = now();
        let roads: Vec<String> = map::motorways_near(place.lat, place.lon, km)
            .into_iter()
            .map(|r| r.0)
            .filter(|r| traffic::is_road(r))
            .take(ROADS)
            .collect();
        let kinds: Vec<(&'static str, i64)> =
            [("closure", 280, true), ("warning", 280, reports), ("roadworks", 1700, works)]
                .into_iter()
                .filter(|k| k.2)
                .map(|k| (k.0, k.1))
                .collect();
        let all: Vec<(String, &'static str, i64)> =
            roads.iter().flat_map(|r| kinds.iter().map(|k| (r.clone(), k.0, k.1))).collect();
        let due: Vec<&(String, &'static str, i64)> = {
            let known = self.roads.lock().unwrap();
            all.iter().filter(|(r, k, max)| known.get(&(r.clone(), *k)).is_none_or(|a| t - a.0 > *max)).collect()
        };
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..ROADS_AT_ONCE.min(due.len()) {
                s.spawn(|| {
                    while let Some((road, kind, _)) = due.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        let entries = match self.net.get_json(&traffic::service_url(road, kind)) {
                            Ok(v) => traffic::parse_service(&v, road, kind, text::german),
                            Err(NetError::NotFound) => vec![],
                            Err(e) => {
                                tracing::debug!("information page: {road}, {kind}: {e}");
                                continue;
                            }
                        };
                        let entries = (now(), Arc::new(entries));
                        self.roads.lock().unwrap().insert((road.clone(), kind), entries);
                    }
                });
            }
        });
        let mut found = Vec::new();
        let mut missing = 0;
        {
            let mut known = self.roads.lock().unwrap();
            known.retain(|_, a| t - a.0 < 3 * 3600);
            for (r, k, _) in &all {
                match known.get(&(r.clone(), *k)) {
                    Some(a) => found.extend(a.1.iter().cloned()),
                    None => missing += 1,
                }
            }
        }
        let value = traffic::relevant(&found, place.lat, place.lon, km, now());
        // "All clear" must not mean that no one answered.
        if missing > 0 && (value.is_empty() || missing == all.len()) {
            return Err(Trouble::Unreachable);
        }
        if missing > 0 {
            tracing::info!("information page: {missing} of {} reports on motorways did not come", all.len());
        }
        Ok(Answer { value, again: if missing > 0 { 60 } else { 300 } })
    }

    /// Places by name or postal code. Blocks.
    pub fn places(&self, q: &str, lang: Lang) -> Result<Vec<Found>, NetError> {
        let q = q.trim();
        if q.chars().count() < 2 {
            return Ok(vec![]);
        }
        let lang = if lang == Lang::De { "de" } else { "en" };
        let site = "https://geocoding-api.open-meteo.com/v1/search";
        let v = self.net.get_json(&format!("{site}?name={}&count=20&language={lang}&format=json", encode(q)))?;
        Ok(parse_places(&v))
    }

    /// The football leagues there are, with their latest season. Kept for a
    /// day. Blocks.
    pub fn known_leagues(&self) -> Result<Arc<Vec<Known>>, NetError> {
        let t = now();
        if let Some((_, l)) = self.known.lock().unwrap().as_ref().filter(|(at, _)| t - at < 86_400) {
            return Ok(l.clone());
        }
        let v = self.net.get_json(&football::leagues_url())?;
        // Seasons begin in July or August; last season's leagues may not
        // have been created anew yet.
        let year = text::stamp(t, 0).year as u32;
        let mut l = football::parse_leagues(&v, year - 1);
        l.extend(teletext::leagues(t));
        football::sort(&mut l);
        let l = Arc::new(l);
        *self.known.lock().unwrap() = Some((t, l.clone()));
        Ok(l)
    }

    /// The names of a league's teams, `None` for a league there is not.
    /// Kept for an hour: a season's first days may still add some. Blocks.
    pub fn teams(&self, key: &str) -> Result<Option<Vec<String>>, NetError> {
        let t = now();
        if let Some((_, l)) = self.teams.lock().unwrap().get(key).filter(|(at, _)| t - at < 3600) {
            return Ok(Some(l.clone()));
        }
        if !self.net.enabled() {
            return Err(NetError::Disabled);
        }
        let teams = if let Some(s) = teletext::source(key) {
            let page = |page| self.text_page(s, page, 1).map(|(lines, _)| lines);
            let mut l: Vec<String> = page(s.table)
                .map(|l| teletext::parse_table(&l))
                .unwrap_or_default()
                .into_iter()
                .map(|r| r.team.name)
                .collect();
            if l.is_empty() {
                // Before the season's first table: whoever plays next.
                let lines = page(s.matches).map_err(|_| NetError::Failed("teletext did not answer".into()))?;
                l = teletext::parse_matches(&lines, t).0.into_iter().flat_map(|m| [m.home.name, m.away.name]).collect();
            }
            l.sort_by_key(|n| n.to_lowercase());
            l.dedup();
            l
        } else {
            let Some(season) = self.known_leagues()?.iter().find(|k| k.key == key).map(|k| k.season) else {
                return Ok(None);
            };
            football::parse_teams(&self.net.get_json(&football::teams_url(key, season))?)
        };
        if !teams.is_empty() {
            self.teams.lock().unwrap().insert(key.to_owned(), (t, teams.clone()));
        }
        Ok(Some(teams))
    }
}

/// Whether there is something to show for an item, or a reason why not.
fn complete(d: &Data) -> bool {
    fn done<T>(f: &Fetched<T>) -> bool {
        f.value.is_some() || f.trouble.is_some()
    }
    match d {
        Data::Weather { weather, radar, warnings } => {
            done(weather) && radar.as_ref().is_none_or(done) && done(warnings)
        }
        Data::Football(l) => l.iter().all(done),
        Data::Fuel(f) => done(f),
        Data::Traffic(f) => done(f),
    }
}

fn trouble(e: &NetError) -> Trouble {
    tracing::debug!("information page: {e}");
    Trouble::Unreachable
}

/// Seconds until a league is worth another look: half a minute while
/// matches are played, else until shortly before the next one, half an hour
/// at most.
fn next_look(l: &League, now: i64) -> i64 {
    const SOON: i64 = 600;
    if l.live(now, SOON) {
        return 30;
    }
    let next = l.matches.iter().map(|m| m.kickoff).filter(|k| *k > now).min();
    next.map_or(1800, |k| (k - SOON - now).clamp(60, 1800))
}

/// Read Open-Meteo's list of places.
fn parse_places(v: &Value) -> Vec<Found> {
    v["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let t = |k: &str| r[k].as_str().map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned);
            let name = t("name")?;
            let mut region: Vec<String> = Vec::new();
            for k in ["admin3", "admin1", "country"] {
                if let Some(p) = t(k)
                    && p != name
                    && !region.contains(&p)
                {
                    region.push(p);
                }
            }
            Some(Found { name, region: region.join(", "), lat: r["latitude"].as_f64()?, lon: r["longitude"].as_f64()? })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::DownloadsConfig;
    use serde_json::json;

    fn info(dir: &std::path::Path) -> Arc<Info> {
        let db = Arc::new(StateDb::open(&dir.join("state.db")).unwrap());
        // No requests: every one fails at once.
        let net = Net::new(&DownloadsConfig { enabled: false, ..Default::default() });
        Arc::new(Info::open(db, net))
    }

    fn place() -> Place {
        Place { name: "Beispielstadt".into(), lat: 50.0, lon: 10.0 }
    }

    #[test]
    fn settings_and_key_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let i = info(dir.path());
        assert_eq!(*i.settings(), Settings::default());
        let page = Page {
            name: "Morgens".into(),
            items: vec![Item::Weather { place: place(), days: 7, hours: 48, radar: true, warnings: true }],
        };
        let seen = i.changes();
        i.set(Settings { pages: vec![page.clone()], close_after: 5 }, None).unwrap();
        assert!(seen.has_changed().unwrap());
        // One of the two is wrong: neither is kept.
        let key = "00000000-0000-0000-0000-000000000001";
        assert!(i.set(Settings { pages: vec![page.clone(); 5], close_after: 6 }, Some(key)).is_err());
        assert!(i.set(Settings { pages: vec![], close_after: 6 }, Some("secret")).is_err());
        assert_eq!((i.settings().pages.len(), i.settings().close_after, i.has_fuel_key()), (1, 5, false));
        assert!(i.set_fuel_key("secret").is_err() && !i.has_fuel_key());
        i.set_fuel_key(" 0000ABCD-0000-0000-0000-000000000002 ").unwrap();
        drop(i);
        let i = info(dir.path());
        assert_eq!((i.settings().pages.clone(), i.settings().close_after), (vec![page], 5));
        assert!(i.has_fuel_key());
        i.set_fuel_key("").unwrap();
        assert!(!i.has_fuel_key());
    }

    #[tokio::test]
    async fn trouble_is_told_and_retried_later() {
        let dir = tempfile::tempdir().unwrap();
        let i = info(dir.path());
        let page = Page {
            name: String::new(),
            items: vec![
                Item::Weather { place: place(), days: 7, hours: 48, radar: false, warnings: false },
                Item::Fuel { place: place(), km: 5.0, fuel: Default::default() },
                Item::Traffic { place: place(), km: 30.0, works: true, reports: true },
            ],
        };
        let d = i.data(&page, &Spot::default());
        assert!(!complete(&d[0]), "nothing is known yet");
        assert_eq!(d[1], Data::Fuel(Fetched { value: None, at: 0, trouble: Some(Trouble::NoKey) }));
        let d = i.data_soon(&page, &Spot::default(), Duration::from_secs(20)).await;
        assert!(d.iter().all(complete));
        let Data::Weather { weather, radar, .. } = &d[0] else { panic!() };
        assert_eq!((weather.trouble.as_ref(), radar), (Some(&Trouble::Unreachable), &None));
        assert_eq!(d[2], Data::Traffic(Fetched { value: None, at: 0, trouble: Some(Trouble::Unreachable) }));
        let due = i.forecasts.slots.lock().unwrap().values().next().unwrap().due;
        assert!((now() + 20..now() + 40).contains(&due));
        // Without a request, no change.
        let seen = i.changes();
        i.data(&page, &Spot::default());
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!seen.has_changed().unwrap());
    }

    #[tokio::test]
    async fn answers_are_shared_and_grow_old() {
        let dir = tempfile::tempdir().unwrap();
        let i = info(dir.path());
        let want = |v: u8| {
            i.want(
                |i| &i.traffic,
                "k".into(),
                move |_, old| {
                    assert_eq!(old.is_some(), v > 1);
                    Ok(Answer { value: vec![], again: 300 })
                },
            )
        };
        let mut c = i.changes();
        assert_eq!(want(1), Fetched::default());
        c.changed().await.unwrap();
        // Known now, and not asked for again.
        assert!(want(1).value.is_some());
        let slot = |f: &dyn Fn(&mut Slot<Vec<Entry>>)| f(i.traffic.slots.lock().unwrap().get_mut("k").unwrap());
        slot(&|s| (s.known.at, s.due) = (now() - 1000, now() - 1));
        c.borrow_and_update();
        assert_eq!(want(2).at, now() - 1000, "shown until the new one is there");
        c.changed().await.unwrap();
        assert!(want(2).at >= now() - 1);
        // Hours later, it is not shown any more.
        slot(&|s| s.known.at = now() - 4 * 3600);
        assert_eq!(want(3).value, None);
    }

    #[test]
    fn the_leagues_in_teletext_have_a_site() {
        for s in teletext::SOURCES {
            assert_eq!(Site::for_channel(s.channel).map(Site::name), Some(s.service));
        }
    }

    #[test]
    fn leagues_are_watched_closely_while_matches_are_played() {
        let l = |kickoff: i64, finished: bool| League {
            matches: vec![Match { kickoff, finished, ..Default::default() }],
            ..Default::default()
        };
        assert_eq!(next_look(&l(1000, false), 2000), 30);
        assert_eq!(next_look(&l(1000, true), 2000), 1800);
        assert_eq!(next_look(&l(2500, false), 2000), 30);
        assert_eq!(next_look(&l(3600, false), 2000), 1000);
        assert_eq!(next_look(&l(2650, false), 2000), 60);
        assert_eq!(next_look(&League::default(), 2000), 1800);
    }

    #[test]
    fn places_are_told_apart() {
        let v = json!({"results": [
            {"name": "Neustadt", "latitude": 49.35, "longitude": 8.13, "admin1": "Rheinland-Pfalz", "country": "Deutschland"},
            {"name": "Neustadt", "latitude": 50.85, "longitude": 9.11, "admin1": "Hessen", "admin3": "Kreis Beispiel", "country": "Deutschland"},
            {"name": "Ohne Ort"}
        ]});
        let p = parse_places(&v);
        assert_eq!(p.len(), 2);
        assert_eq!(p[1].region, "Kreis Beispiel, Hessen, Deutschland");
        assert_eq!(parse_places(&json!({"generationtime_ms": 0.5})), vec![]);
    }
}
