//! Routines: what the lights of some rooms do at a time of day, or when
//! started by hand. A *wake-up light* fades in from very dim and warm to
//! bright, cooler white (a sunrise), reaching full brightness at the
//! routine's time; *go to sleep* fades the lights that are on down to off;
//! the others recall a scene, start an atmosphere or switch off.
//!
//! This module has the routine as stored (`lights.json`, see
//! [`Setup`](crate::Setup)), the schedule's arithmetic on local dates
//! ([`Zone`] says what a local time is; prmpd uses the system's time zone)
//! and the [`Fade`] the runtime steps through.
//!
//! Zigbee budget: a fade sends each light one change every few seconds
//! (a step: brightness and colour, each fading over the step), unicast and
//! acknowledged like the atmospheres; see [`step_period`].

use crate::palette::Rgb;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// Routines in a setup, at most.
pub const MAX_ROUTINES: usize = 32;
/// Longest fade, in minutes.
pub const MAX_MINUTES: u32 = 120;
/// A switching routine (scene, atmosphere, off) still starts this long
/// after its time (the player was busy or just started).
pub const SWITCH_WINDOW: i64 = 120;
/// Shortest and longest time between a light's steps in a fade.
pub const STEP_MIN: Duration = Duration::from_secs(2);
/// See [`STEP_MIN`].
pub const STEP_MAX: Duration = Duration::from_secs(20);
/// A light switched on by a wake-up light gets its first fading step this
/// long after it came on.
const AFTER_ON: Duration = Duration::from_millis(500);
/// Lights begin this far apart, not all at once.
const STAGGER: Duration = Duration::from_millis(300);
/// The colour a wake-up light starts with on colour lights: a deep orange,
/// as the sun just above the horizon (CIE xy).
pub const SUNRISE_XY: (f64, f64) = (0.60, 0.38);
/// The warmest white of a wake-up light (2000 K), reached after
/// [`SUNRISE_PART`] of the fade on colour lights; white lights start with
/// their warmest, at most this.
pub const SUNRISE_MIRED: u16 = 500;
/// The part of a wake-up light that colour lights spend going from
/// [`SUNRISE_XY`] to [`SUNRISE_MIRED`].
pub const SUNRISE_PART: f64 = 0.25;
/// Brightness follows the fade's progress to this power: the eye is
/// sensitive in the dark, so the light rises slowly at first (and a sleep
/// fade dims slowly at the end).
pub const GAMMA: f64 = 2.0;

fn yes() -> bool {
    true
}

fn one() -> u8 {
    1
}

/// What a routine does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    /// Fade in over `minutes`, from `start_brightness` (and very warm) to
    /// `brightness` and `color_temp` (mired) at the routine's time.
    WakeUp {
        /// Length of the fade (1–[`MAX_MINUTES`]).
        minutes: u32,
        /// Brightness at the end (1–254).
        brightness: u8,
        /// White at the end (mired, 153–500: 6500 K to 2000 K).
        color_temp: u16,
        /// Brightness at the start (1–254; some lights are bright at 1).
        #[serde(default = "one")]
        start_brightness: u8,
    },
    /// Fade the lights that are on down to off over `minutes`, from the
    /// routine's time.
    Sleep {
        /// Length of the fade (1–[`MAX_MINUTES`]).
        minutes: u32,
    },
    /// Recall a scene (of the routine's one room).
    Scene {
        /// The scene's ID.
        scene: u32,
    },
    /// Start an atmosphere in the rooms.
    Atmosphere {
        /// The palette's ID.
        palette: String,
    },
    /// Switch the rooms off.
    Off,
}

impl Action {
    /// The fade's length; none for the switching actions.
    pub fn fade(&self) -> Option<Duration> {
        match self {
            Action::WakeUp { minutes, .. } | Action::Sleep { minutes } => {
                Some(Duration::from_secs(*minutes as u64 * 60))
            }
            _ => None,
        }
    }

    /// The kind's name, as in the JSON.
    pub fn kind(&self) -> &'static str {
        match self {
            Action::WakeUp { .. } => "wake_up",
            Action::Sleep { .. } => "sleep",
            Action::Scene { .. } => "scene",
            Action::Atmosphere { .. } => "atmosphere",
            Action::Off => "off",
        }
    }
}

/// A routine, as kept in `lights.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Routine {
    /// ID, unique within the setup (not reused).
    pub id: u32,
    /// Name as given (1–64 characters).
    pub name: String,
    /// Runs at its time. (Without a time it runs only when started.)
    #[serde(default = "yes")]
    pub enabled: bool,
    /// The rooms (group IDs).
    pub rooms: Vec<u32>,
    /// What it does.
    pub action: Action,
    /// `"HH:MM"`, local time: when it runs; a wake-up light is full then
    /// (it starts its length earlier). None: only when started by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<String>,
    /// ISO weekdays it runs on, 1 (Monday) to 7 (Sunday).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub days: Vec<u8>,
    /// Instead of weekdays: once, on this date (`"YYYY-MM-DD"`); the
    /// routine is switched off after it ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// At its time, only if all lights of its rooms are off (someone up
    /// already is not woken). Not for a start by hand.
    #[serde(default)]
    pub only_if_off: bool,
    /// Switch the rooms off this many minutes after the end, unless the
    /// lights were changed meanwhile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub off_after: Option<u32>,
    /// The run due at this time (an occurrence's [`Occurrence::at`], unix
    /// seconds) is skipped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skip: Option<i64>,
    /// The last run its schedule started (an occurrence's
    /// [`Occurrence::at`]): never started twice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<i64>,
}

