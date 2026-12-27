//! Background library scans with progress reporting.
//!
//! One music scan at a time ([`ScanControl::start`]), run by
//! `prmp_library` on a blocking thread. Events on the player's channel:
//! `{"type": "music_scan", "scanning": true}` at the start, the same with
//! `files_seen` and `changed` as it goes, and at the end
//! `{"type": "music_scan", "scanning": false, "last": …}` (the scan's
//! counts, or `{"error": …}`): as in the status. Video scans are in `video/mod.rs`.

use crate::player::Player;
use prmp_library::{Library, ScanStats};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// The music library's scans: one at a time, and the last one's result.
#[derive(Default)]
pub struct ScanControl {
    running: AtomicBool,
    last: Mutex<Value>,
}

impl ScanControl {
    /// `{"scanning": bool, "last": result of the last scan or null}`, the
    /// `music_scan` of the status.
    pub fn status(&self) -> Value {
        json!({"scanning": self.running.load(Ordering::SeqCst), "last": *self.last.lock().unwrap()})
    }

    /// Start a scan unless one is running. Returns false if busy.
    pub fn start(self: &Arc<Self>, player: Arc<Player>) -> bool {
        if self.running.swap(true, Ordering::SeqCst) {
            return false;
        }
        let me = self.clone();
        player.emit(json!({"type": "music_scan", "scanning": true}));
        tokio::task::spawn_blocking(move || {
            let done = Running(&me);
            let p2 = player.clone();
            let progress = move |pr: prmp_library::ScanProgress| {
                p2.emit(
                    json!({"type": "music_scan", "scanning": true, "files_seen": pr.files_seen, "changed": pr.changed}),
                );
            };
            let res = scan(&player.lib, &progress);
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
                    json!({"error": e})
                }
            };
            *me.last.lock().unwrap() = v.clone();
            drop(done);
            player.emit(json!({"type": "music_scan", "scanning": false, "last": v}));
        });
        true
    }
}

/// The scan is over, however it ends: a file that brings a reader down does
/// not keep the next scan from starting (0.8.57).
struct Running<'a>(&'a ScanControl);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.running.store(false, Ordering::SeqCst);
    }
}

fn scan(lib: &Library, progress: &(dyn Fn(prmp_library::ScanProgress) + Sync)) -> Result<ScanStats, String> {
    let indexed = lib.has_tracks().map_err(|e| e.to_string())?;
    match crate::watch::missing("music", lib.root(), indexed) {
        Some(e) => Err(e),
        None => lib.scan(progress).map_err(|e| e.to_string()),
    }
}
