//! `prmpctl keys`, `do` and `press`: the keys of remote controls (API.md,
//! `/keys`).

use crate::client::Player;
use crate::text::{list, s, texts};
use anyhow::{Context, bail};
use serde_json::{Value, json};

#[derive(clap::Subcommand)]
pub enum Cmd {
    /// List the keys that are assigned to something.
    List,
    /// List the names of keys. Other keys have the names Linux or the TV
    /// gives them: `prmpctl keys learn` says which.
    Names,
    /// List what keys can do; with an action, what it can be given: the
    /// channels, playlists, scenes and so on.
    Actions { action: Option<String> },
    /// Wait for a key on a remote control and say what it is called; hold
    /// it down for the name of the long press. With an action: assign it,
    /// e.g. `prmpctl keys learn channel:Arte`.
    Learn {
        action: Option<String>,
        /// Seconds to wait for the key.
        #[arg(long, default_value_t = 30, value_parser = clap::value_parser!(u8).range(1..=60))]
        wait: u8,
    },
    /// Assign a key to an action, e.g. `prmpctl keys set red zoom`; with
    /// `_long` behind the key for holding it down: `mute_long tv_off`.
    /// The action `none` switches a key off; `usual` gives it its own
    /// function where the configuration says something else.
    Set { key: String, action: String },
    /// Forget what was assigned to a key in the app or with prmpctl.
    Reset { key: String },
    /// Show or set the waiting times, in seconds.
    Times {
        /// The digits of a channel number wait this long for more.
        #[arg(long)]
        number_wait: Option<f64>,
        /// A key held this long is a long press.
        #[arg(long)]
        long_press: Option<f64>,
    },
}

/// Everything about the keys, in English.
const KEYS: &str = "/keys?lang=en";

fn assign(p: &Player, key: &str, action: Option<&str>) -> anyhow::Result<String> {
    p.put(KEYS, json!({"assign": {key: action}})).map(|r| changed(&r))
}

pub fn run(p: &Player, cmd: Cmd) -> anyhow::Result<()> {
    match cmd {
        Cmd::List => {
            let r = p.get(KEYS)?;
            print!("{}", assigned(&r));
            if r["tv"] == false {
                println!("The TV's remote is not listened to ([cec] remote_keys).");
            }
            for name in texts(&r, "remotes") {
                println!("Connected: {name}");
            }
        }
        Cmd::Names => {
            for k in list(&p.get(KEYS)?, "keys") {
                println!("{:<14} {}", s(&k["name"]), s(&k["text"]));
            }
        }
        Cmd::Actions { action: None } => print!("{}", actions(&p.get(KEYS)?)),
        Cmd::Actions { action: Some(a) } => print!("{}", one_action(&p.get(KEYS)?, &a)?),
        Cmd::Learn { action, wait } => {
            if let Some(a) = &action {
                // Wrong ones are better known before a key is pressed.
                find(&p.get(KEYS)?, a)?;
            }
            println!("Press a key on the remote control, or hold it down ({wait} s) …");
            let r = p.post("/keys/learn?lang=en", json!({"wait": wait}))?;
            let Some(key) = r["key"].as_str() else {
                bail!(
                    "no key came. The player's log names the remote controls it has (\"remote control … connected\")"
                );
            };
            println!("{key}  ({}, from {})", s(&r["key_text"]), r["remote"].as_str().unwrap_or("the TV's remote"));
            match (action, r["text"].as_str()) {
                (Some(a), _) => print!("{}", assign(p, key, Some(&a))?),
                (None, Some(t)) => println!("Does: {t}"),
                (None, None) => println!("Not assigned. `prmpctl keys set {key} ACTION` gives it a function."),
            }
        }
        Cmd::Set { key, action } => print!("{}", assign(p, &key, Some(&action))?),
        Cmd::Reset { key } => print!("{}", assign(p, &key, None)?),
        Cmd::Times { number_wait, long_press } => {
            let r = if number_wait.is_some() || long_press.is_some() {
                p.put(KEYS, json!({"number_wait": number_wait, "long_press": long_press}))?
            } else {
                p.get(KEYS)?
            };
            println!("The digits of a channel number wait {} s for more.", r["number_wait"]);
            println!("A key held for {} s is a long press.", r["long_press"]);
        }
    }
    Ok(())
}

/// Press a key as a remote control would.
pub fn press(p: &Player, key: &str) -> anyhow::Result<()> {
    p.post("/keys/press", json!({"key": key})).map(|_| ())
}

/// Do an action.
pub fn act(p: &Player, action: &str) -> anyhow::Result<()> {
    p.post("/keys/do", json!({"action": action})).map(|_| ())
}

fn line(a: &Value) -> String {
    let by = if a["by"] == "config" { "  [configuration]" } else { "" };
    format!("{:<18} {:<24} {}{by}\n", s(&a["key"]), s(&a["action"]), s(&a["text"]))
}

fn assigned(r: &Value) -> String {
    let list: String = list(r, "assigned").iter().map(line).collect();
    if list.is_empty() { "All keys do what they always do.\n".into() } else { list }
}

/// What the keys just changed do now.
fn changed(r: &Value) -> String {
    let now = |key: &Value| {
        let a = list(r, "assigned").iter().find(|a| a["key"] == *key);
        a.map_or_else(|| format!("{:<18} as usual\n", s(key)), line)
    };
    list(r, "changed").iter().map(now).collect()
}

