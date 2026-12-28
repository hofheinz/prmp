//! The weather: what is known, and reading it from Open-Meteo's forecast
//! and from Bright Sky's radar, warnings and forecast (data of the German
//! weather service, DWD).

use crate::Lang;
use crate::map::{self, Point};
use crate::text::{german, parse_iso, stamp};
use base64::Engine;
use serde_json::Value;
use std::io::Read;

/// What cannot be read.
#[derive(Debug, thiserror::Error, PartialEq)]
#[error("{0}")]
pub struct Unreadable(pub String);

/// A place's weather.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Weather {
    /// The German weather service's own forecast, not Open-Meteo's.
    pub dwd: bool,
    /// The place's difference to UTC, in seconds.
    pub offset: i32,
    /// Now.
    pub now: Option<Now>,
    /// By the hour, from the start of today.
    pub hours: Vec<Hour>,
    /// By the day, from today.
    pub days: Vec<Day>,
}

/// The weather now.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Now {
    /// When.
    pub t: i64,
    /// °C.
    pub temp: f32,
    /// What it feels like, °C.
    pub feels: Option<f32>,
    /// Relative humidity, %.
    pub humidity: Option<f32>,
    /// The WMO weather code.
    pub code: u8,
    /// Whether the sun is up.
    pub day: bool,
    /// Mean wind, km/h.
    pub wind: Option<f32>,
    /// Gusts, km/h.
    pub gusts: Option<f32>,
    /// Where the wind comes from, degrees from north.
    pub wind_from: Option<f32>,
    /// Air pressure at sea level, hPa.
    pub pressure: Option<f32>,
}

/// One hour's weather.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Hour {
    /// Its end; rain is what fell in the hour before.
    pub t: i64,
    /// °C at that time.
    pub temp: f32,
    /// mm in the hour before (snow as water).
    pub rain: f32,
    /// Probability of rain or snow, %.
    pub chance: Option<f32>,
    /// cm of snow in the hour before.
    pub snow: f32,
    /// The WMO weather code.
    pub code: u8,
    /// Whether the sun is up.
    pub day: bool,
}

/// One day's weather.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Day {
    /// Its start.
    pub t: i64,
    /// The WMO weather code of its most notable weather.
    pub code: u8,
    /// Lowest temperature, °C.
    pub min: f32,
    /// Highest temperature, °C.
    pub max: f32,
    /// mm of rain (and snow as water).
    pub rain: f32,
    /// Highest probability of rain or snow, %.
    pub chance: Option<f32>,
    /// cm of snow.
    pub snow: f32,
    /// Hours of sunshine.
    pub sunshine: Option<f32>,
    /// Sunrise.
    pub sunrise: Option<i64>,
    /// Sunset.
    pub sunset: Option<i64>,
    /// Highest UV index.
    pub uv: Option<f32>,
    /// Strongest wind, km/h.
    pub wind: Option<f32>,
    /// Strongest gust, km/h.
    pub gusts: Option<f32>,
    /// The prevailing wind's direction, degrees from north.
    pub wind_from: Option<f32>,
}

/// The address of Open-Meteo's forecast for a place, `days` from today.
pub fn forecast_url(lat: f64, lon: f64, days: u8) -> String {
    format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}\
         &current=temperature_2m,apparent_temperature,relative_humidity_2m,is_day,weather_code,wind_speed_10m,\
         wind_direction_10m,wind_gusts_10m,pressure_msl\
         &hourly=temperature_2m,precipitation,precipitation_probability,snowfall,weather_code,is_day\
         &daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_sum,precipitation_probability_max,\
         snowfall_sum,sunshine_duration,sunrise,sunset,uv_index_max,wind_speed_10m_max,wind_gusts_10m_max,\
         wind_direction_10m_dominant\
         &timezone=auto&timeformat=unixtime&forecast_days={}",
        days.clamp(1, 16)
    )
}

