//! The pages as they are set up, what is known for them, and moving
//! through them with the arrow keys.

use crate::Lang;
use crate::football::League;
use crate::fuel::{Fuel, Station};
use crate::traffic::Entry;
use crate::weather::{Radar, Warning, Weather};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Pages at most: as many as there are buttons for them.
pub const MAX_PAGES: usize = 4;
/// Items on a page at most: more could not be read from a sofa.
pub const MAX_ITEMS: usize = 4;
/// Favourite teams of an item at most.
pub const MAX_TEAMS: usize = 20;

/// A place chosen in the app.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    /// Its name.
    pub name: String,
    /// Latitude, degrees.
    pub lat: f64,
    /// Longitude, degrees.
    pub lon: f64,
}

/// A football league of a page.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeagueRef {
    /// The provider's short name, "bl1".
    pub key: String,
    /// What to call it.
    pub name: String,
}

/// Something shown on a page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Item {
    /// The weather at a place.
    Weather {
        /// Where.
        place: Place,
        /// Days of the forecast.
        #[serde(default = "seven")]
        days: u8,
        /// Hours of the first graph.
        #[serde(default = "two_days")]
        hours: u8,
        /// With rain radar, where there is one.
        #[serde(default = "yes")]
        radar: bool,
        /// With the weather service's warnings.
        #[serde(default = "yes")]
        warnings: bool,
    },
    /// Football leagues.
    Football {
        /// Which.
        leagues: Vec<LeagueRef>,
        /// With the table.
        #[serde(default = "yes")]
        table: bool,
        /// Favourite teams by name: their matches come first.
        #[serde(default)]
        teams: Vec<String>,
        /// The favourite teams stand out in the table.
        #[serde(default = "yes")]
        highlight: bool,
    },
    /// Fuel prices around a place.
    Fuel {
        /// Where.
        place: Place,
        /// How far around, km.
        km: f32,
        /// Which.
        #[serde(default)]
        fuel: Fuel,
    },
    /// Closures and roadworks on motorways around a place.
    Traffic {
        /// Where.
        place: Place,
        /// How far around, km.
        km: f32,
        /// With roadworks (closures always).
        #[serde(default = "yes")]
        works: bool,
        /// With traffic jams and other reports.
        #[serde(default = "yes")]
        reports: bool,
    },
}

fn yes() -> bool {
    true
}
fn seven() -> u8 {
    7
}
fn two_days() -> u8 {
    48
}

/// A page.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    /// Its name.
    pub name: String,
    /// What it shows, in order.
    pub items: Vec<Item>,
}

/// Why something is not shown.
#[derive(Debug, Clone, PartialEq)]
pub enum Trouble {
    /// The provider cannot be reached.
    Unreachable,
    /// No key has been entered.
    NoKey,
    /// The provider's own words.
    Says(String),
}

impl From<crate::weather::Unreadable> for Trouble {
    fn from(e: crate::weather::Unreadable) -> Self {
        Trouble::Says(e.0)
    }
}

/// Something fetched from a provider.
#[derive(Debug, PartialEq)]
pub struct Fetched<T> {
    /// The latest answer.
    pub value: Option<Arc<T>>,
    /// When it came.
    pub at: i64,
    /// Why there is none, or no newer one.
    pub trouble: Option<Trouble>,
}

impl<T> Clone for Fetched<T> {
    fn clone(&self) -> Self {
        Fetched { value: self.value.clone(), at: self.at, trouble: self.trouble.clone() }
    }
}

impl<T> Default for Fetched<T> {
    fn default() -> Self {
        Fetched { value: None, at: 0, trouble: None }
    }
}

impl<T> Fetched<T> {
    /// An answer that came at `at`.
    pub fn new(value: T, at: i64) -> Self {
        Fetched { value: Some(Arc::new(value)), at, trouble: None }
    }
}

