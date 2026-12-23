//! Playing and recording from the command line (0.7.6): times and lengths
//! as people write them, channels by number or name, programmes from the
//! guide, and short answers about what plays.

use anyhow::{Context, bail};
use serde_json::{Value, json};
use std::path::PathBuf;

use crate::{percent_encode, request, request_with};

/// Unix time now, in seconds.
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// A local date and time (the player's time zone).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Local {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub min: u32,
    /// 0 = Sunday.
    pub wday: u32,
}

/// `t` in local time.
pub fn local(t: i64) -> Local {
    let tt = t as libc::time_t;
    // SAFETY: an all-zero tm is valid; localtime_r fills it and is thread-safe.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&tt, &mut tm) };
    Local {
        year: tm.tm_year + 1900,
        month: (tm.tm_mon + 1) as u32,
        day: tm.tm_mday as u32,
        hour: tm.tm_hour as u32,
        min: tm.tm_min as u32,
        wday: tm.tm_wday as u32,
    }
}

/// Unix time of a local date and time; a day past the month's end rolls
/// over into the next (as `mktime` does).
pub fn from_local(year: i32, month: u32, day: u32, hour: u32, min: u32) -> anyhow::Result<i64> {
    // SAFETY: an all-zero tm is valid; mktime reads and normalises it.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    tm.tm_year = year - 1900;
    tm.tm_mon = month as i32 - 1;
    tm.tm_mday = day as i32;
    tm.tm_hour = hour as i32;
    tm.tm_min = min as i32;
    tm.tm_isdst = -1;
    let t = unsafe { libc::mktime(&mut tm) };
    if t == -1 {
        bail!("not a valid time");
    }
    Ok(t as i64)
}

/// "Sat 2026-12-14 20:15".
pub fn fmt_time(t: i64) -> String {
    let l = local(t);
    let day = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][l.wday as usize % 7];
    format!("{day} {:04}-{:02}-{:02} {:02}:{:02}", l.year, l.month, l.day, l.hour, l.min)
}

/// "20:15–21:45" with the date before (a second date if it ends another day).
pub fn fmt_span(start: i64, stop: i64) -> String {
    let (a, b) = (local(start), local(stop));
    if (a.year, a.month, a.day) == (b.year, b.month, b.day) {
        format!("{}–{:02}:{:02}", fmt_time(start), b.hour, b.min)
    } else {
        format!("{} – {}", fmt_time(start), fmt_time(stop))
    }
}

/// "HH:MM".
fn parse_hm(s: &str) -> anyhow::Result<(u32, u32)> {
    let (h, m) = s.split_once(':').with_context(|| format!("\"{s}\": a time is written 20:15"))?;
    let (h, m): (u32, u32) = (h.parse()?, m.parse()?);
    if h > 23 || m > 59 {
        bail!("\"{s}\" is no time of day");
    }
    Ok((h, m))
}

/// When something is to happen, written as `now`, `+30m` (from now),
/// `20:15` (the next 20:15: today, or tomorrow once it is past), `today
/// 20:15`, `tomorrow 20:15`, `2026-12-24 20:15` or `24.12.[2026] 20:15`
/// (a date without year: the next one).
pub fn parse_when(s: &str, now: i64) -> anyhow::Result<i64> {
    let s = s.trim().to_lowercase();
    if s == "now" {
        return Ok(now);
    }
    if let Some(r) = s.strip_prefix('+') {
        return Ok(now + parse_length(r)?);
    }
    // "2026-12-24 20:15", also "2026-12-24T20:15".
    let split =
        s.split_once(' ').or_else(|| s.starts_with(|c: char| c.is_ascii_digit()).then(|| s.split_once('t')).flatten());
    let (date, time) = match split {
        Some((d, t)) => (Some(d.trim()), t.trim()),
        None => (None, s.as_str()),
    };
    let (h, m) = parse_hm(time)?;
    let today = local(now);
    let at = |y: i32, mo: u32, d: u32| from_local(y, mo, d, h, m);
    match date {
        None => {
            let t = at(today.year, today.month, today.day)?;
            if t > now { Ok(t) } else { at(today.year, today.month, today.day + 1) }
        }
        Some("today") => at(today.year, today.month, today.day),
        Some("tomorrow") => at(today.year, today.month, today.day + 1),
        Some(d) if d.contains('-') => {
            let p: Vec<&str> = d.split('-').collect();
            let [y, mo, dd] = p[..] else { bail!("\"{d}\": a date is written 2026-12-24 or 24.12.2026") };
            at(y.parse()?, mo.parse()?, dd.parse()?)
        }
        Some(d) if d.contains('.') => {
            let p: Vec<&str> = d.split('.').collect();
            let (dd, mo): (u32, u32) = (p[0].parse()?, p.get(1).context("a date is written 24.12.")?.parse()?);
            match p.get(2).filter(|y| !y.is_empty()) {
                Some(y) => at(y.parse()?, mo, dd),
                None => {
                    let t = at(today.year, mo, dd)?;
                    if t > now { Ok(t) } else { at(today.year + 1, mo, dd) }
                }
            }
        }
        Some(d) => bail!("\"{d}\": a date is written 2026-12-24, 24.12., today or tomorrow"),
    }
}