/// Read Open-Meteo's answer to [`forecast_url`].
pub fn parse_forecast(v: &Value) -> Result<Weather, Unreadable> {
    if v["error"].as_bool() == Some(true) {
        return Err(Unreadable(format!("Open-Meteo: {}", v["reason"].as_str().unwrap_or("error"))));
    }
    let num = |v: &Value| v.as_f64().map(|n| n as f32);
    let now = &v["current"];
    let now = num(&now["temperature_2m"]).map(|temp| Now {
        t: now["time"].as_i64().unwrap_or(0),
        temp,
        feels: num(&now["apparent_temperature"]),
        humidity: num(&now["relative_humidity_2m"]),
        code: num(&now["weather_code"]).unwrap_or(3.0) as u8,
        day: num(&now["is_day"]) != Some(0.0),
        wind: num(&now["wind_speed_10m"]),
        gusts: num(&now["wind_gusts_10m"]),
        wind_from: num(&now["wind_direction_10m"]),
        pressure: num(&now["pressure_msl"]),
    });
    let h = &v["hourly"];
    let hours: Vec<Hour> = h["time"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, t)| {
            Some(Hour {
                t: t.as_i64()?,
                temp: num(&h["temperature_2m"][i])?,
                rain: num(&h["precipitation"][i]).unwrap_or(0.0),
                chance: num(&h["precipitation_probability"][i]),
                snow: num(&h["snowfall"][i]).unwrap_or(0.0),
                code: num(&h["weather_code"][i]).unwrap_or(3.0) as u8,
                day: num(&h["is_day"][i]) != Some(0.0),
            })
        })
        .collect();
    let d = &v["daily"];
    let days: Vec<Day> = d["time"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, t)| {
            Some(Day {
                t: t.as_i64()?,
                code: num(&d["weather_code"][i]).unwrap_or(3.0) as u8,
                min: num(&d["temperature_2m_min"][i])?,
                max: num(&d["temperature_2m_max"][i])?,
                rain: num(&d["precipitation_sum"][i]).unwrap_or(0.0),
                chance: num(&d["precipitation_probability_max"][i]),
                snow: num(&d["snowfall_sum"][i]).unwrap_or(0.0),
                sunshine: num(&d["sunshine_duration"][i]).map(|s| s / 3600.0),
                // No sunrise beyond the polar circles: 0.
                sunrise: d["sunrise"][i].as_i64().filter(|t| *t > 0),
                sunset: d["sunset"][i].as_i64().filter(|t| *t > 0),
                uv: num(&d["uv_index_max"][i]),
                wind: num(&d["wind_speed_10m_max"][i]),
                gusts: num(&d["wind_gusts_10m_max"][i]),
                wind_from: num(&d["wind_direction_10m_dominant"][i]),
            })
        })
        .collect();
    if hours.is_empty() || days.is_empty() {
        return Err(Unreadable("Open-Meteo gave no forecast".into()));
    }
    Ok(Weather { dwd: false, offset: v["utc_offset_seconds"].as_i64().unwrap_or(0) as i32, now, hours, days })
}

/// The address of the German weather service's forecast (from Bright Sky)
/// for a place in Germany, from today's first hour. It reaches ten days
/// ahead.
pub fn dwd_url(lat: f64, lon: f64, days: u8, now: i64) -> String {
    let date = |t: i64| {
        let s = stamp(t, german(t));
        format!("{:04}-{:02}-{:02}", s.year, s.month, s.day)
    };
    format!(
        "https://api.brightsky.dev/weather?lat={lat}&lon={lon}&date={}&last_date={}&tz=Europe/Berlin",
        date(now),
        date(now + days.clamp(1, 11) as i64 * 86_400)
    )
}

