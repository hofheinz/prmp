//! From analysis frames and track colours to light commands, each with the
//! time it must be *sent* so that the light changes when the sound is heard.
//!
//! Safety: pulses at most 2.5 per second (photosensitivity guidance is
//! below 3 flashes per second), and the brightness swing is limited.

use crate::analysis::{Frame, Grid};
use crate::palette::Rgb;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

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
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub effect: Effect,
    /// 0–1: brightness and the size of changes.
    pub intensity: f32,
    /// Zigbee2MQTT names of the lights, in the order they stand.
    pub lights: Vec<String>,
    /// A Zigbee2MQTT group with these lights: one message moves them all.
    pub group: Option<String>,
    /// Send commands this much before the sound leaves the player (ms):
    /// the bulbs' latency (Zigbee, ~100–200 ms) minus the soundbar's delay.
    /// Negative if the soundbar is slower than the lights.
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brightness: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    /// Seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transition: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Color {
    pub hex: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    /// When to send it.
    pub at: Instant,
    /// A light or group name.
    pub target: String,
    pub state: LightState,
    /// A pulse that comes too late is better dropped than shown.
    pub droppable: bool,
}

const MIN_PULSE_GAP: Duration = Duration::from_millis(400);
const AMBIENT_GAP: Duration = Duration::from_millis(400);
/// Beats from the grid are used when it is at least this sure.
const GRID_CONFIDENCE: f32 = 0.3;

pub struct Effects {
    pub settings: Settings,
    palette: Vec<Rgb>,
    /// Rotation of the palette over the lights (pulse mode).
    shift: usize,
    beats: u32,
    loud_avg: Option<f32>,
    last_level: Option<(Instant, u8)>,
    last_pulse: Option<Instant>,
}

impl Effects {
    pub fn new(settings: Settings) -> Self {
        Effects {
            settings,
            palette: vec![crate::palette::WARM],
            shift: 0,
            beats: 0,
            loud_avg: None,
            last_level: None,
            last_pulse: None,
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

    /// Targets for changes that are the same on every light.
    fn all(&self) -> Vec<String> {
        match &self.settings.group {
            Some(g) => vec![g.clone()],
            None => self.settings.lights.clone(),
        }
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
        match self.settings.effect {
            Effect::Scene => vec![],
            Effect::Ambient => self.ambient(f, avg, now),
            Effect::Pulse => self.pulse(f, grid, now),
        }
    }

    fn ambient(&mut self, f: &Frame, avg: f32, _now: Instant) -> Vec<Command> {
        // −12 dB below the track's average: half; at the average and above: full.
        let x = ((f.loudness_db - (avg - 12.0)) / 12.0).clamp(0.0, 1.0);
        let base = self.base() as f32;
        let level = (base * (0.45 + 0.55 * x)).round() as u8;
        let at = self.send_at(f.at);
        if let Some((t, l)) = self.last_level {
            if at < t + AMBIENT_GAP || l.abs_diff(level) < 10 {
                return vec![];
            }
        }
        self.last_level = Some((at, level));
        let state = LightState { brightness: Some(level), transition: Some(0.4), ..Default::default() };
        self.all().into_iter().map(|target| Command { at, target, state: state.clone(), droppable: true }).collect()
    }

    fn pulse(&mut self, f: &Frame, grid: Option<Grid>, now: Instant) -> Vec<Command> {
        let latency = self.lead();
        // The beat to show: a predicted one far enough ahead to be sent in
        // time, or else this frame's onset if it is strong.
        let beat = match grid.filter(|g| g.confidence >= GRID_CONFIDENCE) {
            Some(g) => {
                let b = g.next_after(now + latency);
                (b < now + latency + g.period).then_some(b)
            }
            None => f.onset.filter(|s| *s >= 0.5).map(|_| f.at),
        };
        let Some(beat) = beat else { return vec![] };
        if self.last_pulse.is_some_and(|p| beat < p + MIN_PULSE_GAP) {
            return vec![];
        }
        self.last_pulse = Some(beat);
        self.beats += 1;
        let at = self.send_at(beat);
        let base = self.base();
        let swing = (80.0 * self.settings.intensity.clamp(0.0, 1.0)) as u8;
        let peak = base.saturating_add(swing).min(254);
        let low = (base as f32 * 0.75) as u8;
        let mut out = Vec::new();
        for target in self.all() {
            out.push(Command {
                at,
                target: target.clone(),
                state: LightState { brightness: Some(peak), transition: Some(0.0), ..Default::default() },
                droppable: true,
            });
            out.push(Command {
                at: at + Duration::from_millis(90),
                target,
                state: LightState { brightness: Some(low), transition: Some(0.35), ..Default::default() },
                droppable: true,
            });
        }
        // Every 8 beats the colours move one light on.
        if self.beats % 8 == 0 && self.settings.lights.len() > 1 && self.palette.len() > 1 {
            self.shift += 1;
            out.extend(self.colours(at + Duration::from_millis(150), 0.3).into_iter().map(|mut c| {
                c.state.brightness = None;
                c
            }));
        }
        out
    }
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
        assert!(!sent.is_empty() && sent.iter().all(|c| c.target == "living"), "one message for the group");
        let first = sent.first().unwrap().state.brightness.unwrap();
        let last = sent.last().unwrap().state.brightness.unwrap();
        assert!(last < first, "quieter is dimmer: {first} → {last}");
        for w in sent.windows(2) {
            assert!(w[1].at >= w[0].at + AMBIENT_GAP, "at most 2.5 changes per second");
        }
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
        // Beats every 500 ms over 4 s, both lights.
        let left: Vec<_> = pulses.iter().filter(|c| c.target == "left").collect();
        assert!((7..=9).contains(&left.len()), "{} pulses", left.len());
        for c in &left {
            let heard = c.at + Duration::from_millis(150);
            let off = (heard - now).as_millis() % 500;
            assert!(off == 0, "pulse heard {} ms after a beat", off);
        }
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
        assert!(e.frame(&frame(now, -15.0, Some(0.3)), None, now).is_empty(), "weak onset");
        assert!(!e.frame(&frame(now + Duration::from_millis(500), -15.0, Some(0.9)), None, now).is_empty());
    }
}
