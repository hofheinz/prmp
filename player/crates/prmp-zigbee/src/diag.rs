//! What happens to the frames prmp sends: delivered or not (and why), how
//! long the stick took to confirm them, how well each device is heard, and
//! the recent problems. Counted always (it is cheap); shown on request.

use crate::link::LinkError;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

/// Confirm latencies kept for the statistics.
const LATENCIES: usize = 500;
/// Problems kept.
const PROBLEMS: usize = 50;
/// A delivery slower than this counts as a problem.
const SLOW: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Default)]
struct NodeDiag {
    sent: u64,
    delivered: u64,
    failed: u64,
    latencies: VecDeque<u32>,
    lqi: Option<u8>,
    rssi: Option<i8>,
    heard: Option<Instant>,
}

/// A failed or slow delivery, or a disconnection, worth telling the user.
#[derive(Debug, Clone)]
pub struct Problem {
    /// When it happened.
    pub at: SystemTime,
    /// A device or group name, or "stick".
    pub target: String,
    /// What happened, in words for the user.
    pub what: String,
}

#[derive(Debug)]
struct Inner {
    since: Instant,
    sent: u64,
    delivered: u64,
    /// Failures by kind (see [`kind`]).
    failed: BTreeMap<&'static str, u64>,
    latencies: VecDeque<u32>,
    nodes: HashMap<u64, NodeDiag>,
    problems: VecDeque<Problem>,
    connects: u32,
    disconnects: u32,
    /// Changes merged into one still waiting to be sent.
    merged: u64,
}

/// Delivery statistics for one network: totals, failures by kind, confirm
/// latencies (the last 500), per-device counts and link quality, and the
/// last 50 problems. Behind one mutex; every method may be called from any
/// thread and returns at once.
#[derive(Debug)]
pub struct Diag {
    inner: Mutex<Inner>,
}

impl Default for Diag {
    fn default() -> Self {
        Diag { inner: Mutex::new(Inner::default()) }
    }
}

/// A failure's kind (a stable key) and what it means.
pub fn kind(e: &LinkError) -> (&'static str, &'static str) {
    match e {
        LinkError::Delivery(0xA7) => ("no_aps_ack", "the device did not acknowledge it (out of reach, or busy)"),
        LinkError::Delivery(0xE1) => ("channel_busy", "the radio channel was busy (interference)"),
        LinkError::Delivery(0xE9) => ("no_mac_ack", "no radio acknowledgement (out of reach)"),
        LinkError::Delivery(0xD0) | LinkError::Delivery(0xCD) => ("no_route", "no route to the device"),
        LinkError::Delivery(_) => ("not_delivered", "not delivered"),
        LinkError::Timeout => ("no_confirm", "the stick did not confirm it in time"),
        LinkError::Status(_) => ("stick_refused", "the stick refused it"),
        LinkError::Closed => ("disconnected", "the stick is not connected"),
        LinkError::Malformed => ("malformed", "unexpected answer from the stick"),
    }
}

fn pct(sorted: &[u32], p: f64) -> Option<u32> {
    (!sorted.is_empty()).then(|| sorted[((sorted.len() - 1) as f64 * p).round() as usize])
}

fn latency_json(l: &VecDeque<u32>) -> Value {
    let mut v: Vec<u32> = l.iter().copied().collect();
    v.sort_unstable();
    json!({"median_ms": pct(&v, 0.5), "p90_ms": pct(&v, 0.9), "max_ms": v.last()})
}

impl Diag {
    /// A change was merged into one waiting to be sent.
    pub fn merged(&self) {
        self.inner.lock().unwrap().merged += 1;
    }

    /// One frame's outcome (`ieee`: the device it was for, if one).
    /// Returns a problem worth reporting.
    pub fn record(
        &self,
        ieee: Option<u64>,
        target: &str,
        r: &Result<(), LinkError>,
        took: Duration,
    ) -> Option<Problem> {
        let mut s = self.inner.lock().unwrap();
        s.sent += 1;
        let ms = took.as_millis().min(u32::MAX as u128) as u32;
        let mut node = ieee.map(|i| s.nodes.entry(i).or_default().clone());
        if let Some(n) = node.as_mut() {
            n.sent += 1;
        }
        let problem = match r {
            Ok(()) => {
                s.delivered += 1;
                s.latencies.push_back(ms);
                if s.latencies.len() > LATENCIES {
                    s.latencies.pop_front();
                }
                if let Some(n) = node.as_mut() {
                    n.delivered += 1;
                    n.latencies.push_back(ms);
                    if n.latencies.len() > LATENCIES {
                        n.latencies.pop_front();
                    }
                }
                (took > SLOW).then(|| format!("delivered only after {ms} ms"))
            }
            Err(e) => {
                let (k, what) = kind(e);
                *s.failed.entry(k).or_default() += 1;
                if let Some(n) = node.as_mut() {
                    n.failed += 1;
                }
                Some(format!("{what} ({e})"))
            }
        };
        if let (Some(i), Some(n)) = (ieee, node) {
            s.nodes.insert(i, n);
        }
        let p = problem.map(|what| Problem { at: SystemTime::now(), target: target.to_string(), what });
        if let Some(p) = &p {
            s.problems.push_back(p.clone());
            if s.problems.len() > PROBLEMS {
                s.problems.pop_front();
            }
        }
        p
    }