/// Seconds in `s`: units h, m and s in any combination (`1h30m`, `90s`),
/// a plain number in `unit` seconds.
fn parse_units(s: &str, unit: i64) -> anyhow::Result<i64> {
    let s = s.trim();
    if s.is_empty() {
        bail!("no length given");
    }
    if let Ok(n) = s.parse::<f64>() {
        return Ok((n * unit as f64).round() as i64);
    }
    let mut total = 0i64;
    let mut num = String::new();
    for c in s.chars() {
        match c {
            '0'..='9' | '.' => num.push(c),
            'h' | 'm' | 's' if !num.is_empty() => {
                let n: f64 = num.parse()?;
                total += (n * match c {
                    'h' => 3600.0,
                    'm' => 60.0,
                    _ => 1.0,
                })
                .round() as i64;
                num.clear();
            }
            ' ' => {}
            _ => bail!("\"{s}\": write a length as 90m, 1h30m or 1:30"),
        }
    }
    if !num.is_empty() {
        bail!("\"{s}\": a unit (h, m, s) is missing at the end");
    }
    Ok(total)
}

/// A length for a recording: `90m`, `1h30m`, `1:30` (hours and minutes)
/// or `90` (minutes). In seconds.
pub fn parse_length(s: &str) -> anyhow::Result<i64> {
    match s.split_once(':') {
        Some((h, m)) => Ok(h.trim().parse::<i64>()? * 3600 + m.trim().parse::<i64>()? * 60),
        None => parse_units(s, 60),
    }
}

/// A position: `1:23:45`, `83:12`, `90` (seconds), `5m`; with `+` or `-`
/// a jump from where it is. In milliseconds, and whether it is a jump.
pub fn parse_position(s: &str) -> anyhow::Result<(i64, bool)> {
    let s = s.trim();
    let (sign, rest) = match s.chars().next() {
        Some('+') => (1, &s[1..]),
        Some('-') => (-1, &s[1..]),
        _ => (0, s),
    };
    let secs = if rest.contains(':') {
        let mut t = 0i64;
        for p in rest.split(':') {
            t = t * 60 + p.trim().parse::<i64>().with_context(|| format!("\"{s}\" is no position"))?;
        }
        t
    } else {
        parse_units(rest, 1)?
    };
    Ok((if sign == 0 { secs * 1000 } else { sign * secs * 1000 }, sign != 0))
}

fn name(c: &Value) -> &str {
    c["name"].as_str().unwrap_or("")
}

/// The channel meant by `spec`: its number, its name, or a part of the
/// name that only one channel has (shown ones first).
pub fn pick_channel(list: &[Value], spec: &str) -> anyhow::Result<Value> {
    let spec = spec.trim();
    if let Ok(n) = spec.parse::<u64>() {
        return list
            .iter()
            .find(|c| c["number"].as_u64() == Some(n))
            .cloned()
            .with_context(|| format!("no channel number {n} (see prmpctl live-tv list)"));
    }
    let low = spec.to_lowercase();
    if let Some(c) = list.iter().find(|c| name(c).to_lowercase() == low) {
        return Ok(c.clone());
    }
    let hits: Vec<&Value> = list.iter().filter(|c| name(c).to_lowercase().contains(&low)).collect();
    let shown: Vec<&Value> = hits.iter().copied().filter(|c| c["hidden"].as_bool() != Some(true)).collect();
    match (hits.len(), shown.len()) {
        (0, _) => bail!("no channel \"{spec}\" (see prmpctl live-tv list)"),
        (1, _) => Ok(hits[0].clone()),
        (_, 1) => Ok(shown[0].clone()),
        _ => bail!("\"{spec}\" fits several channels: {}", hits.iter().map(|c| name(c)).collect::<Vec<_>>().join(", ")),
    }
}

