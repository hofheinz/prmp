//! Made-up data for all kinds of items, for the example and the tests.

use prmp_info::football::{Goal, League, Match, Row, Team};
use prmp_info::fuel::{Fuel, Station};
use prmp_info::map;
use prmp_info::page::{Data, Fetched, Item, LeagueRef, Place};
use prmp_info::traffic::{Entry, Kind};
use prmp_info::weather::{Day, Frame, Hour, Now, Radar, Warning, Weather, level};

pub const NOW: i64 = 1_776_520_500; // Saturday, 18 April 2026, 15:55

fn weather() -> Weather {
    let start = NOW - NOW.rem_euclid(86_400) - 7200;
    let hours: Vec<Hour> = (0..24 * 10)
        .map(|i| {
            let (h, day) = ((i % 24) as f32, (i / 24) as f32);
            let wave = ((h - 15.0) / 24.0 * std::f32::consts::TAU).cos();
            let front = [9.0, 13.5, 16.0, 12.0, 7.0, 4.0, 8.0, 12.0, 15.0, 17.0][i / 24];
            let rain = match i {
                20..=29 => [0.2, 0.6, 1.4, 3.8, 5.2, 2.1, 0.9, 0.4, 0.2, 0.1][i - 20],
                66..=78 => 1.8 - (i as f32 - 72.0).abs() * 0.25,
                100..=112 => 0.9,
                _ => 0.0,
            };
            let night = !(6.5..20.4).contains(&h);
            let code = match (rain, i % 24) {
                (r, _) if r > 3.0 => 95,
                (r, _) if r > 1.0 => 63,
                (r, _) if r > 0.0 && i > 95 => 73,
                (r, _) if r > 0.0 => 80,
                (_, 5..=8) if day as i32 % 3 == 2 => 45,
                (_, 9..=14) => 1,
                _ => [2, 0, 3, 3, 71, 1, 0, 2, 0, 1][i / 24],
            };
            Hour {
                t: start + i as i64 * 3600,
                temp: front + wave * 5.2 + (h * 0.7).sin() * 0.4,
                rain,
                chance: Some(if rain > 0.0 { 85.0 } else { 5.0 + 20.0 * wave.max(0.0) }),
                snow: if i > 95 && rain > 0.0 { 0.6 } else { 0.0 },
                code,
                day: !night,
            }
        })
        .collect();
    let days = hours
        .chunks(24)
        .enumerate()
        .map(|(i, h)| Day {
            t: h[0].t,
            code: [80, 95, 2, 63, 73, 3, 1, 45, 0, 2][i],
            min: h.iter().map(|h| h.temp).fold(f32::MAX, f32::min),
            max: h.iter().map(|h| h.temp).fold(f32::MIN, f32::max),
            rain: h.iter().map(|h| h.rain).sum(),
            chance: Some([60.0, 95.0, 10.0, 80.0, 85.0, 20.0, 5.0, 10.0, 0.0, 15.0][i]),
            snow: h.iter().map(|h| h.snow).sum(),
            sunshine: Some([5.2, 2.4, 9.8, 1.0, 0.2, 4.0, 11.6, 7.3, 12.8, 9.0][i]),
            sunrise: Some(h[0].t + 6 * 3600 + 1500),
            sunset: Some(h[0].t + 20 * 3600 + 1320),
            uv: Some(4.2),
            wind: Some(18.0),
            gusts: Some([48.0, 72.0, 31.0, 40.0, 38.0, 22.0, 20.0, 18.0, 25.0, 30.0][i]),
            wind_from: Some(230.0 + i as f32 * 20.0),
        })
        .collect();
    let now = Now {
        t: NOW,
        temp: 14.3,
        feels: Some(12.6),
        humidity: Some(58.0),
        code: 2,
        day: true,
        wind: Some(17.0),
        gusts: Some(41.0),
        wind_from: Some(240.0),
        pressure: Some(1008.4),
    };
    Weather { dwd: false, offset: 7200, now: Some(now), hours, days }
}

/// Bands of showers moving north-east.
fn radar(lat: f64, lon: f64, n: usize) -> Radar {
    let p = map::grid(lat, lon);
    let (left, top) = (p.0 as usize - n / 2, p.1 as usize - n / 2);
    let frames = (0..=36)
        .map(|k| {
            let s = k as f32 * 4.0;
            let cells = (0..n * n)
                .map(|i| {
                    let (x, y) = ((i % n) as f32 - s, (i / n) as f32 + s * 0.6);
                    let a = ((x * 0.021 + y * 0.034).sin() + (x * 0.047 - y * 0.015).cos()) * 0.5;
                    let b = (x * 0.11).sin() * (y * 0.13).cos() * 0.5 + (x * 0.31 + y * 0.2).sin() * 0.16;
                    let v = a + b * 0.7 - 0.42;
                    if v > 0.0 { level((v * 7.0).exp2() * 0.12) } else { 0 }
                })
                .collect();
            Frame { t: NOW - NOW % 300 - 3600 + k * 300, forecast: k > 12, cells }
        })
        .collect();
    Radar { left, top, width: n, height: n, frames }
}

