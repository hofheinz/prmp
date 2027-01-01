//! Whether a video plays smoothly, for the log: when pictures are dropped,
//! or mpv stops to wait for data, one line says for how long, how much and
//! what the player was busy with. Seconds of choppy playback are over
//! before anyone can look, and the line tells their usual causes apart:
//! data that come too slowly (little held in advance, pauses), a processor
//! with too much to do, or one slowed by heat or a weak power supply.

use std::collections::HashMap;
use std::time::Duration;

/// How often mpv's counters are looked at.
pub const EVERY: Duration = Duration::from_secs(5);
/// So many pictures dropped within [`EVERY`] are seen as choppy.
const SEEN: u64 = 10;
/// The first looks after a start or a jump do not count: pictures are
/// always dropped there.
const SETTLES: u32 = 2;
/// A choppy time this long is reported while it goes on.
const LONG: u32 = 12;

/// What mpv has counted since it started.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Counts {
    /// Pictures dropped by the output, because they came late.
    pub dropped: u64,
    /// Pictures the decoder left out.
    pub decoder: u64,
    /// Stops to wait for data, and their time.
    pub waits: u32,
    pub waited: Duration,
}

impl Counts {
    fn since(self, old: Counts) -> Counts {
        Counts {
            dropped: self.dropped.saturating_sub(old.dropped),
            decoder: self.decoder.saturating_sub(old.decoder),
            waits: self.waits.saturating_sub(old.waits),
            waited: self.waited.saturating_sub(old.waited),
        }
    }

    fn add(&mut self, more: Counts) {
        self.dropped += more.dropped;
        self.decoder += more.decoder;
        self.waits += more.waits;
        self.waited += more.waited;
    }

    fn choppy(&self) -> bool {
        // A wait may go on from the last look.
        self.dropped + self.decoder >= SEEN || self.waits > 0 || self.waited > Duration::ZERO
    }
}

/// A time of choppy playback.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Choppy {
    /// Where in the video it began (ms).
    pub at: u64,
    /// How many looks ([`EVERY`]) it has lasted.
    looks: u32,
    pub counts: Counts,
    /// The least that was held of the video ahead of the picture (seconds).
    pub held: Option<f64>,
    /// What the player was busy with ([`Machine`]).
    pub machine: Option<Machine>,
}

impl Choppy {
    /// What it shows now, in the middle of it.
    pub fn saw(&mut self, held: Option<f64>) {
        self.held = match (self.held, held) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
    }
}

impl std::fmt::Display for Choppy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let c = &self.counts;
        let mut said = Vec::new();
        if c.waits > 0 {
            let times = if c.waits == 1 { "once".to_string() } else { format!("{} times", c.waits) };
            said.push(format!("waited for data {times}, {:.1} s in all", c.waited.as_secs_f64()));
        }
        if c.dropped + c.decoder > 0 {
            said.push(format!("{} pictures dropped ({} of them by the decoder)", c.dropped + c.decoder, c.decoder));
        }
        // (None at all, if it had to wait.)
        if let Some(h) = self.held.filter(|_| c.waits == 0) {
            said.push(format!("{h:.0} s of it held in advance at the least"));
        }
        if let Some(m) = self.machine.as_ref().map(Machine::to_string).filter(|m| !m.is_empty()) {
            said.push(m);
        }
        let s = self.at / 1000;
        write!(
            f,
            "not smooth for about {} s from {}:{:02}:{:02}: {}",
            u64::from(self.looks) * EVERY.as_secs(),
            s / 3600,
            s / 60 % 60,
            s % 60,
            said.join("; ")
        )
    }
}

/// Follows mpv's counters, a look every [`EVERY`].
#[derive(Debug, Default)]
pub struct Smooth {
    last: Counts,
    restarts: u64,
    /// Looks since the last start or jump.
    settled: u32,
    now: Option<Choppy>,
}

impl Smooth {
    /// One look: a choppy time that is over (or goes on for long). `plays`:
    /// not paused; `restarts`: starts and jumps so far; `at`: the position.
    pub fn look(&mut self, counts: Counts, restarts: u64, plays: bool, at: u64) -> Option<Choppy> {
        let new = counts.since(std::mem::replace(&mut self.last, counts));
        if restarts != self.restarts || !plays || restarts == 0 {
            self.restarts = restarts;
            self.settled = 0;
            return self.now.take();
        }
        self.settled += 1;
        if self.settled < SETTLES || !new.choppy() {
            return self.now.take();
        }
        let begun = at.saturating_sub(EVERY.as_millis() as u64);
        let c = self.now.get_or_insert_with(|| Choppy { at: begun, ..Choppy::default() });
        c.looks += 1;
        c.counts.add(new);
        if c.looks >= LONG { self.now.take() } else { None }
    }