/// The channel meant by `spec`, from the player's list.
pub fn channel(socket: &PathBuf, spec: &str) -> anyhow::Result<Value> {
    let r = request(socket, "GET", "/admin/api/tv/channels")?;
    pick_channel(r["channels"].as_array().map(Vec::as_slice).unwrap_or_default(), spec)
}

/// The guide's programmes of channel `id` from `from` to `to`.
pub fn programmes(socket: &PathBuf, id: i64, from: i64, to: i64) -> anyhow::Result<Vec<Value>> {
    let r = request(socket, "GET", &format!("/admin/api/tv/guide?channel={id}&from={from}&to={to}"))?;
    Ok(r["programmes"].as_array().cloned().unwrap_or_default())
}

/// The programme to record: the first that ends after `from` whose title
/// has all of `words`; without words, the one on at `from`.
pub fn pick_programme<'a>(list: &'a [Value], words: &[String], from: i64) -> Option<&'a Value> {
    let words: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    let mut hits = list.iter().filter(|p| {
        let (start, stop) = (p["start"].as_i64().unwrap_or(0), p["stop"].as_i64().unwrap_or(0));
        if words.is_empty() {
            start <= from && from < stop
        } else {
            let title = format!("{} {}", p["title"].as_str().unwrap_or(""), p["subtitle"].as_str().unwrap_or(""))
                .to_lowercase();
            stop > from && words.iter().all(|w| title.contains(w.as_str()))
        }
    });
    hits.next()
}

/// A programme in one line: when, title, episode.
pub fn programme_line(p: &Value, now: i64) -> String {
    let (start, stop) = (p["start"].as_i64().unwrap_or(0), p["stop"].as_i64().unwrap_or(0));
    let mut line = format!("{}  {}", fmt_span(start, stop), p["title"].as_str().unwrap_or("?"));
    for k in ["subtitle", "episode"] {
        if let Some(v) = p[k].as_str().filter(|v| !v.is_empty()) {
            line.push_str(&format!(" · {v}"));
        }
    }
    if start <= now && now < stop {
        line.push_str("  (on now)");
    }
    line
}

/// What plays, in one line.
pub fn now_line(st: &Value) -> String {
    let v = &st["video"];
    if v.is_object() {
        let what = v["channel"]["name"].as_str().or(v["title"].as_str()).unwrap_or("?");
        return format!("{} ({}).", what, v["state"].as_str().unwrap_or("?"));
    }
    let w = &st["web"];
    if w.is_object() {
        let what = w["name"].as_str().filter(|n| !n.is_empty()).or(w["url"].as_str()).unwrap_or("?");
        let state = match (w["watching"] == true, w["playing"] == true, w["paused"] == true) {
            (false, _, _) => "choosing",
            (true, true, _) => "playing",
            (true, _, true) => "paused",
            _ => "open",
        };
        return format!("Web page {what} ({state}).");
    }
    let r = &st["radio"];
    if r.is_object() {
        return format!(
            "Radio {} ({}).",
            r["station"]["name"].as_str().unwrap_or("?"),
            r["state"].as_str().unwrap_or("?")
        );
    }
    let t = &st["current"]["track"];
    match st["state"].as_str() {
        Some(s) if t.is_object() && s != "stopped" => {
            format!("{} – {} ({s}).", t["artist"].as_str().unwrap_or("?"), t["title"].as_str().unwrap_or("?"))
        }
        _ => "Nothing plays.".into(),
    }
}

/// Jump in what plays: to `ms`, or by it (`jump`).
pub fn seek(socket: &PathBuf, ms: i64, jump: bool) -> anyhow::Result<Value> {
    let to = if jump {
        let st = request(socket, "GET", "/admin/status")?;
        if st["radio"].is_object() && !st["video"].is_object() {
            bail!("the radio plays: there is nowhere to jump");
        }
        let now = st["video"]["position_ms"].as_i64().or(st["position_ms"].as_i64()).unwrap_or(0);
        now + ms
    } else {
        ms
    };
    request_with(socket, "POST", "/admin/api/player/seek", json!({"position_ms": to.max(0)}).to_string().as_bytes())
        .map_err(|e| if e.to_string().contains("(empty_queue,") { anyhow::anyhow!("nothing plays") } else { e })
}

/// "12.3 GB".
pub fn gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1e9)
}

