//! From analysis frames and track colours to light commands, each with the
//! time it must be *sent* so that the light changes when the sound is heard.
//!
//! Safety: pulses at most 2.5 per second (photosensitivity guidance is
//! below 3 flashes per second), and the brightness swing is limited.
//!
//! Zigbee budget: changes that follow the music go to each light (unicast),
//! never to a group. A group command is a network-wide broadcast, and each
//! router remembers recent broadcasts for ~9 s in a small table: a steady
//! stream of them fills it within seconds, after which everything (the
//! unicasts too) is delayed or lost. Pulse sends one change per beat and
//! light; Mood a few per minute.

use crate::analysis::{Frame, Grid};
use crate::palette::Rgb;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// How the lights follow the music. Serialised in snake case (`scene`,
/// `ambient`, `pulse`, `mood`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    /// Colours from the cover, changed per track.
    #[default]
    Scene,
    /// Scene, with brightness following the loudness.
    Ambient,
    /// Scene, with a pulse on each beat and the colours moving on.
    Pulse,
    /// Slow: every few seconds the lights drift to the cover's colours,
    /// tinted by the sound (warmer with more bass, cooler with more
    /// treble) and as bright as the passage is loud; sooner when the music
    /// changes a lot. Easy on any Zigbee network.
    Mood,
}

/// Settings for following the music (kept by prmpd). Missing fields take
/// their defaults when deserialised.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The effect.
    pub effect: Effect,
    /// 0–1: brightness and the size of changes.
    pub intensity: f32,
    /// Zigbee2MQTT names of the lights, in the order they stand.
    pub lights: Vec<String>,
    /// A Zigbee2MQTT group with these lights: one message moves them all.
    pub group: Option<String>,
    /// Send commands this much before the sound leaves the player (ms):
    /// the bulbs' latency (Zigbee, ~100–200 ms) minus the soundbar's delay.
    /// Negative if the soundbar is slower than the lights. Taken as
    /// −1000…2000.
    pub lead_ms: i32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { effect: Effect::Scene, intensity: 0.6, lights: vec![], group: None, lead_ms: 120 }
    }
}

/// What a light should do (Zigbee2MQTT `set` payload).
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub struct LightState {
    /// `"ON"` or `"OFF"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<&'static str>,
    /// Brightness, 0–254.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brightness: Option<u8>,
    /// Colour.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    /// Seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transition: Option<f32>,
}

/// A colour as Zigbee2MQTT takes it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Color {
    /// `#rrggbb`.
    pub hex: String,
}

/// A light command and when to send it.
#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    /// When to send it.
    pub at: Instant,
    /// A light or group name.
    pub target: String,
    /// What to set.
    pub state: LightState,
    /// A pulse that comes too late is better dropped than shown.
    pub droppable: bool,
}

/// What the effects made of the music (for diagnostics).
#[derive(Debug, Clone, Default, Serialize)]
pub struct EffectStats {
    /// Onsets seen.
    pub onsets: u64,
    /// Onsets strong enough for a pulse without a beat grid.
    pub strong_onsets: u64,
    /// Pulses on predicted beats.
    pub grid_pulses: u64,
    /// Pulses on onsets (without a usable grid).
    pub onset_pulses: u64,
    /// Beats skipped: too close to the previous pulse.
    pub too_close: u64,
    /// Onset pulses that could not be sent ahead by the full lead.
    pub onset_pulses_behind: u64,
}

const MIN_PULSE_GAP: Duration = Duration::from_millis(400);
/// Onsets at least this strong pulse when there is no beat grid.
const STRONG_ONSET: f32 = 0.35;
const AMBIENT_GAP: Duration = Duration::from_millis(1000);
/// Mood: a change this often, or sooner (but not before the short gap)
/// when the loudness moved by `MOOD_JUMP_DB`.
pub(crate) const MOOD_GAP: Duration = Duration::from_secs(6);
const MOOD_MIN_GAP: Duration = Duration::from_millis(1500);
const MOOD_JUMP_DB: f32 = 6.0;
/// Tints for bass-heavy and treble-heavy passages.
const WARM_TINT: Rgb = Rgb(255, 110, 30);
const COOL_TINT: Rgb = Rgb(70, 120, 255);
/// Beats from the grid are used when it is at least this sure.
pub(crate) const GRID_CONFIDENCE: f32 = 0.3;

