//! Dates, times and numbers as people write them, in both languages.

use crate::Lang;

/// A moment in local time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    /// Year.
    pub year: i64,
    /// 1 to 12.
    pub month: u32,
    /// 1 to 31.
    pub day: u32,
    /// 0 to 23.
    pub hour: u32,
    /// 0 to 59.
    pub minute: u32,
    /// 0 is Monday.
    pub weekday: usize,
    /// Days since 1 January 1970, for comparing dates.
    pub date: i64,
}

/// The local time at Unix time `t`, `offset` seconds ahead of UTC.
pub fn stamp(t: i64, offset: i32) -> Stamp {
    let l = t + offset as i64;
    let (date, secs) = (l.div_euclid(86_400), l.rem_euclid(86_400));
    // Days to a date, after Howard Hinnant.
    let z = date + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    Stamp {
        year: yoe + era * 400 + (month <= 2) as i64,
        month,
        day: (doy - (153 * mp + 2) / 5 + 1) as u32,
        hour: (secs / 3600) as u32,
        minute: (secs / 60 % 60) as u32,
        weekday: (date + 3).rem_euclid(7) as usize,
        date,
    }
}

/// Days since 1 January 1970 of a date.
pub fn days(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// Central European time: seconds ahead of UTC at a Unix time, with
/// summer time from the last Sunday of March to that of October. German
/// providers give times without saying so, wherever the player's own clock
/// is set to.
pub fn german(t: i64) -> i32 {
    let year = stamp(t, 0).year;
    let last_sunday = |month: i64| {
        let last = days(year, month, 31);
        // Day 0, 1 January 1970, was a Thursday.
        (last - (last + 4).rem_euclid(7)) * 86_400 + 3600
    };
    if (last_sunday(3)..last_sunday(10)).contains(&t) { 7200 } else { 3600 }
}

/// The Unix time of an ISO 8601 time such as `2026-01-31T15:30:00+01:00`;
/// `offset` applies when it names none. Fractions of a second are ignored.
pub fn parse_iso(s: &str, offset: impl Fn(i64) -> i32) -> Option<i64> {
    let s = s.trim();
    let num = |r: std::ops::Range<usize>| s.get(r).and_then(|t| t.parse::<i64>().ok());
    let date =
        days(num(0..4)?, num(5..7).filter(|m| (1..=12).contains(m))?, num(8..10).filter(|d| (1..=31).contains(d))?);
    let seconds = if s.as_bytes().get(16) == Some(&b':') { num(17..19).unwrap_or(0) } else { 0 };
    let secs = num(11..13).unwrap_or(0) * 3600 + num(14..16).unwrap_or(0) * 60 + seconds;
    let local = date * 86_400 + secs;
    let rest = s.get(16..).unwrap_or("");
    let zone = rest.find(['+', '-', 'Z']).map(|i| &rest[i..]);
    Some(match zone {
        Some("Z") => local,
        Some(z) => {
            let d: String = z[1..].chars().filter(char::is_ascii_digit).collect();
            let v = |r: std::ops::Range<usize>| d.get(r).and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
            let o = v(0..2) * 3600 + v(2..4) * 60;
            if z.starts_with('-') { local + o } else { local - o }
        }
        None => local - offset(local) as i64,
    })
}

const DAYS: [[&str; 2]; 7] = [
    ["Monday", "Montag"],
    ["Tuesday", "Dienstag"],
    ["Wednesday", "Mittwoch"],
    ["Thursday", "Donnerstag"],
    ["Friday", "Freitag"],
    ["Saturday", "Samstag"],
    ["Sunday", "Sonntag"],
];
const MONTHS: [[&str; 2]; 12] = [
    ["January", "Januar"],
    ["February", "Februar"],
    ["March", "März"],
    ["April", "April"],
    ["May", "Mai"],
    ["June", "Juni"],
    ["July", "Juli"],
    ["August", "August"],
    ["September", "September"],
    ["October", "Oktober"],
    ["November", "November"],
    ["December", "Dezember"],
];

impl Lang {
    /// One of two texts.
    pub fn pick<'a>(self, en: &'a str, de: &'a str) -> &'a str {
        if self == Lang::De { de } else { en }
    }

    /// The day of the week.
    pub fn weekday(self, s: &Stamp) -> &'static str {
        DAYS[s.weekday][self as usize]
    }

    /// The day of the week in two or three letters.
    pub fn weekday_short(self, s: &Stamp) -> &'static str {
        let d = self.weekday(s);
        &d[..if self == Lang::De { 2 } else { 3 }]
    }

    /// "Today", "Tomorrow" or the day of the week, seen from `today`.
    pub fn day(self, s: &Stamp, today: i64) -> &'static str {
        match s.date - today {
            0 => self.pick("Today", "Heute"),
            1 => self.pick("Tomorrow", "Morgen"),
            _ => self.weekday(s),
        }
    }

    /// "24 December" or "24. Dezember".
    pub fn date(self, s: &Stamp) -> String {
        let m = MONTHS[s.month as usize - 1][self as usize];
        if self == Lang::De { format!("{}. {m}", s.day) } else { format!("{} {m}", s.day) }
    }

    /// "24/12" or "24.12.".
    pub fn date_short(self, s: &Stamp) -> String {
        if self == Lang::De { format!("{}.{}.", s.day, s.month) } else { format!("{}/{}", s.day, s.month) }
    }

    /// "15:30".
    pub fn time(self, s: &Stamp) -> String {
        format!("{}:{:02}", s.hour, s.minute)
    }

    /// A number with `places` decimals; a real minus sign.
    pub fn number(self, v: f32, places: usize) -> String {
        let mut t = format!("{v:.places$}");
        if t.starts_with('-') && !t.contains(|c: char| ('1'..='9').contains(&c)) {
            t.remove(0);
        }
        let t = t.replace('-', "−");
        if self == Lang::De { t.replace('.', ",") } else { t }
    }

    /// A temperature in whole degrees: "−3°".
    pub fn degrees(self, v: f32) -> String {
        self.number(v.round(), 0) + "°"
    }

    /// An amount of rain: one decimal below 10 mm.
    pub fn millimetres(self, v: f32) -> String {
        format!("{} mm", self.number(v, if v < 9.95 { 1 } else { 0 }))
    }

    /// How old something is: "just now", "12 min ago".
    pub fn age(self, secs: i64) -> String {
        match secs {
            ..90 => self.pick("just now", "gerade eben").to_owned(),
            90..5400 => {
                let m = (secs + 30) / 60;
                if self == Lang::De { format!("vor {m} min") } else { format!("{m} min ago") }
            }
            _ => {
                let h = (secs + 1800) / 3600;
                if self == Lang::De { format!("vor {h} h") } else { format!("{h} h ago") }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_become_dates_and_back() {
        let s = stamp(1_772_285_400, 3600); // Saturday
        assert_eq!((s.year, s.month, s.day, s.hour, s.minute), (2026, 2, 28, 14, 30));
        assert_eq!(Lang::De.weekday(&s), "Samstag");
        assert_eq!(Lang::En.weekday_short(&s), "Sat");
        for d in [-800_000, -1, 0, 59, 60, 11_016, 20_000, 20_512] {
            let s = stamp(d * 86_400, 0);
            assert_eq!(days(s.year, s.month as i64, s.day as i64), d);
        }
        assert_eq!(parse_iso("2026-02-28T14:30:00+01:00", |_| 0), Some(1_772_285_400));
        assert_eq!(parse_iso("2026-02-28T13:30:00Z", |_| 0), Some(1_772_285_400));
        assert_eq!(parse_iso("2026-02-28T14:30:00.000+0100", |_| 0), Some(1_772_285_400));
        assert_eq!(parse_iso("2026-02-28T14:30:00", |_| 3600), Some(1_772_285_400));
        assert_eq!(parse_iso("2026-02-28T11:30-02:00", |_| 0), Some(1_772_285_400));
        assert_eq!(parse_iso("tomorrow", |_| 0), None);
    }

    #[test]
    fn numbers_look_like_numbers() {
        assert_eq!(Lang::De.number(-3.25, 1), "−3,2");
        assert_eq!(Lang::En.number(-0.04, 1), "0.0");
        assert_eq!(Lang::De.degrees(-0.4), "0°");
        assert_eq!(Lang::De.millimetres(9.96), "10 mm");
        assert_eq!(Lang::En.millimetres(0.3), "0.3 mm");
        assert_eq!(Lang::De.age(700), "vor 12 min");
        assert_eq!(Lang::En.date(&stamp(0, 0)), "1 January");
    }

    #[test]
    fn german_summer_time() {
        // 29 March and 25 October 2026, 01:00 UTC.
        let (on, off) = (days(2026, 3, 29) * 86_400 + 3600, days(2026, 10, 25) * 86_400 + 3600);
        assert_eq!([on - 1, on, off - 1, off].map(german), [3600, 7200, 7200, 3600]);
        // 31 March 2024 was itself a Sunday.
        assert_eq!(german(days(2024, 3, 31) * 86_400 + 3600), 7200);
    }
}
