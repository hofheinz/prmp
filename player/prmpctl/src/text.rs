//! Reading answers and writing them for people.

use crate::times::fmt_time;
use anyhow::Context;
use serde_json::Value;
use std::path::Path;

/// A text, "?" if there is none.
pub fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("?")
}

/// The list at `key`, empty if there is none.
pub fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v[key].as_array().map(Vec::as_slice).unwrap_or_default()
}

/// The list at `key`; if it is empty, `none` is said.
pub fn list_or<'a>(v: &'a Value, key: &str, none: &str) -> &'a [Value] {
    let l = list(v, key);
    if l.is_empty() {
        println!("{none}");
    }
    l
}

/// The texts of the list at `key`.
pub fn texts<'a>(v: &'a Value, key: &str) -> Vec<&'a str> {
    list(v, key).iter().filter_map(Value::as_str).collect()
}

/// Unix seconds as local date and time, "-" for none.
pub fn when(t: &Value) -> String {
    t.as_i64().map_or_else(|| "-".into(), fmt_time)
}

/// "12.3 GB".
pub fn gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1e9)
}

/// The one of `list` meant by `key`: its id, or its name.
pub fn find<'a>(list: &'a [Value], key: &str, what: &str) -> anyhow::Result<&'a Value> {
    list.iter()
        .find(|x| x["id"].to_string().trim_matches('"') == key)
        .or_else(|| list.iter().find(|x| x["name"].as_str().is_some_and(|n| n.to_lowercase() == key.to_lowercase())))
        .with_context(|| format!("no {what} \"{key}\""))
}

pub fn read(file: &Path) -> anyhow::Result<Vec<u8>> {
    std::fs::read(file).with_context(|| format!("cannot read {}", file.display()))
}

pub fn write(file: &Path, data: impl AsRef<[u8]>) -> anyhow::Result<()> {
    std::fs::write(file, data).with_context(|| format!("cannot write {}", file.display()))
}

#[derive(Clone, Copy, PartialEq, clap::ValueEnum)]
pub enum OnOff {
    On,
    Off,
}

impl From<OnOff> for bool {
    fn from(o: OnOff) -> bool {
        o == OnOff::On
    }
}

impl From<OnOff> for Value {
    fn from(o: OnOff) -> Value {
        bool::from(o).into()
    }
}

/// A `clap::ValueEnum`'s value as it is written, with `_` as in the player's
/// interface.
pub fn word<T: clap::ValueEnum>(v: T) -> String {
    v.to_possible_value().map(|v| v.get_name().replace('-', "_")).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn finding() {
        let l = [json!({"id": 1, "name": "Küche"}), json!({"id": "sea", "name": "1"})];
        assert_eq!(find(&l, "1", "room").unwrap()["name"], "Küche", "an id before a name");
        assert_eq!(find(&l, "KÜCHE", "room").unwrap()["id"], 1);
        assert_eq!(find(&l, "sea", "palette").unwrap()["name"], "1");
        assert_eq!(find(&l, "x", "palette").unwrap_err().to_string(), "no palette \"x\"");
    }

    #[test]
    fn lists() {
        let v = json!({"a": ["x", 1, "y"]});
        assert_eq!((texts(&v, "a"), list(&v, "b").len()), (vec!["x", "y"], 0));
    }
}
