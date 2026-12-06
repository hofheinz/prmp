//! Background library scans with progress reporting.

use crate::player::Player;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct ScanControl {
    running: AtomicBool,
    last: Mutex<Value>,
}

impl ScanControl {
    pub fn status(&self) -> Value {
        json!({"scanning": self.running.load(Ordering::SeqCst), "last": *self.last.lock().unwrap()})
    }

    /// Start a scan unless one is running. Returns false if busy.
    pub fn start(self: &Arc<Self>, player: Arc<Player>) -> bool {
        if self.running.swap(true, Ordering::SeqCst) {
            return false;
        }
        let me = self.clone();
        player.emit(json!({"type": "library", "scanning": true}));
        tokio::task::spawn_blocking(move || {
            let p2 = player.clone();
            let progress = move |pr: prmp_library::ScanProgress| {
                p2.emit(
                    json!({"type": "library", "scanning": true, "files_seen": pr.files_seen, "changed": pr.changed}),
                );
            };
            let res = player.lib.scan(&progress);
            let v = match &res {
                Ok(st) => {
                    tracing::info!(
                        "library scan: {} files, {} added, {} updated, {} removed, {} errors in {} ms",
                        st.files_seen,
                        st.added,
                        st.updated,
                        st.removed,
                        st.errors,
                        st.duration_ms
                    );
                    json!(st)
                }
                Err(e) => {
                    tracing::error!("library scan failed: {e}");
                    json!({"error": e.to_string()})
                }
            };
            *me.last.lock().unwrap() = v.clone();
            me.running.store(false, Ordering::SeqCst);
            player.emit(json!({"type": "library", "scanning": false, "result": v}));
        });
        true
    }
}
