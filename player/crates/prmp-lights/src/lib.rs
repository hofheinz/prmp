//! Zigbee lights: rooms, scenes and atmospheres, and lights that follow
//! the music.
//!
//! For the music, the audio engine hands over every block it writes to the
//! sound card, with the time it will be heard. [`Lights`] analyses it (loudness, bands,
//! onsets, beat grid), turns it into light commands with the chosen effect
//! and sends each to the Zigbee network (prmp's own coordinator or
//! Zigbee2MQTT) ahead of time by the configured lead,
//! so that the light changes when the sound is heard. When playback stops
//! or a video starts, the lights go back to how they were.
//!
//! Without music, a room can have an atmosphere ([`atmosphere`]): its lights
//! drift slowly through a palette. The music takes over lights it shares
//! with an atmosphere, which goes on when they are given back. A routine's
//! fade ([`routine`]: a wake-up light, going to sleep) steps lights from one
//! brightness and colour to another over minutes; lights the music has wait.
//!
//! [`Z2m`] is the network in Zigbee2MQTT's terms (devices by friendly name,
//! `set` payloads, bridge requests), whichever way it is reached; [`Setup`]
//! is what prmp keeps about rooms, scenes and palettes (`lights.json`);
//! [`testrun`] tests the lights against a click signal.
//!
//! Runtime: [`Lights::start`], [`Z2m::start`] and [`Z2m::native`] spawn
//! tasks and must be called within a Tokio runtime. All changes go through
//! one queue with a message budget for the whole network (12 a second,
//! bursts of 6): changes that follow the music are dropped when late or
//! over budget, others wait. Brightness is 0–254 and colours `#rrggbb`, as
//! Zigbee2MQTT has them; times are `Instant`s at which a sound is heard.

#![warn(missing_docs)]

pub mod analysis;
pub mod atmosphere;
pub mod effects;
pub mod native;
pub mod palette;
pub mod routine;
pub mod setup;
pub mod testrun;
pub mod z2m;

pub use analysis::{Analyzer, Frame, Grid};
pub use atmosphere::{Atmosphere, Palette, Speed};
pub use effects::{Effect, Effects, Settings};
pub use palette::Rgb;
pub use routine::Routine;
pub use setup::{RoutineRun, Scene, Setup};
pub use testrun::{Plan, TestKind};
pub use z2m::{COORDINATOR, Device, Group, Kind, MqttConfig, RequestError, Z2m, ZEvent};

use effects::Command;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

/// Lights go back to how they were after this long without audio.
const IDLE: Duration = Duration::from_secs(4);
/// Late by more than this, a pulse is dropped.
const LATE: Duration = Duration::from_millis(60);
/// Messages per second over the whole Zigbee network (bursts of 6).
const RATE: f64 = 12.0;
const BURST: f64 = 6.0;
/// Changes a second all atmospheres together send at most: a third of
/// [`RATE`] (each change is two frames), leaving room for the rest.
const ATMOSPHERE_RATE: f64 = 4.0;
/// Steps a second all routines' fades send at most (each up to two frames).
const FADE_RATE: f64 = 2.0;
/// Changes that follow the music, per light: at least this far apart; the
/// gap grows (up to the most) while the light is still busy with the
/// previous one, and shrinks again while it keeps up.
const PACE_MIN: Duration = Duration::from_millis(300);
const PACE_MAX: Duration = Duration::from_millis(2000);
const PACE_SHRINK: Duration = Duration::from_millis(25);

enum Input {
    Audio {
        samples: Vec<f32>,
        channels: usize,
        heard_at: Instant,
    },
    Track {
        palette: Vec<Rgb>,
        heard_at: Instant,
    },
    Suspend(bool),
    Settings {
        settings: Settings,
        enabled: bool,
    },
    Identify(Vec<String>),
    Test(Arc<Plan>),
    /// The test signal's frame `pos` is heard at `heard_at`.
    TestSignal {
        pos: u64,
        heard_at: Instant,
    },
    TestStop,
    ResetStats,
    /// The atmospheres to run, by room (group ID).
    Atmospheres(BTreeMap<u32, atmosphere::Run>),
    /// The fades to run, by routine ID.
    Fades(BTreeMap<u32, routine::FadeRun>),
}