/// The recordings, newest first, with the space they take.
pub fn print_recordings(r: &Value) {
    let list = r["recordings"].as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        println!("No recordings.");
    }
    let playing = r["playing"].as_i64();
    for rec in &list {
        let state = rec["state"].as_str().unwrap_or("?");
        let mut line = format!(
            "{:>4}  {:<9}  {}  {}  {}",
            rec["id"],
            state,
            fmt_span(rec["start"].as_i64().unwrap_or(0), rec["stop"].as_i64().unwrap_or(0)),
            rec["channel"].as_str().unwrap_or("?"),
            rec["title"].as_str().unwrap_or("?"),
        );
        if let Some(b) = rec["bytes"].as_u64().filter(|b| *b > 0) {
            line.push_str(&format!("  ({})", gb(b)));
        }
        if playing == rec["id"].as_i64() {
            line.push_str("  [playing]");
        }
        if let Some(e) = rec["error"].as_str() {
            line.push_str(&format!("  – {e}"));
        }
        println!("{line}");
    }
    let s = &r["space"];
    if let (Some(used), Some(free)) = (s["used"].as_u64(), s["free"].as_u64()) {
        println!("Space: {} used, {} free.", gb(used), gb(free));
    }
}

/// The videos, or those whose title has all of `words`.
pub fn print_video_list(r: &Value, words: &[String]) {
    let words: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    let list: Vec<&Value> = r["videos"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|v| {
                    let t = v["title"].as_str().unwrap_or("").to_lowercase();
                    words.iter().all(|w| t.contains(w.as_str()))
                })
                .collect()
        })
        .unwrap_or_default();
    if list.is_empty() {
        println!("No videos.");
    }
    for v in list {
        let mut line = format!("{:>5}  {}", v["id"], v["title"].as_str().unwrap_or("?"));
        if let Some(y) = v["year"].as_i64() {
            line.push_str(&format!(" ({y})"));
        }
        // A disc of several seasons: "seasons 5–6".
        let season = v["season"].as_i64().map(|s| match v["last_season"].as_i64() {
            Some(l) => format!("seasons {s}–{l}"),
            None => format!("season {s}"),
        });
        if let (Some(s), Some(d)) = (&season, v["disc"].as_i64()) {
            line.push_str(&format!("  {s}, disc {d}"));
        } else if let Some(s) = &season {
            line.push_str(&format!("  {s}"));
        }
        if v["watched"].as_bool() == Some(true) {
            line.push_str("  ✓");
        } else if v["resume_ms"].as_i64().is_some_and(|ms| ms > 0) {
            line.push_str("  (started)");
        }
        println!("{line}");
    }
}

/// Plan a recording of `channel`: a stretch of time (`until` or `length`),
/// else a programme from the guide (see [`pick_programme`]).
#[allow(clippy::too_many_arguments)]
pub fn record(
    socket: &PathBuf,
    channel: &str,
    words: &[String],
    at: Option<&str>,
    until: Option<&str>,
    length: Option<&str>,
    name: Option<String>,
) -> anyhow::Result<()> {
    let now = now();
    let ch = self::channel(socket, channel)?;
    let id = ch["id"].as_i64().context("channel without id")?;
    let from = at.map(|a| parse_when(a, now)).transpose()?;
    let mut body = json!({"channel": id});
    if until.is_some() || length.is_some() {
        let start = from.unwrap_or(now);
        let stop = match (until, length) {
            (Some(u), _) => {
                let t = parse_when(u, start)?;
                if t > start { t } else { t + 86_400 }
            }
            (None, Some(l)) => start + parse_length(l)?,
            _ => unreachable!(),
        };
        let title = name.or_else(|| (!words.is_empty()).then(|| words.join(" ")));
        body["start"] = start.into();
        body["stop"] = stop.into();
        if let Some(t) = title {
            body["title"] = t.into();
        }
    } else {
        let from = from.unwrap_or(now);
        let list = programmes(socket, id, from - 12 * 3600, from + 8 * 86_400)?;
        if list.is_empty() {
            bail!(
                "the guide has no programmes for {} (prmpctl live-tv guide); give --for or --until to record a stretch of time",
                name_of(&ch)
            );
        }
        let Some(p) = pick_programme(&list, words, from) else {
            if words.is_empty() {
                bail!("nothing on {} at {} in the guide; give --for or --until", name_of(&ch), fmt_time(from));
            }
            bail!("no programme \"{}\" on {} in the guide", words.join(" "), name_of(&ch));
        };
        body["start"] = p["start"].clone();
        body["stop"] = p["stop"].clone();
        body["title"] = name.map(Value::from).unwrap_or_else(|| p["title"].clone());
        if let Some(d) = p["desc"].as_str() {
            body["desc"] = d.into();
        }
    }
    let r = request_with(socket, "POST", "/admin/api/recordings", body.to_string().as_bytes())?;
    let (start, stop) = (r["start"].as_i64().unwrap_or(0), r["stop"].as_i64().unwrap_or(0));
    println!(
        "{} \"{}\" on {}, {} (recording {}).",
        if r["state"] == "recording" || start <= now { "Recording" } else { "Planned:" },
        r["title"].as_str().unwrap_or("?"),
        r["channel"].as_str().unwrap_or("?"),
        fmt_span(start, stop),
        r["id"]
    );
    Ok(())
}