/// Turns analysis frames and track colours into [`Command`]s for the chosen
/// effect. Owned by the lights runtime.
pub struct Effects {
    /// The settings in use.
    pub settings: Settings,
    palette: Vec<Rgb>,
    /// Rotation of the palette over the lights (pulse mode).
    shift: usize,
    beats: u32,
    loud_avg: Option<f32>,
    last_level: Option<(Instant, u8)>,
    last_pulse: Option<Instant>,
    last_skip: Option<Instant>,
    /// Smoothed band shares and loudness (over ~2 s), for Mood.
    bands: Option<(f32, f32, f32)>,
    short_db: Option<f32>,
    /// Mood: the last change (sent then, at this loudness), and how many.
    mood_last: Option<(Instant, f32)>,
    moods: u32,
    /// What the effects made of the music so far.
    pub stats: EffectStats,
}

impl Effects {
    /// Effects with `settings` and a warm white until the first track's colours.
    pub fn new(settings: Settings) -> Self {
        Effects {
            settings,
            palette: vec![crate::palette::WARM],
            shift: 0,
            beats: 0,
            loud_avg: None,
            last_level: None,
            last_pulse: None,
            last_skip: None,
            bands: None,
            short_db: None,
            mood_last: None,
            moods: 0,
            stats: EffectStats::default(),
        }
    }

    /// When to send a change that should be seen at `heard`.
    fn send_at(&self, heard: Instant) -> Instant {
        let lead = self.settings.lead_ms.clamp(-1000, 2000);
        if lead >= 0 {
            heard.checked_sub(Duration::from_millis(lead as u64)).unwrap_or(heard)
        } else {
            heard + Duration::from_millis(lead.unsigned_abs() as u64)
        }
    }

    /// How far ahead of the sound commands go out (0 if they go later).
    fn lead(&self) -> Duration {
        Duration::from_millis(self.settings.lead_ms.max(0) as u64)
    }

    /// Normal brightness (0–254).
    pub fn base(&self) -> u8 {
        (50.0 + 160.0 * self.settings.intensity.clamp(0.0, 1.0)) as u8
    }

    /// Targets for changes that are the same on every light (and rare:
    /// a group goes out as a broadcast).
    pub fn all(&self) -> Vec<String> {
        match &self.settings.group {
            Some(g) => vec![g.clone()],
            None => self.settings.lights.clone(),
        }
    }

    /// Targets for changes that follow the music: each light.
    fn each(&self) -> Vec<String> {
        self.settings.lights.clone()
    }