/// Follows the music on the lights; see the [crate documentation](crate).
///
/// A handle to a task on the Tokio runtime: the methods only queue a
/// message for it and return at once, so they may be called from any thread
/// (the audio tap calls [`audio`](Self::audio) on the output thread).
pub struct Lights {
    tx: mpsc::UnboundedSender<Input>,
    z2m: Arc<Z2m>,
    enabled: AtomicBool,
    status: Arc<Mutex<Value>>,
}

impl Lights {
    /// Start (within a Tokio runtime) on a network.
    pub fn start(z2m: Arc<Z2m>, settings: Settings, enabled: bool) -> Arc<Lights> {
        let (tx, rx) = mpsc::unbounded_channel();
        let status = Arc::new(Mutex::new(json!({"active": false})));
        tokio::spawn(run(rx, z2m.clone(), settings, enabled, status.clone()));
        Arc::new(Lights { tx, z2m, enabled: AtomicBool::new(enabled), status })
    }

    /// A block of output samples, heard from `heard_at` on. Cheap when off.
    pub fn audio(&self, samples: &[f32], channels: usize, heard_at: Instant) {
        if self.enabled.load(Ordering::Relaxed) {
            let _ = self.tx.send(Input::Audio { samples: samples.to_vec(), channels, heard_at });
        }
    }

    /// A new track is heard from `heard_at` on; its cover's colours.
    pub fn track(&self, palette: Vec<Rgb>, heard_at: Instant) {
        let _ = self.tx.send(Input::Track { palette, heard_at });
    }

    /// Hand the lights back (e.g. during a video) or take them again.
    pub fn suspend(&self, on: bool) {
        let _ = self.tx.send(Input::Suspend(on));
    }

    /// New settings, and whether to follow the music at all. Turning it off,
    /// or changing the lights, gives the lights back first.
    pub fn configure(&self, settings: Settings, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
        let _ = self.tx.send(Input::Settings { settings, enabled });
    }

    /// Blink each light once, in order (to tell them apart).
    pub fn identify(&self, names: Vec<String>) {
        let _ = self.tx.send(Input::Identify(names));
    }

    /// Start a test of the lights: play `Plan::frames` of `Plan::render`
    /// and report each block with [`Lights::test_signal`].
    pub fn test(&self, kind: TestKind) -> Arc<Plan> {
        self.test_plan(Plan::new(kind))
    }

    /// A test with a plan of one's own.
    pub fn test_plan(&self, plan: Plan) -> Arc<Plan> {
        let plan = Arc::new(plan);
        // Seen as running at once (the runtime takes it over shortly).
        self.status.lock().unwrap()["test"] = json!({
            "kind": plan.kind, "state": "running", "done": 0, "changes": plan.changes.len(), "steps": [],
        });
        let _ = self.tx.send(Input::Test(plan.clone()));
        plan
    }

    /// The test signal's frame `pos` is heard at `heard_at`.
    pub fn test_signal(&self, pos: u64, heard_at: Instant) {
        let _ = self.tx.send(Input::TestSignal { pos, heard_at });
    }

    /// Stop a running test; the lights go back to how they were.
    pub fn stop_test(&self) {
        let _ = self.tx.send(Input::TestStop);
    }

    /// Count the music statistics afresh.
    pub fn reset_stats(&self) {
        let _ = self.tx.send(Input::ResetStats);
    }

    /// Run these atmospheres (by room); others stop (the lights stay as
    /// they are).
    pub fn atmospheres(&self, runs: BTreeMap<u32, atmosphere::Run>) {
        let _ = self.tx.send(Input::Atmospheres(runs));
    }

    /// Run these routines' fades (by routine ID); others stop (the lights
    /// stay as they are). A fade given again unchanged goes on; a finished
    /// one is not begun again while it is given.
    pub fn fades(&self, runs: BTreeMap<u32, routine::FadeRun>) {
        let _ = self.tx.send(Input::Fades(runs));
    }

    /// The network the lights are driven through.
    pub fn z2m(&self) -> &Z2m {
        &self.z2m
    }

    /// Connection, whether the lights are being driven, tempo.
    pub fn status(&self) -> Value {
        let mut s = self.status.lock().unwrap().clone();
        s["connected"] = self.z2m.connected().into();
        s
    }
}

/// A message to send at a given time.
#[derive(Clone)]
struct Msg {
    at: Instant,
    target: String,
    payload: Value,
    droppable: bool,
}