impl Routine {
    /// Whether the routine is acceptable as given; why not. (Whether its
    /// rooms, scene or palette exist is checked by the caller.)
    pub fn check(&self) -> Result<(), String> {
        let n = self.name.trim().chars().count();
        if n == 0 || n > 64 {
            return Err("routine names need 1 to 64 characters".into());
        }
        if self.rooms.is_empty() {
            return Err("a routine needs a room".into());
        }
        match &self.action {
            Action::WakeUp { minutes, brightness, color_temp, start_brightness } => {
                check_minutes(*minutes)?;
                if !(1..=254).contains(brightness) || !(1..=254).contains(start_brightness) {
                    return Err("brightness: 1 to 254".into());
                }
                if start_brightness > brightness {
                    return Err("the start brightness must not exceed the end brightness".into());
                }
                if !(153..=500).contains(color_temp) {
                    return Err("color_temp: 153 to 500 mired".into());
                }
            }
            Action::Sleep { minutes } => check_minutes(*minutes)?,
            Action::Scene { .. } if self.rooms.len() != 1 => {
                return Err("a scene belongs to one room".into());
            }
            _ => {}
        }
        if let Some(t) = &self.time {
            parse_time(t).ok_or("time: \"HH:MM\"")?;
            match &self.date {
                Some(d) => {
                    Date::parse(d).ok_or("date: \"YYYY-MM-DD\"")?;
                }
                None if self.days.is_empty() => return Err("choose the days".into()),
                None => {}
            }
        } else if self.date.is_some() || !self.days.is_empty() {
            return Err("days and a date need a time".into());
        }
        if self.days.iter().any(|d| !(1..=7).contains(d)) {
            return Err("days: 1 (Monday) to 7 (Sunday)".into());
        }
        if self.off_after.is_some_and(|m| m == 0 || m > 24 * 60) {
            return Err("off_after: 1 to 1440 minutes".into());
        }
        Ok(())
    }

    /// The minute of the day it runs at, if it has a time.
    pub fn minute(&self) -> Option<u32> {
        self.time.as_deref().and_then(parse_time)
    }

    /// The run on `date` (if the routine runs that day).
    fn on(&self, zone: &impl Zone, date: Date) -> Option<Occurrence> {
        let minute = self.minute()?;
        match &self.date {
            Some(d) if Date::parse(d) != Some(date) => return None,
            Some(_) => {}
            None if !self.days.contains(&date.weekday()) => return None,
            None => {}
        }
        let at = zone.unix(date, minute);
        let (start, end) = match &self.action {
            Action::WakeUp { minutes, .. } => (at - *minutes as i64 * 60, at),
            Action::Sleep { minutes } => (at, at + *minutes as i64 * 60),
            _ => (at, at + SWITCH_WINDOW),
        };
        Some(Occurrence { at, start, end })
    }

    /// Its runs around `now` (from the day before to a week later), in
    /// order; for a routine with a date, the run then.
    fn around(&self, zone: &impl Zone, now: i64) -> Vec<Occurrence> {
        if let Some(d) = &self.date {
            return Date::parse(d).and_then(|d| self.on(zone, d)).into_iter().collect();
        }
        let today = zone.date(now);
        (-1..=8).filter_map(|d| self.on(zone, today.add_days(d))).collect()
    }

    /// The run the schedule should be in at `now`: started (or, for a
    /// fade, under way), not run yet, the routine switched on. A skipped
    /// one is returned too (the caller marks it run, and clears the skip).
    pub fn due(&self, zone: &impl Zone, now: i64) -> Option<Occurrence> {
        if !self.enabled {
            return None;
        }
        self.around(zone, now).into_iter().find(|o| o.start <= now && now < o.end && self.last != Some(o.at))
    }

    /// Its next run starting after `now` (a skipped one included), if it
    /// has a schedule and is switched on.
    pub fn next(&self, zone: &impl Zone, now: i64) -> Option<Occurrence> {
        if !self.enabled {
            return None;
        }
        self.around(zone, now).into_iter().find(|o| o.start > now && self.last != Some(o.at))
    }
}

fn check_minutes(m: u32) -> Result<(), String> {
    if !(1..=MAX_MINUTES).contains(&m) {
        return Err(format!("minutes: 1 to {MAX_MINUTES}"));
    }
    Ok(())
}

/// `"HH:MM"` as the minute of the day.
pub fn parse_time(s: &str) -> Option<u32> {
    let (h, m) = s.split_once(':')?;
    if h.len() > 2 || m.len() != 2 {
        return None;
    }
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// One run of a routine's schedule (unix seconds).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Occurrence {
    /// The routine's time that day (its key: run at most once).
    pub at: i64,
    /// When it starts (a wake-up light: its length before `at`).
    pub start: i64,
    /// When the fade ends; for the switching actions, when it is too
    /// late to start ([`SWITCH_WINDOW`]).
    pub end: i64,
}

/// A date of the proleptic Gregorian calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    /// Year.
    pub y: i32,
    /// Month, 1–12.
    pub m: u32,
    /// Day, 1–31.
    pub d: u32,
}