/// How an action is written: `seek_back[:NUMBER]`, `channel:NAME`.
fn written(a: &Value) -> String {
    let v = &a["value"];
    let what = match v["kind"].as_str() {
        None => return s(&a["name"]).to_string(),
        Some("number") => "NUMBER",
        Some(_) => "NAME",
    };
    if v["needed"] == true { format!("{}:{what}", s(&a["name"])) } else { format!("{}[:{what}]", s(&a["name"])) }
}

fn actions(r: &Value) -> String {
    let mut out = String::new();
    for g in list(r, "groups") {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&format!("{}\n", s(&g["text"])));
        for a in list(r, "actions").iter().filter(|a| a["group"] == g["name"]) {
            let off = if a["available"] == false { "  [not switched on]" } else { "" };
            out.push_str(&format!("  {:<26} {}{off}\n", written(a), s(&a["list"])));
        }
    }
    out.push_str("\n`prmpctl keys actions ACTION` lists the names or numbers an action can be given.\n");
    out
}

/// The action that `given` (perhaps with a value) names.
fn find<'a>(r: &'a Value, given: &str) -> anyhow::Result<&'a Value> {
    let name = given.split(':').next().unwrap_or_default().trim();
    list(r, "actions")
        .iter()
        .find(|a| s(&a["name"]).eq_ignore_ascii_case(name))
        .with_context(|| format!("no action \"{name}\" (`prmpctl keys actions` lists them)"))
}

fn one_action(r: &Value, given: &str) -> anyhow::Result<String> {
    let a = find(r, given)?;
    let mut out = format!("{}  {}\n", written(a), s(&a["list"]));
    let v = &a["value"];
    match v["kind"].as_str() {
        Some("number") => {
            out.push_str(format!("NUMBER: from {} to {} {}", v["min"], v["max"], s(&v["unit"])).trim_end());
            if let Some(u) = v["usual"].as_i64() {
                out.push_str(&format!(", {u} without one"));
            }
            out.push('\n');
        }
        Some(_) => {
            if v["needed"] == false {
                out.push_str(&format!("  {:<26} {}\n", s(&a["name"]), s(&a["text"])));
            }
            let list = list(&r["choices"], s(&v["of"]));
            if list.is_empty() {
                out.push_str("There is nothing to choose from now.\n");
            }
            for c in list {
                let (value, text) = (s(&c["value"]), s(&c["text"]));
                let text = if text == value { String::new() } else { format!("  ({text})") };
                out.push_str(&format!("  {}:{value}{text}\n", s(&a["name"])));
            }
            if list.iter().any(|c| s(&c["value"]).contains(' ')) {
                out.push_str("In a command, put quotes around names with spaces: \"channel:My channel\".\n");
            }
        }
        None => {}
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer() -> Value {
        json!({
            "assigned": [
                {"key": "red", "action": "channel:Arte", "text": "Channel Arte", "by": "app"},
                {"key": "mute_long", "action": "tv_off", "text": "Switch the TV off", "by": "config"},
            ],
            "changed": ["mute_long", "blue"],
            "groups": [{"name": "playback", "text": "Playback"}, {"name": "tv", "text": "Live TV and radio"}],
            "actions": [
                {"name": "play", "group": "playback", "text": "Play", "list": "Play", "value": null, "available": true},
                {"name": "seek_back", "group": "playback", "text": "Jump back", "list": "Jump back", "available": true,
                 "value": {"kind": "number", "usual": 10, "min": 1, "max": 3600, "unit": "s", "needed": false}},
                {"name": "channel", "group": "tv", "text": "Go to a channel", "list": "Go to a channel", "available": false,
                 "value": {"kind": "name", "of": "channel", "needed": true}},
                {"name": "web", "group": "tv", "text": "Open the last web page", "list": "Open a web page",
                 "available": true, "value": {"kind": "name", "of": "web", "needed": false}},
            ],
            "choices": {"web": [{"value": "Probe", "text": "Probe"}], "channel": [{"value": "Arte", "text": "12  Arte"}, {"value": "7", "text": "7  Probe"}]},
        })
    }

    #[test]
    fn keys_and_what_they_do() {
        let r = answer();
        let list = assigned(&r);
        assert!(list.starts_with("red ") && list.contains("channel:Arte") && list.contains("[configuration]"));
        let now = changed(&r);
        assert!(now.contains("Switch the TV off") && now.ends_with("blue               as usual\n"), "{now}");
        assert_eq!(assigned(&json!({"assigned": []})), "All keys do what they always do.\n");
    }

    #[test]
    fn the_actions() {
        let r = answer();
        let list = actions(&r);
        assert!(list.contains("seek_back[:NUMBER]") && list.contains("channel:NAME"));
        assert!(list.contains("Go to a channel  [not switched on]"), "{list}");
        let c = one_action(&r, "channel").unwrap();
        assert!(c.contains("channel:Arte  (12  Arte)") && c.contains("channel:7  (7  Probe)"), "{c}");
        assert!(list.contains("web[:NAME]                 Open a web page"), "{list}");
        let w = one_action(&r, "web").unwrap();
        assert!(w.contains("Open the last web page") && w.contains("web:Probe"), "{w}");
        assert!(one_action(&r, "seek_back:30").unwrap().contains("from 1 to 3600 s, 10 without one"));
        assert!(find(&r, "chanel:Arte").is_err());
    }
}
