//! Tests of the lights against controlled sound.
//!
//! The player plays a signal of short clicks; with each click the lights
//! change, sent ahead by the configured lead exactly like the music
//! effects. Two plans:
//!
//! * **sync**: a flash every second for a minute. Change the lead while it
//!   runs until flash and click coincide.
//! * **rate**: steps of 1, 2, 4 and 8 changes per second (8 changes each),
//!   to see whether the lights follow them all. Every change is sent with a
//!   confirmation (the device acknowledges it) and after each step the
//!   lights are asked for their brightness, which must be the last one sent.

use crate::Z2m;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Sample rate of the signal.
pub const RATE: f64 = 48_000.0;
/// Silence before the first click (the sound needs a moment to start).
const LEAD_IN: f64 = 1.5;
/// A click: 40 ms with 2 ms fades, about −10 dBFS.
const CLICK: f64 = 0.040;
const FADE: f64 = 0.002;
const AMPLITUDE: f32 = 0.3;
/// Sync test: flashes, each this long.
const FLASHES: usize = 60;
const FLASH: f64 = 0.25;
/// Rate test: changes per second in each step, and changes per step.
const RATES: [f32; 4] = [1.0, 2.0, 4.0, 8.0];
const PER_STEP: usize = 8;
const HIGH: u8 = 220;
const LOW: u8 = 40;
/// After a step's last change, ask for the brightness this much later.
const CHECK_AFTER: f64 = 0.8;
const STEP_GAP: f64 = 2.5;
/// A change whose time has passed by more than this is not sent at all.
const MISSED: Duration = Duration::from_millis(150);
/// Sent later than this counts as late.
const LATE: Duration = Duration::from_millis(30);
/// Without sound for this long after the start, the test fails.
const NO_SOUND: Duration = Duration::from_secs(6);

/// Which test (see the module documentation). Serialised as `sync` or
/// `rate`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TestKind {
    /// A flash every second for a minute, to set the lead.
    Sync,
    /// Steps of 1, 2, 4 and 8 changes a second, to see what the lights keep up
    /// with.
    Rate,
}

/// One change of the lights, with the click that marks it.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    /// Seconds into the signal (when it is heard).
    pub t: f64,
    /// Brightness to set, 1–254.
    pub brightness: u8,
    /// Pitch of the click heard with it (Hz); none: silent.
    pub click: Option<f32>,
    /// Index of its step in [`Plan::steps`].
    pub step: usize,
}

/// One step of a plan (the sync test has one).
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// Changes per second.
    pub rate: f32,
    /// Seconds into the signal when the lights are asked for their level.
    pub check_at: Option<f64>,
}

/// A test: the changes of the lights and the signal (clicks) that goes with
/// them.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// Which test.
    pub kind: TestKind,
    /// In time order.
    pub changes: Vec<Change>,
    /// The steps, in order.
    pub steps: Vec<Step>,
    /// Length of the signal.
    pub seconds: f64,
}

impl Plan {
    /// The plan for a test of `kind`.
    pub fn new(kind: TestKind) -> Plan {
        let mut changes = Vec::new();
        let mut steps = Vec::new();
        let seconds = match kind {
            TestKind::Sync => {
                for k in 0..FLASHES {
                    let t = LEAD_IN + k as f64;
                    changes.push(Change { t, brightness: 254, click: Some(1000.0), step: 0 });
                    changes.push(Change { t: t + FLASH, brightness: 1, click: None, step: 0 });
                }
                steps.push(Step { rate: 1.0, check_at: None });
                LEAD_IN + FLASHES as f64 + 0.5
            }
            TestKind::Rate => {
                let mut t = LEAD_IN;
                for (i, &rate) in RATES.iter().enumerate() {
                    let gap = 1.0 / rate as f64;
                    let mut last = t;
                    for k in 0..PER_STEP {
                        let high = k % 2 == 0;
                        last = t + k as f64 * gap;
                        changes.push(Change {
                            t: last,
                            brightness: if high { HIGH } else { LOW },
                            click: Some(if high { 1200.0 } else { 800.0 }),
                            step: i,
                        });
                    }
                    steps.push(Step { rate, check_at: Some(last + CHECK_AFTER) });
                    t = last + STEP_GAP;
                }
                t
            }
        };
        Plan { kind, changes, steps, seconds }
    }