/// Read Bright Sky's answer to [`dwd_url`]: hours only, so the days are
/// summed up here, and the sun's times worked out.
pub fn parse_dwd(v: &Value, lat: f64, lon: f64, now: i64) -> Result<Weather, Unreadable> {
    /// The sky without rain, by how much of it is covered.
    fn clouds(percent: f32) -> u8 {
        match percent {
            ..13.0 => 0,
            ..38.0 => 1,
            ..75.0 => 2,
            _ => 3,
        }
    }
    let num = |v: &Value| v.as_f64().map(|n| n as f32);
    let mut all: Vec<(i64, Value)> = v["weather"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|h| Some((parse_iso(h["timestamp"].as_str()?, german)?, h.clone())))
        .collect();
    // What the hours gone by had is measured, each value at the nearest
    // station that has it: that may stand on a mountain. Then the forecast
    // for the place says more.
    let source = |id: &Value| v["sources"].as_array()?.iter().find(|s| s["id"] == *id);
    let first = all.iter().find(|(_, h)| source(&h["source_id"]).is_some_and(|s| s["observation_type"] == "forecast"));
    if let Some(first) = first.map(|(_, h)| h.clone())
        && let Some(here) = source(&first["source_id"]).and_then(|s| num(&s["height"]))
    {
        for (_, h) in &mut all {
            for name in ["temperature", "wind_speed", "wind_gust_speed", "wind_direction"] {
                let by = &h["fallback_source_ids"][name];
                let by = if by.is_null() { &h["source_id"] } else { by };
                if source(by).and_then(|s| num(&s["height"])).is_some_and(|there| (there - here).abs() > 300.0) {
                    h[name] = first[name].clone();
                }
            }
        }
    }
    let day_of = |t: i64| (t + german(t) as i64).div_euclid(86_400);
    let up = |t: i64| sun(day_of(t), lat, lon).is_some_and(|(rise, set)| (rise..set).contains(&t));
    let mut hours = Vec::with_capacity(all.len());
    for (t, h) in &all {
        let Some(temp) = num(&h["temperature"]) else { continue };
        let rain = num(&h["precipitation"]).unwrap_or(0.0);
        let strong = |light: u8, more: u8, heavy: u8, by: [f32; 2]| match rain {
            r if r < by[0] => light,
            r if r < by[1] => more,
            _ => heavy,
        };
        let cover = clouds(num(&h["cloud_cover"]).unwrap_or(100.0));
        let (code, snow) = match h["condition"].as_str().unwrap_or("") {
            "thunderstorm" => (95, 0.0),
            "hail" => (96, 0.0),
            "fog" => (45, 0.0),
            // Rain may be likely without an amount: then the clouds.
            _ if rain < 0.1 => (cover, 0.0),
            // A centimetre of snow is about 1.4 mm of water.
            "snow" => (strong(71, 73, 75, [1.0, 3.0]), rain * 0.7),
            "sleet" => (68, rain * 0.3),
            _ => (strong(61, 63, 65, [2.5, 7.6]), 0.0),
        };
        hours.push(Hour { t: *t, temp, rain, chance: num(&h["precipitation_probability"]), snow, code, day: up(*t) });
    }
    let mut days: Vec<Day> = Vec::new();
    for day in hours.iter().map(|h| day_of(h.t)).collect::<std::collections::BTreeSet<_>>() {
        // Amounts are those of the hour before, so an hour at midnight
        // counts for the day it ends.
        let ended = |t: i64| day_of(t - 1) == day;
        let of: Vec<&Hour> = hours.iter().filter(|h| day_of(h.t) == day).collect();
        // The last day may only begin.
        if of.len() < 18 {
            continue;
        }
        let sums: Vec<&Hour> = hours.iter().filter(|h| ended(h.t)).collect();
        let most = |f: &dyn Fn(&Hour) -> f32| of.iter().map(|h| f(h)).fold(f32::MIN, f32::max);
        let raw = |name: &str| -> Vec<(f32, &Value)> {
            all.iter().filter(|(t, _)| day_of(*t) == day).filter_map(|(_, h)| Some((num(&h[name])?, h))).collect()
        };
        let strongest = |name: &str| raw(name).into_iter().max_by(|a, b| a.0.total_cmp(&b.0));
        let sunshine: Vec<f32> =
            all.iter().filter(|(t, _)| ended(*t)).filter_map(|(_, h)| num(&h["sunshine"])).collect();
        let rain: f32 = sums.iter().map(|h| h.rain).sum();
        let light: Vec<&&Hour> = of.iter().filter(|h| h.day).collect();
        let wet = sums.iter().filter(|h| h.code >= 51).count();
        let worst = sums.iter().map(|h| h.code).max().unwrap_or(3);
        let code = if worst >= 95 || (wet >= 2 && rain >= 0.5) {
            worst
        } else if light.iter().filter(|h| h.code == 45).count() >= 4 {
            45
        } else {
            // The clouds on average, while it is day.
            let cover: Vec<f32> = raw("cloud_cover")
                .into_iter()
                .filter(|(_, h)| h["timestamp"].as_str().and_then(|t| parse_iso(t, german)).is_some_and(up))
                .map(|(c, _)| c)
                .collect();
            if cover.is_empty() { 3 } else { clouds(cover.iter().sum::<f32>() / cover.len() as f32) }
        };
        let times = sun(day, lat, lon);
        let midnight = day * 86_400 - german(day * 86_400) as i64;
        let wind = strongest("wind_speed");
        days.push(Day {
            t: midnight,
            code,
            min: -most(&|h| -h.temp),
            max: most(&|h| h.temp),
            rain,
            chance: sums.iter().filter_map(|h| h.chance).reduce(f32::max),
            snow: sums.iter().map(|h| h.snow).sum(),
            sunshine: (!sunshine.is_empty()).then(|| sunshine.iter().sum::<f32>() / 60.0),
            sunrise: times.map(|t| t.0),
            sunset: times.map(|t| t.1),
            uv: None,
            wind: wind.map(|w| w.0),
            gusts: strongest("wind_gust_speed").map(|w| w.0),
            wind_from: wind.and_then(|w| num(&w.1["wind_direction"])),
        });
    }
    if hours.is_empty() || days.is_empty() {
        return Err(Unreadable("Bright Sky gave no forecast".into()));
    }
    // What was measured last, at the hour.
    let current = all.iter().rev().find(|(t, _)| *t <= now && *t > now - 3 * 3600).and_then(|(t, h)| {
        let hour = hours.iter().find(|x| x.t == *t)?;
        Some(Now {
            t: *t,
            temp: hour.temp,
            feels: None,
            humidity: num(&h["relative_humidity"]),
            code: hour.code,
            day: up(now),
            wind: num(&h["wind_speed"]),
            gusts: num(&h["wind_gust_speed"]),
            wind_from: num(&h["wind_direction"]),
            pressure: num(&h["pressure_msl"]),
        })
    });
    Ok(Weather { dwd: true, offset: german(now), now: current, hours, days })
}

/// Sunrise and sunset (Unix time) on `day` (days since 1970) at a place, to
/// a minute or two; none beyond the polar circles in summer and winter.
pub fn sun(day: i64, lat: f64, lon: f64) -> Option<(i64, i64)> {
    // Days since noon of 1 January 2000, at the sun's highest.
    let noon = (day - 10_957) as f64 - lon / 360.0;
    let m = (357.5291 + 0.985_600_28 * noon).to_radians();
    let ahead = 1.9148 * m.sin() + 0.02 * (2.0 * m).sin() + 0.0003 * (3.0 * m).sin();
    let along = (m.to_degrees() + ahead + 180.0 + 102.9372).to_radians();
    let highest = noon + 0.0053 * m.sin() - 0.0069 * (2.0 * along).sin();
    let tilt = (along.sin() * 23.4397f64.to_radians().sin()).asin();
    let lat = lat.to_radians();
    let half = ((-0.833f64).to_radians().sin() - lat.sin() * tilt.sin()) / (lat.cos() * tilt.cos());
    if !(-1.0..=1.0).contains(&half) {
        return None;
    }
    let half = half.acos().to_degrees() / 360.0;
    let unix = |d: f64| ((d + 10_957.5) * 86_400.0) as i64;
    Some((unix(highest - half), unix(highest + half)))
}

