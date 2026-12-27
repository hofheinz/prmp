//! The keys of remote controls over the interface (0.8.47): what they do,
//! what they can do, assigning them, finding out what a key is called, and
//! doing an action from here. Also on the admin socket, for `prmpctl`.

use super::*;
use crate::actions::{self, Do, Value as Given};
use crate::keys::{KNOWN, Press, Slot};
use crate::screen_guide::Lang;
use std::collections::BTreeMap;
use std::time::Duration;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/keys", get(list).put(assign))
        .route("/keys/learn", post(learn))
        .route("/keys/press", post(press))
        .route("/keys/do", post(act))
}

#[derive(Deserialize)]
struct Asked {
    lang: Option<String>,
}

impl Asked {
    /// The language asked for, else the one on the TV.
    fn lang(&self, app: &AppState) -> Lang {
        match self.lang.as_deref() {
            Some(l) if l.starts_with("de") => Lang::De,
            Some(_) => Lang::En,
            None => app.player.words_lang(),
        }
    }
}

fn overview(app: &AppState, lang: Lang) -> Value {
    let p = &app.player;
    let i = usize::from(lang == Lang::De);
    let assigned: Vec<Value> = p
        .keys_assigned()
        .into_iter()
        .map(|a| {
            json!({
                "key": a.slot.name(),
                "of": a.slot.key.name(),
                "long": a.slot.long,
                "key_text": a.slot.text(lang),
                "of_text": a.slot.key.text(lang),
                "action": a.act.name(),
                "text": p.act_text(&a.act, lang),
                "by": if a.by_app { "app" } else { "config" },
            })
        })
        .collect();
    let mut choices = serde_json::Map::new();
    let list: Vec<Value> = actions::ACTIONS
        .iter()
        .map(|a| {
            let value = match a.value {
                Given::None => Value::Null,
                Given::Number { usual, min, max, unit } => json!({
                    "kind": "number", "usual": usual, "min": min, "max": max, "unit": unit,
                    "needed": usual.is_none() && a.name != "teletext",
                }),
                Given::Name { what, needed } => {
                    choices.entry(what.name()).or_insert_with(|| {
                        let named = |(value, text)| json!({"value": value, "text": text});
                        p.choices(what, lang).into_iter().map(named).collect::<Vec<_>>().into()
                    });
                    json!({"kind": "name", "of": what.name(), "needed": needed})
                }
            };
            let named = |(name, text)| json!({"name": name, "text": text});
            let each = p.each(a, lang).map(|e| e.into_iter().map(named).collect::<Vec<_>>());
            json!({
                "name": a.name, "group": a.group, "text": a.text[i], "list": a.list[i], "with": a.with[i],
                "value": value, "each": each,
                "repeats": a.repeats, "available": p.can(a),
            })
        })
        .collect();
    let groups: Vec<Value> =
        actions::GROUPS.iter().map(|g| json!({"name": g.0, "text": if i == 1 { g.2 } else { g.1 }})).collect();
    let keys: Vec<Value> = KNOWN.iter().map(|k| json!({"name": k.0, "text": if i == 1 { k.3 } else { k.2 }})).collect();
    let mut remotes: Vec<String> = p.keys.remotes.lock().unwrap().values().cloned().collect();
    remotes.dedup();
    let range = |r: std::ops::RangeInclusive<f64>| json!([r.start(), r.end()]);
    json!({
        "assigned": assigned,
        "keys": keys,
        "groups": groups,
        "actions": list,
        "choices": choices,
        "number_wait": p.number_wait().as_secs_f64(),
        "number_wait_range": range(crate::config::NUMBER_WAIT),
        "long_press": p.long_press().as_secs_f64(),
        "long_press_range": range(crate::config::LONG_PRESS),
        "tv": p.takes_tv_keys(),
        "remotes": remotes,
    })
}

async fn list(State(app): State<AppState>, Query(q): Query<Asked>) -> ApiResult {
    let lang = q.lang(&app);
    Ok(Json(blocking(move || Ok(overview(&app, lang))).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AssignReq {
    /// Key → action; null: nothing assigned here any more.
    #[serde(default)]
    assign: BTreeMap<String, Option<String>>,
    number_wait: Option<f64>,
    long_press: Option<f64>,
}

async fn assign(State(app): State<AppState>, Query(q): Query<Asked>, b: Bytes) -> ApiResult {
    let r: AssignReq = body_req(&b)?;
    let changed = app.player.keys_assign(&r.assign, r.number_wait, r.long_press)?;
    let lang = q.lang(&app);
    let mut v = blocking(move || Ok(overview(&app, lang))).await?;
    v["changed"] = changed.into();
    Ok(Json(v))
}

/// Longest wait for a key, in seconds.
const LEARN_S: u64 = 60;

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct LearnReq {
    /// Seconds to wait for a key (1 to [`LEARN_S`], 30 unless given).
    wait: Option<u64>,
}

/// The next key pressed on a remote control; `key` null: none came.
async fn learn(State(app): State<AppState>, Query(q): Query<Asked>, b: Bytes) -> ApiResult {
    let r: LearnReq = body(&b)?;
    let lang = q.lang(&app);
    let wait = Duration::from_secs(r.wait.unwrap_or(30).clamp(1, LEARN_S));
    let Some(Press { slot, from, .. }) = app.player.key_learn(wait).await else {
        return Ok(Json(json!({"key": null})));
    };
    let now = app.player.keys_assigned().into_iter().find(|a| a.slot == slot);
    Ok(Json(json!({
        "key": slot.name(),
        "of": slot.key.name(),
        "long": slot.long,
        "key_text": slot.text(lang),
        "of_text": slot.key.text(lang),
        "remote": from,
        "action": now.as_ref().map(|a| a.act.name()),
        "text": now.as_ref().map(|a| app.player.act_text(&a.act, lang)),
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PressReq {
    key: String,
}

/// As if a key were pressed on a remote control of the player's own.
async fn press(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: PressReq = body_req(&b)?;
    let slot = Slot::parse(&r.key).ok_or_else(|| ApiError::bad(format!("no key \"{}\"", r.key)))?;
    app.player.key_press(Press { slot, from: Some("the interface".into()), again: false }).await;
    ok()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DoReq {
    action: String,
}

/// Do an action.
async fn act(State(app): State<AppState>, b: Bytes) -> ApiResult {
    let r: DoReq = body_req(&b)?;
    let d = Do::parse(&r.action).map_err(ApiError::bad)?;
    app.player.remote_do(&d).await?;
    Ok(Json(app.player.status()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests() {
        let r: AssignReq =
            serde_json::from_str(r#"{"assign": {"red": "zoom", "blue": null}, "number_wait": 3}"#).unwrap();
        assert_eq!((r.assign["red"].as_deref(), r.assign["blue"].as_deref()), (Some("zoom"), None));
        assert_eq!((r.number_wait, r.long_press), (Some(3.0), None));
        assert!(serde_json::from_str::<AssignReq>(r#"{"assign": {}, "wait": 3}"#).is_err());
    }
}
