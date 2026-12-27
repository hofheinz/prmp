//! A long job in the background ("fetch all missing …"): one of its kind at
//! a time, item by item, with its progress for the apps.

use crate::net::NetError;
use serde::Serialize;
use serde_json::Value;
use std::future::Future;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// So many failures in a row for want of an answer end the job: there is no
/// connection, and the rest would only take hours to fail.
const NO_ANSWER: usize = 5;
/// Failures listed.
const LISTED: usize = 50;

/// What the apps are told (`GET` of the job, and its events).
#[derive(Debug, Clone, Default, Serialize)]
pub struct State {
    pub running: bool,
    /// Items handled so far, of `total`.
    pub done: usize,
    pub total: usize,
    /// Of those, found and stored.
    pub found: usize,
    /// There is nothing (or no clear answer): not asked again.
    pub not_found: usize,
    /// Failed: asked again next time.
    pub failed: usize,
    /// Ran to the end.
    pub finished: bool,
    pub cancelled: bool,
    /// Why it stopped early.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The first failures (at most 50): what, and an `error`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<Value>,
}

/// How it went with one item.
#[derive(Debug)]
pub enum Outcome {
    Found,
    NotFound,
    /// What failed, with its `error`.
    Failed(Value),
    /// The same, for want of an answer.
    NoAnswer(Value),
    /// The job cannot go on.
    Stop(String),
}

impl Outcome {
    /// A download that failed.
    pub fn net(e: &NetError, failed: impl FnOnce(String) -> Value) -> Outcome {
        match e {
            NetError::Disabled => Outcome::Stop(e.to_string()),
            e if e.refused() => Outcome::Failed(failed(e.to_string())),
            e => Outcome::NoAnswer(failed(e.to_string())),
        }
    }
}

pub struct Job {
    /// The type of its events.
    kind: &'static str,
    state: Mutex<State>,
    cancel: AtomicBool,
}

impl Job {
    pub fn new(kind: &'static str) -> Job {
        Job { kind, state: Mutex::default(), cancel: AtomicBool::new(false) }
    }

    pub fn state(&self) -> State {
        self.state.lock().unwrap().clone()
    }

    /// Mark the job as running; false if one already is.
    pub fn begin(&self) -> bool {
        let mut s = self.state.lock().unwrap();
        if s.running {
            return false;
        }
        *s = State { running: true, ..Default::default() };
        self.cancel.store(false, Ordering::SeqCst);
        true
    }

    /// End it after the item under way.
    pub fn cancel(&self) {
        if self.state.lock().unwrap().running {
            self.cancel.store(true, Ordering::SeqCst);
        }
    }