/// What a WMO weather code means.
pub fn describe(code: u8, lang: Lang) -> &'static str {
    let (en, de) = match code {
        0 => ("Clear", "Klar"),
        1 => ("Mostly clear", "Meist klar"),
        2 => ("Partly cloudy", "Teils bewölkt"),
        3 => ("Overcast", "Bedeckt"),
        45 => ("Fog", "Nebel"),
        48 => ("Freezing fog", "Nebel mit Reif"),
        51 | 53 | 55 => ("Drizzle", "Nieselregen"),
        56 | 57 => ("Freezing drizzle", "Gefrierender Niesel"),
        61 => ("Light rain", "Leichter Regen"),
        63 => ("Rain", "Regen"),
        65 => ("Heavy rain", "Starker Regen"),
        66 | 67 => ("Freezing rain", "Gefrierender Regen"),
        68 | 69 => ("Sleet", "Schneeregen"),
        71 => ("Light snow", "Leichter Schneefall"),
        73 => ("Snow", "Schneefall"),
        75 => ("Heavy snow", "Starker Schneefall"),
        77 => ("Snow grains", "Schneegriesel"),
        80 => ("Light showers", "Leichte Schauer"),
        81 => ("Showers", "Schauer"),
        82 => ("Heavy showers", "Starke Schauer"),
        85 | 86 => ("Snow showers", "Schneeschauer"),
        95 => ("Thunderstorm", "Gewitter"),
        96 | 99 => ("Thunderstorm with hail", "Gewitter mit Hagel"),
        _ => ("Cloudy", "Bewölkt"),
    };
    lang.pick(en, de)
}

/// An official warning of the German weather service.
#[derive(Debug, Clone, PartialEq)]
pub struct Warning {
    /// 1 (minor) to 4 (extreme).
    pub level: u8,
    /// The event in few words, English and German.
    pub event: [String; 2],
    /// What to expect.
    pub text: [String; 2],
    /// What to do.
    pub advice: [String; 2],
    /// From when.
    pub from: i64,
    /// Until when, if known.
    pub until: Option<i64>,
}

/// The address of the warnings for a place.
pub fn warnings_url(lat: f64, lon: f64) -> String {
    format!("https://api.brightsky.dev/alerts?lat={lat}&lon={lon}")
}

/// Read Bright Sky's answer to [`warnings_url`]: the most severe first.
pub fn parse_warnings(v: &Value) -> Vec<Warning> {
    let mut all: Vec<Warning> = v["alerts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|a| a["status"].as_str() != Some("test") && a["response_type"].as_str() != Some("allclear"))
        .filter_map(|a| {
            let both = |k: &str| {
                let t = |l: &str| a[format!("{k}_{l}")].as_str().unwrap_or("").trim().to_owned();
                [t("en"), t("de")]
            };
            let time = |k: &str| a[k].as_str().and_then(|t| parse_iso(t, |_| 0));
            Some(Warning {
                level: match a["severity"].as_str()? {
                    "extreme" => 4,
                    "severe" => 3,
                    "moderate" => 2,
                    _ => 1,
                },
                event: both("event").map(|t| sentence(&t)),
                text: both("description"),
                advice: both("instruction"),
                from: time("onset").or_else(|| time("effective"))?,
                until: time("expires"),
            })
        })
        .collect();
    all.sort_by_key(|w| (std::cmp::Reverse(w.level), w.from));
    all.dedup_by(|a, b| a.event == b.event && a.from == b.from && a.until == b.until);
    all
}

/// "STURMBÖEN" as "Sturmböen", "heavy rain" as "Heavy rain".
fn sentence(t: &str) -> String {
    let shout = t.chars().filter(|c| c.is_alphabetic()).all(char::is_uppercase);
    let small = |w: &str| -> String {
        let mut c = w.chars();
        c.next().map(|f| f.to_uppercase().chain(c.flat_map(char::to_lowercase)).collect()).unwrap_or_default()
    };
    if shout {
        let joining = ["UND", "MIT", "BIS", "VON", "VOR", "IN", "AND", "WITH", "OF"];
        let words = t.split(' ').map(|w| if joining.contains(&w) { w.to_lowercase() } else { small(w) });
        return words.collect::<Vec<_>>().join(" ");
    }
    let mut c = t.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// Radar pictures of rain and snow, on the grid of [`map::grid`]: one cell
/// per km².
#[derive(Clone, PartialEq, Default)]
pub struct Radar {
    /// The left column of the part covered.
    pub left: usize,
    /// Its upper row.
    pub top: usize,
    /// Columns.
    pub width: usize,
    /// Rows.
    pub height: usize,
    /// The pictures, five minutes apart.
    pub frames: Vec<Frame>,
}

impl std::fmt::Debug for Radar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Radar({}×{}, {} pictures)", self.width, self.height, self.frames.len())
    }
}

/// One radar picture.
#[derive(Clone, PartialEq)]
pub struct Frame {
    /// When.
    pub t: i64,
    /// Forecast rather than measured.
    pub forecast: bool,
    /// The cells' [`level`]s, row by row.
    pub cells: Vec<u8>,
}

/// The strength of rain (mm/h) on a scale of equal ratios: 0 for none,
/// twenty steps for twice as much.
pub fn level(mm_per_hour: f32) -> u8 {
    if mm_per_hour < 0.06 { 0 } else { (1.0 + 20.0 * (mm_per_hour / 0.06).log2()).round().min(255.0) as u8 }
}

/// The rain in mm/h at a [`level`].
pub fn strength(level: f32) -> f32 {
    if level < 0.5 { 0.0 } else { 0.06 * ((level - 1.0) / 20.0).exp2() }
}

