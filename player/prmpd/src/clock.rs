//! Local times of day and days, as the TV shows them.

use crate::words::Lang;

/// When the evening's programmes begin (hour, minute): the time German
/// channels agree on.
pub const EVENING: (i32, i32) = (20, 15);

/// Times of day and days: the local ones (in tests, UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clock {
    Local,
    #[cfg(test)]
    Utc,
}

impl Clock {
    pub fn tm(self, t: i64) -> libc::tm {
        let tt = t as libc::time_t;
        // SAFETY: a tm of zeros is valid; both pointers are too, and the
        // functions are thread-safe.
        unsafe {
            let mut tm: libc::tm = std::mem::zeroed();
            match self {
                Clock::Local => libc::localtime_r(&tt, &mut tm),
                #[cfg(test)]
                Clock::Utc => libc::gmtime_r(&tt, &mut tm),
            };
            tm
        }
    }

    /// The time of a date; days past the month's end count on.
    pub fn time(self, mut tm: libc::tm) -> i64 {
        tm.tm_isdst = -1;
        // SAFETY: tm is valid.
        unsafe {
            match self {
                Clock::Local => libc::mktime(&mut tm) as i64,
                #[cfg(test)]
                Clock::Utc => libc::timegm(&mut tm) as i64,
            }
        }
    }

    /// The time of day: "20:15".
    pub fn hm(self, t: i64) -> String {
        let tm = self.tm(t);
        format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
    }

    /// The first [`EVENING`] after `t`.
    pub fn evening(self, t: i64) -> i64 {
        let mut tm = self.tm(t);
        (tm.tm_hour, tm.tm_min, tm.tm_sec) = (EVENING.0, EVENING.1, 0);
        let e = self.time(tm);
        if e > t {
            return e;
        }
        tm.tm_mday += 1;
        self.time(tm)
    }

    /// The same time of day `n` days later.
    pub fn days_later(self, t: i64, n: i32) -> i64 {
        let mut tm = self.tm(t);
        tm.tm_mday += n;
        self.time(tm)
    }

    /// "Today", "Tomorrow" or "Yesterday", if `t` is then, seen from `now`.
    pub fn near(self, t: i64, now: i64, lang: Lang) -> Option<&'static str> {
        let w = lang.words();
        let d = self.tm(t);
        let is = |n: i32| {
            let o = self.tm(self.days_later(now, n));
            (o.tm_year, o.tm_yday) == (d.tm_year, d.tm_yday)
        };
        [(0, w.today), (1, w.tomorrow), (-1, w.yesterday)].into_iter().find(|(n, _)| is(*n)).map(|(_, word)| word)
    }

    /// The day of `t`, seen from `now`: "Today", "Fri 25 Dec".
    pub fn day(self, t: i64, now: i64, lang: Lang) -> String {
        if let Some(word) = self.near(t, now, lang) {
            return word.to_string();
        }
        let weekday = lang.words().weekdays[self.tm(t).tm_wday.rem_euclid(7) as usize];
        format!("{weekday} {}", self.date(t, lang))
    }

    /// The date of `t`: "25 Dec".
    pub fn date(self, t: i64, lang: Lang) -> String {
        let d = self.tm(t);
        match lang {
            Lang::De => format!("{}.{}.", d.tm_mday, d.tm_mon + 1),
            Lang::En => format!("{} {}", d.tm_mday, MONTHS[d.tm_mon.rem_euclid(12) as usize]),
        }
    }
}

/// The time now in Unix seconds.
pub fn now() -> i64 {
    now_ms().div_euclid(1000)
}

/// The time now in Unix milliseconds.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// A length or a position: "1:02:03" or "2:03".
pub fn length(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// The local time of day: "20:15".
pub fn local_hm(t: i64) -> String {
    Clock::Local.hm(t)
}

#[cfg(test)]
mod tests {
    #[test]
    fn lengths() {
        assert_eq!([super::length(3_723_000), super::length(123_400)], ["1:02:03", "2:03"]);
    }
}