impl From<Command> for Msg {
    fn from(c: Command) -> Msg {
        Msg {
            at: c.at,
            payload: serde_json::to_value(&c.state).unwrap_or_default(),
            target: c.target,
            droppable: c.droppable,
        }
    }
}

/// Messages waiting for their time, in order.
#[derive(Default)]
struct Queue {
    items: BTreeMap<(Instant, u64), Msg>,
    seq: u64,
}

impl Queue {
    fn push(&mut self, m: impl Into<Msg>) {
        let m = m.into();
        self.seq += 1;
        self.items.insert((m.at, self.seq), m);
    }
    fn next_at(&self) -> Option<Instant> {
        self.items.keys().next().map(|k| k.0)
    }
    fn pop_due(&mut self, now: Instant) -> Option<Msg> {
        let k = *self.items.keys().next()?;
        (k.0 <= now).then(|| self.items.remove(&k).unwrap())
    }
    fn clear(&mut self) {
        self.items.clear();
    }
    /// Whether a change for `target` is still waiting.
    fn waiting(&self, target: &str) -> bool {
        self.items.values().any(|m| m.target == target)
    }
}

struct Runtime {
    z2m: Arc<Z2m>,
    effects: Effects,
    analyzer: Analyzer,
    enabled: bool,
    suspended: bool,
    /// Lights we drive, with the state to restore.
    saved: Option<HashMap<String, Value>>,
    palette: Vec<Rgb>,
    last_audio: Option<Instant>,
    queue: Queue,
    tokens: f64,
    refill: Instant,
    /// Per light: the gap between music changes, and the last one sent.
    pace: HashMap<String, (Duration, Option<Instant>)>,
    status: Arc<Mutex<Value>>,
    test: Option<testrun::TestRun>,
    stats: Stats,
    /// Atmospheres running, by room.
    drifts: BTreeMap<u32, atmosphere::Drift>,
    /// Routines' fades, by routine ID (kept when finished, until no longer given).
    fades: BTreeMap<u32, routine::Fade>,
    seed: u64,
}

/// What became of the music's light commands.
#[derive(Default, serde::Serialize)]
struct Stats {
    #[serde(skip)]
    since: Option<Instant>,
    sent: u64,
    /// Dropped: too late to be worth showing; over the message budget.
    dropped_late: u64,
    dropped_budget: u64,
    /// Waited for the budget (not droppable).
    deferred: u64,
    /// Dropped: the light was not ready for another change (its pace).
    dropped_pace: u64,
    /// The light was still busy: its gap grew.
    slowed: u64,
    /// The widest gap between changes now (ms), over the lights.
    pace_ms: u64,
}

impl Runtime {
    fn targets(&self) -> Vec<String> {
        self.effects.settings.lights.clone()
    }

    /// Remember how the lights are, to restore them later.
    fn take_over(&mut self) {
        let saved: HashMap<String, Value> =
            self.targets().into_iter().filter_map(|n| self.z2m.state(&n).map(|s| (n, s))).collect();
        self.saved = Some(saved);
    }

    fn activate(&mut self, now: Instant) {
        if self.saved.is_some() || self.effects.settings.lights.is_empty() {
            return;
        }
        tracing::info!("lights: following the music on {} lights", self.effects.settings.lights.len());
        self.take_over();
        self.analyzer.reset();
        self.effects.track(self.palette.clone(), now, now).into_iter().for_each(|c| self.queue.push(c));
    }

    fn deactivate(&mut self) {
        self.queue.clear();
        self.analyzer.reset();
        if let Some(saved) = self.saved.take() {
            tracing::info!("lights: restoring {} lights", saved.len());
            for (name, state) in saved {
                if let Some(p) = z2m::restore_payload(&state) {
                    self.z2m.set(&name, &p);
                }
            }
        }
    }

    fn send(&mut self, c: &Msg, now: Instant) -> bool {
        self.tokens = (self.tokens + (now - self.refill).as_secs_f64() * RATE).min(BURST);
        self.refill = now;
        if c.droppable && now > c.at + LATE {
            self.stats.dropped_late += 1;
            return true;
        }
        if c.droppable && !self.paced(&c.target, now) {
            self.stats.dropped_pace += 1;
            return true;
        }
        if c.droppable && self.tokens < 1.0 {
            self.stats.dropped_budget += 1;
            return true;
        }
        if self.tokens < 1.0 {
            self.stats.deferred += 1;
            return false;
        }
        self.tokens -= 1.0;
        self.stats.sent += 1;
        if c.droppable {
            self.z2m.set_music(&c.target, &c.payload);
        } else {
            self.z2m.set(&c.target, &c.payload);
        }
        true
    }