/// What is known for an [`Item`], in the same order as the page's items.
#[derive(Debug, Clone, PartialEq)]
pub enum Data {
    /// For [`Item::Weather`].
    Weather {
        /// The forecast.
        weather: Fetched<Weather>,
        /// The radar; `None` where there is none, or it is not wanted.
        radar: Option<Fetched<Radar>>,
        /// Warnings.
        warnings: Fetched<Vec<Warning>>,
    },
    /// For [`Item::Football`]: one per league.
    Football(Vec<Fetched<League>>),
    /// For [`Item::Fuel`].
    Fuel(Fetched<Vec<Station>>),
    /// For [`Item::Traffic`]: already reduced to what is relevant.
    Traffic(Fetched<Vec<Entry>>),
}

/// The keys that move through the pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// Up.
    Up,
    /// Down.
    Down,
    /// Left.
    Left,
    /// Right.
    Right,
    /// OK.
    Ok,
    /// Back.
    Back,
    /// The next page.
    Next,
    /// The page before.
    Previous,
}

/// Where someone is on the pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Spot {
    /// The page.
    pub page: usize,
    /// The item selected on it; `None` until an arrow key is pressed.
    pub focus: Option<usize>,
    /// The item filling the screen.
    pub open: Option<usize>,
    /// Which view of that item.
    pub view: usize,
    /// How far its list is scrolled, or the map zoomed.
    pub step: usize,
}

/// What a key did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moved {
    /// Something else is shown now.
    Yes,
    /// Nothing.
    No,
    /// The pages are to be closed.
    Close,
}

/// The names of an item's views: what the left and right keys go through
/// while it fills the screen.
pub fn views(item: &Item, data: &Data, lang: Lang) -> Vec<String> {
    let t = |en: &str, de: &str| lang.pick(en, de).to_owned();
    match (item, data) {
        (Item::Weather { .. }, Data::Weather { radar, warnings, .. }) => {
            let mut v = vec![t("Overview", "Überblick"), t("The next days", "Die nächsten Tage")];
            if radar.is_some() {
                v.push(t("Rain radar", "Regenradar"));
            }
            if warnings.value.as_ref().is_some_and(|w| !w.is_empty()) {
                v.push(t("Warnings", "Warnungen"));
            }
            v
        }
        (Item::Football { leagues, .. }, _) => leagues.iter().map(|l| l.name.clone()).collect(),
        (Item::Fuel { .. }, _) => [Fuel::E5, Fuel::E10, Fuel::Diesel].iter().map(|f| f.name().to_owned()).collect(),
        (Item::Traffic { works, reports, .. }, _) => {
            let mut v = vec![t("All", "Alles"), t("Closures", "Sperrungen")];
            if *works {
                v.push(t("Roadworks", "Baustellen"));
            }
            if *reports {
                v.push(t("Reports", "Meldungen"));
            }
            v
        }
        _ => vec![String::new()],
    }
}

/// The view an item opens with.
pub fn first_view(item: &Item) -> usize {
    match item {
        Item::Fuel { fuel, .. } => *fuel as usize,
        _ => 0,
    }
}

/// How often the Down key does something in a view: the parts of a list,
/// the steps of a map's zoom.
pub fn steps(item: &Item, data: &Data, view: usize) -> usize {
    match (item, data) {
        (Item::Weather { .. }, Data::Weather { warnings, radar, .. }) => match view {
            0 | 1 => 1,
            2 if radar.is_some() => crate::view::weather::ZOOMS.len(),
            _ => warnings.value.as_ref().map_or(1, |w| w.len().div_ceil(crate::view::weather::WARNINGS).max(1)),
        },
        (Item::Fuel { .. }, Data::Fuel(s)) => {
            let n = s
                .value
                .as_ref()
                .map_or(0, |s| s.iter().filter(|s| s.prices.get(view).is_some_and(|p| p.is_some())).count());
            n.div_ceil(crate::view::fuel::ROWS).max(1)
        }
        (Item::Traffic { .. }, Data::Traffic(e)) => {
            let n = e.value.as_ref().map_or(0, |e| crate::view::traffic::chosen(e, item, view).len());
            n.div_ceil(crate::view::traffic::ROWS).max(1)
        }
        _ => 1,
    }
}