fn name_of(c: &Value) -> String {
    name(c).to_string()
}

/// The guide's programmes of `channel` for the next `hours`.
pub fn print_programmes(socket: &PathBuf, channel: &str, hours: u32) -> anyhow::Result<()> {
    let now = now();
    let ch = self::channel(socket, channel)?;
    let id = ch["id"].as_i64().context("channel without id")?;
    let list = programmes(socket, id, now, now + hours as i64 * 3600)?;
    println!("{}", name(&ch));
    if list.is_empty() {
        println!("Nothing in the guide (prmpctl live-tv guide).");
    }
    for p in list.iter().filter(|p| p["stop"].as_i64().unwrap_or(0) > now) {
        println!("  {}", programme_line(p, now));
    }
    Ok(())
}

/// Watch `channel`.
pub fn watch(socket: &PathBuf, channel: &str, force: bool) -> anyhow::Result<()> {
    let ch = self::channel(socket, channel)?;
    let body = json!({"channel": ch["id"], "force": force});
    let st = request_with(socket, "POST", "/admin/api/tv/play", body.to_string().as_bytes()).map_err(tv_in_use)?;
    println!("{}", now_line(&st));
    Ok(())
}

/// Back to the channel watched before, and say what plays now.
pub fn watch_previous(socket: &PathBuf, force: bool) -> anyhow::Result<()> {
    let body = json!({"previous": true, "force": force});
    let st = request_with(socket, "POST", "/admin/api/tv/play", body.to_string().as_bytes()).map_err(tv_in_use)?;
    println!("{}", now_line(&st));
    Ok(())
}

/// "The TV shows another source" explained for the command line.
pub fn tv_in_use(e: anyhow::Error) -> anyhow::Error {
    if e.to_string().contains("tv_in_use") {
        anyhow::anyhow!("the TV shows another source; add --force to switch it to the player")
    } else {
        e
    }
}