/// The address of the radar pictures within `km` of a place, from an hour
/// before `now` to two hours after.
pub fn radar_url(lat: f64, lon: f64, km: u32, now: i64) -> String {
    let time = |t: i64| {
        let s = crate::text::stamp(t - t.rem_euclid(300), 0);
        format!("{:04}-{:02}-{:02}T{:02}:{:02}Z", s.year, s.month, s.day, s.hour, s.minute)
    };
    format!(
        "https://api.brightsky.dev/radar?lat={lat}&lon={lon}&distance={}&date={}&last_date={}&format=compressed",
        km * 1000,
        time(now - 3600),
        time(now + 7200)
    )
}

/// Read Bright Sky's answer to [`radar_url`].
pub fn parse_radar(v: &Value) -> Result<Radar, Unreadable> {
    let side = |i: usize| v["bbox"][i].as_u64().map(|n| n as usize);
    // Upper, left, lower and right edge, both ends included; without them
    // the whole grid.
    let (top, left, bottom, right) = match (side(0), side(1), side(2), side(3)) {
        (Some(a), Some(b), Some(c), Some(d)) if c >= a && d >= b && c < 1200 && d < 1100 => (a, b, c, d),
        _ => (0, 0, 1199, 1099),
    };
    let (width, height) = (right - left + 1, bottom - top + 1);
    let mut frames = Vec::new();
    for r in v["radar"].as_array().into_iter().flatten() {
        let Some(t) = r["timestamp"].as_str().and_then(|t| parse_iso(t, |_| 0)) else { continue };
        let run = r["source"].as_str().and_then(|s| s.rsplit("::").next()).and_then(|t| parse_iso(t, |_| 0));
        let packed = r["precipitation_5"].as_str().unwrap_or("");
        let Ok(packed) = base64::engine::general_purpose::STANDARD.decode(packed) else { continue };
        let mut raw = Vec::with_capacity(width * height * 2);
        let limit = (width * height * 2) as u64;
        if flate2::read::ZlibDecoder::new(&packed[..]).take(limit + 1).read_to_end(&mut raw).is_err()
            || raw.len() as u64 != limit
        {
            return Err(Unreadable("a radar picture has the wrong size".into()));
        }
        // Hundredths of a millimetre in five minutes.
        let cells =
            raw.as_chunks::<2>().0.iter().map(|b| level(u16::from_le_bytes(*b).min(9000) as f32 * 0.12)).collect();
        frames.push(Frame { t, forecast: run.is_some_and(|r| t > r), cells });
    }
    frames.sort_by_key(|f| f.t);
    frames.dedup_by_key(|f| f.t);
    if frames.is_empty() {
        return Err(Unreadable("there are no radar pictures".into()));
    }
    Ok(Radar { left, top, width, height, frames })
}

/// Rain at a place in the next two hours, from the radar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outlook {
    /// None.
    Dry,
    /// Some. It is over once it stays dry for [`DRY`]; a shorter break is
    /// a part of it.
    Rain {
        /// Its start; none: it rains now.
        from: Option<i64>,
        /// Its end.
        until: End,
        /// When it rains again, if the radar sees that far.
        again: Option<i64>,
    },
}

/// The end of rain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// By the radar.
    At(i64),
    /// After the radar's two hours: by the hourly forecast.
    About(i64),
    /// Not known. It still rains at this time, the radar's last.
    After(i64),
}

/// How long it stays dry after rain, at least: 30 minutes. Time to go out,
/// and not every gap between two showers.
pub const DRY: i64 = 1800;

impl Radar {
    /// The rain's strength in mm/h at a place, averaged over the cells
    /// around it.
    pub fn rain_at(&self, frame: &Frame, p: Point) -> f32 {
        let (x, y) = (p.0 - self.left as f32, p.1 - self.top as f32);
        let mut sum = 0.0;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (i, j) = (x as i32 + dx, y as i32 + dy);
                if (0..self.width as i32).contains(&i) && (0..self.height as i32).contains(&j) {
                    sum += strength(frame.cells[j as usize * self.width + i as usize] as f32);
                }
            }
        }
        sum / 9.0
    }

    /// Whether, when and how long it rains at a place after `now`; `hours`
    /// is the forecast for the time after the radar's.
    pub fn outlook(&self, hours: &[Hour], lat: f64, lon: f64, now: i64) -> Option<Outlook> {
        let p = map::grid(lat, lon);
        // From the picture of now on: the last one before it, if it is fresh.
        let current = self.frames.iter().map(|f| f.t).filter(|t| *t <= now).max().unwrap_or(now).max(now - 420);
        let ahead: Vec<(i64, bool)> =
            self.frames.iter().filter(|f| f.t >= current).map(|f| (f.t, self.rain_at(f, p) >= 0.1)).collect();
        // Fresh pictures and at least an hour of forecast.
        let (first, last) = (ahead.first()?.0, ahead.last()?.0);
        if last < now + 3000 || first > now + 900 {
            return None;
        }
        let wet: Vec<i64> = ahead.iter().filter(|a| a.1).map(|a| a.0).collect();
        let Some(&start) = wet.first() else { return Some(Outlook::Dry) };
        // Dry from the picture after `t`.
        let dry_from = |t: i64| ahead.iter().map(|a| a.0).find(|a| *a > t);
        let gap = wet.windows(2).find_map(|w| dry_from(w[0]).filter(|d| w[1] - d >= DRY).map(|d| (d, w[1])));
        let (until, again) = match gap {
            Some((end, next)) => (End::At(end), Some(next)),
            None => (end(dry_from(wet[wet.len() - 1]), last, hours), None),
        };
        Some(Outlook::Rain { from: (start > first).then_some(start), until, again })
    }
}