fn team(name: &str, short: &str) -> Team {
    Team { id: name.len() as u64, name: name.into(), short: short.into() }
}

fn league(shift: i64) -> League {
    let names = [
        ("FC Bayern München", "Bayern"),
        ("Borussia Dortmund", "Dortmund"),
        ("Bayer 04 Leverkusen", "Leverkusen"),
        ("RB Leipzig", "Leipzig"),
        ("Eintracht Frankfurt", "Frankfurt"),
        ("SC Freiburg", "Freiburg"),
        ("TSG 1899 Hoffenheim", "Hoffenheim"),
        ("VfL Wolfsburg", "Wolfsburg"),
        ("Borussia Mönchengladbach", "Gladbach"),
        ("1. FSV Mainz 05", "Mainz"),
        ("FC Augsburg", "Augsburg"),
        ("SV Werder Bremen", "Bremen"),
        ("1. FC Union Berlin", "Union Berlin"),
        ("1. FC Heidenheim 1846", "Heidenheim"),
        ("VfB Stuttgart", "Stuttgart"),
        ("1. FC Köln", "Köln"),
        ("Hamburger SV", "Hamburg"),
        ("FC St. Pauli", "St. Pauli"),
    ];
    let t = |i: usize| team(names[(i + shift as usize) % 18].0, names[(i + shift as usize) % 18].1);
    let sat = NOW - 1500;
    let goal = |minute, by: &str, a, b| Goal {
        minute: Some(minute),
        by: by.into(),
        score: (a, b),
        penalty: minute == 12,
        own: false,
    };
    let m = |i: usize, kickoff: i64, score: Option<(u32, u32)>, finished: bool, goals: Vec<Goal>| Match {
        kickoff,
        home: t(i * 2),
        away: t(i * 2 + 1),
        score,
        half: score.map(|s| (s.0 / 2, s.1 / 2)),
        finished,
        goals,
        ..Match::default()
    };
    let matches = vec![
        m(
            0,
            sat - 68_400,
            Some((3, 1)),
            true,
            vec![
                goal(12, "Erster Spieler", 1, 0),
                goal(44, "Zweiter Spieler", 1, 1),
                goal(61, "Dritter Spieler", 2, 1),
                goal(88, "Erster Spieler", 3, 1),
            ],
        ),
        m(1, sat, Some((1, 0)), false, vec![goal(18, "Vierter Spieler", 1, 0)]),
        m(2, sat, None, false, vec![]),
        m(3, sat, Some((0, 1)), false, vec![goal(7, "Fünfter Spieler", 0, 1)]),
        m(4, sat, Some((1, 1)), false, vec![goal(12, "Sechster Spieler", 1, 0), goal(23, "Siebter Spieler", 1, 1)]),
        m(5, sat, None, false, vec![]),
        m(6, sat + 10_800, None, false, vec![]),
        m(7, sat + 86_400, None, false, vec![]),
        m(8, sat + 93_600, None, false, vec![]),
    ];
    let table = (0..18)
        .map(|i| Row {
            team: t(i * 5),
            played: 29,
            results: (20 - i as u32, 5, 4 + i as u32),
            goals: (70 - 2 * i as i32, 25 + 2 * i as i32),
            points: 65 - 3 * i as i32,
        })
        .collect();
    League { round: "30. Spieltag".into(), season: 2025, matches, table }
}

fn stations(lat: f64, lon: f64) -> Vec<Station> {
    let brands = [
        "ARAL",
        "Shell",
        "ESSO",
        "JET",
        "TotalEnergies",
        "AVIA",
        "star",
        "HEM",
        "Freie Tankstelle",
        "Raiffeisen",
        "bft",
        "OMV",
    ];
    (0..12)
        .map(|i| {
            let a = i as f64 * 2.4;
            let km = 0.8 + i as f64 * 0.62;
            Station {
                brand: brands[i].into(),
                street: format!("Musterstraße {}", 3 + i * 7),
                town: "Beispielstadt".into(),
                lat: lat + a.sin() * km / 111.3,
                lon: lon + a.cos() * km / 71.0,
                km: km as f32,
                open: i != 3,
                prices: [
                    Some(1709 + (i as u32 * 7 % 5) * 20),
                    Some(1649 + (i as u32 * 7 % 5) * 20),
                    Some(1559 + (i as u32 * 5 % 7) * 10),
                ],
            }
        })
        .collect()
}