    /// Whether a music change may go to `target` now (and then counts it).
    fn paced(&mut self, target: &str, now: Instant) -> bool {
        let (gap, last) = self.pace.entry(target.to_string()).or_insert((PACE_MIN, None));
        if last.is_some_and(|l| now < l + *gap) {
            return false;
        }
        let ok = if self.z2m.busy(target) {
            // Still sending the last one: slow down.
            *gap = (*gap * 3 / 2).min(PACE_MAX);
            self.stats.slowed += 1;
            false
        } else {
            *gap = gap.saturating_sub(PACE_SHRINK).max(PACE_MIN);
            *last = Some(now);
            true
        };
        self.stats.pace_ms = self.pace.values().map(|p| p.0.as_millis() as u64).max().unwrap_or(0);
        ok
    }

    /// The atmospheres' changes that are due, except for lights the music
    /// (or a test) has and lights switched off.
    fn drift(&mut self, now: Instant) {
        if self.drifts.is_empty() {
            return;
        }
        let driven: Vec<String> = if self.saved.is_some() || self.test.is_some() { self.targets() } else { vec![] };
        let z2m = self.z2m.clone();
        let queue = &self.queue;
        let mut due = Vec::new();
        for d in self.drifts.values_mut() {
            due.extend(d.tick(
                now,
                |l| driven.iter().any(|n| n == l),
                |l| z2m.state(l).is_some_and(|s| s["state"] == "OFF"),
                // Still in our queue (over the network's budget) or still
                // being sent: the light waits its turn.
                |l| queue.waiting(l) || z2m.busy(l),
            ));
        }
        for c in due {
            self.queue.push(c);
        }
    }

    /// The fades' steps that are due, except for lights the music (or a
    /// test) has.
    fn fade(&mut self, now: Instant) {
        if self.fades.is_empty() {
            return;
        }
        let driven: Vec<String> = if self.saved.is_some() || self.test.is_some() { self.targets() } else { vec![] };
        let z2m = self.z2m.clone();
        let queue = &self.queue;
        let mut due = Vec::new();
        for f in self.fades.values_mut().filter(|f| !f.finished()) {
            due.extend(f.tick(
                now,
                |l| z2m.state(l),
                |l| driven.iter().any(|n| n == l),
                |l| queue.waiting(l) || z2m.busy(l),
            ));
        }
        for s in due {
            self.queue.push(Msg { at: s.at, target: s.target, payload: s.payload, droppable: false });
        }
    }

    fn set_fades(&mut self, runs: BTreeMap<u32, routine::FadeRun>, now: Instant) {
        self.fades.retain(|id, f| runs.get(id).is_some_and(|r| r == f.run()));
        for (id, run) in runs {
            if let std::collections::btree_map::Entry::Vacant(e) = self.fades.entry(id) {
                tracing::info!(
                    "lights: routine {id} fades {} lights over {:.0} s",
                    run.lights.len(),
                    run.length.as_secs_f64()
                );
                e.insert(routine::Fade::new(run, now, FADE_RATE));
            }
        }
    }

    fn set_atmospheres(&mut self, mut runs: BTreeMap<u32, atmosphere::Run>, now: Instant) {
        self.drifts.retain(|room, _| runs.contains_key(room));
        atmosphere::within_rate(runs.values_mut(), ATMOSPHERE_RATE);
        for (room, run) in runs {
            match self.drifts.get_mut(&room) {
                Some(d) if *d.run() == run => {}
                Some(d) => d.update(run, now),
                None => {
                    tracing::info!("lights: atmosphere in room {room} on {} lights", run.lights.len());
                    self.seed = self.seed.wrapping_add(0x9E37_79B9);
                    self.drifts.insert(room, atmosphere::Drift::new(run, now, self.seed));
                }
            }
        }
    }

