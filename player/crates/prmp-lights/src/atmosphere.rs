//! Atmospheres: without music, the lights of a room drift slowly through a
//! palette ("Jungle", "Ocean", or one of the user's), each light on its own
//! rhythm, breathing between a low and a high brightness.
//!
//! Zigbee budget: every change goes to one light (unicast, acknowledged),
//! never to a group (a group command is a network-wide broadcast). A light
//! gets one change per period (5–20 s, ± a fifth), its fade lasting until
//! the next one, i.e. 3–15 changes a minute.

use crate::effects::{Color, Command, LightState};
use crate::palette::Rgb;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// Colours per palette, and palettes (the built-in ones included), at most.
pub const MIN_COLORS: usize = 2;
pub const MAX_COLORS: usize = 8;
pub const MAX_PALETTES: usize = 40;

/// The first change after a start fades this long (then the period).
pub const FIRST_FADE: Duration = Duration::from_secs(2);
/// Lights start (and resume) this far apart, not all at once.
const STAGGER: Duration = Duration::from_millis(400);
/// After the music gave a light back: wait this long before going on.
const RESUME_AFTER: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Speed {
    Slow,
    #[default]
    Medium,
    Fast,
}

impl Speed {
    /// Time between a light's changes (each fades over it).
    pub fn period(self) -> Duration {
        match self {
            Speed::Slow => Duration::from_secs(20),
            Speed::Medium => Duration::from_secs(10),
            Speed::Fast => Duration::from_secs(5),
        }
    }
}

fn default_brightness() -> u8 {
    170
}

fn default_depth() -> f64 {
    0.5
}

/// A palette for atmospheres (in `lights.json`): one prmp comes with
/// (seeded, then the user's to change or delete), or the user's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Palette {
    pub id: String,
    pub name: String,
    /// `#rrggbb`, [`MIN_COLORS`] to [`MAX_COLORS`].
    pub colors: Vec<String>,
    /// Defaults when an atmosphere is started with this palette.
    #[serde(default)]
    pub speed: Speed,
    /// The highest brightness (1–254).
    #[serde(default = "default_brightness")]
    pub brightness: u8,
    /// How far the lights dim between their brightest moments (0–1).
    #[serde(default = "default_depth")]
    pub depth: f64,
}

impl Palette {
    pub fn rgb(&self) -> Vec<Rgb> {
        self.colors.iter().filter_map(|c| Rgb::parse(c)).collect()
    }

    /// Whether name, colours and levels are acceptable; why not.
    pub fn check(&self) -> Result<(), String> {
        let n = self.name.trim().chars().count();
        if n == 0 || n > 64 {
            return Err("palette names need 1 to 64 characters".into());
        }
        if !(MIN_COLORS..=MAX_COLORS).contains(&self.colors.len()) {
            return Err(format!("a palette needs {MIN_COLORS} to {MAX_COLORS} colours"));
        }
        if self.colors.iter().any(|c| Rgb::parse(c).is_none()) {
            return Err("colours: \"#rrggbb\"".into());
        }
        check_levels(self.brightness, self.depth)
    }
}

pub fn check_levels(brightness: u8, depth: f64) -> Result<(), String> {
    if !(1..=254).contains(&brightness) {
        return Err("brightness: 1 to 254".into());
    }
    if !(0.0..=1.0).contains(&depth) {
        return Err("depth: 0 to 1".into());
    }
    Ok(())
}

/// The palettes prmp comes with: seeded into `lights.json`, and restored
/// from here (ids stay fixed: the app names them while their name is this).
pub fn builtin() -> Vec<Palette> {
    let p = |id: &str, name: &str, colors: &[&str], speed, brightness, depth| Palette {
        id: id.into(),
        name: name.into(),
        colors: colors.iter().map(|c| c.to_string()).collect(),
        speed,
        brightness,
        depth,
    };
    vec![
        // Greens of leaves and moss, a little sunlight and teal.
        p(
            "jungle",
            "Jungle",
            &["#1e7b1e", "#4caf50", "#8bc34a", "#5e8c1f", "#16a085", "#e3c34a"],
            Speed::Slow,
            160,
            0.5,
        ),
        // Sand, amber, ochre, warm orange.
        p("desert", "Desert", &["#e8c27a", "#ffb300", "#cc7722", "#ff7f27", "#c8553d"], Speed::Slow, 180, 0.4),
        // Deep blue, cyan, teal and slate grey-blue.
        p("ocean", "Ocean", &["#0b3d91", "#00bcd4", "#008b8b", "#5d7a99", "#1e6fd9"], Speed::Slow, 150, 0.6),
        // Orange, pink and purple of an evening sky.
        p("sunset", "Sunset", &["#ff6a00", "#ff4f81", "#8e3fbf", "#e63b2e", "#ffa21f"], Speed::Slow, 170, 0.4),
        // Embers: red to yellow, livelier.
        p("fire", "Fire", &["#d62200", "#ff5a00", "#ff8c00", "#ffb000", "#b81d00"], Speed::Fast, 190, 0.6),
        // Northern lights: green, teal, violet, magenta.
        p("aurora", "Aurora", &["#3ddc84", "#00c2a8", "#7b3fe4", "#c13fd6", "#2e5bff"], Speed::Medium, 160, 0.5),
    ]
}

