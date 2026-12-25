//! Fuel prices, read from Tankerkönig (prices of the German market
//! transparency unit for fuels).

use crate::weather::Unreadable;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A kind of fuel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fuel {
    /// Petrol with up to 5 % ethanol.
    #[default]
    E5,
    /// Petrol with up to 10 % ethanol.
    E10,
    /// Diesel.
    Diesel,
}

impl Fuel {
    /// Its name on the price board.
    pub fn name(self) -> &'static str {
        match self {
            Fuel::E5 => "Super E5",
            Fuel::E10 => "Super E10",
            Fuel::Diesel => "Diesel",
        }
    }
}

/// A filling station.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Station {
    /// The brand, or the name without one.
    pub brand: String,
    /// Street and number.
    pub street: String,
    /// The town.
    pub town: String,
    /// Latitude.
    pub lat: f64,
    /// Longitude.
    pub lon: f64,
    /// Distance from the place asked for, km.
    pub km: f32,
    /// Whether it is open now.
    pub open: bool,
    /// Prices in thousandths of a euro: E5, E10, diesel.
    pub prices: [Option<u32>; 3],
}

impl Station {
    /// The price of a fuel.
    pub fn price(&self, f: Fuel) -> Option<u32> {
        self.prices[f as usize]
    }
}

/// The address of the stations within `km` of a place. The answer must not
/// be asked for more than once in five minutes.
pub fn stations_url(lat: f64, lon: f64, km: f32, key: &str) -> String {
    format!(
        "https://creativecommons.tankerkoenig.de/json/list.php?lat={lat}&lng={lon}&rad={}&sort=dist&type=all&apikey={key}",
        km.clamp(1.0, 25.0)
    )
}

/// Whether this looks like a key of the service (a UUID).
pub fn is_key(key: &str) -> bool {
    key.len() == 36
        && key.char_indices().all(|(i, c)| if [8, 13, 18, 23].contains(&i) { c == '-' } else { c.is_ascii_hexdigit() })
}

/// Read the answer to [`stations_url`]; the message of the service if it
/// refuses (a wrong key, for example).
pub fn parse_stations(v: &Value) -> Result<Vec<Station>, Unreadable> {
    if v["ok"].as_bool() != Some(true) {
        return Err(Unreadable(format!("Tankerkönig: {}", v["message"].as_str().unwrap_or("no answer"))));
    }
    let text = |v: &Value| match v {
        Value::String(s) => s.trim().to_owned(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    };
    let price = |v: &Value| v.as_f64().filter(|p| (0.2..9.0).contains(p)).map(|p| (p * 1000.0).round() as u32);
    let stations = v["stations"].as_array().into_iter().flatten().filter_map(|s| {
        let brand = Some(text(&s["brand"])).filter(|b| !b.is_empty()).unwrap_or_else(|| text(&s["name"]));
        let street = [text(&s["street"]), text(&s["houseNumber"])].join(" ");
        Some(Station {
            brand: readable(&brand),
            street: readable(street.trim()),
            town: readable(&text(&s["place"])),
            lat: s["lat"].as_f64()?,
            lon: s["lng"].as_f64()?,
            km: s["dist"].as_f64().unwrap_or(0.0) as f32,
            open: s["isOpen"].as_bool() == Some(true),
            prices: [price(&s["e5"]), price(&s["e10"]), price(&s["diesel"])],
        })
    });
    Ok(stations.collect())
}

/// Names given in capitals, in ordinary letters; brands of up to four
/// letters stay as they are.
fn readable(t: &str) -> String {
    let word = |w: &str| {
        let letters = w.chars().filter(|c| c.is_alphabetic()).count();
        if letters > 4 && w.chars().filter(|c| c.is_alphabetic()).all(|c| c.is_uppercase() || c == 'ß') {
            let mut start = true;
            w.chars()
                .flat_map(|c| {
                    let out: Vec<char> = if start { vec![c] } else { c.to_lowercase().collect() };
                    start = !c.is_alphabetic();
                    out
                })
                .collect()
        } else {
            w.to_owned()
        }
    };
    t.split_whitespace().map(word).collect::<Vec<String>>().join(" ")
}

/// The stations with a price for `f`, the cheapest first; those closed now
/// at the end.
pub fn by_price(stations: &[Station], f: Fuel) -> Vec<&Station> {
    let mut l: Vec<&Station> = stations.iter().filter(|s| s.price(f).is_some()).collect();
    l.sort_by(|a, b| (!a.open, a.price(f)).cmp(&(!b.open, b.price(f))).then(a.km.total_cmp(&b.km)));
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn stations_are_read_and_sorted_by_price() {
        let s = |brand: &str, e5: Value, open: bool, km: f64| {
            json!({"name": "Tankstelle Beispiel", "brand": brand, "street": "MUSTERSTRAßE", "houseNumber": "2",
                   "postCode": 12345, "place": "BEISPIELSTADT", "lat": 50.0, "lng": 10.0, "dist": km, "isOpen": open,
                   "e5": e5, "e10": false, "diesel": 1.559})
        };
        let v = json!({"ok": true, "stations": [
            s("ARAL", json!(1.739), true, 1.0), s("", json!(1.699), true, 2.0), s("Jet", json!(1.599), false, 3.0),
            s("Shell", json!(null), true, 0.5), s("Esso", json!(1.699), true, 0.7)
        ]});
        let all = parse_stations(&v).unwrap();
        assert_eq!(all[0].street, "Musterstraße 2");
        assert_eq!((all[0].brand.as_str(), all[1].brand.as_str()), ("ARAL", "Tankstelle Beispiel"));
        assert_eq!(all[0].prices, [Some(1739), None, Some(1559)]);
        let l: Vec<&str> = by_price(&all, Fuel::E5).iter().map(|s| s.brand.as_str()).collect();
        assert_eq!(l, ["Esso", "Tankstelle Beispiel", "ARAL", "Jet"]);
        assert!(by_price(&all, Fuel::E10).is_empty());
        let e = parse_stations(&json!({"ok": false, "message": "apikey nicht angegeben"})).unwrap_err();
        assert!(e.0.contains("apikey"));
    }

    #[test]
    fn keys_are_checked_before_they_are_used() {
        assert!(is_key("00000000-0000-0000-0000-000000000002"));
        assert!(!is_key("00000000-0000-0000-0000-00000000000&"));
        assert!(!is_key("abc"));
        assert!(!is_key("0000000000000-0000-0000-0000-000000000"));
    }
}
