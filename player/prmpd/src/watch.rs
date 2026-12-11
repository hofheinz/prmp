//! Watch the library folders (inotify): when files are added, changed or
//! removed, rescan once the changes have settled (a copy of an album takes
//! a while). The scans are the usual incremental ones and tell the apps.

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::Instant;

/// Rescan after this long without changes …
const QUIET: Duration = Duration::from_secs(5);
/// … or at the latest this long after the first change (long copies).
const AT_MOST: Duration = Duration::from_secs(120);
/// A scan was running: try again after this.
const BUSY_RETRY: Duration = Duration::from_secs(5);

/// Whether an event may change what a scan finds.
fn relevant(ev: &notify::Event, ignore: &[PathBuf]) -> bool {
    use notify::event::{MetadataKind, ModifyKind};
    match ev.kind {
        EventKind::Access(_) | EventKind::Other => return false,
        EventKind::Modify(ModifyKind::Metadata(m)) if m != MetadataKind::Permissions => return false,
        _ => {}
    }
    ev.paths.iter().any(|p| {
        // Partial copies (rsync, many tools) are hidden files until done.
        let hidden = p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('.'));
        !hidden && !ignore.iter().any(|i| p.starts_with(i))
    })
}

/// Watch `root` (with its subfolders) and call `rescan` once changes have
/// settled; `rescan` returns false when a scan is running (tried again
/// later). Paths under `ignore` (our own folders inside a library) do not
/// count. The watcher stops when the returned value is dropped.
pub async fn spawn(
    name: &'static str,
    root: PathBuf,
    ignore: Vec<PathBuf>,
    rescan: impl Fn() -> bool + Send + 'static,
) -> Option<RecommendedWatcher> {
    let (tx, mut rx) = mpsc::unbounded_channel::<()>();
    let r = tokio::task::spawn_blocking(move || -> notify::Result<RecommendedWatcher> {
        let mut w = notify::recommended_watcher(move |res: notify::Result<notify::Event>| match res {
            Ok(ev) if relevant(&ev, &ignore) => {
                let _ = tx.send(());
            }
            Ok(_) => {}
            Err(e) => tracing::debug!("watch: {e}"),
        })?;
        w.watch(&root, RecursiveMode::Recursive)?;
        Ok(w)
    })
    .await;
    let watcher = match r {
        Ok(Ok(w)) => w,
        Ok(Err(e)) => {
            let hint = if matches!(e.kind, notify::ErrorKind::MaxFilesWatch) {
                " (raise fs.inotify.max_user_watches)"
            } else {
                ""
            };
            tracing::warn!("cannot watch the {name} folder for changes: {e}{hint}; rescan by hand after changes");
            return None;
        }
        Err(e) => {
            tracing::warn!("cannot watch the {name} folder: {e}");
            return None;
        }
    };
    tracing::info!("watching the {name} folder for changes");
    tokio::spawn(async move {
        while rx.recv().await.is_some() {
            let first = Instant::now();
            // Wait until it has been quiet for a while (or long enough).
            loop {
                let until = (Instant::now() + QUIET).min(first + AT_MOST);
                match tokio::time::timeout_at(until, rx.recv()).await {
                    Ok(Some(())) if Instant::now() < first + AT_MOST => continue,
                    Ok(None) => return,
                    _ => break,
                }
            }
            tracing::info!("{name} folder changed: rescanning");
            while !rescan() {
                tokio::time::sleep(BUSY_RETRY).await;
            }
            // Changes during the scan are seen by it or start another one.
        }
    });
    Some(watcher)
}

/// The folder as it is reached on disk (for comparing paths of events).
pub fn real(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// On its own thread with a deadline: a hang inside notify (setting up
    /// or dropping the watcher, which joins its thread) once stalled CI.
    #[test]
    fn rescans_after_changes_settle() {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            rt.block_on(settle());
            let _ = tx.send(());
        });
        match rx.recv_timeout(Duration::from_secs(120)) {
            Ok(()) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => panic!("the watcher test hung"),
            Err(_) => panic!("the watcher test failed (see above)"),
        }
    }

    async fn settle() {
        let dir = tempfile::tempdir().unwrap();
        let root = real(dir.path());
        std::fs::create_dir(root.join("own")).unwrap();
        let n = Arc::new(AtomicUsize::new(0));
        let c = n.clone();
        let _w = spawn("test", root.clone(), vec![root.join("own")], move || {
            c.fetch_add(1, Ordering::SeqCst);
            true
        })
        .await
        .expect("inotify");
        // Hidden partial files and our own folder do not count.
        std::fs::write(root.join(".part"), b"x").unwrap();
        std::fs::write(root.join("own/rec.ts"), b"x").unwrap();
        tokio::time::sleep(QUIET + Duration::from_secs(1)).await;
        assert_eq!(n.load(Ordering::SeqCst), 0);
        // A burst of changes in a new folder: one rescan.
        std::fs::create_dir(root.join("Album")).unwrap();
        for i in 0..5 {
            std::fs::write(root.join(format!("Album/{i}.flac")), b"x").unwrap();
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        std::fs::rename(root.join(".part"), root.join("Album/done.flac")).unwrap();
        tokio::time::sleep(QUIET + Duration::from_secs(2)).await;
        assert_eq!(n.load(Ordering::SeqCst), 1);
        // Removing counts too.
        std::fs::remove_file(root.join("Album/0.flac")).unwrap();
        tokio::time::sleep(QUIET + Duration::from_secs(2)).await;
        assert_eq!(n.load(Ordering::SeqCst), 2);
    }
}
