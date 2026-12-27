//! Times and lengths as people write them, and as they are shown.

use anyhow::{Context, bail};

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
}