/// `/admin/api/videos`, sorted by title.
pub fn videos(socket: &PathBuf) -> anyhow::Result<Value> {
    request(socket, "GET", &format!("/admin/api/videos?sort={}", percent_encode("title")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_of_day() {
        let now = from_local(2026, 12, 14, 18, 0).unwrap();
        assert_eq!(parse_when("now", now).unwrap(), now);
        assert_eq!(parse_when("+90m", now).unwrap(), now + 5400);
        assert_eq!(local(parse_when("20:15", now).unwrap()), local(from_local(2026, 12, 14, 20, 15).unwrap()));
        // Already past today: tomorrow.
        assert_eq!(parse_when("17:30", now).unwrap(), from_local(2026, 12, 15, 17, 30).unwrap());
        assert_eq!(parse_when("today 17:30", now).unwrap(), from_local(2026, 12, 14, 17, 30).unwrap());
        assert_eq!(parse_when("Tomorrow 8:05", now).unwrap(), from_local(2026, 12, 15, 8, 5).unwrap());
        assert_eq!(parse_when("2026-12-24 20:15", now).unwrap(), from_local(2026, 12, 24, 20, 15).unwrap());
        assert_eq!(parse_when("2026-12-24T20:15", now).unwrap(), from_local(2026, 12, 24, 20, 15).unwrap());
        assert_eq!(parse_when("24.12.2026 20:15", now).unwrap(), from_local(2026, 12, 24, 20, 15).unwrap());
        assert_eq!(parse_when("24.12. 20:15", now).unwrap(), from_local(2026, 12, 24, 20, 15).unwrap());
        // A date without year that is past: next year's.
        assert_eq!(parse_when("1.3. 9:00", now).unwrap(), from_local(2027, 3, 1, 9, 0).unwrap());
        // The end of the month rolls over.
        assert_eq!(from_local(2026, 12, 32, 0, 0).unwrap(), from_local(2027, 1, 1, 0, 0).unwrap());
        assert!(parse_when("25:00", now).is_err());
        assert!(parse_when("someday 20:15", now).is_err());
        assert!(parse_when("2026-12 20:15", now).is_err());
    }

    #[test]
    fn lengths_and_positions() {
        assert_eq!(parse_length("90").unwrap(), 5400);
        assert_eq!(parse_length("90m").unwrap(), 5400);
        assert_eq!(parse_length("1h30m").unwrap(), 5400);
        assert_eq!(parse_length("1:30").unwrap(), 5400);
        assert_eq!(parse_length("2h").unwrap(), 7200);
        assert!(parse_length("1h30").is_err());
        assert!(parse_length("soon").is_err());
        assert_eq!(parse_position("1:23:45").unwrap(), (5_025_000, false));
        assert_eq!(parse_position("83:12").unwrap(), (4_992_000, false));
        assert_eq!(parse_position("90").unwrap(), (90_000, false));
        assert_eq!(parse_position("+30").unwrap(), (30_000, true));
        assert_eq!(parse_position("-1:00").unwrap(), (-60_000, true));
        assert_eq!(parse_position("+5m").unwrap(), (300_000, true));
        assert!(parse_position("x").is_err());
    }

    #[test]
    fn channels_by_number_or_name() {
        let list = vec![
            json!({"id": 1, "number": 1, "name": "SRF 1"}),
            json!({"id": 2, "number": 2, "name": "SRF 1 HD", "hidden": true}),
            json!({"id": 3, "number": 3, "name": "SRF zwei"}),
            json!({"id": 4, "number": 4, "name": "ARD"}),
        ];
        assert_eq!(pick_channel(&list, "3").unwrap()["id"], 3);
        assert_eq!(pick_channel(&list, "srf 1").unwrap()["id"], 1, "the exact name");
        assert_eq!(pick_channel(&list, "zwei").unwrap()["id"], 3);
        assert_eq!(pick_channel(&list, "1 hd").unwrap()["id"], 2, "a hidden one, when it is the only one");
        assert!(pick_channel(&list, "srf").is_err(), "several");
        assert!(pick_channel(&list, "9").is_err());
        assert!(pick_channel(&list, "ZDF").is_err());
    }

    #[test]
    fn programmes_by_title_or_time() {
        let list = vec![
            json!({"start": 1000, "stop": 2000, "title": "Tagesschau"}),
            json!({"start": 2000, "stop": 5000, "title": "Tatort", "subtitle": "Borowski"}),
            json!({"start": 5000, "stop": 6000, "title": "Tagesthemen"}),
            json!({"start": 9000, "stop": 9500, "title": "Tagesschau"}),
        ];
        let at = |w: &[&str], from| {
            pick_programme(&list, &w.iter().map(|s| s.to_string()).collect::<Vec<_>>(), from)
                .map(|p| p["start"].clone())
        };
        assert_eq!(at(&[], 2500), Some(json!(2000)), "on at that time");
        assert_eq!(at(&[], 2000), Some(json!(2000)), "starting then");
        assert_eq!(at(&[], 7000), None);
        assert_eq!(at(&["tagesschau"], 1500), Some(json!(1000)), "running now");
        assert_eq!(at(&["tagesschau"], 2000), Some(json!(9000)), "the next one");
        assert_eq!(at(&["tatort", "borowski"], 0), Some(json!(2000)), "words of title and subtitle");
        assert_eq!(at(&["krimi"], 0), None);
    }

    #[test]
    fn what_plays() {
        assert_eq!(now_line(&json!({"state": "stopped"})), "Nothing plays.");
        assert_eq!(
            now_line(&json!({"state": "playing", "current": {"track": {"artist": "A", "title": "T"}}})),
            "A – T (playing)."
        );
        assert_eq!(
            now_line(&json!({"video": {"title": "x", "channel": {"name": "SRF 1"}, "state": "playing"}})),
            "SRF 1 (playing)."
        );
        assert_eq!(
            now_line(&json!({"web": {"name": "Football", "playing": true, "watching": true}})),
            "Web page Football (playing)."
        );
        assert_eq!(now_line(&json!({"web": {"name": "Football", "playing": true}})), "Web page Football (choosing).");
        assert_eq!(now_line(&json!({"radio": {"station": {"name": "R"}, "state": "playing"}})), "Radio R (playing).");
    }
}