    fn colours(&self, at: Instant, transition: f32) -> Vec<Command> {
        self.settings
            .lights
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let c = self.palette[(i + self.shift) % self.palette.len()].for_bulb(0.55);
                Command {
                    at,
                    target: name.clone(),
                    state: LightState {
                        state: Some("ON"),
                        color: Some(Color { hex: c.hex() }),
                        brightness: Some(self.base()),
                        transition: Some(transition),
                    },
                    droppable: false,
                }
            })
            .collect()
    }

    /// A new track starts at `heard` (when it is heard), with these colours.
    pub fn track(&mut self, palette: Vec<Rgb>, heard: Instant, now: Instant) -> Vec<Command> {
        self.palette = if palette.is_empty() { vec![crate::palette::WARM] } else { palette };
        self.shift = 0;
        self.beats = 0;
        self.loud_avg = None;
        let at = self.send_at(heard).max(now);
        self.mood_last = None;
        self.moods = 0;
        self.colours(at, 2.0)
    }

    /// The scene again (after a pause, or new settings).
    pub fn refresh(&mut self, now: Instant) -> Vec<Command> {
        self.colours(now, 1.0)
    }

    /// One analysis frame (heard at `f.at`), with the current beat grid.
    pub fn frame(&mut self, f: &Frame, grid: Option<Grid>, now: Instant) -> Vec<Command> {
        let avg = self.loud_avg.get_or_insert(f.loudness_db);
        *avg += 0.002 * (f.loudness_db - *avg);
        let avg = *avg;
        let b = self.bands.get_or_insert((f.bass, f.mid, f.high));
        let k = 0.005; // ~2 s at 100 frames per second
        *b = (b.0 + k * (f.bass - b.0), b.1 + k * (f.mid - b.1), b.2 + k * (f.high - b.2));
        let short = self.short_db.get_or_insert(f.loudness_db);
        *short += k * (f.loudness_db - *short);
        if let Some(o) = f.onset {
            self.stats.onsets += 1;
            if o >= STRONG_ONSET {
                self.stats.strong_onsets += 1;
            }
        }
        match self.settings.effect {
            Effect::Scene => vec![],
            Effect::Ambient => self.ambient(f, avg, now),
            Effect::Pulse => self.pulse(f, grid, now),
            Effect::Mood => self.mood(avg, now),
        }
    }

    fn mood(&mut self, avg: f32, now: Instant) -> Vec<Command> {
        let short = self.short_db.unwrap_or(avg);
        let transition = match self.mood_last {
            None => MOOD_GAP,
            Some((t, _)) if now >= t + MOOD_GAP => MOOD_GAP,
            Some((t, db)) if now >= t + MOOD_MIN_GAP && (short - db).abs() >= MOOD_JUMP_DB => MOOD_MIN_GAP,
            Some(_) => return vec![],
        };
        // The first change of a track waits a whole gap (the track's
        // colours were just set).
        if self.mood_last.is_none() {
            self.mood_last = Some((now, short));
            return vec![];
        }
        self.mood_last = Some((now, short));
        self.moods += 1;
        // Every third change, the colours move one light on.
        if self.moods.is_multiple_of(3) && self.settings.lights.len() > 1 && self.palette.len() > 1 {
            self.shift += 1;
        }
        let (bass, _, high) = self.bands.unwrap_or((0.5, 0.3, 0.2));
        let warmth = bass / (bass + high).max(1e-3); // 0 (treble) … 1 (bass)
        let tint = if warmth >= 0.5 { WARM_TINT } else { COOL_TINT };
        let amount = (warmth - 0.5).abs() * 2.0 * 0.35 * self.settings.intensity.clamp(0.0, 1.0);
        // The track's average loudness: 3/4; 6 dB above: full; 6 below: half.
        let x = (0.5 + (short - avg) / 12.0).clamp(0.0, 1.0);
        let level = (self.base() as f32 * (0.5 + 0.5 * x)).round() as u8;
        let len = self.palette.len();
        self.each()
            .into_iter()
            .enumerate()
            .map(|(i, target)| {
                let c = mix(self.palette[(i + self.shift) % len], tint, amount).for_bulb(0.55);
                Command {
                    at: now,
                    target,
                    state: LightState {
                        state: Some("ON"),
                        brightness: Some(level.max(1)),
                        color: Some(Color { hex: c.hex() }),
                        transition: Some(transition.as_secs_f32()),
                    },
                    droppable: false,
                }
            })
            .collect()
    }

    fn ambient(&mut self, f: &Frame, avg: f32, _now: Instant) -> Vec<Command> {
        // −12 dB below the track's average: half; at the average and above: full.
        let x = ((f.loudness_db - (avg - 12.0)) / 12.0).clamp(0.0, 1.0);
        let base = self.base() as f32;
        let level = (base * (0.45 + 0.55 * x)).round() as u8;
        let at = self.send_at(f.at);
        if let Some((t, l)) = self.last_level
            && (at < t + AMBIENT_GAP || l.abs_diff(level) < 10)
        {
            return vec![];
        }
        self.last_level = Some((at, level));
        let state = LightState { brightness: Some(level), transition: Some(1.0), ..Default::default() };
        self.each().into_iter().map(|target| Command { at, target, state: state.clone(), droppable: true }).collect()
    }

    fn pulse(&mut self, f: &Frame, grid: Option<Grid>, now: Instant) -> Vec<Command> {
        let latency = self.lead();
        // The beat to show: a predicted one far enough ahead to be sent in
        // time, or else this frame's onset if it is strong.
        let (beat, from_grid) = match grid.filter(|g| g.confidence >= GRID_CONFIDENCE) {
            Some(g) => {
                let b = g.next_after(now + latency);
                ((b < now + latency + g.period).then_some(b), true)
            }
            None => (f.onset.filter(|s| *s >= STRONG_ONSET).map(|_| f.at), false),
        };
        let Some(beat) = beat else { return vec![] };
        if let Some(p) = self.last_pulse.filter(|p| beat < *p + MIN_PULSE_GAP) {
            // The grid names the same beat frame after frame: count it once.
            let near = |t: Instant| beat < t + Duration::from_millis(50);
            if !from_grid || !(near(p) || self.last_skip.is_some_and(near)) {
                self.stats.too_close += 1;
                self.last_skip = Some(beat);
            }
            return vec![];
        }
        self.last_pulse = Some(beat);
        self.beats += 1;
        // An onset is known only when it is analysed: if that is too late
        // for the lead, the pulse goes out at once (a little late) rather
        // than being dropped.
        let mut at = self.send_at(beat);
        if from_grid {
            self.stats.grid_pulses += 1;
        } else {
            self.stats.onset_pulses += 1;
            if at < now {
                self.stats.onset_pulses_behind += 1;
                at = now;
            }
        }
        // One change per beat and light: up at once on one beat, fading
        // down over the next (the bulb does the fade).
        let base = self.base();
        let swing = (80.0 * self.settings.intensity.clamp(0.0, 1.0)) as u8;
        let state = if self.beats % 2 == 1 {
            LightState {
                brightness: Some(base.saturating_add(swing).min(254)),
                transition: Some(0.0),
                ..Default::default()
            }
        } else {
            let fade = grid.map_or(0.4, |g| (g.period.as_secs_f32() * 0.8).clamp(0.2, 0.8));
            LightState { brightness: Some((base as f32 * 0.7) as u8), transition: Some(fade), ..Default::default() }
        };
        let mut out: Vec<Command> = self
            .each()
            .into_iter()
            .map(|target| Command { at, target, state: state.clone(), droppable: true })
            .collect();
        // Every 8 beats the colours move one light on.
        if self.beats.is_multiple_of(8) && self.settings.lights.len() > 1 && self.palette.len() > 1 {
            self.shift += 1;
            out.extend(self.colours(at + Duration::from_millis(150), 0.3).into_iter().map(|mut c| {
                c.state.brightness = None;
                c
            }));
        }
        out
    }
}