impl Spot {
    /// The first spot of a page: its only item in full, if it has one.
    pub fn page(page: usize, pages: &[Page]) -> Spot {
        let mut s = Spot { page: page.min(pages.len().saturating_sub(1)), ..Spot::default() };
        if let Some([only]) = pages.get(s.page).map(|p| &p.items[..]) {
            s.open = Some(0);
            s.view = first_view(only);
        }
        s
    }

    /// Stay within the pages and items there are, after a change to them.
    pub fn settle(&mut self, pages: &[Page], data: &[Data], lang: Lang) {
        let Some(p) = pages.get(self.page) else {
            *self = Spot::page(self.page, pages);
            return;
        };
        if self.open.is_some_and(|i| i >= p.items.len()) || (self.open.is_none() && p.items.len() == 1) {
            *self = Spot::page(self.page, pages);
        }
        self.focus = self.focus.filter(|f| *f < p.items.len());
        if let Some(i) = self.open
            && let (Some(item), Some(d)) = (p.items.get(i), data.get(i))
        {
            self.view = self.view.min(views(item, d, lang).len().saturating_sub(1));
            self.step = self.step.min(steps(item, d, self.view) - 1);
        }
    }

    /// Act on a key.
    pub fn key(&mut self, key: Key, pages: &[Page], data: &[Data], lang: Lang) -> Moved {
        let before = *self;
        let Some(p) = pages.get(self.page) else { return Moved::Close };
        match (key, self.open) {
            (Key::Next, _) => *self = Spot::page((self.page + 1) % pages.len(), pages),
            (Key::Previous, _) => *self = Spot::page((self.page + pages.len() - 1) % pages.len(), pages),
            // A page's only item is always in full.
            (Key::Back, Some(i)) if p.items.len() > 1 => {
                *self = Spot { page: self.page, focus: Some(i), ..Spot::default() };
            }
            (Key::Back, _) => return Moved::Close,
            (Key::Left | Key::Right | Key::Ok | Key::Up | Key::Down, Some(i)) => {
                let (Some(item), Some(d)) = (p.items.get(i), data.get(i)) else { return Moved::No };
                let n = views(item, d, lang).len().max(1);
                match key {
                    Key::Left => (self.view, self.step) = ((self.view + n - 1) % n, 0),
                    Key::Right | Key::Ok => (self.view, self.step) = ((self.view + 1) % n, 0),
                    Key::Up => self.step = self.step.saturating_sub(1),
                    _ => self.step = (self.step + 1).min(steps(item, d, self.view) - 1),
                }
                if before == *self {
                    return Moved::No;
                }
            }
            (Key::Ok, None) => {
                let i = self.focus.unwrap_or(0);
                if let Some(item) = p.items.get(i) {
                    (self.open, self.view, self.step) = (Some(i), first_view(item), 0);
                }
            }
            (_, None) => {
                let Some(f) = self.focus else {
                    self.focus = (!p.items.is_empty()).then_some(0);
                    return if p.items.is_empty() { Moved::No } else { Moved::Yes };
                };
                self.focus = Some(neighbour(f, p.items.len(), key));
            }
        }
        if before == *self { Moved::No } else { Moved::Yes }
    }
}

/// The item next to `f` on a page of `n`, as `view::tiles` lays them out.
fn neighbour(f: usize, n: usize, key: Key) -> usize {
    match (n, key) {
        // One large, two small ones to its right.
        (3, Key::Left) => 0,
        (3, Key::Right) if f == 0 => 1,
        (3, Key::Down) if f == 1 => 2,
        (3, Key::Up) if f == 2 => 1,
        (3, _) => f,
        (_, Key::Left) if f % 2 == 1 => f - 1,
        (_, Key::Right) if f.is_multiple_of(2) && f + 1 < n => f + 1,
        (_, Key::Up) if f >= 2 => f - 2,
        (_, Key::Down) if f + 2 < n => f + 2,
        _ => f,
    }
}