impl Date {
    /// `"YYYY-MM-DD"`.
    pub fn parse(s: &str) -> Option<Date> {
        let mut it = s.splitn(3, '-');
        let (y, m, d) = (it.next()?.parse().ok()?, it.next()?.parse().ok()?, it.next()?.parse().ok()?);
        let date = Date { y, m, d };
        (s.len() == 10 && (1..=12).contains(&m) && d >= 1 && Date::from_days(date.days()) == date).then_some(date)
    }

    /// Days since 1970-01-01 (H. Hinnant's algorithm).
    pub fn days(self) -> i64 {
        let y = self.y as i64 - if self.m <= 2 { 1 } else { 0 };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let mp = (self.m as i64 + 9) % 12;
        let doy = (153 * mp + 2) / 5 + self.d as i64 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    /// The date `days` after 1970-01-01.
    pub fn from_days(days: i64) -> Date {
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let y = (yoe + era * 400 + if m <= 2 { 1 } else { 0 }) as i32;
        Date { y, m, d }
    }

    /// `n` days later (earlier if negative).
    pub fn add_days(self, n: i64) -> Date {
        Date::from_days(self.days() + n)
    }

    /// ISO weekday: 1 (Monday) to 7 (Sunday).
    pub fn weekday(self) -> u8 {
        // 1970-01-01 was a Thursday.
        ((self.days() + 3).rem_euclid(7) + 1) as u8
    }
}

impl std::fmt::Display for Date {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.y, self.m, self.d)
    }
}

/// Local time: what the schedule needs of a time zone.
pub trait Zone {
    /// The unix time of `minute` (of the day) on a local `date`. A time
    /// that does not exist that day (a summer-time gap) is a moment after
    /// the gap; one that occurs twice is either.
    fn unix(&self, date: Date, minute: u32) -> i64;
    /// The local date at unix time `t`.
    fn date(&self, t: i64) -> Date;
}

/// A fixed offset from UTC (tests; a system without time zone data).
pub struct Fixed(pub i64);

impl Zone for Fixed {
    fn unix(&self, date: Date, minute: u32) -> i64 {
        date.days() * 86_400 + minute as i64 * 60 - self.0
    }
    fn date(&self, t: i64) -> Date {
        Date::from_days((t + self.0).div_euclid(86_400))
    }
}

// ---- the fade ----

/// What a fade does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FadeKind {
    /// See [`Action::WakeUp`].
    WakeUp {
        /// Brightness at the start (1–254).
        from: u8,
        /// Brightness at the end (1–254).
        to: u8,
        /// White at the end (mired).
        mired: u16,
    },
    /// See [`Action::Sleep`]: from each light's brightness to off.
    Sleep,
}

/// A light a fade drives, with what it can do.
#[derive(Debug, Clone, PartialEq)]
pub struct FadeLight {
    /// Its name in the network.
    pub name: String,
    /// It takes colours (CIE xy).
    pub color: bool,
    /// The whites it takes (mired, warmest last), if any.
    pub color_temp: Option<(u16, u16)>,
}

/// What the runtime needs to run a fade.
#[derive(Debug, Clone, PartialEq)]
pub struct FadeRun {
    /// The lights (never a group).
    pub lights: Vec<FadeLight>,
    /// What it does.
    pub kind: FadeKind,
    /// When it began (may be in the past: a fade resumed after a restart).
    pub start: Instant,
    /// How long it lasts from `start`.
    pub length: Duration,
}

/// Time between a light's steps for a fade of `length` over `lights`
/// lights: about 120 steps, from [`STEP_MIN`] to [`STEP_MAX`], and all
/// lights together at most `rate` steps a second.
pub fn step_period(length: Duration, lights: usize, rate: f64) -> Duration {
    let p = (length / 120).clamp(STEP_MIN, STEP_MAX);
    p.max(Duration::from_secs_f64(lights as f64 / rate))
}

/// A white as CIE xy (Kang et al., 2002; 1667–25000 K).
pub fn mired_to_xy(mired: f64) -> (f64, f64) {
    let t = (1e6 / mired.max(1.0)).clamp(1667.0, 25_000.0);
    let (t2, t3) = (t * t, t * t * t);
    let x = if t <= 4000.0 {
        -0.266_123_9e9 / t3 - 0.234_358_9e6 / t2 + 0.877_695_6e3 / t + 0.179_910
    } else {
        -3.025_846_9e9 / t3 + 2.107_037_9e6 / t2 + 0.222_634_7e3 / t + 0.240_390
    };
    let (x2, x3) = (x * x, x * x * x);
    let y = if t <= 2222.0 {
        -1.106_381_4 * x3 - 1.348_110_20 * x2 + 2.185_558_32 * x - 0.202_196_83
    } else if t <= 4000.0 {
        -0.954_947_6 * x3 - 1.374_185_93 * x2 + 2.091_370_15 * x - 0.167_488_67
    } else {
        3.081_758_0 * x3 - 5.873_386_70 * x2 + 3.751_129_97 * x - 0.370_014_83
    };
    (x, y)
}