    /// After [`Job::begin`]: work through `items`, with `pause` between two
    /// (gentle on the servers). `emit` sends the events.
    pub async fn run<T, F: Future<Output = Outcome>>(
        &self,
        items: anyhow::Result<Vec<T>>,
        pause: Duration,
        emit: impl Fn(Value),
        one: impl Fn(T) -> F,
    ) {
        let update = |f: &mut dyn FnMut(&mut State)| {
            let s = {
                let mut s = self.state.lock().unwrap();
                f(&mut s);
                s.clone()
            };
            let mut e = serde_json::to_value(&s).unwrap_or_default();
            e["type"] = self.kind.into();
            emit(e);
            s
        };
        let items = match items {
            Ok(i) => i,
            Err(e) => {
                update(&mut |s| {
                    s.running = false;
                    s.error = Some(e.to_string());
                });
                return;
            }
        };
        tracing::info!("{}: {} to look up", self.kind, items.len());
        update(&mut |s| s.total = items.len());
        let mut silent = 0;
        for (i, item) in items.into_iter().enumerate() {
            if i > 0 {
                tokio::time::sleep(pause).await;
            }
            if self.cancel.load(Ordering::SeqCst) {
                break;
            }
            let r = one(item).await;
            silent = if matches!(r, Outcome::NoAnswer(_)) { silent + 1 } else { 0 };
            let stop = match &r {
                Outcome::Stop(why) => Some(why.clone()),
                Outcome::NoAnswer(f) if silent >= NO_ANSWER => Some(f["error"].as_str().unwrap_or("").to_string()),
                _ => None,
            };
            let mut r = Some(r);
            update(&mut |s| {
                match r.take() {
                    Some(Outcome::Found) => s.found += 1,
                    Some(Outcome::NotFound) => s.not_found += 1,
                    Some(Outcome::Failed(f) | Outcome::NoAnswer(f)) => {
                        tracing::info!("{}: {f}", self.kind);
                        s.failed += 1;
                        if s.failures.len() < LISTED {
                            s.failures.push(f);
                        }
                    }
                    Some(Outcome::Stop(_)) | None => {
                        s.error = stop.clone();
                        return;
                    }
                }
                s.done += 1;
                s.error = stop.clone();
            });
            if stop.is_some() {
                break;
            }
        }
        let cancelled = self.cancel.load(Ordering::SeqCst);
        let end = update(&mut |s| {
            s.running = false;
            s.cancelled = cancelled;
            s.finished = !cancelled && s.error.is_none();
        });
        tracing::info!(
            "{}: {} found, {} without, {} failed of {}{}",
            self.kind,
            end.found,
            end.not_found,
            end.failed,
            end.total,
            end.error.map_or(String::new(), |e| format!("; stopped: {e}"))
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Arc;

    async fn run(job: &Job, items: Vec<i32>, one: impl Fn(i32) -> Outcome) -> Vec<Value> {
        let events = Arc::new(Mutex::new(Vec::new()));
        let e = events.clone();
        assert!(job.begin() && !job.begin());
        job.run(
            Ok(items),
            Duration::ZERO,
            move |v| e.lock().unwrap().push(v),
            |i| {
                let r = one(i);
                async move { r }
            },
        )
        .await;
        std::mem::take(&mut *events.lock().unwrap())
    }

    #[tokio::test]
    async fn counts_and_ends() {
        let job = Job::new("things");
        let events = run(&job, (0..6).collect(), |i| match i {
            0 | 1 => Outcome::Found,
            2 => Outcome::NotFound,
            3 => Outcome::Failed(json!({"name": "x", "error": "odd"})),
            _ => Outcome::NoAnswer(json!({"name": "y", "error": "no answer"})),
        })
        .await;
        let s = job.state();
        assert_eq!((s.done, s.total, s.found, s.not_found, s.failed), (6, 6, 2, 1, 3));
        assert!(s.finished && !s.running && s.error.is_none() && s.failures.len() == 3);
        assert_eq!(events.len(), 8, "the total, each item, the end");
        assert!(events.iter().all(|e| e["type"] == "things"));
    }

    #[tokio::test]
    async fn gives_up_without_a_connection() {
        let job = Job::new("things");
        // One that answers in between: the count starts again.
        run(&job, (0..100).collect(), |i| match i {
            3 => Outcome::Found,
            _ => Outcome::NoAnswer(json!({"error": "no answer"})),
        })
        .await;
        let s = job.state();
        assert_eq!((s.done, s.failed, s.finished), (9, 8, false));
        assert_eq!(s.error.as_deref(), Some("no answer"));
        run(&job, vec![1, 2], |_| Outcome::Stop("switched off".into())).await;
        let s = job.state();
        assert_eq!((s.done, s.finished, s.error.as_deref()), (0, false, Some("switched off")));
        job.begin();
        job.run(Err::<Vec<i32>, _>(anyhow::anyhow!("no list")), Duration::ZERO, |_| {}, |_| async { Outcome::Found })
            .await;
        assert_eq!(job.state().error.as_deref(), Some("no list"));
        assert!(!job.state().running);
    }
}