    /// Length of the signal in frames at [`RATE`].
    pub fn frames(&self) -> u64 {
        (self.seconds * RATE).round() as u64
    }

    /// The signal (mono) from frame `first` on, added to `out`.
    pub fn render(&self, first: u64, out: &mut [f32]) {
        let end = first + out.len() as u64;
        let len = (CLICK * RATE) as u64;
        let fade = (FADE * RATE) as f32;
        for c in &self.changes {
            let Some(hz) = c.click else { continue };
            let start = (c.t * RATE).round() as u64;
            if start >= end || start + len <= first {
                continue;
            }
            let w = 2.0 * std::f32::consts::PI * hz / RATE as f32;
            for i in start.max(first)..(start + len).min(end) {
                let k = (i - start) as f32;
                let env = (k / fade).min((len as f32 - k) / fade).min(1.0);
                out[(i - first) as usize] += AMPLITUDE * env * (w * k).sin();
            }
        }
    }
}

/// What happened in one step of a test.
#[derive(Debug, Default)]
struct StepResult {
    rate: f32,
    /// Changes of the plan due so far.
    due: u32,
    sent: u32,
    /// Acknowledged by the device (a group: confirmed by the stick).
    delivered: u32,
    failed: u32,
    /// Sent without confirmation (Zigbee2MQTT).
    unconfirmed: u32,
    /// Sent later than planned / not at all (too late).
    late: u32,
    missed: u32,
    errors: BTreeMap<&'static str, u32>,
    latencies: Vec<u32>,
    readback: Vec<Value>,
}

impl StepResult {
    fn json(&self) -> Value {
        let mut l = self.latencies.clone();
        l.sort_unstable();
        let at = |p: f64| (!l.is_empty()).then(|| l[((l.len() - 1) as f64 * p).round() as usize]);
        json!({
            "rate": self.rate,
            "due": self.due,
            "sent": self.sent,
            "delivered": self.delivered,
            "failed": self.failed,
            "unconfirmed": self.unconfirmed,
            "late": self.late,
            "missed": self.missed,
            "errors": self.errors,
            "latency": {"median_ms": at(0.5), "p90_ms": at(0.9), "max_ms": l.last()},
            "readback": self.readback,
        })
    }
}

/// A test running in the lights runtime.
pub(crate) struct TestRun {
    plan: Arc<Plan>,
    /// When the signal's first frame is heard.
    anchor: Option<Instant>,
    next: usize,
    checks: usize,
    started: Instant,
    pub(crate) state: &'static str,
    /// Where changes go (the group, or each light).
    targets: Vec<String>,
    /// The lights to ask for their brightness.
    lights: Vec<String>,
    lead_ms: i32,
    results: Arc<Mutex<Vec<StepResult>>>,
}

/// `heard` minus the lead (which may be negative).
fn shift(heard: Instant, lead_ms: i32) -> Instant {
    if lead_ms >= 0 {
        heard.checked_sub(Duration::from_millis(lead_ms as u64)).unwrap_or(heard)
    } else {
        heard + Duration::from_millis(lead_ms.unsigned_abs() as u64)
    }
}

impl TestRun {
    pub(crate) fn new(plan: Arc<Plan>, targets: Vec<String>, lights: Vec<String>, now: Instant) -> TestRun {
        let results = plan.steps.iter().map(|s| StepResult { rate: s.rate, ..Default::default() }).collect();
        TestRun {
            plan,
            anchor: None,
            next: 0,
            checks: 0,
            started: now,
            state: "running",
            targets,
            lights,
            lead_ms: 0,
            results: Arc::new(Mutex::new(results)),
        }
    }

    pub(crate) fn running(&self) -> bool {
        self.state == "running"
    }

