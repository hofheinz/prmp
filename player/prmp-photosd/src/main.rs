//! `prmp-photosd`: the photo library of whoever uses this computer (DESIGN
//! §8.23). It belongs to prmp Photos, which starts it with the user's session
//! and talks to it ([`server`]).
//!
//! The library is an ordinary folder ([`service`]); the service keeps an
//! index of it, takes in photos from cameras and phones ([`receive`]), and
//! keeps a copy of it on the player ([`copier`], [`plan`], [`remote`]).

mod copier;
mod edit;
mod home;
mod plan;
mod receive;
mod remote;
mod server;
mod service;
mod trash;

use home::Home;
use prmp_serve::watch;
use service::Service;
use std::os::fd::AsRawFd;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const HELP: &str = "\
prmp-photosd: the photo service of prmp Photos

It looks after the photo library of whoever starts it, and copies it to the
player. prmp Photos starts it by itself (systemctl --user status prmp-photosd);
what it does is in its log (journalctl --user -u prmp-photosd).

Options:
  --version  Print the version
  --help     Print this text";

/// So often is it checked whether the library's folder is there.
const LOOK: Duration = Duration::from_secs(20);

fn main() -> anyhow::Result<()> {
    match std::env::args().nth(1).as_deref() {
        None => {}
        Some("--version" | "-V") => {
            println!("prmp-photosd {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some("--help" | "-h") => {
            println!("{HELP}");
            return Ok(());
        }
        Some(other) => anyhow::bail!("unknown option {other} (see --help)"),
    }
    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into());
    // The journal has the times.
    tracing_subscriber::fmt().with_env_filter(filter).with_writer(std::io::stderr).without_time().init();
    let home = Home::of_user()?;
    let Some(_lock) = lock(&home)? else {
        tracing::info!("the service is running already");
        return Ok(());
    };
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
    let again = rt.block_on(serve(home))?;
    // Scans and copies end with their threads.
    rt.shutdown_timeout(Duration::from_secs(2));
    if again {
        tracing::info!("beginning anew");
        return Err(std::process::Command::new(program()).exec().into());
    }
    Ok(())
}

/// This program, also after an update has replaced it.
fn program() -> PathBuf {
    let called = std::env::args_os().next().map(PathBuf::from).filter(|p| p.is_absolute() && p.exists());
    called.or_else(|| std::env::current_exe().ok()).unwrap_or_else(|| "prmp-photosd".into())
}

/// One service for a user. The lock lasts as long as the process (`exec`
/// closes it).
fn lock(home: &Home) -> anyhow::Result<Option<std::fs::File>> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().mode(0o700).recursive(true).create(&home.runtime)?;
    let f = std::fs::File::create(home.runtime.join("lock"))?;
    // SAFETY: the descriptor is that of the open file.
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        return Ok(Some(f));
    }
    let e = std::io::Error::last_os_error();
    if e.kind() == std::io::ErrorKind::WouldBlock { Ok(None) } else { Err(e.into()) }
}

/// Run until the user's session ends (false) or the service has to begin
/// anew (true).
async fn serve(home: Home) -> anyhow::Result<bool> {
    let login = std::env::var("USER").or_else(|_| std::env::var("LOGNAME")).unwrap_or_default();
    let login = Some(prmp_serve::photos::plain_name(&login)).filter(|l| !l.is_empty());
    let s = Service::open(home, login.as_deref().unwrap_or("photos"))?;
    let (listener, door) = server::open(&s).await?;
    tracing::info!("prmp-photosd {} on port {}", door.version, door.port);
    let app = server::router(&s, &door.token);
    tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, app).await {
            tracing::error!("the interface: {e}");
        }
    });
    let _watchers = follow(&s).await;
    tokio::spawn(copier::run(s.clone()));
    let mut end = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    let again = tokio::select! {
        _ = end.recv() => false,
        _ = tokio::signal::ctrl_c() => false,
        // The answer to who asked for it goes out first.
        _ = s.restart.notified() => { tokio::time::sleep(Duration::from_millis(300)).await; true }
        _ = folder_changed(&s) => true,
    };
    Ok(again)
}

/// Notice what the user does in the folder, with whatever program.
async fn follow(s: &Arc<Service>) -> Vec<impl Sized> {
    let Some(ph) = s.photos.clone() else { return vec![] };
    ph.scan();
    let mut changes = ph.changes();
    let me = s.clone();
    tokio::spawn(async move {
        while changes.changed().await.is_ok() {
            me.copier.library_changed();
        }
    });
    let (root, me) = (watch::real(ph.root()), s.clone());
    let w = watch::spawn("photo library", root, vec![], move || {
        // Films and raw files, which the index does not know, too.
        me.copier.library_changed();
        ph.scan()
    });
    w.await.into_iter().collect()
}

/// Which folder it is, if it is there: another disk may be in its place.
fn which(folder: &Path) -> Option<(u64, u64)> {
    std::fs::metadata(folder).ok().filter(|m| m.is_dir()).map(|m| (m.dev(), m.ino()))
}

/// Wait until the library's folder is another one than at the start, or
/// there again: a disk was plugged in.
async fn folder_changed(s: &Service) {
    let Some(folder) = s.settings().library else { return std::future::pending().await };
    let at_start = s.photos.as_ref().and_then(|_| which(&folder));
    let mut was_there = at_start.is_some();
    loop {
        tokio::time::sleep(LOOK).await;
        let now = which(&folder);
        if now.is_some() && (!was_there || now != at_start) {
            tracing::info!("the folder of the library is there now");
            return;
        }
        if was_there && now.is_none() {
            tracing::warn!("the folder of the library is gone: {}", folder.display());
            s.copier.library_changed();
        }
        was_there = now.is_some();
    }
}
