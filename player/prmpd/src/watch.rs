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
            // A folder that is not there: the scan says so, and what to do.
            let why = match e.kind {
                notify::ErrorKind::PathNotFound => "it does not exist".to_string(),
                notify::ErrorKind::MaxFilesWatch => format!("{e} (raise fs.inotify.max_user_watches)"),
                _ => e.to_string(),
            };
            tracing::warn!("cannot watch the {name} folder for changes: {why}; rescan by hand after changes");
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

/// Why a scan of library `part` (`music` or `video`, its section in the
/// configuration) cannot start: its folder is missing, or it is empty while
/// the index knows files (`indexed`): then most likely the disk is not
/// mounted there, and everything would be forgotten (0.8.57). `None`: go on.
pub fn missing(part: &str, root: &Path, indexed: bool) -> Option<String> {
    let dir = root.display();
    if !root.is_dir() {
        return Some(format!(
            "the {part} folder {dir} does not exist (mounted? if this player has no {part} library, set [{part}] enabled = false)"
        ));
    }
    let entries = match std::fs::read_dir(root) {
        Ok(mut d) => d.next().is_some(),
        Err(e) => return Some(format!("the {part} folder {dir} cannot be read: {e}")),
    };
    (indexed && !entries).then(|| format!("the {part} folder {dir} is empty (mounted?); the library stays as it was"))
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

    #[test]
    fn missing_folder() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(missing("music", dir.path(), false), None);
        assert!(missing("music", dir.path(), true).unwrap().contains("is empty (mounted?)"));
        std::fs::create_dir(dir.path().join("a")).unwrap();
        assert_eq!(missing("music", dir.path(), true), None);
        let msg = missing("video", &dir.path().join("films"), false).unwrap();
        assert!(msg.contains("films does not exist") && msg.contains("[video] enabled = false"), "{msg}");
    }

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