    fn update_status(&mut self, now: Instant) {
        let grid = self.analyzer.grid();
        let test = match &self.test {
            Some(t) => t.json(now),
            None => self.status.lock().unwrap()["test"].clone(),
        };
        let since = *self.stats.since.get_or_insert(now);
        let mut music = serde_json::to_value(&self.stats).unwrap_or_default();
        music["seconds"] = (now - since).as_secs().into();
        music["effect"] = serde_json::to_value(&self.effects.stats).unwrap_or_default();
        music["grid"] = json!(grid.map(|g| json!({
            "bpm": (g.bpm() * 10.0).round() / 10.0,
            "confidence": (g.confidence * 100.0).round() / 100.0,
            "used": g.confidence >= effects::GRID_CONFIDENCE,
        })));
        *self.status.lock().unwrap() = json!({
            "active": self.saved.is_some(),
            "suspended": self.suspended,
            "bpm": grid.filter(|g| g.confidence >= effects::GRID_CONFIDENCE).map(|g| (g.bpm() * 10.0).round() / 10.0),
            "music": music,
            "test": test,
            "atmospheres": self.drifts.iter().map(|(room, d)| (room.to_string(), json!({
                "paused": d.paused(),
                "sent": d.sent,
                "waited": d.waited,
            }))).collect::<serde_json::Map<String, Value>>(),
            "fades": self.fades.iter().map(|(id, f)| (id.to_string(), json!({
                "progress": (f.progress(now) * 1000.0).round() / 1000.0,
                "finished": f.finished(),
                "sent": f.sent,
                "step_s": f.period().as_secs_f64(),
            }))).collect::<serde_json::Map<String, Value>>(),
        });
    }

    fn start_test(&mut self, plan: Arc<Plan>, now: Instant) {
        self.end_test("stopped", now);
        let targets = self.effects.all();
        let lights = self.effects.settings.lights.clone();
        tracing::info!("lights: {:?} test on {}", plan.kind, targets.join(", "));
        if targets.is_empty() {
            let mut t = testrun::TestRun::new(plan, targets, lights, now);
            t.state = "no_lights";
            self.test = Some(t);
            self.end_test("no_lights", now);
            return;
        }
        // The music's commands make way.
        self.queue.clear();
        if self.saved.is_none() {
            self.take_over();
        }
        self.test = Some(testrun::TestRun::new(plan, targets, lights, now));
        self.update_status(now);
    }

    /// End the test (if one runs) and give the lights back.
    fn end_test(&mut self, state: &'static str, now: Instant) {
        let Some(mut t) = self.test.take() else { return };
        if t.running() {
            t.state = state;
        }
        tracing::info!("lights: test {}", t.state);
        self.status.lock().unwrap()["test"] = t.json(now);
        self.deactivate();
        self.update_status(now);
    }
}