/// Eases in and out (0–1 to 0–1).
fn smooth(p: f64) -> f64 {
    let p = p.clamp(0.0, 1.0);
    p * p * (3.0 - 2.0 * p)
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// A wake-up light's brightness at progress `p` (0–1).
pub fn wake_level(from: u8, to: u8, p: f64) -> u8 {
    lerp(from as f64, to as f64, p.clamp(0.0, 1.0).powf(GAMMA)).round().clamp(1.0, 254.0) as u8
}

/// A sleep fade's brightness at progress `p`, for a light at `level` at
/// progress `p0` (when the fade took it over).
pub fn sleep_level(level: u8, p0: f64, p: f64) -> u8 {
    let left = if p0 >= 1.0 { 0.0 } else { ((1.0 - p) / (1.0 - p0)).clamp(0.0, 1.0) };
    (level as f64 * left.powf(GAMMA)).round().clamp(1.0, 254.0) as u8
}

/// A wake-up light's colour at progress `p`, for a light that can do
/// what `l` says, ending at `mired`: the `set` payload's colour part
/// (empty for a light with neither colours nor whites).
pub fn wake_color(l: &FadeLight, mired: u16, p: f64) -> serde_json::Map<String, Value> {
    let mut m = serde_json::Map::new();
    let p = p.clamp(0.0, 1.0);
    if l.color {
        let warm = SUNRISE_MIRED as f64;
        let (x, y) = if p < SUNRISE_PART {
            let w = mired_to_xy(warm);
            let t = smooth(p / SUNRISE_PART);
            (lerp(SUNRISE_XY.0, w.0, t), lerp(SUNRISE_XY.1, w.1, t))
        } else {
            mired_to_xy(lerp(warm, mired as f64, smooth((p - SUNRISE_PART) / (1.0 - SUNRISE_PART))))
        };
        m.insert("color".into(), json!({"x": round4(x), "y": round4(y)}));
    } else if let Some((lo, hi)) = l.color_temp {
        let warm = hi.min(SUNRISE_MIRED).max(lo) as f64;
        let end = mired.clamp(lo, hi) as f64;
        m.insert("color_temp".into(), (lerp(warm, end, smooth(p)).round() as u64).into());
    }
    m
}

fn round4(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

/// A step of a fade: a `set` payload for a light, due at a time.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// When to send it.
    pub at: Instant,
    /// The light.
    pub target: String,
    /// What to set (Zigbee2MQTT's terms; `while_off`: a colour set before
    /// the light is switched on, see `prmp_zigbee`).
    pub payload: Value,
}

#[derive(Debug, Clone)]
struct Lit {
    light: FadeLight,
    /// The next step is due then.
    next: Instant,
    /// Not begun yet (how it is, is taken at its first step).
    first: bool,
    /// The fade switched it on (or found it on): it is ours.
    on: bool,
    /// Its brightness when the fade took it over, and the progress then.
    level: u8,
    p0: f64,
    /// Left alone from now on (switched off by hand, or finished).
    done: bool,
}

/// A fade running over some lights; see the [module documentation](self).
pub struct Fade {
    run: FadeRun,
    lights: Vec<Lit>,
    period: Duration,
    /// Steps sent.
    pub sent: u64,
}

impl Fade {
    /// The fade, its lights beginning 300 ms apart from `now`; `rate`:
    /// steps a second all fades may send together (see [`step_period`]).
    pub fn new(run: FadeRun, now: Instant, rate: f64) -> Fade {
        let period = step_period(run.length, run.lights.len(), rate);
        let lights = run
            .lights
            .iter()
            .enumerate()
            .map(|(i, l)| Lit {
                light: l.clone(),
                next: now + STAGGER * i as u32,
                first: true,
                on: false,
                level: 0,
                p0: 0.0,
                done: false,
            })
            .collect();
        Fade { run, lights, period, sent: 0 }
    }

    /// What it runs.
    pub fn run(&self) -> &FadeRun {
        &self.run
    }

    /// Time between a light's steps.
    pub fn period(&self) -> Duration {
        self.period
    }

    /// Progress at `t`, 0–1.
    pub fn progress(&self, t: Instant) -> f64 {
        progress_of(self.run.start, self.run.length, t)
    }

    /// Whether every light is finished (or left alone).
    pub fn finished(&self) -> bool {
        self.lights.iter().all(|l| l.done)
    }

    /// The steps due by `now`. `state`: a light's last known state
    /// (Zigbee2MQTT's terms); `driven`: the music (or a test) has it: it
    /// waits; `busy`: its last change has not gone out yet: it waits.
    pub fn tick(
        &mut self,
        now: Instant,
        state: impl Fn(&str) -> Option<Value>,
        driven: impl Fn(&str) -> bool,
        busy: impl Fn(&str) -> bool,
    ) -> Vec<Step> {
        let (start, length) = (self.run.start, self.run.length);
        let end = start + length;
        let period = self.period;
        let kind = self.run.kind;
        let progress = |t: Instant| progress_of(start, length, t);
        let mut sent = 0;
        let mut steps = Vec::new();
        for l in &mut self.lights {
            if l.done || now < l.next {
                continue;
            }
            if driven(&l.light.name) || busy(&l.light.name) {
                l.next = now + STEP_MIN.min(period);
                continue;
            }
            let st = state(&l.light.name);
            let is_on = st.as_ref().is_some_and(|s| s["state"] == "ON");
            let level = st.as_ref().and_then(|s| s["brightness"].as_u64()).map(|b| b.clamp(1, 254) as u8);
            let p_now = progress(now);
            if l.first {
                l.first = false;
                l.p0 = p_now;
                match kind {
                    FadeKind::WakeUp { from, to, mired } => {
                        if is_on {
                            l.on = true;
                            l.level = level.unwrap_or(from);
                        } else {
                            // Its colour first (while still off, where the
                            // light takes that), then on at the curve's
                            // level, at once: no flash of how it was.
                            let start = wake_level(from, to, p_now);
                            let color = wake_color(&l.light, mired, p_now);
                            if !color.is_empty() {
                                let mut c = color.clone();
                                c.insert("while_off".into(), true.into());
                                steps.push(Step { at: now, target: l.light.name.clone(), payload: Value::Object(c) });
                            }
                            let mut p = color;
                            p.insert("state".into(), "ON".into());
                            p.insert("brightness".into(), start.into());
                            p.insert("transition".into(), 0.into());
                            steps.push(Step {
                                at: now + Duration::from_millis(250),
                                target: l.light.name.clone(),
                                payload: Value::Object(p),
                            });
                            sent += 2;
                            l.on = true;
                            l.level = 0;
                            l.next = now + AFTER_ON;
                            continue;
                        }
                    }
                    FadeKind::Sleep => {
                        if !is_on {
                            // Off already: left so.
                            l.done = true;
                            continue;
                        }
                        l.on = true;
                        l.level = level.unwrap_or(254);
                    }
                }
            } else if l.on && st.as_ref().is_some_and(|s| s["state"] == "OFF") {
                // Switched off meanwhile (a remote bound to the light, its
                // wall switch): leave it off.
                l.done = true;
                continue;
            }
            // Aim at where the curve is when this step's fade ends.
            let last = now + period >= end;
            let until = if last { end.max(now) } else { now + period };
            let p = progress(until);
            let secs = until.saturating_duration_since(now).as_secs_f64();
            let secs = (secs * 10.0).round() / 10.0;
            let mut payload = serde_json::Map::new();
            match kind {
                FadeKind::WakeUp { from, to, mired } => {
                    // A light that was brighter keeps that until the curve passes it.
                    let b = wake_level(from, to, p).max(l.level);
                    payload.insert("brightness".into(), b.into());
                    payload.extend(wake_color(&l.light, mired, p));
                    payload.insert("transition".into(), secs.into());
                }
                FadeKind::Sleep if last && now >= end => {
                    payload.insert("state".into(), "OFF".into());
                }
                FadeKind::Sleep => {
                    payload.insert("brightness".into(), sleep_level(l.level, l.p0, p).into());
                    payload.insert("transition".into(), secs.into());
                }
            }
            steps.push(Step { at: now, target: l.light.name.clone(), payload: Value::Object(payload) });
            sent += 1;
            match (kind, last) {
                // The sleep fade's last step reaches the lowest level; off follows at the end.
                (FadeKind::Sleep, true) if now < end => l.next = end,
                (_, true) => l.done = true,
                _ => l.next = now + period,
            }
        }
        self.sent += sent;
        steps
    }
}

/// Progress at `t` of a fade from `start` lasting `length`, 0–1.
fn progress_of(start: Instant, length: Duration, t: Instant) -> f64 {
    let len = length.as_secs_f64();
    if len <= 0.0 {
        return 1.0;
    }
    (t.saturating_duration_since(start).as_secs_f64() / len).clamp(0.0, 1.0)
}

/// The payload that brings a light to a wake-up light's end, at once (a
/// remote's "on" during the fade): brightness, and colour as it can.
pub fn wake_end(l: &FadeLight, to: u8, mired: u16) -> Value {
    let mut p = wake_color(l, mired, 1.0);
    p.insert("state".into(), "ON".into());
    p.insert("brightness".into(), to.into());
    p.insert("transition".into(), 1.into());
    Value::Object(p)
}

/// The colour of a `set` payload as `#rrggbb` (for logs and tests).
pub fn hex_of(payload: &Value) -> Option<String> {
    let c = &payload["color"];
    match (c["x"].as_f64(), c["y"].as_f64(), payload["color_temp"].as_f64()) {
        (Some(x), Some(y), _) => Some(Rgb::from_xy(x, y).hex()),
        (_, _, Some(m)) => Some(Rgb::from_mired(m).hex()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    fn routine(action: Action) -> Routine {
        Routine {
            id: 1,
            name: "Morning".into(),
            enabled: true,
            rooms: vec![3],
            action,
            time: Some("07:00".into()),
            days: vec![1, 2, 3, 4, 5],
            date: None,
            only_if_off: true,
            off_after: None,
            skip: None,
            last: None,
        }
    }

    fn wake() -> Action {
        Action::WakeUp { minutes: 20, brightness: 254, color_temp: 250, start_brightness: 1 }
    }

    #[test]
    fn dates() {
        let d = Date::parse("2026-12-21").unwrap();
        assert_eq!(d.weekday(), 1, "a Monday");
        assert_eq!(Date::from_days(0), Date { y: 1970, m: 1, d: 1 });
        assert_eq!(Date { y: 1970, m: 1, d: 1 }.weekday(), 4);
        assert_eq!(d.add_days(11).to_string(), "2027-01-01");
        assert_eq!(Date::parse("2024-02-29").unwrap().add_days(1).to_string(), "2024-03-01");
        assert!(Date::parse("2025-02-29").is_none());
        assert!(Date::parse("2025-13-01").is_none());
        assert!(Date::parse("2025-1-01").is_none());
        for n in -800_000..-799_000 {
            assert_eq!(Date::from_days(n).days(), n);
        }
        assert_eq!(parse_time("07:05"), Some(425));
        assert_eq!(parse_time("7:05"), Some(425));
        assert!(parse_time("24:00").is_none() && parse_time("07:5").is_none() && parse_time("x").is_none());
    }

    #[test]
    fn checks() {
        assert!(routine(wake()).check().is_ok());
        let bad = |f: &dyn Fn(&mut Routine)| {
            let mut r = routine(wake());
            f(&mut r);
            r.check().is_err()
        };
        assert!(bad(&|r| r.name = " ".into()));
        assert!(bad(&|r| r.rooms.clear()));
        assert!(bad(&|r| r.days.clear()), "a time needs days or a date");
        assert!(bad(&|r| r.days = vec![0]));
        assert!(bad(&|r| r.time = Some("25:00".into())));
        assert!(bad(&|r| r.time = None), "days without a time");
        assert!(bad(&|r| r.action = Action::Sleep { minutes: 0 }));
        assert!(bad(
            &|r| r.action = Action::WakeUp { minutes: 20, brightness: 100, color_temp: 250, start_brightness: 150 }
        ));
        assert!(bad(&|r| {
            r.rooms = vec![1, 2];
            r.action = Action::Scene { scene: 4 };
        }));
        let mut manual = routine(Action::Off);
        manual.time = None;
        manual.days.clear();
        assert!(manual.check().is_ok(), "only by hand");
        let mut once = routine(Action::Off);
        once.days.clear();
        once.date = Some("2026-12-24".into());
        assert!(once.check().is_ok());
        // Stored as JSON and read back.
        let r = routine(wake());
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["action"]["kind"], "wake_up");
        assert_eq!(serde_json::from_value::<Routine>(v).unwrap(), r);
        let off: Routine =
            serde_json::from_value(json!({"id": 2, "name": "x", "rooms": [1], "action": {"kind": "off"}})).unwrap();
        assert!(off.enabled && off.time.is_none());
    }

    #[test]
    fn schedule() {
        let z = Fixed(3600);
        let mon = Date::parse("2026-12-21").unwrap();
        let at = |d: Date, h: u32, m: u32| z.unix(d, h * 60 + m);
        let r = routine(wake());
        // Monday 06:30: the wake-up light (06:40–07:00) is next.
        let o = r.next(&z, at(mon, 6, 30)).unwrap();
        assert_eq!((o.start, o.at, o.end), (at(mon, 6, 40), at(mon, 7, 0), at(mon, 7, 0)));
        assert!(r.due(&z, at(mon, 6, 30)).is_none());
        // 06:50: under way.
        assert_eq!(r.due(&z, at(mon, 6, 50)), Some(o));
        // Ran: not again; the next is Tuesday.
        let ran = Routine { last: Some(o.at), ..r.clone() };
        assert!(ran.due(&z, at(mon, 6, 50)).is_none());
        assert_eq!(ran.next(&z, at(mon, 6, 50)).unwrap().at, at(mon.add_days(1), 7, 0));
        // Friday after: Monday next (not the weekend).
        let fri = mon.add_days(4);
        assert_eq!(r.next(&z, at(fri, 8, 0)).unwrap().at, at(mon.add_days(7), 7, 0));
        // Off: nothing.
        assert!(Routine { enabled: false, ..r.clone() }.due(&z, at(mon, 6, 50)).is_none());
        // Switching: due within its window.
        let off = routine(Action::Off);
        assert!(off.due(&z, at(mon, 7, 1)).is_some());
        assert!(off.due(&z, at(mon, 7, 3)).is_none());
        // Sleep: from its time.
        let s = routine(Action::Sleep { minutes: 30 });
        assert_eq!(s.due(&z, at(mon, 7, 20)).unwrap().end, at(mon, 7, 30));
        // Once: that date only.
        let mut once = routine(Action::Off);
        once.days.clear();
        once.date = Some("2026-12-24".into());
        assert_eq!(once.next(&z, at(mon, 8, 0)).unwrap().at, at(mon.add_days(3), 7, 0));
        assert!(once.next(&z, at(mon.add_days(3), 8, 0)).is_none());
        // A wake-up light just after midnight starts the day before.
        let mut early = routine(Action::WakeUp { minutes: 30, brightness: 254, color_temp: 250, start_brightness: 1 });
        early.time = Some("00:10".into());
        early.days = vec![2];
        let tue = mon.add_days(1);
        assert_eq!(early.due(&z, at(mon, 23, 50)).unwrap().at, at(tue, 0, 10));
    }

    #[test]
    fn a_far_date() {
        let mut r = routine(Action::Off);
        r.days.clear();
        r.date = Some("2027-08-01".into());
        let z = Fixed(0);
        let now = Date::parse("2026-12-21").unwrap();
        let day = Date::parse("2027-08-01").unwrap();
        assert_eq!(r.next(&z, z.unix(now, 0)).unwrap().at, z.unix(day, 7 * 60), "months ahead, still shown");
        assert_eq!(r.next(&z, z.unix(day.add_days(1), 0)), None, "over");
    }

    /// A zone with summer time from 02:00 to 03:00 on 2027-03-28 (a gap)
    /// and back from 03:00 to 02:00 on 2027-10-31.
    struct Dst;
    impl Zone for Dst {
        fn unix(&self, date: Date, minute: u32) -> i64 {
            let local = date.days() * 86_400 + minute as i64 * 60;
            let spring = Date::parse("2027-03-28").unwrap().days() * 86_400 + 2 * 3600;
            let autumn = Date::parse("2027-10-31").unwrap().days() * 86_400 + 2 * 3600;
            if local < spring {
                local - 3600
            } else if local < spring + 3600 {
                // In the gap: after it.
                spring - 3600
            } else if local < autumn {
                local - 7200
            } else {
                local - 3600
            }
        }
        fn date(&self, t: i64) -> Date {
            let spring = Date::parse("2027-03-28").unwrap().days() * 86_400 + 3600;
            let autumn = Date::parse("2027-10-31").unwrap().days() * 86_400 + 3600;
            let off = if (spring..autumn).contains(&t) { 7200 } else { 3600 };
            Date::from_days((t + off).div_euclid(86_400))
        }
    }

    #[test]
    fn summer_time() {
        let mut r = routine(Action::Off);
        r.time = Some("02:30".into());
        r.days = (1..=7).collect();
        let sat = Date::parse("2027-03-27").unwrap();
        let sun = sat.add_days(1);
        let before = Dst.unix(sat, 12 * 60);
        // The night with the gap: once, at the end of the gap.
        let o = r.next(&Dst, before).unwrap();
        assert_eq!(o.at, Dst.unix(sun, 2 * 60 + 30));
        assert_eq!(Dst.date(o.at), sun);
        let ran = Routine { last: Some(o.at), ..r.clone() };
        let after = ran.next(&Dst, o.at + 1).unwrap();
        assert_eq!(after.at - o.at, 86_400 - 1800, "the next night is a normal one");
        // The night that repeats an hour: once.
        let oct = Date::parse("2027-10-30").unwrap();
        let o = r.next(&Dst, Dst.unix(oct, 12 * 60)).unwrap();
        let ran = Routine { last: Some(o.at), ..r };
        let n = ran.next(&Dst, o.at + 60).unwrap();
        assert!(n.at - o.at >= 86_400, "not twice in that night");
    }

    #[test]
    fn curves() {
        assert_eq!(wake_level(1, 254, 0.0), 1);
        assert_eq!(wake_level(1, 254, 1.0), 254);
        assert!(wake_level(1, 254, 0.5) < 80, "slow at first");
        let levels: Vec<u8> = (0..=10).map(|i| wake_level(1, 254, i as f64 / 10.0)).collect();
        assert!(levels.windows(2).all(|w| w[0] <= w[1]));
        assert_eq!(sleep_level(200, 0.0, 0.0), 200);
        assert_eq!(sleep_level(200, 0.0, 1.0), 1);
        assert_eq!(sleep_level(200, 0.5, 0.5), 200, "from where it took over");
        // Whites: warm to cool.
        let (x1, _) = mired_to_xy(500.0);
        let (x2, _) = mired_to_xy(153.0);
        assert!(x1 > 0.5 && x2 < 0.33);
        let colour = FadeLight { name: "a".into(), color: true, color_temp: Some((153, 500)) };
        let start = wake_color(&colour, 250, 0.0);
        assert_eq!(start["color"]["x"], SUNRISE_XY.0);
        let end = wake_color(&colour, 250, 1.0);
        let (ex, _) = mired_to_xy(250.0);
        assert!((end["color"]["x"].as_f64().unwrap() - ex).abs() < 1e-3);
        let white = FadeLight { name: "b".into(), color: false, color_temp: Some((250, 454)) };
        assert_eq!(wake_color(&white, 200, 0.0)["color_temp"], 454);
        assert_eq!(wake_color(&white, 200, 1.0)["color_temp"], 250, "within what it takes");
        let dim = FadeLight { name: "c".into(), color: false, color_temp: None };
        assert!(wake_color(&dim, 250, 0.5).is_empty());
        assert_eq!(step_period(Duration::from_secs(1200), 2, 4.0), Duration::from_secs(10));
        assert_eq!(step_period(Duration::from_secs(30), 2, 4.0), STEP_MIN);
        assert_eq!(step_period(Duration::from_secs(7200), 2, 4.0), STEP_MAX);
        assert_eq!(step_period(Duration::from_secs(30), 40, 4.0), Duration::from_secs(10), "many lights");
    }

    /// Runs a fade with simulated lights that take every payload.
    fn simulate(run: FadeRun, states: HashMap<String, Value>, until: Duration) -> (Vec<Step>, HashMap<String, Value>) {
        let t0 = run.start;
        let mut fade = Fade::new(run, t0, 4.0);
        let states = RefCell::new(states);
        let mut all = Vec::new();
        let mut now = t0;
        while now <= t0 + until && !fade.finished() {
            let steps = fade.tick(now, |l| states.borrow().get(l).cloned(), |_| false, |_| false);
            for s in &steps {
                let mut st = states.borrow_mut();
                let e = st.entry(s.target.clone()).or_insert_with(|| json!({"state": "OFF"}));
                if s.payload["while_off"] == true {
                    continue;
                }
                for (k, v) in s.payload.as_object().unwrap() {
                    e[k] = v.clone();
                }
                if s.payload["brightness"].is_u64() {
                    e["state"] = "ON".into();
                }
            }
            all.extend(steps);
            now += Duration::from_millis(250);
        }
        (all, states.into_inner())
    }

    #[test]
    fn wake_up_fade() {
        let t0 = Instant::now();
        let lights = vec![
            FadeLight { name: "a".into(), color: true, color_temp: Some((153, 500)) },
            FadeLight { name: "b".into(), color: false, color_temp: Some((250, 454)) },
        ];
        let run = FadeRun {
            lights,
            kind: FadeKind::WakeUp { from: 1, to: 254, mired: 250 },
            start: t0,
            length: Duration::from_secs(600),
        };
        let states = HashMap::from([
            ("a".to_string(), json!({"state": "OFF", "brightness": 200})),
            ("b".to_string(), json!({"state": "OFF", "brightness": 254})),
        ]);
        let (steps, end) = simulate(run, states, Duration::from_secs(700));
        // Each light: its colour while off, then on at the lowest level at once.
        let a: Vec<&Step> = steps.iter().filter(|s| s.target == "a").collect();
        assert_eq!(a[0].payload["while_off"], true);
        assert_eq!(a[1].payload["state"], "ON");
        assert_eq!(a[1].payload["brightness"], 1);
        assert_eq!(a[1].payload["transition"], 0);
        // Then steps 5 s apart (600 s / 120), brightness rising.
        let levels: Vec<u64> = a[2..].iter().filter_map(|s| s.payload["brightness"].as_u64()).collect();
        assert!(levels.windows(2).all(|w| w[0] <= w[1]), "{levels:?}");
        assert!(a.len() > 100 && a.len() < 130, "{}", a.len());
        assert_eq!(a[3].at - a[2].at, Duration::from_secs(5));
        assert_eq!(a[2].payload["transition"], 5.0);
        // At the end: bright and the white asked for.
        assert_eq!(end["a"]["brightness"], 254);
        assert_eq!(end["b"]["brightness"], 254);
        assert_eq!(end["b"]["color_temp"], 250);
        assert!(steps.iter().all(|s| s.at <= t0 + Duration::from_secs(601)));
    }

    #[test]
    fn a_light_on_keeps_its_brightness_and_one_switched_off_is_left() {
        let t0 = Instant::now();
        let l = |n: &str| FadeLight { name: n.into(), color: false, color_temp: None };
        let run = FadeRun {
            lights: vec![l("a"), l("b")],
            kind: FadeKind::WakeUp { from: 1, to: 254, mired: 250 },
            start: t0,
            length: Duration::from_secs(240),
        };
        let mut fade = Fade::new(run, t0, 4.0);
        let st = |n: &str| match n {
            "a" => Some(json!({"state": "ON", "brightness": 150})),
            _ => Some(json!({"state": "OFF"})),
        };
        let first = fade.tick(t0 + Duration::from_millis(400), st, |_| false, |_| false);
        let a = first.iter().find(|s| s.target == "a").unwrap();
        assert_eq!(a.payload["brightness"], 150, "brighter than the curve: kept");
        // b was switched on by the fade; reported off later: left alone.
        let later = fade.tick(t0 + Duration::from_secs(10), |_| Some(json!({"state": "OFF"})), |_| false, |_| false);
        assert!(later.is_empty());
        assert!(fade.finished());
    }

    #[test]
    fn sleep_fade() {
        let t0 = Instant::now();
        let l = |n: &str| FadeLight { name: n.into(), color: true, color_temp: None };
        let run = FadeRun {
            lights: vec![l("a"), l("b")],
            kind: FadeKind::Sleep,
            start: t0,
            length: Duration::from_secs(300),
        };
        let states = HashMap::from([
            ("a".to_string(), json!({"state": "ON", "brightness": 200})),
            ("b".to_string(), json!({"state": "OFF", "brightness": 254})),
        ]);
        let (steps, end) = simulate(run, states, Duration::from_secs(400));
        assert!(steps.iter().all(|s| s.target == "a"), "a light off stays off");
        let levels: Vec<u64> = steps.iter().filter_map(|s| s.payload["brightness"].as_u64()).collect();
        assert!(levels.windows(2).all(|w| w[0] >= w[1]), "{levels:?}");
        assert_eq!(steps.last().unwrap().payload, json!({"state": "OFF"}));
        assert_eq!(end["a"]["state"], "OFF");
        assert_eq!(end["b"]["state"], "OFF");
        assert!(steps.last().unwrap().at >= t0 + Duration::from_secs(300));
    }

    #[test]
    fn a_resumed_fade_begins_where_it_was() {
        let now = Instant::now();
        let run = FadeRun {
            lights: vec![FadeLight { name: "a".into(), color: false, color_temp: None }],
            kind: FadeKind::WakeUp { from: 1, to: 254, mired: 250 },
            start: now - Duration::from_secs(300),
            length: Duration::from_secs(600),
        };
        let mut fade = Fade::new(run, now, 4.0);
        let steps = fade.tick(now, |_| Some(json!({"state": "OFF"})), |_| false, |_| false);
        assert_eq!(steps[0].payload["brightness"], wake_level(1, 254, 0.5) as u64);
    }

    #[test]
    fn driven_lights_wait() {
        let t0 = Instant::now();
        let run = FadeRun {
            lights: vec![FadeLight { name: "a".into(), color: false, color_temp: None }],
            kind: FadeKind::Sleep,
            start: t0,
            length: Duration::from_secs(60),
        };
        let mut fade = Fade::new(run, t0, 4.0);
        let on = |_: &str| Some(json!({"state": "ON", "brightness": 100}));
        assert!(fade.tick(t0, on, |_| true, |_| false).is_empty());
        assert!(fade.tick(t0 + Duration::from_secs(1), on, |_| false, |_| true).is_empty());
        assert_eq!(fade.tick(t0 + Duration::from_secs(2), on, |_| false, |_| false).len(), 1);
        assert_eq!(hex_of(&json!({"color_temp": 370})).map(|h| h.len()), Some(7));
    }
}