/// Settings as they may be stored: names and places in order, numbers
/// within what the providers and the screen allow.
pub fn checked(mut pages: Vec<Page>) -> Result<Vec<Page>, &'static str> {
    if pages.len() > MAX_PAGES {
        return Err("there can be four pages at most");
    }
    for p in &mut pages {
        p.name = clean(&p.name, 40);
        if p.items.len() > MAX_ITEMS {
            return Err("a page can have four items at most");
        }
        for i in &mut p.items {
            match i {
                Item::Weather { place, days, hours, .. } => {
                    settle_place(place)?;
                    *days = (*days).clamp(2, 14);
                    *hours = (*hours).clamp(12, 72);
                }
                Item::Football { leagues, teams, .. } => {
                    if leagues.is_empty() || leagues.len() > 8 {
                        return Err("choose between one and eight leagues");
                    }
                    let mut kept: Vec<String> = Vec::new();
                    for t in teams.iter().map(|t| clean(t, 60)).filter(|t| !t.is_empty()) {
                        if !kept.contains(&t) {
                            kept.push(t);
                        }
                    }
                    if kept.len() > MAX_TEAMS {
                        return Err("there can be 20 favourite teams at most");
                    }
                    *teams = kept;
                    for l in leagues {
                        l.key = l.key.trim().to_lowercase();
                        if !crate::football::usable(&l.key) {
                            return Err("a league has no usable key");
                        }
                        l.name = clean(&l.name, 60);
                        if l.name.is_empty() {
                            l.name = l.key.clone();
                        }
                    }
                }
                Item::Fuel { place, km, .. } => {
                    settle_place(place)?;
                    *km = if km.is_finite() { km.clamp(1.0, 25.0) } else { 5.0 };
                }
                Item::Traffic { place, km, .. } => {
                    settle_place(place)?;
                    *km = if km.is_finite() { km.clamp(5.0, 100.0) } else { 30.0 };
                }
            }
        }
    }
    Ok(pages)
}

fn clean(t: &str, most: usize) -> String {
    let t: String = t.chars().filter(|c| !c.is_control()).take(most).collect();
    t.trim().to_owned()
}