fn entries(lat: f64, lon: f64) -> Vec<Entry> {
    let e = |road: &str, kind, dlat: f64, dlon: f64, place: &str, dir: &str, until: i64| {
        let p = map::grid(lat + dlat, lon + dlon);
        Entry {
            road: road.into(),
            kind,
            place: place.into(),
            direction: dir.into(),
            text: "Es steht nur ein Fahrstreifen zur Verfügung.".into(),
            at: p,
            line: vec![p, (p.0 + 2.0, p.1 - 5.0)],
            from: Some(NOW - 86_400),
            until: (until > 0).then_some(NOW + until),
            spans: vec![],
            future: false,
            lorries: false,
        }
    };
    vec![
        e("A7", Kind::Closed, 0.12, 0.10, "AS Musterstadt-Nord – AK Musterstadt", "Hannover Richtung Kassel", 20_000),
        e("A44", Kind::Junction, -0.05, -0.12, "AS Beispielheim", "Dortmund Richtung Kassel", 200_000),
        e("A49", Kind::Report, -0.12, -0.02, "Zwischen AS Eins und AS Zwei", "Gießen Richtung Kassel", 0),
        e("A7", Kind::Works, -0.15, 0.08, "AS Süd – AS Mitte", "Kassel Richtung Fulda", 9_000_000),
        e("A7", Kind::Works, 0.22, 0.22, "AS Nord – AS Drei", "Göttingen Richtung Kassel", 40_000_000),
        e("A44", Kind::Works, 0.12, -0.30, "AS Vier – AS Fünf", "Kassel Richtung Dortmund", 4_000_000),
        e("A38", Kind::Works, 0.10, 0.48, "AS Sechs – AS Sieben", "Halle Richtung Göttingen", 900_000),
        e("A7", Kind::Works, 0.30, 0.25, "AS Acht – AS Neun", "Kassel Richtung Hannover", 700_000),
        e("A49", Kind::Works, -0.22, -0.15, "AS Zehn – AS Elf", "Kassel Richtung Gießen", 800_000),
    ]
}

/// One item of each kind with its data; `radar` is the size of the radar's
/// pictures in kilometres.
pub fn all(radar_km: usize) -> Vec<(Item, Data)> {
    let place = Place { name: "Beispielstadt".into(), lat: 51.31, lon: 9.48 };
    let weather_item = Item::Weather { place: place.clone(), days: 10, hours: 48, radar: true, warnings: true };
    let leagues = vec![
        LeagueRef { key: "bl1".into(), name: "Bundesliga".into() },
        LeagueRef { key: "bl2".into(), name: "2. Bundesliga".into() },
        LeagueRef { key: "x".into(), name: "Regionalliga Beispiel".into() },
    ];
    let football = Item::Football { leagues, table: true, teams: vec!["Eintracht Frankfurt".into()], highlight: true };
    let fuel = Item::Fuel { place: place.clone(), km: 8.0, fuel: Fuel::E10 };
    let traffic = Item::Traffic { place: place.clone(), km: 40.0, works: true, reports: true };
    let warnings = vec![
        Warning {
            level: 3,
            event: ["Severe thunderstorm".into(), "Schweres Gewitter".into()],
            text: ["There is a risk of severe thunderstorms with gusts up to 90 km/h and heavy rain.".into(), "Es treten schwere Gewitter auf. Dabei gibt es Sturmböen mit Geschwindigkeiten um 90 km/h sowie Starkregen mit Niederschlagsmengen um 25 l/m² pro Stunde und kleinkörnigen Hagel.".into()],
            advice: ["Avoid being outdoors.".into(), "Schließe Fenster und Türen. Sichere lose Gegenstände und meide den Aufenthalt im Freien.".into()],
            from: NOW + 18_000,
            until: Some(NOW + 40_000),
        },
        Warning { level: 1, event: ["Wind gusts".into(), "Windböen".into()], text: ["Gusts up to 55 km/h.".into(), "Es treten Windböen mit Geschwindigkeiten um 55 km/h auf.".into()], advice: Default::default(), from: NOW - 100, until: Some(NOW + 60_000) },
    ];
    let w = Data::Weather {
        weather: Fetched::new(weather(), NOW - 300),
        radar: Some(Fetched::new(radar(place.lat, place.lon, radar_km), NOW)),
        warnings: Fetched::new(warnings, NOW),
    };
    let f = Data::Football((0..3).map(|i| Fetched::new(league(i * 4), NOW)).collect());
    let s = Data::Fuel(Fetched::new(stations(place.lat, place.lon), NOW - 200));
    let t = Data::Traffic(Fetched::new(entries(place.lat, place.lon), NOW));
    vec![(weather_item, w), (football, f), (fuel, s), (traffic, t)]
}