/// An atmosphere running in a room (kept in `lights.json` while it runs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Atmosphere {
    /// A palette's ID.
    pub palette: String,
    #[serde(default)]
    pub speed: Speed,
    #[serde(default = "default_brightness")]
    pub brightness: u8,
    #[serde(default = "default_depth")]
    pub depth: f64,
}

/// What the runtime needs to run an atmosphere.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    /// The room's lights (never its group).
    pub lights: Vec<String>,
    pub colors: Vec<Rgb>,
    pub period: Duration,
    pub brightness: u8,
    pub depth: f32,
}

/// A small, fast pseudo-random generator (xorshift64*); good enough for
/// lights.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// 0 ≤ x < 1.
    fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n.max(1) as u64) as usize
    }
}

struct Light {
    name: String,
    /// The next change is due then.
    next: Instant,
    /// Its colour (index into the palette).
    colour: usize,
    /// The last change went up (to the bright level).
    up: bool,
    /// The first change is still to come (it switches the light on).
    first: bool,
    /// The music has it.
    paused: bool,
}

/// An atmosphere running in one room.
pub struct Drift {
    run: Run,
    lights: Vec<Light>,
    rng: Rng,
    /// Changes made.
    pub sent: u64,
}

impl Drift {
    pub fn new(run: Run, now: Instant, seed: u64) -> Drift {
        let mut rng = Rng::new(seed);
        let n = run.colors.len().max(1);
        // Neighbours start with different colours.
        let offset = rng.below(n);
        let lights = run
            .lights
            .iter()
            .enumerate()
            .map(|(i, name)| Light {
                name: name.clone(),
                next: now + STAGGER * i as u32,
                colour: (offset + i) % n,
                up: rng.unit() < 0.5,
                first: true,
                paused: false,
            })
            .collect();
        Drift { run, lights, rng, sent: 0 }
    }

    pub fn run(&self) -> &Run {
        &self.run
    }

    /// New levels or speed; the same lights and colours keep their rhythm.
    /// Other lights or colours: start afresh.
    pub fn update(&mut self, run: Run, now: Instant) {
        if run.lights != self.run.lights || run.colors != self.run.colors {
            let seed = self.rng.next_u64();
            *self = Drift::new(run, now, seed);
            return;
        }
        if run.period < self.run.period {
            for l in &mut self.lights {
                l.next = l.next.min(now + run.period);
            }
        }
        self.run = run;
    }

    /// Whether the music has (some of) its lights.
    pub fn paused(&self) -> bool {
        self.lights.iter().any(|l| l.paused)
    }