async fn run(
    mut rx: mpsc::UnboundedReceiver<Input>,
    z2m: Arc<Z2m>,
    settings: Settings,
    enabled: bool,
    status: Arc<Mutex<Value>>,
) {
    let now = Instant::now();
    let mut rt = Runtime {
        z2m,
        effects: Effects::new(settings),
        analyzer: Analyzer::new(),
        enabled,
        suspended: false,
        saved: None,
        palette: vec![palette::WARM],
        last_audio: None,
        queue: Queue::default(),
        tokens: BURST,
        refill: now,
        pace: HashMap::new(),
        status,
        test: None,
        stats: Stats::default(),
        drifts: BTreeMap::new(),
        fades: BTreeMap::new(),
        seed: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64),
    };
    rt.z2m.request_state(&rt.effects.settings.lights);
    let mut frames = Vec::new();
    let mut next_poll = Instant::now();
    let mut tick = tokio::time::interval(Duration::from_millis(250));
    loop {
        let test_wake = rt.test.as_ref().and_then(|t| t.wake(rt.effects.settings.lead_ms));
        let wake = [rt.queue.next_at(), test_wake].into_iter().flatten().min().map(tokio::time::Instant::from_std);
        tokio::select! {
            input = rx.recv() => {
                let Some(input) = input else { break };
                let now = Instant::now();
                match input {
                    Input::Audio { samples, channels, heard_at } => {
                        // Music again: the test is over.
                        rt.end_test("interrupted", now);
                        if !rt.enabled || rt.suspended {
                            continue;
                        }
                        rt.last_audio = Some(now);
                        rt.activate(now);
                        frames.clear();
                        rt.analyzer.push(&samples, channels, heard_at, &mut frames);
                        let grid = rt.analyzer.grid();
                        for f in &frames {
                            for c in rt.effects.frame(f, grid, now) {
                                rt.queue.push(c);
                            }
                        }
                    }
                    Input::Track { palette, heard_at } => {
                        rt.palette = palette.clone();
                        if rt.saved.is_some() {
                            for c in rt.effects.track(palette, heard_at, now) {
                                rt.queue.push(c);
                            }
                        }
                    }
                    Input::Suspend(on) => {
                        rt.suspended = on;
                        if on {
                            rt.end_test("interrupted", now);
                            rt.deactivate();
                        }
                    }
                    Input::Settings { settings, enabled } => {
                        let changed_lights = settings.lights != rt.effects.settings.lights || settings.group != rt.effects.settings.group;
                        rt.enabled = enabled;
                        if rt.test.is_some() {
                            // A new lead applies to the test's next changes.
                            if changed_lights {
                                rt.end_test("interrupted", now);
                            }
                            rt.effects.settings = settings;
                            continue;
                        }
                        if !enabled || changed_lights {
                            rt.deactivate();
                        }
                        rt.z2m.request_state(&settings.lights);
                        let active = rt.saved.is_some();
                        rt.effects.settings = settings;
                        if active {
                            rt.queue.clear();
                            for c in rt.effects.refresh(now) {
                                rt.queue.push(c);
                            }
                        }
                    }
                    Input::Identify(names) => {
                        for (i, n) in names.iter().enumerate() {
                            let at = now + Duration::from_millis(1500 * i as u64);
                            let msg = |ms: u64, payload: Value| Msg { at: at + Duration::from_millis(ms), target: n.clone(), payload, droppable: false };
                            rt.queue.push(msg(0, json!({"state": "ON", "brightness": 254, "transition": 0})));
                            rt.queue.push(msg(400, json!({"brightness": 10, "transition": 0.2})));
                            rt.queue.push(msg(800, json!({"brightness": 254, "transition": 0})));
                            // Back as it was, unless the music drives it.
                            let back = rt.saved.as_ref().and_then(|s| s.get(n)).is_none().then(|| rt.z2m.state(n)).flatten();
                            if let Some(p) = back.as_ref().and_then(z2m::restore_payload) {
                                rt.queue.push(msg(1200, p));
                            }
                        }
                    }
                    Input::Test(plan) => rt.start_test(plan, now),
                    Input::TestSignal { pos, heard_at } => {
                        if let Some(t) = rt.test.as_mut() {
                            t.heard(pos, heard_at);
                        }
                    }
                    Input::TestStop => rt.end_test("stopped", now),
                    Input::ResetStats => {
                        rt.stats = Stats::default();
                        rt.effects.stats = Default::default();
                    }
                    Input::Atmospheres(runs) => {
                        rt.set_atmospheres(runs, now);
                        rt.drift(now);
                        rt.update_status(now);
                    }
                    Input::Fades(runs) => {
                        rt.set_fades(runs, now);
                        rt.fade(now);
                        rt.update_status(now);
                    }
                }
            }
            _ = async { tokio::time::sleep_until(wake.unwrap()).await }, if wake.is_some() => {}
            _ = tick.tick() => {
                let now = Instant::now();
                if rt.test.is_none() && rt.saved.is_some() && rt.last_audio.is_none_or(|t| now - t > IDLE) {
                    rt.deactivate();
                }
                // Know how the lights are before taking them over.
                if rt.enabled && rt.saved.is_none() && rt.z2m.connected() && now >= next_poll {
                    let missing: Vec<String> = rt.targets().into_iter().filter(|n| rt.z2m.state(n).is_none()).collect();
                    rt.z2m.request_state(&missing);
                    next_poll = now + Duration::from_secs(10);
                }
                rt.drift(now);
                rt.fade(now);
                rt.update_status(now);
            }
        }
        let now = Instant::now();
        let lead = rt.effects.settings.lead_ms;
        if let Some(t) = rt.test.as_mut()
            && t.poll(now, lead, &rt.z2m)
        {
            let state = t.state;
            rt.end_test(state, now);
        }
        while let Some(c) = rt.queue.pop_due(now) {
            if !rt.send(&c, now) {
                // Out of budget: try again shortly.
                rt.queue.push(Msg { at: now + Duration::from_millis(1000 / RATE as u64), ..c });
                break;
            }
        }
    }
}