    /// A frame from a device, with its link quality.
    pub fn heard(&self, ieee: u64, lqi: u8, rssi: i8) {
        let mut s = self.inner.lock().unwrap();
        let n = s.nodes.entry(ieee).or_default();
        n.lqi = Some(lqi);
        n.rssi = Some(rssi);
        n.heard = Some(Instant::now());
    }

    /// The stick came or went.
    pub fn connection(&self, up: bool) -> Option<Problem> {
        let mut s = self.inner.lock().unwrap();
        if up {
            s.connects += 1;
            return None;
        }
        s.disconnects += 1;
        let p = Problem { at: SystemTime::now(), target: "stick".into(), what: "the Zigbee stick disconnected".into() };
        s.problems.push_back(p.clone());
        if s.problems.len() > PROBLEMS {
            s.problems.pop_front();
        }
        Some(p)
    }

    /// Start counting afresh.
    pub fn reset(&self) {
        let mut s = self.inner.lock().unwrap();
        let (c, d) = (s.connects, s.disconnects);
        *s = Default::default();
        s.since = Instant::now();
        s.connects = c;
        s.disconnects = d;
    }

    /// Everything, with device names from `name`.
    pub fn json(&self, name: impl Fn(u64) -> Option<String>, slot_waits: u64) -> Value {
        let s = self.inner.lock().unwrap();
        let now = Instant::now();
        let mut nodes: Vec<Value> = s
            .nodes
            .iter()
            .filter_map(|(ieee, n)| {
                Some(json!({
                    "name": name(*ieee)?,
                    "sent": n.sent,
                    "delivered": n.delivered,
                    "failed": n.failed,
                    "latency": latency_json(&n.latencies),
                    "lqi": n.lqi,
                    "rssi": n.rssi,
                    "heard_s_ago": n.heard.map(|h| (now - h).as_secs()),
                }))
            })
            .collect();
        nodes.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        let problems: Vec<Value> = s
            .problems
            .iter()
            .rev()
            .map(|p| {
                json!({
                    "at": p.at.duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0),
                    "target": p.target,
                    "what": p.what,
                })
            })
            .collect();
        json!({
            "seconds": (now - s.since).as_secs(),
            "sent": s.sent,
            "delivered": s.delivered,
            "failed": s.failed,
            "latency": latency_json(&s.latencies),
            "slot_waits": slot_waits,
            "merged": s.merged,
            "connects": s.connects,
            "disconnects": s.disconnects,
            "devices": nodes,
            "problems": problems,
        })
    }
}

impl Default for Inner {
    fn default() -> Self {
        Inner {
            since: Instant::now(),
            sent: 0,
            delivered: 0,
            failed: BTreeMap::new(),
            latencies: VecDeque::new(),
            nodes: HashMap::new(),
            problems: VecDeque::new(),
            connects: 0,
            disconnects: 0,
            merged: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_problems() {
        let d = Diag::default();
        assert!(d.record(Some(1), "lamp", &Ok(()), Duration::from_millis(40)).is_none());
        assert!(d.record(Some(1), "lamp", &Ok(()), Duration::from_millis(80)).is_none());
        let p = d.record(Some(1), "lamp", &Err(LinkError::Delivery(0xA7)), Duration::from_millis(900)).unwrap();
        assert!(p.what.contains("did not acknowledge"), "{}", p.what);
        assert!(d.record(None, "group", &Ok(()), Duration::from_millis(700)).unwrap().what.contains("700 ms"));
        d.heard(1, 200, -50);
        let j = d.json(|i| (i == 1).then(|| "lamp".to_string()), 3);
        assert_eq!(j["sent"], 4);
        assert_eq!(j["delivered"], 3);
        assert_eq!(j["failed"]["no_aps_ack"], 1);
        assert_eq!(j["slot_waits"], 3);
        assert_eq!(j["devices"][0]["name"], "lamp");
        assert_eq!(j["devices"][0]["failed"], 1);
        assert_eq!(j["devices"][0]["lqi"], 200);
        assert_eq!(j["devices"][0]["latency"]["max_ms"], 80);
        assert_eq!(j["problems"].as_array().unwrap().len(), 2);
        assert_eq!(j["problems"][0]["target"], "group", "newest first");
        d.reset();
        assert_eq!(d.json(|_| None, 0)["sent"], 0);
    }
}