/// `a` moved towards `b` by `t` (0–1).
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Rgb(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(at: Instant, db: f32, onset: Option<f32>) -> Frame {
        Frame { at, loudness_db: db, bass: 0.5, mid: 0.3, high: 0.2, onset }
    }

    fn settings(effect: Effect) -> Settings {
        Settings { effect, intensity: 0.5, lights: vec!["left".into(), "right".into()], group: None, lead_ms: 150 }
    }

    #[test]
    fn scene_per_track() {
        let now = Instant::now();
        let mut e = Effects::new(settings(Effect::Scene));
        let cmds = e.track(vec![Rgb(20, 60, 200), Rgb(240, 120, 20)], now + Duration::from_millis(400), now);
        assert_eq!(cmds.len(), 2);
        assert_eq!(cmds[0].at, now + Duration::from_millis(250), "sent ahead by the light latency");
        assert_eq!(cmds[0].state.color.as_ref().unwrap().hex, Rgb(20, 60, 200).for_bulb(0.55).hex());
        assert_eq!(cmds[1].target, "right");
        assert_eq!(serde_json::to_value(&cmds[0].state).unwrap()["state"], "ON");
        assert!(e.frame(&frame(now, -20.0, Some(1.0)), None, now).is_empty(), "scene ignores beats");
    }

    #[test]
    fn ambient_follows_loudness_slowly() {
        let now = Instant::now();
        let mut e = Effects::new(Settings { group: Some("living".into()), ..settings(Effect::Ambient) });
        let mut sent = vec![];
        for i in 0..300 {
            let t = now + Duration::from_millis(10 * i);
            let db = if i < 150 { -14.0 } else { -40.0 };
            sent.extend(e.frame(&frame(t, db, None), None, now));
        }
        // Each light, never the group (a broadcast).
        assert!(!sent.is_empty() && sent.iter().all(|c| c.target != "living"));
        sent.retain(|c| c.target == "left");
        let first = sent.first().unwrap().state.brightness.unwrap();
        let last = sent.last().unwrap().state.brightness.unwrap();
        assert!(last < first, "quieter is dimmer: {first} → {last}");
        for w in sent.windows(2) {
            assert!(w[1].at >= w[0].at + AMBIENT_GAP, "at most one change per second");
        }
    }

    #[test]
    fn mood_changes_slowly_with_the_sound() {
        let now = Instant::now();
        let mut e = Effects::new(Settings { group: Some("living".into()), ..settings(Effect::Mood) });
        e.track(vec![Rgb(200, 40, 40), Rgb(40, 200, 40)], now, now);
        let mut sent = vec![];
        let f = |e: &mut Effects, ms: u64, db: f32, bass: f32| {
            let t = now + Duration::from_millis(ms);
            let fr = Frame { at: t, loudness_db: db, bass, mid: 0.2, high: 0.8 - bass, onset: Some(1.0) };
            e.frame(&fr, None, t)
        };
        for i in 0..2000 {
            sent.extend(f(&mut e, 10 * i, -20.0, 0.6));
        }
        // 20 s of steady music: the first change after one gap, then one
        // per gap, for each light (not the group), slow fades.
        let left: Vec<_> = sent.iter().filter(|c| c.target == "left").collect();
        assert!(sent.iter().all(|c| c.target != "living" && !c.droppable));
        assert!((2..=3).contains(&left.len()), "{} changes", left.len());
        for w in left.windows(2) {
            assert!(w[1].at >= w[0].at + MOOD_GAP);
        }
        assert_eq!(left[0].state.transition, Some(MOOD_GAP.as_secs_f32()));
        // Bass-heavy: the red is pulled towards warm; the lights differ.
        let right = sent.iter().find(|c| c.target == "right").unwrap();
        assert_ne!(left[0].state.color, right.state.color);
        // A loud section starts: a change soon, with a quicker fade.
        let before = sent.len();
        let mut soon = vec![];
        for i in 2000..2400 {
            soon.extend(f(&mut e, 10 * i, -6.0, 0.6));
        }
        assert!(soon.len() >= 2 && sent.len() == before, "{soon:?}");
        assert_eq!(soon[0].state.transition, Some(MOOD_MIN_GAP.as_secs_f32()));
        assert!(soon[0].state.brightness > left[0].state.brightness, "louder is brighter");
    }

    #[test]
    fn pulses_on_predicted_beats_and_capped() {
        let now = Instant::now();
        let mut e = Effects::new(settings(Effect::Pulse));
        e.track(vec![Rgb(255, 0, 0), Rgb(0, 0, 255)], now, now);
        let grid = Grid { period: Duration::from_millis(500), beat: now, confidence: 0.8 };
        let mut pulses = vec![];
        for i in 0..400 {
            let t = now + Duration::from_millis(10 * i);
            // The scheduler's clock moves with the frames (audio is heard ~200 ms later).
            let cmds = e.frame(&frame(t + Duration::from_millis(200), -15.0, None), Some(grid), t);
            pulses.extend(cmds.into_iter().filter(|c| c.state.transition == Some(0.0)));
        }
        // Beats every 500 ms over 4 s, both lights: up on every other beat
        // (and down on the others).
        let left: Vec<_> = pulses.iter().filter(|c| c.target == "left").collect();
        assert!((3..=5).contains(&left.len()), "{} pulses", left.len());
        for c in &left {
            let heard = c.at + Duration::from_millis(150);
            let off = (heard - now).as_millis() % 500;
            assert!(off == 0, "pulse heard {} ms after a beat", off);
        }
        assert!((8..=9).contains(&e.stats.grid_pulses), "one change per beat");
        assert_eq!(pulses.len(), 2 * left.len(), "one command per light");
        assert!(left[0].state.brightness.unwrap() > e.base());
        // A fast grid (8 beats/s) is capped at 2.5 pulses per second.
        let mut e = Effects::new(settings(Effect::Pulse));
        let fast = Grid { period: Duration::from_millis(125), beat: now, confidence: 0.9 };
        let mut n = 0;
        for i in 0..200 {
            let t = now + Duration::from_millis(10 * i);
            n += e
                .frame(&frame(t, -15.0, None), Some(fast), t)
                .iter()
                .filter(|c| c.target == "left" && c.state.transition == Some(0.0))
                .count();
        }
        assert!(n <= 6, "{n} pulses in 2 s");
        // Without a grid, strong onsets pulse at once.
        let mut e = Effects::new(settings(Effect::Pulse));
        assert!(e.frame(&frame(now, -15.0, Some(0.25)), None, now).is_empty(), "weak onset");
        assert!(!e.frame(&frame(now + Duration::from_millis(500), -15.0, Some(0.9)), None, now).is_empty());
        // Analysed too late for the lead (150 ms): sent at once, not dropped.
        let late = e.frame(
            &frame(now + Duration::from_millis(1050), -15.0, Some(0.9)),
            None,
            now + Duration::from_millis(1000),
        );
        assert_eq!(late[0].at, now + Duration::from_millis(1000));
        assert_eq!(
            (e.stats.onset_pulses, e.stats.onset_pulses_behind, e.stats.onsets, e.stats.strong_onsets),
            (2, 1, 3, 2)
        );
    }
}