    /// The choppy time that goes on now.
    pub fn now(&mut self) -> Option<&mut Choppy> {
        self.now.as_mut()
    }

    /// The video has ended.
    pub fn end(&mut self) -> Option<Choppy> {
        self.now.take()
    }
}

/// How the player itself is: its processor's temperature and speed, its
/// power supply, and the programs that keep it busy.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Machine {
    /// °C.
    pub temperature: Option<u32>,
    /// The processor's speed now and at most (MHz).
    pub speed: Option<(u32, u32)>,
    /// A Raspberry Pi whose power supply is too weak.
    pub low_voltage: bool,
    /// Programs by name and share of one processor core (%), busiest first.
    pub busy: Vec<(String, u32)>,
}

impl std::fmt::Display for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut said = Vec::new();
        if let Some((now, most)) = self.speed {
            said.push(format!("{now} of {most} MHz"));
        }
        if let Some(t) = self.temperature {
            said.push(format!("{t} °C"));
        }
        if self.low_voltage {
            said.push("the power supply is too weak".into());
        }
        if !self.busy.is_empty() {
            let b: Vec<String> = self.busy.iter().map(|(n, p)| format!("{n} {p} %")).collect();
            said.push(format!("busiest: {}", b.join(", ")));
        }
        if said.is_empty() { Ok(()) } else { write!(f, "processor: {}", said.join(", ")) }
    }
}

impl Machine {
    /// How it is now. Takes about a second, to see who is busy.
    pub fn look() -> Machine {
        let number = |p: &str| std::fs::read_to_string(p).ok()?.trim().parse::<u32>().ok();
        let cpu = |n: &str| number(&format!("/sys/devices/system/cpu/cpu0/cpufreq/{n}")).map(|khz| khz / 1000);
        let speed = cpu("scaling_cur_freq").zip(cpu("cpuinfo_max_freq"));
        let before = ticks();
        std::thread::sleep(Duration::from_secs(1));
        Machine {
            temperature: number("/sys/class/thermal/thermal_zone0/temp").map(|t| t / 1000),
            speed,
            low_voltage: low_voltage(),
            busy: busiest(&before, &ticks()),
        }
    }
}

/// The Raspberry Pi's firmware says so since the last look at it
/// (the driver `rpi_volt`).
fn low_voltage() -> bool {
    let Ok(all) = std::fs::read_dir("/sys/class/hwmon") else { return false };
    let read = |p: std::path::PathBuf| std::fs::read_to_string(p).unwrap_or_default();
    all.flatten()
        .map(|d| d.path())
        .any(|d| read(d.join("name")).trim() == "rpi_volt" && read(d.join("in0_lcrit_alarm")).trim() == "1")
}

/// Processor time so far (in hundredths of a second) by process, with its
/// name.
fn ticks() -> HashMap<u32, (String, u64)> {
    let Ok(all) = std::fs::read_dir("/proc") else { return HashMap::new() };
    all.flatten()
        .filter_map(|e| {
            let pid: u32 = e.file_name().to_str()?.parse().ok()?;
            let stat = std::fs::read_to_string(e.path().join("stat")).ok()?;
            Some((pid, parse_stat(&stat)?))
        })
        .collect()
}

/// Name and processor time from `/proc/PID/stat`.
fn parse_stat(stat: &str) -> Option<(String, u64)> {
    let (name, rest) = stat.split_once('(')?.1.rsplit_once(')')?;
    let f: Vec<&str> = rest.split_whitespace().collect();
    // "kworker/u8:3-events" and its like: one name for all.
    let name = name.split('/').next().unwrap_or(name);
    Some((name.to_string(), f.get(11)?.parse::<u64>().ok()? + f.get(12)?.parse::<u64>().ok()?))
}