    /// The signal's frame `pos` is heard at `heard_at`.
    pub(crate) fn heard(&mut self, pos: u64, heard_at: Instant) {
        let a = heard_at.checked_sub(Duration::from_secs_f64(pos as f64 / RATE)).unwrap_or(heard_at);
        self.anchor = Some(a);
    }

    /// When the next thing is due.
    pub(crate) fn wake(&self, lead_ms: i32) -> Option<Instant> {
        if !self.running() {
            return None;
        }
        let Some(a) = self.anchor else { return Some(self.started + NO_SOUND) };
        let at = |t: f64| a + Duration::from_secs_f64(t);
        let change = self.plan.changes.get(self.next).map(|c| shift(at(c.t), lead_ms));
        let check = self.plan.steps.get(self.checks).and_then(|s| s.check_at).map(at);
        let end = at(self.plan.seconds);
        [change, check, Some(end)].into_iter().flatten().min()
    }

    /// Send what is due; whether the test is over.
    pub(crate) fn poll(&mut self, now: Instant, lead_ms: i32, z2m: &Arc<Z2m>) -> bool {
        if !self.running() {
            return true;
        }
        self.lead_ms = lead_ms;
        let Some(anchor) = self.anchor else {
            if now >= self.started + NO_SOUND {
                self.state = "no_sound";
                return true;
            }
            return false;
        };
        let at = |t: f64| anchor + Duration::from_secs_f64(t);
        while let Some(c) = self.plan.changes.get(self.next) {
            let send = shift(at(c.t), lead_ms);
            if send > now + Duration::from_millis(2) {
                break;
            }
            self.next += 1;
            let late = now.saturating_duration_since(send);
            {
                let mut r = self.results.lock().unwrap();
                let s = &mut r[c.step];
                s.due += 1;
                if late > MISSED {
                    s.missed += 1;
                    continue;
                }
                if late > LATE {
                    s.late += 1;
                }
            }
            let payload = json!({"state": "ON", "brightness": c.brightness, "transition": 0});
            for target in &self.targets {
                send_change(z2m.clone(), target.clone(), payload.clone(), c.step, self.results.clone());
            }
        }
        while let Some(s) = self.plan.steps.get(self.checks) {
            if let Some(t) = s.check_at {
                if at(t) > now {
                    break;
                }
                let expected = self.plan.changes.iter().rev().find(|c| c.step == self.checks).map(|c| c.brightness);
                for light in &self.lights {
                    read_back(z2m.clone(), light.clone(), expected, self.checks, self.results.clone());
                }
            }
            self.checks += 1;
        }
        if self.next >= self.plan.changes.len()
            && self.checks >= self.plan.steps.len()
            && now >= at(self.plan.seconds) + Duration::from_millis(500)
        {
            self.state = "done";
            return true;
        }
        false
    }

    pub(crate) fn json(&self, now: Instant) -> Value {
        json!({
            "kind": self.plan.kind,
            "state": self.state,
            "seconds": (now - self.started).as_secs_f32().round(),
            "length": self.plan.seconds.round(),
            "done": self.next,
            "changes": self.plan.changes.len(),
            "lead_ms": self.lead_ms,
            "targets": self.targets,
            "steps": self.results.lock().unwrap().iter().map(StepResult::json).collect::<Vec<_>>(),
        })
    }
}

fn send_change(z2m: Arc<Z2m>, target: String, payload: Value, step: usize, results: Arc<Mutex<Vec<StepResult>>>) {
    let Some(net) = z2m.network().cloned() else {
        z2m.set(&target, &payload);
        let mut r = results.lock().unwrap();
        r[step].sent += 1;
        r[step].unconfirmed += 1;
        return;
    };
    results.lock().unwrap()[step].sent += 1;
    tokio::spawn(async move {
        let res = net.set_checked(&target, &payload, prmp_zigbee::Delivery::Prompt).await;
        let mut r = results.lock().unwrap();
        let s = &mut r[step];
        match res {
            Ok(took) => {
                s.delivered += 1;
                s.latencies.push(took.as_millis() as u32);
            }
            Err(e) => {
                s.failed += 1;
                *s.errors.entry(e.kind()).or_default() += 1;
            }
        }
    });
}