fn settle_place(p: &mut Place) -> Result<(), &'static str> {
    if !(-90.0..=90.0).contains(&p.lat) || !(-180.0..=180.0).contains(&p.lon) {
        return Err("a place has no position");
    }
    // About 100 m: a town's weather and roads need no more, and the
    // providers need not know the house.
    p.lat = (p.lat * 1000.0).round() / 1000.0;
    p.lon = (p.lon * 1000.0).round() / 1000.0;
    p.name = clean(&p.name, 60);
    if p.name.is_empty() {
        p.name = format!("{:.2}, {:.2}", p.lat, p.lon);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn place() -> Place {
        Place { name: "Beispielstadt".into(), lat: 50.0, lon: 10.0 }
    }
    fn fuel() -> Item {
        Item::Fuel { place: place(), km: 5.0, fuel: Fuel::Diesel }
    }
    fn weather() -> Item {
        Item::Weather { place: place(), days: 7, hours: 48, radar: true, warnings: true }
    }
    fn data(items: &[Item]) -> Vec<Data> {
        items
            .iter()
            .map(|i| match i {
                Item::Fuel { .. } => Data::Fuel(Fetched::default()),
                _ => Data::Weather {
                    weather: Fetched::default(),
                    radar: Some(Fetched::default()),
                    warnings: Fetched::default(),
                },
            })
            .collect()
    }

    #[test]
    fn settings_are_read_with_defaults_and_checked() {
        let p: Vec<Page> = serde_json::from_value(json!([{"name": " Morgens\u{7} ", "items": [
            {"kind": "weather", "place": {"name": "A", "lat": 50.123456, "lon": 9.98765}},
            {"kind": "traffic", "place": {"name": "", "lat": 50.0, "lon": 10.0}, "km": 500.0}
        ]}]))
        .unwrap();
        let p = checked(p).unwrap();
        assert_eq!(p[0].name, "Morgens");
        let Item::Weather { place, days, hours, radar, .. } = &p[0].items[0] else { panic!() };
        assert_eq!((place.lat, place.lon, *days, *hours, *radar), (50.123, 9.988, 7, 48, true));
        let Item::Traffic { place, km, works, .. } = &p[0].items[1] else { panic!() };
        assert_eq!((place.name.as_str(), *km, *works), ("50.00, 10.00", 100.0, true));
        assert!(checked(vec![Page { items: vec![fuel(); 5], ..Page::default() }]).is_err());
        assert!(checked(vec![Page::default(); 5]).is_err());
        let empty = Item::Football { leagues: vec![], table: true, teams: vec![], highlight: true };
        assert!(checked(vec![Page { items: vec![empty], ..Page::default() }]).is_err());
        // Football as 0.8.40 stored it; names of teams once each.
        let f: Vec<Page> = serde_json::from_value(json!([{"name": "", "items": [
            {"kind": "football", "leagues": [{"key": "bl1", "name": "1"}], "table": true},
            {"kind": "football", "leagues": [{"key": "bl1", "name": "1"}], "teams": ["SG Muster", " SG Muster ", ""]}
        ]}]))
        .unwrap();
        let f = checked(f).unwrap();
        let teams = |i: usize| match &f[0].items[i] {
            Item::Football { teams, highlight, .. } => (teams.clone(), *highlight),
            _ => panic!(),
        };
        assert_eq!((teams(0), teams(1)), ((vec![], true), (vec!["SG Muster".to_owned()], true)));
        // Stored and read again, nothing changes.
        let again: Vec<Page> = serde_json::from_value(serde_json::to_value(&p).unwrap()).unwrap();
        assert_eq!(again, p);
    }

    #[test]
    fn keys_move_through_items_and_views() {
        let items = vec![weather(), fuel(), fuel()];
        let d = data(&items);
        let pages = vec![Page { name: "A".into(), items }, Page { name: "B".into(), items: vec![fuel()] }];
        let mut s = Spot::page(0, &pages);
        let press = |s: &mut Spot, k: Key| s.key(k, &pages, &d, Lang::De);
        assert_eq!(s.focus, None);
        assert_eq!(press(&mut s, Key::Down), Moved::Yes);
        assert_eq!(s.focus, Some(0));
        press(&mut s, Key::Right);
        press(&mut s, Key::Down);
        assert_eq!(s.focus, Some(2));
        assert_eq!(press(&mut s, Key::Down), Moved::No);
        press(&mut s, Key::Ok);
        // The fuel chosen in the settings first.
        assert_eq!((s.open, s.view), (Some(2), Fuel::Diesel as usize));
        press(&mut s, Key::Right);
        assert_eq!(s.view, 0);
        press(&mut s, Key::Back);
        assert_eq!((s.open, s.focus), (None, Some(2)));
        assert_eq!(press(&mut s, Key::Back), Moved::Close);
        press(&mut s, Key::Next);
        // A page with one item shows it in full, and Back closes.
        assert_eq!((s.page, s.open), (1, Some(0)));
        assert_eq!(press(&mut s, Key::Back), Moved::Close);
        press(&mut s, Key::Next);
        assert_eq!(s.page, 0);
    }

    #[test]
    fn a_spot_settles_after_the_pages_changed() {
        let items = vec![fuel(), fuel()];
        let d = data(&items);
        let pages = vec![Page { name: "A".into(), items }];
        let mut s = Spot { page: 3, focus: Some(3), open: Some(2), view: 9, step: 4 };
        s.settle(&pages, &d, Lang::En);
        assert_eq!(s, Spot::default());
        let mut s = Spot { open: Some(1), view: 9, step: 4, ..Spot::default() };
        s.settle(&pages, &d, Lang::En);
        assert_eq!((s.open, s.view, s.step), (Some(1), 2, 0));
        assert_eq!(neighbour(0, 4, Key::Right), 1);
        assert_eq!(neighbour(1, 4, Key::Down), 3);
        assert_eq!(neighbour(0, 2, Key::Down), 0);
    }
}