/// The three busiest programs between two looks a second apart.
fn busiest(before: &HashMap<u32, (String, u64)>, after: &HashMap<u32, (String, u64)>) -> Vec<(String, u32)> {
    let mut by: HashMap<&str, u64> = HashMap::new();
    for (pid, (name, t)) in after {
        let old = before.get(pid).map_or(0, |b| b.1);
        *by.entry(name).or_default() += t.saturating_sub(old);
    }
    let mut all: Vec<(String, u32)> =
        by.into_iter().filter(|(_, t)| *t >= 5).map(|(n, t)| (n.to_string(), t as u32)).collect();
    all.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    all.truncate(3);
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dropped(n: u64) -> Counts {
        Counts { dropped: n, ..Counts::default() }
    }

    #[test]
    fn a_choppy_time_is_told_once_it_is_over() {
        let mut s = Smooth::default();
        // Not started; then the start with its usual dropped pictures.
        assert_eq!(s.look(dropped(0), 0, true, 0), None);
        assert_eq!(s.look(dropped(20), 1, true, 2_000), None);
        assert_eq!(s.look(dropped(40), 1, true, 7_000), None);
        // A few are not seen.
        assert_eq!(s.look(dropped(45), 1, true, 12_000), None);
        assert!(s.now().is_none());
        // Ten seconds of it.
        assert_eq!(s.look(dropped(75), 1, true, 3_605_000), None);
        s.now().unwrap().saw(Some(31.0));
        let c = Counts { dropped: 85, decoder: 12, waits: 2, waited: Duration::from_millis(1500) };
        assert_eq!(s.look(c, 1, true, 3_610_000), None);
        s.now().unwrap().saw(Some(0.4));
        let was = s.look(c, 1, true, 3_615_000).unwrap();
        assert_eq!(
            was.to_string(),
            "not smooth for about 10 s from 1:00:00: waited for data 2 times, 1.5 s in all; \
             52 pictures dropped (12 of them by the decoder)"
        );
        assert_eq!(s.look(c, 1, true, 3_620_000), None);
        // A wait that goes on over several looks counts in full.
        let waits = |ms| Counts { waits: 3, waited: Duration::from_millis(ms), ..c };
        assert_eq!(s.look(waits(3_000), 1, true, 3_625_000), None);
        assert_eq!(s.look(waits(6_500), 1, true, 3_625_000), None);
        let was = s.look(waits(6_500), 1, true, 3_630_000).unwrap();
        assert_eq!(was.to_string(), "not smooth for about 10 s from 1:00:20: waited for data once, 5.0 s in all");
        // Nothing but dropped pictures, with enough of the video at hand.
        assert_eq!(s.look(Counts { dropped: 105, ..waits(6_500) }, 1, true, 3_640_000), None);
        s.now().unwrap().saw(Some(31.0));
        let was = s.end().unwrap().to_string();
        assert!(
            was.ends_with(": 20 pictures dropped (0 of them by the decoder); 31 s of it held in advance at the least")
        );
    }

    #[test]
    fn a_jump_or_a_pause_is_none() {
        let mut s = Smooth::default();
        for i in 0..4 {
            assert_eq!(s.look(dropped(0), 1, true, i * 5_000), None);
        }
        // A jump drops pictures, and so does going on after a pause.
        assert_eq!(s.look(dropped(50), 2, true, 90_000), None);
        assert_eq!(s.look(dropped(70), 2, true, 95_000), None);
        assert_eq!(s.look(dropped(70), 2, false, 95_000), None);
        assert_eq!(s.look(dropped(100), 2, true, 95_100), None);
        assert!(s.now().is_none());
        // It ends in the middle of it, or goes on for long.
        assert_eq!(s.look(dropped(200), 2, true, 100_000), None);
        assert_eq!(s.end().unwrap().counts.dropped, 100);
        let told = (1..=24).filter_map(|i| s.look(dropped(200 + i * 100), 2, true, 100_000)).count();
        assert_eq!(told, 2);
    }

    #[test]
    fn who_is_busy() {
        let stat = "812 (Web Content (x)) S 1 812 812 0 -1 4194560 1 0 0 0 1500 250 0 0 20 0 9 0 5 1 2";
        assert_eq!(parse_stat(stat), Some(("Web Content (x)".into(), 1750)));
        assert_eq!(parse_stat("7 (kworker/u8:3-ev) I 2 0 0 0 -1 1 0 0 0 0 0 9 0 0 20"), Some(("kworker".into(), 9)));
        let at = |l: &[(u32, &str, u64)]| l.iter().map(|(p, n, t)| (*p, (n.to_string(), *t))).collect();
        let busy = busiest(
            &at(&[(1, "mpv", 100), (2, "prmpd", 50), (3, "sh", 7), (4, "ffmpeg", 0)]),
            &at(&[(1, "mpv", 280), (2, "prmpd", 62), (3, "sh", 8), (4, "ffmpeg", 30), (5, "ffmpeg", 20)]),
        );
        assert_eq!(busy, [("mpv".into(), 180), ("ffmpeg".into(), 50), ("prmpd".into(), 12)]);
        let m = Machine { temperature: Some(84), speed: Some((1500, 2400)), low_voltage: true, busy };
        assert_eq!(
            m.to_string(),
            "processor: 1500 of 2400 MHz, 84 °C, the power supply is too weak, \
             busiest: mpv 180 %, ffmpeg 50 %, prmpd 12 %"
        );
        assert_eq!(Machine::default().to_string(), "");
        // This machine: no more than three, and no failure.
        assert!(Machine::look().busy.len() <= 3);
    }
}