    /// The changes due by `now`. `driven`: the music (or a test) has the
    /// light: leave it alone and go on when it is given back. `off`: it was
    /// switched off: leave it off.
    pub fn tick(&mut self, now: Instant, driven: impl Fn(&str) -> bool, off: impl Fn(&str) -> bool) -> Vec<Command> {
        let mut out = Vec::new();
        let n = self.run.colors.len();
        if n == 0 {
            return out;
        }
        for i in 0..self.lights.len() {
            let l = &mut self.lights[i];
            if driven(&l.name) {
                l.paused = true;
                continue;
            }
            if l.paused {
                // Given back as it was when the music took it: go on from there.
                l.paused = false;
                l.next = now + RESUME_AFTER + STAGGER * i as u32;
                continue;
            }
            if now < l.next {
                continue;
            }
            let period = self.run.period.mul_f32(0.8 + 0.4 * self.rng.unit());
            let l = &mut self.lights[i];
            if !l.first && off(&l.name) {
                l.next = now + period;
                continue;
            }
            let first = l.first;
            // Another colour, unlike the neighbours' where the palette allows.
            if !first {
                let mine = self.lights[i].colour;
                let near: Vec<usize> = [i.wrapping_sub(1), i + 1]
                    .into_iter()
                    .filter_map(|j| self.lights.get(j).map(|o| o.colour))
                    .collect();
                let mut choice: Vec<usize> = (0..n).filter(|c| *c != mine && !near.contains(c)).collect();
                if choice.is_empty() {
                    choice = (0..n).filter(|c| *c != mine).collect();
                }
                if !choice.is_empty() {
                    let c = choice[self.rng.below(choice.len())];
                    self.lights[i].colour = c;
                }
            }
            // Breathing: up and down in turns, a little uneven.
            let jitter = 0.94 + 0.12 * self.rng.unit();
            let high = self.run.brightness as f32;
            let low = high * (1.0 - self.run.depth.clamp(0.0, 1.0));
            let l = &mut self.lights[i];
            l.up = !l.up;
            let level = ((if l.up { high } else { low }) * jitter).round().clamp(1.0, 254.0) as u8;
            let fade = if first { FIRST_FADE } else { period };
            l.next = if first { now + FIRST_FADE + self.run.period.mul_f32(self.rng.unit()) } else { now + period };
            let l = &mut self.lights[i];
            l.first = false;
            let colour = self.run.colors[l.colour].for_bulb(0.0);
            out.push(Command {
                at: now,
                target: l.name.clone(),
                state: LightState {
                    state: first.then_some("ON"),
                    brightness: Some(level),
                    color: Some(Color { hex: colour.hex() }),
                    transition: Some((fade.as_secs_f32() * 10.0).round() / 10.0),
                },
                droppable: false,
            });
        }
        self.sent += out.len() as u64;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn run(lights: &[&str], speed: Speed) -> Run {
        let p = builtin().into_iter().find(|p| p.id == "jungle").unwrap();
        Run {
            lights: lights.iter().map(|l| l.to_string()).collect(),
            colors: p.rgb(),
            period: speed.period(),
            brightness: 200,
            depth: 0.5,
        }
    }

    /// Ten minutes in 250 ms ticks (as the runtime does).
    fn simulate(d: &mut Drift, now: Instant, secs: u64) -> Vec<Command> {
        let mut out = vec![];
        for t in 0..secs * 4 {
            out.extend(d.tick(now + Duration::from_millis(250 * t), |_| false, |_| false));
        }
        out
    }

    #[test]
    fn builtin_palettes_are_valid() {
        let all = builtin();
        assert!(all.len() >= 5);
        for p in &all {
            p.check().unwrap();
            assert_eq!(p.rgb().len(), p.colors.len());
        }
        let bad = Palette { colors: vec!["#00ff00".into()], ..all[0].clone() };
        assert!(bad.check().is_err(), "one colour is not a palette");
        assert!(Palette { name: " ".into(), ..all[0].clone() }.check().is_err());
        assert!(Palette { colors: vec!["#00ff00".into(), "green".into()], ..all[0].clone() }.check().is_err());
        assert!(check_levels(0, 0.5).is_err() && check_levels(200, 1.5).is_err());
    }

    #[test]
    fn unicast_slow_and_from_the_palette() {
        let now = Instant::now();
        let lights = ["a", "b", "c", "d"];
        for speed in [Speed::Slow, Speed::Medium, Speed::Fast] {
            let r = run(&lights, speed);
            let palette: Vec<String> = r.colors.iter().map(|c| c.for_bulb(0.0).hex()).collect();
            let mut d = Drift::new(r, now, 7);
            let cmds = simulate(&mut d, now, 600);
            // Only the room's lights, one at a time, acknowledged.
            assert!(cmds.iter().all(|c| lights.contains(&c.target.as_str()) && !c.droppable));
            let per_light = 600.0 / speed.period().as_secs_f32();
            for l in lights {
                let mine: Vec<&Command> = cmds.iter().filter(|c| c.target == l).collect();
                // About one change per period: at most 1/0.8 of that (and the first).
                let n = mine.len() as f32;
                assert!(n <= per_light / 0.8 + 2.0 && n >= per_light / 1.2 - 1.0, "{speed:?} {l}: {n}");
                for w in mine.windows(2).skip(1) {
                    let gap = w[1].at - w[0].at;
                    assert!(gap >= speed.period().mul_f32(0.8) - Duration::from_millis(250), "{gap:?}");
                    // The fade lasts until the next change.
                    let fade = Duration::from_secs_f32(w[0].state.transition.unwrap());
                    assert!(fade.abs_diff(gap) <= Duration::from_millis(400), "{fade:?} vs {gap:?}");
                }
                // Each change another colour of the palette; breathing up and down.
                for w in mine.windows(2) {
                    let (a, b) = (&w[0].state, &w[1].state);
                    assert_ne!(a.color, b.color);
                    assert!(palette.contains(&b.color.as_ref().unwrap().hex));
                    assert_ne!(a.brightness > Some(150), b.brightness > Some(150), "{a:?} {b:?}");
                }
                // Switched on with the first change only.
                assert_eq!(mine[0].state.state, Some("ON"));
                assert!(mine[1..].iter().all(|c| c.state.state.is_none()));
            }
            // At most a few commands per light and minute over the network.
            assert!(cmds.len() as f32 / 10.0 / lights.len() as f32 <= 60.0 / speed.period().as_secs_f32() / 0.8 + 0.5);
        }
    }

    #[test]
    fn neighbours_differ_and_lights_keep_their_own_rhythm() {
        let now = Instant::now();
        let mut d = Drift::new(run(&["a", "b", "c"], Speed::Medium), now, 3);
        let first = d.tick(now + Duration::from_secs(1), |_| false, |_| false);
        assert_eq!(first.len(), 3, "staggered over the first second");
        assert_ne!(first[0].state.color, first[1].state.color);
        assert_ne!(first[1].state.color, first[2].state.color);
        // Afterwards the lights change at different moments.
        let cmds = simulate(&mut d, now + Duration::from_secs(2), 60);
        let times = |l: &str| cmds.iter().filter(|c| c.target == l).map(|c| c.at).collect::<Vec<_>>();
        assert_ne!(times("a"), times("b"));
        // With six colours and two neighbours, never a neighbour's colour.
        let mut colour: HashMap<String, String> =
            first.iter().map(|c| (c.target.clone(), c.state.color.clone().unwrap().hex)).collect();
        for c in &cmds {
            let hex = c.state.color.clone().unwrap().hex;
            if c.target == "b" {
                assert!(hex != colour["a"] && hex != colour["c"]);
            }
            colour.insert(c.target.clone(), hex);
        }
    }

    #[test]
    fn pauses_for_the_music_and_skips_lights_switched_off() {
        let now = Instant::now();
        let mut d = Drift::new(run(&["a", "b"], Speed::Fast), now, 5);
        assert_eq!(d.tick(now + Duration::from_secs(1), |_| false, |_| false).len(), 2);
        // The music has "a": nothing for it, "b" goes on.
        let mut t = now + Duration::from_secs(1);
        let mut during = vec![];
        for _ in 0..120 {
            t += Duration::from_millis(250);
            during.extend(d.tick(t, |l| l == "a", |_| false));
        }
        assert!(d.paused());
        assert!(during.iter().all(|c| c.target == "b") && !during.is_empty());
        // Given back: "a" goes on after a moment, without switching on.
        assert!(d.tick(t + Duration::from_millis(250), |_| false, |_| false).iter().all(|c| c.target != "a"));
        assert!(!d.paused());
        let after = simulate(&mut d, t + Duration::from_millis(500), 10);
        let a: Vec<_> = after.iter().filter(|c| c.target == "a").collect();
        assert!(!a.is_empty() && a.iter().all(|c| c.state.state.is_none()));
        // "b" switched off by hand: left off.
        let off = simulate_with_off(&mut d, t + Duration::from_secs(11), 30, "b");
        assert!(off.iter().all(|c| c.target == "a"));
    }

    fn simulate_with_off(d: &mut Drift, now: Instant, secs: u64, off: &str) -> Vec<Command> {
        let mut out = vec![];
        for t in 0..secs * 4 {
            out.extend(d.tick(now + Duration::from_millis(250 * t), |_| false, |l| l == off));
        }
        out
    }

    #[test]
    fn updates_keep_the_rhythm_or_start_afresh() {
        let now = Instant::now();
        let mut d = Drift::new(run(&["a", "b"], Speed::Slow), now, 9);
        simulate(&mut d, now, 5);
        // Faster: the next change comes within the new period.
        let mut faster = run(&["a", "b"], Speed::Fast);
        d.update(faster.clone(), now + Duration::from_secs(5));
        let soon = simulate(&mut d, now + Duration::from_secs(5), 6);
        assert!(soon.iter().any(|c| c.target == "a") && soon.iter().any(|c| c.target == "b"));
        assert!(soon.iter().all(|c| c.state.state.is_none()));
        // Other colours: from the start, switching on.
        faster.colors = builtin()[2].rgb();
        d.update(faster, now + Duration::from_secs(20));
        let fresh = d.tick(now + Duration::from_secs(21), |_| false, |_| false);
        assert_eq!(fresh.len(), 2);
        assert!(fresh.iter().all(|c| c.state.state == Some("ON")));
    }
}