fn read_back(z2m: Arc<Z2m>, light: String, expected: Option<u8>, step: usize, results: Arc<Mutex<Vec<StepResult>>>) {
    let Some(net) = z2m.network().cloned() else {
        results.lock().unwrap()[step].readback.push(json!({"light": light, "error": "not_available"}));
        return;
    };
    tokio::spawn(async move {
        let v = match net.read_level(&light).await {
            Ok(level) => json!({"light": light, "level": level, "expected": expected,
                "ok": expected.is_none_or(|e| e == level)}),
            Err(e) => json!({"light": light, "error": e.kind(), "message": e.to_string()}),
        };
        results.lock().unwrap()[step].readback.push(v);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans() {
        let s = Plan::new(TestKind::Sync);
        assert_eq!(s.changes.len(), 2 * FLASHES);
        assert_eq!(s.changes.iter().filter(|c| c.click.is_some()).count(), FLASHES);
        assert!(s.changes.windows(2).all(|w| w[0].t < w[1].t));
        let r = Plan::new(TestKind::Rate);
        assert_eq!(r.changes.len(), RATES.len() * PER_STEP);
        assert_eq!(r.steps.len(), 4);
        let step3: Vec<f64> = r.changes.iter().filter(|c| c.step == 3).map(|c| c.t).collect();
        assert!((step3[1] - step3[0] - 0.125).abs() < 1e-9, "8 per second");
        assert_eq!(r.changes.iter().rev().find(|c| c.step == 0).unwrap().brightness, LOW, "ends low");
        assert!(r.steps.iter().all(|s| s.check_at.unwrap() < r.seconds));
    }

    #[test]
    fn clicks_where_planned() {
        let p = Plan::new(TestKind::Sync);
        let mut out = vec![0f32; p.frames() as usize];
        // In pieces, like the engine.
        for (k, chunk) in out.chunks_mut(4096).enumerate() {
            p.render(k as u64 * 4096, chunk);
        }
        let rms = |from: f64, to: f64| {
            let (a, b) = ((from * RATE) as usize, (to * RATE) as usize);
            (out[a..b].iter().map(|x| x * x).sum::<f32>() / (b - a) as f32).sqrt()
        };
        assert_eq!(rms(0.0, LEAD_IN - 0.01), 0.0, "silent lead-in");
        let click = rms(LEAD_IN + 0.005, LEAD_IN + 0.035);
        assert!((0.15..0.25).contains(&click), "about −10 dBFS: {click}");
        assert_eq!(rms(LEAD_IN + 0.05, LEAD_IN + 0.95), 0.0, "silent between clicks");
        assert!(rms(LEAD_IN + 30.005, LEAD_IN + 30.035) > 0.15);
        assert!(out.iter().all(|x| x.abs() <= AMPLITUDE));
        // No click at the flash's end.
        assert_eq!(rms(LEAD_IN + FLASH, LEAD_IN + FLASH + 0.04), 0.0);
    }

    #[test]
    fn schedule_follows_the_lead() {
        let now = Instant::now();
        let plan = Arc::new(Plan::new(TestKind::Sync));
        let mut t = TestRun::new(plan, vec!["lamp".into()], vec!["lamp".into()], now);
        assert_eq!(t.wake(100), Some(now + NO_SOUND), "waits for the sound");
        t.heard(0, now + Duration::from_millis(200));
        let first = now + Duration::from_millis(200) + Duration::from_secs_f64(LEAD_IN);
        assert_eq!(t.wake(100), Some(first - Duration::from_millis(100)));
        assert_eq!(t.wake(-50), Some(first + Duration::from_millis(50)));
        // A later block says the same.
        t.heard(48_000, now + Duration::from_millis(1200));
        assert_eq!(t.wake(0), Some(first));
    }
}