/// The end of rain by the radar, whose last picture is `last`: it is dry from
/// `dry` on, or still wet; the forecast's `hours` tell what comes then.
fn end(dry: Option<i64>, last: i64, hours: &[Hour]) -> End {
    if let Some(t) = dry.filter(|t| last - t >= DRY) {
        return End::At(t);
    }
    // An hour that is mostly before the last picture may have been wet only
    // by the rain that is over.
    let least = if dry.is_some() { DRY } else { 1 };
    let after = hours.iter().skip_while(|h| h.t - last < least);
    match (after.take_while(|h| h.rain >= 0.1).last(), dry) {
        // It ends with the last of the wet hours, if the forecast goes on.
        (Some(h), _) if hours.last().is_some_and(|l| l.t > h.t) => End::About(h.t),
        (None, Some(t)) => End::At(t),
        // The forecast does not know of this rain.
        _ => End::After(last),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    /// The day's hours as Bright Sky gives them.
    fn dwd(day: i64, hours: std::ops::Range<i64>, f: impl Fn(i64, &mut Value)) -> Vec<Value> {
        hours
            .map(|h| {
                let mut v = json!({"timestamp": format!("2026-02-{:02}T{h:02}:00:00+01:00", day),
                    "temperature": 2.0 + h as f64 / 4.0, "precipitation": 0.0, "condition": "dry", "cloud_cover": 20,
                    "wind_speed": 10.0, "wind_gust_speed": 20.0, "wind_direction": 90, "sunshine": 0,
                    "precipitation_probability": null});
                f(h, &mut v);
                v
            })
            .collect()
    }

    #[test]
    fn the_weather_services_own_forecast_is_read() {
        let mut all = dwd(10, 0..24, |h, v| match h {
            // The night before's.
            0 => v["precipitation"] = json!(9.0),
            13 => {
                v["sunshine"] = json!(45);
                v["wind_speed"] = json!(31.0);
                v["wind_direction"] = json!(270);
                v["relative_humidity"] = json!(70);
            }
            _ => {}
        });
        all.extend(dwd(11, 0..24, |h, v| {
            if (8..12).contains(&h) {
                v["precipitation"] = json!([0.4, 3.0, 1.0, 0.0][h as usize - 8]);
                v["condition"] = json!(["rain", "rain", "snow", "rain"][h as usize - 8]);
                v["precipitation_probability"] = json!(60 + h);
                v["cloud_cover"] = json!(100);
            }
        }));
        // The last day only begins.
        all.extend(dwd(12, 0..5, |_, _| {}));
        let now = parse_iso("2026-02-10T13:20:00+01:00", german).unwrap();
        let w = parse_dwd(&json!({"weather": &all}), 51.31, 9.48, now).unwrap();
        assert_eq!((w.dwd, w.offset, w.hours.len(), w.days.len()), (true, 3600, 53, 2));
        let n = w.now.unwrap();
        assert_eq!((n.temp, n.code, n.day, n.humidity, n.wind_from), (5.25, 1, true, Some(70.0), Some(270.0)));
        let d = &w.days[0];
        assert_eq!((d.min, d.max, d.rain, d.code, d.chance), (2.0, 7.75, 0.0, 1, None));
        assert_eq!((d.sunshine, d.wind, d.gusts, d.wind_from), (Some(0.75), Some(31.0), Some(20.0), Some(270.0)));
        assert_eq!(stamp(d.t, 3600), stamp(parse_iso("2026-02-10T00:00:00+01:00", german).unwrap(), 3600));
        let d = &w.days[1];
        assert_eq!((d.code, d.chance), (73, Some(71.0)));
        assert!((d.rain - 4.4).abs() < 1e-3 && (d.snow - 0.7).abs() < 1e-3, "{d:?}");
        // Likely rain without an amount is a cloudy hour.
        assert_eq!(w.hours[24 + 11].code, 3);
        assert_eq!(w.hours[24 + 9].code, 63);
        assert!(!w.hours[2].day && w.hours[12].day);
        assert!(parse_dwd(&json!({"weather": []}), 51.31, 9.48, now).is_err());
        // Measured on a mountain, but for one value: the forecast's.
        for (i, h) in all.iter_mut().enumerate() {
            h["source_id"] = json!(if i < 14 { 1 } else { 2 });
        }
        all[12]["fallback_source_ids"] = json!({"temperature": 3});
        let sources = json!([{"id": 1, "height": 1200.0, "observation_type": "synop"},
                             {"id": 2, "height": 200.0, "observation_type": "forecast"},
                             {"id": 3, "height": 250.0, "observation_type": "current"}]);
        let w = parse_dwd(&json!({"weather": all, "sources": sources}), 51.31, 9.48, now).unwrap();
        let n = w.now.unwrap();
        assert_eq!((n.temp, n.wind, n.wind_from), (5.5, Some(10.0), Some(90.0)));
        assert_eq!((w.hours[12].temp, w.hours[13].temp, w.hours[15].temp), (5.0, 5.5, 5.75));
        assert!(dwd_url(51.31, 9.48, 8, now).ends_with("&date=2026-02-10&last_date=2026-02-18&tz=Europe/Berlin"));
    }

    #[test]
    fn the_sun_rises_and_sets() {
        // As almanacs have it for Greenwich (UTC), to two minutes.
        for (date, rise, set) in [("2026-06-21", "03:43", "20:21"), ("2026-12-21", "08:04", "15:53")] {
            let at = |time: &str| parse_iso(&format!("{date}T{time}:00Z"), |_| 0).unwrap();
            let (r, s) = sun(at("00:00") / 86_400, 51.48, 0.0).unwrap();
            assert!((r - at(rise)).abs() <= 120 && (s - at(set)).abs() <= 120, "{date}: {r} {s}");
        }
        // Midsummer in the far north.
        assert_eq!(sun(20_625, 70.0, 25.0), None);
    }

    #[test]
    fn a_forecast_is_read() {
        let v = json!({
            "utc_offset_seconds": 3600,
            "current": {"time": 1_772_285_400, "temperature_2m": 7.4, "apparent_temperature": 4.1, "is_day": 1,
                        "relative_humidity_2m": 81, "weather_code": 61, "wind_speed_10m": 14.2,
                        "wind_direction_10m": 250, "wind_gusts_10m": 33.0, "pressure_msl": 1009.8},
            "hourly": {"time": [1_772_233_200, 1_772_236_800], "temperature_2m": [5.0, null],
                       "precipitation": [0.4, 0.0], "precipitation_probability": [80, 10], "snowfall": [0.0, 0.0],
                       "weather_code": [61, 3], "is_day": [0, 0]},
            "daily": {"time": [1_772_233_200], "weather_code": [63], "temperature_2m_max": [9.1],
                      "temperature_2m_min": [3.9], "precipitation_sum": [6.2], "precipitation_probability_max": [90],
                      "snowfall_sum": [0.0], "sunshine_duration": [7200.0], "sunrise": [1_772_259_600],
                      "sunset": [0], "uv_index_max": [1.8], "wind_speed_10m_max": [22.0],
                      "wind_gusts_10m_max": [48.0], "wind_direction_10m_dominant": [240]}
        });
        let w = parse_forecast(&v).unwrap();
        assert_eq!(w.offset, 3600);
        let n = w.now.unwrap();
        assert_eq!((n.temp, n.code, n.day, n.wind_from), (7.4, 61, true, Some(250.0)));
        // An hour without a temperature is left out.
        assert_eq!(w.hours.len(), 1);
        assert!(!w.hours[0].day);
        let d = &w.days[0];
        assert_eq!((d.min, d.max, d.sunshine, d.sunset), (3.9, 9.1, Some(2.0), None));
        assert!(parse_forecast(&json!({"error": true, "reason": "Latitude"})).unwrap_err().0.contains("Latitude"));
        assert!(parse_forecast(&json!({})).is_err());
    }

    #[test]
    fn warnings_are_sorted_and_not_shouted() {
        let a = |sev: &str, ev: &str, onset: &str, kind: &str| {
            json!({"status": "actual", "severity": sev, "event_de": ev, "event_en": "wind gusts", "onset": onset,
                   "expires": "2026-02-28T20:00:00+00:00", "response_type": kind, "description_de": "Text",
                   "instruction_de": null})
        };
        let v = json!({"alerts": [
            a("minor", "WINDBÖEN", "2026-02-28T10:00:00+00:00", "prepare"),
            a("severe", "SCHWERES GEWITTER mit ORKANBÖEN", "2026-02-28T12:00:00+00:00", "prepare"),
            a("minor", "WINDBÖEN", "2026-02-28T10:00:00+00:00", "prepare"),
            a("moderate", "FROST", "2026-02-28T12:00:00+00:00", "allclear"),
        ]});
        let w = parse_warnings(&v);
        assert_eq!(w.len(), 2);
        assert_eq!((w[0].level, w[1].level), (3, 1));
        assert_eq!(w[1].event, ["Wind gusts", "Windböen"]);
        assert_eq!(sentence("STARKES GEWITTER UND STURMBÖEN"), "Starkes Gewitter und Sturmböen");
        assert_eq!(w[1].advice[1], "");
        assert!(parse_warnings(&json!({"detail": "outside"})).is_empty());
    }

    fn packed(cells: &[u16]) -> String {
        let raw: Vec<u8> = cells.iter().flat_map(|c| c.to_le_bytes()).collect();
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        z.write_all(&raw).unwrap();
        base64::engine::general_purpose::STANDARD.encode(z.finish().unwrap())
    }

    #[test]
    fn radar_pictures_are_unpacked_and_tell_when_rain_comes() {
        let p = map::grid(50.0, 10.0);
        let (x, y) = (p.0 as usize, p.1 as usize);
        let frame = |t: &str, rain: u16| {
            let cells = [rain; 25];
            json!({"timestamp": t, "source": "RADOLAN::RV::2026-02-28T13:30:00+00:00", "precipitation_5": packed(&cells)})
        };
        let pictures = |rain: &[u16]| {
            let frames: Vec<Value> = rain
                .iter()
                .enumerate()
                .map(|(i, r)| frame(&format!("2026-02-28T{}:{:02}:00+00:00", 13 + (6 + i) / 12, (6 + i) % 12 * 5), *r))
                .collect();
            parse_radar(&json!({"radar": frames, "bbox": [y - 2, x - 2, y + 2, x + 2]})).unwrap()
        };
        let now = 1_772_285_400; // 13:30 UTC
        let mut rain = vec![0u16; 13];
        let r = pictures(&rain);
        assert_eq!((r.width, r.height, r.frames.len()), (5, 5, 13));
        assert!(!r.frames[0].forecast && r.frames[1].forecast);
        assert_eq!(r.outlook(&[], 50.0, 10.0, now), Some(Outlook::Dry));
        rain[4..].fill(10); // 1.2 mm/h
        let r = pictures(&rain);
        let until = End::After(now + 3600);
        let from = Some(now + 1200);
        assert_eq!(r.outlook(&[], 50.0, 10.0, now), Some(Outlook::Rain { from, until, again: None }));
        assert!((r.rain_at(&r.frames[5], p) - 1.2).abs() < 0.05);
        rain[..4].fill(10);
        assert_eq!(
            pictures(&rain).outlook(&[], 50.0, 10.0, now),
            Some(Outlook::Rain { from: None, until, again: None })
        );
        // Pictures of this morning say nothing about now.
        assert_eq!(pictures(&rain).outlook(&[], 50.0, 10.0, now + 7200), None);
        let short = json!({"radar": [frame("2026-02-28T13:30:00+00:00", 1)], "bbox": [0, 0, 9, 9]});
        assert!(parse_radar(&short).is_err());
        assert!(parse_radar(&json!({"radar": []})).is_err());
    }

    #[test]
    fn rain_ends_when_it_stays_dry() {
        let p = map::grid(50.0, 10.0);
        let now = 1_772_285_400; // 13:30 UTC
        let min = |m: i64| now + m * 60;
        // Two hours of pictures, wet in the ranges of minutes given; the
        // hours after 14:00, 15:00, … with their mm.
        let pictures = |wet: &[(i64, i64)]| {
            let frames = (0..=24)
                .map(|i| {
                    let v = if wet.iter().any(|w| (w.0..w.1).contains(&(i * 5))) { level(1.0) } else { 0 };
                    Frame { t: min(i * 5), forecast: i > 0, cells: vec![v; 25] }
                })
                .collect();
            Radar { left: p.0 as usize - 2, top: p.1 as usize - 2, width: 5, height: 5, frames }
        };
        let ask = |wet: &[(i64, i64)], mm: &[f32]| {
            let hours: Vec<Hour> = mm
                .iter()
                .enumerate()
                .map(|(i, mm)| Hour { t: min(30 + i as i64 * 60), rain: *mm, ..Hour::default() })
                .collect();
            match pictures(wet).outlook(&hours, 50.0, 10.0, now) {
                Some(Outlook::Rain { from, until, again }) => (from, until, again),
                o => panic!("{o:?}"),
            }
        };
        // A shower to come, and one now, with a break too short to count.
        assert_eq!(ask(&[(20, 45)], &[]), (Some(min(20)), End::At(min(45)), None));
        assert_eq!(ask(&[(0, 20), (45, 60)], &[]), (None, End::At(min(60)), None));
        // Half an hour is time enough, until the next.
        assert_eq!(ask(&[(0, 20), (50, 60)], &[]), (None, End::At(min(20)), Some(min(50))));
        assert_eq!(ask(&[(10, 20), (60, 70), (110, 121)], &[]), (Some(min(10)), End::At(min(20)), Some(min(60))));
        // Over by now (the pictures are of 13:30, 13:35, …).
        let later = |f: i64| pictures(&[(0, 5), (60, 70)]).outlook(&[], 50.0, 10.0, now + f);
        assert!(matches!(later(299), Some(Outlook::Rain { from: None, .. })));
        assert!(matches!(later(300), Some(Outlook::Rain { from: Some(_), .. })));
        // Longer than the pictures (until 15:30): by the hours, until 18:00.
        let wet = [0.4, 1.0, 1.0, 0.8, 0.1, 0.0, 2.0];
        assert_eq!(ask(&[(0, 121)], &wet), (None, End::About(min(270)), None));
        assert_eq!(ask(&[(60, 121)], &wet), (Some(min(60)), End::About(min(270)), None));
        // Dry for the last ten minutes only, and the forecast says more.
        assert_eq!(ask(&[(0, 110)], &wet), (None, End::About(min(270)), None));
        assert_eq!(ask(&[(0, 110)], &[0.4, 1.0, 0.0, 0.0]), (None, End::At(min(110)), None));
        // Dry for half an hour: what comes later is another rain.
        assert_eq!(ask(&[(0, 90)], &wet), (None, End::At(min(90)), None));
        // The forecast does not know of the rain, or ends in it.
        assert_eq!(ask(&[(0, 121)], &[0.0; 9]), (None, End::After(min(120)), None));
        assert_eq!(ask(&[(0, 121)], &[1.0; 4]), (None, End::After(min(120)), None));
    }

    #[test]
    fn levels_keep_ratios() {
        assert_eq!(level(0.0), 0);
        for v in [0.12, 1.0, 5.0, 60.0, 300.0] {
            assert!((strength(level(v) as f32) / v - 1.0).abs() < 0.03, "{v}");
        }
        assert!(
            radar_url(50.0, 10.0, 300, 1_772_285_555).contains("date=2026-02-28T12:30Z&last_date=2026-02-28T15:30Z")
        );
    }
}
