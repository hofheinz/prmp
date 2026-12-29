//! What the service knows, for its interface ([`crate::server`]) and for
//! copying the library to the player ([`crate::copier`]).

use crate::copier::Copier;
use crate::edit::Edits;
use crate::home::{Home, Settings};
use crate::receive::Receiver;
use prmp_serve::db::{Db, VALUES};
use prmp_serve::photos::copies::ALBUMS;
use prmp_serve::photos::{Arrivals, Photos, Setup, UPLOADS};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::sync::{Notify, broadcast};

pub struct Service {
    pub home: Home,
    settings: Mutex<Settings>,
    /// The library, if it is set up and its folder is there.
    pub photos: Option<Arc<Photos>>,
    pub db: Arc<Db>,
    /// An object for each change, for the clients.
    pub events: broadcast::Sender<Value>,
    pub copier: Copier,
    /// The last changes of photos' files.
    pub edits: Edits,
    /// Where phones in the network send photos to, if it is open.
    pub receiver: Receiver,
    /// The library is another one now: the service begins anew.
    pub restart: Notify,
}

impl Service {
    pub fn open(home: Home, login: &str) -> anyhow::Result<Arc<Service>> {
        std::fs::create_dir_all(&home.data)?;
        std::fs::create_dir_all(&home.cache)?;
        let settings = Settings::load(&home, login)?;
        // What the tables are for, step by step.
        let steps: Vec<&str> = std::iter::once(VALUES).chain(UPLOADS).collect();
        let db = Arc::new(Db::open(&home.state_db(), &steps)?);
        let (events, _) = broadcast::channel(256);
        let photos = settings.library.as_ref().filter(|l| l.is_dir()).map(|library| {
            Photos::open(Setup {
                library: library.clone(),
                albums: library.join(ALBUMS),
                cache: home.cache.clone(),
                arrivals: Arrivals::Library,
                copies: None,
                db: db.clone(),
                events: events.clone(),
            })
        });
        Ok(Arc::new(Service {
            photos: photos.transpose()?.map(Arc::new),
            copier: Copier::new(&home, &db),
            edits: Edits::default(),
            receiver: Receiver::default(),
            settings: Mutex::new(settings),
            home,
            db,
            events,
            restart: Notify::new(),
        }))
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }

    /// Change the settings and keep them; the clients are told, and copying
    /// goes on with them.
    pub fn change(&self, f: impl FnOnce(&mut Settings)) -> std::io::Result<()> {
        {
            let mut now = self.settings.lock().unwrap();
            let mut s = now.clone();
            f(&mut s);
            if s == *now {
                return Ok(());
            }
            s.save(&self.home)?;
            *now = s;
        }
        self.copier.settings_changed();
        let _ = self.events.send(json!({"type": "library"}));
        Ok(())
    }

    /// Everything about the library that is not about its photos.
    pub fn library_json(&self) -> Value {
        let s = self.settings();
        json!({
            "path": s.library,
            // The folder is there; without it nothing is copied or removed.
            "there": s.library.as_ref().is_some_and(|l| l.is_dir()),
            "suggested": self.home.pictures(),
            "name": s.name,
            "here_only": s.here_only,
            "copying": s.copying,
            "player": s.player.map(|p| json!({"host": p.host, "port": p.port, "fingerprint": p.fingerprint})),
            "copy": self.copier.status(),
        })
    }

    /// Take another folder as the library, with `more` changes that belong to
    /// it: at once, or something would be copied that is to stay here. The
    /// service begins anew with it.
    pub fn set_library(&self, path: &Path, more: impl FnOnce(&mut Settings)) -> anyhow::Result<()> {
        let path = usable(path, &self.home.user)?;
        if self.settings().library.as_ref() == Some(&path) {
            return Ok(self.change(more)?);
        }
        self.change(|s| {
            // (Those that were left out of another library are none here.)
            s.here_only = Settings::default().here_only;
            s.library = Some(path.clone());
            more(s);
        })?;
        tracing::info!("the library is in {} now", path.display());
        self.restart.notify_one();
        Ok(())
    }
}

/// A folder that can be a library; made if it is not there.
fn usable(path: &Path, user: &Path) -> anyhow::Result<PathBuf> {
    anyhow::ensure!(path.is_absolute(), "the folder must be given with its whole path");
    std::fs::create_dir_all(path)?;
    let path = std::fs::canonicalize(path)?;
    let user = std::fs::canonicalize(user).unwrap_or_else(|_| user.to_path_buf());
    // Everything below would be looked through, and be copied to the player.
    anyhow::ensure!(!user.starts_with(&path), "the library must be a folder of its own, not {}", path.display());
    let below = path.strip_prefix(&user).unwrap_or(Path::new(""));
    let hidden = below.components().any(|c| c.as_os_str().to_str().is_some_and(|c| c.starts_with('.')));
    anyhow::ensure!(!hidden, "a hidden folder cannot be the library");
    anyhow::ensure!(path.to_str().is_some(), "the name of the folder is not in UTF-8");
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::tests::home;

    #[tokio::test]
    async fn setting_up_a_library() {
        let d = tempfile::tempdir().unwrap();
        let home = home(d.path());
        std::fs::create_dir_all(&home.user).unwrap();
        let s = Service::open(home.clone(), "anna").unwrap();
        assert!(s.photos.is_none());
        let v = s.library_json();
        assert_eq!((&v["path"], &v["name"], v["there"].as_bool()), (&Value::Null, &json!("anna"), Some(false)));
        for wrong in [home.user.clone(), "/".into(), "Pictures".into(), home.user.join(".hidden/x")] {
            assert!(s.set_library(&wrong, |_| ()).is_err(), "{}", wrong.display());
        }
        s.set_library(&home.user.join("Bilder"), |s| s.here_only.push("Private".into())).unwrap();
        assert!(s.library_json()["there"].as_bool().unwrap());
        // It begins anew, with the library.
        s.restart.notified().await;
        let s = Service::open(home, "anna").unwrap();
        let ph = s.photos.clone().unwrap();
        assert_eq!((ph.uploads(), ph.copies().is_none()), (Some(""), true));
        assert_eq!(s.settings().here_only, ["Screenshots", "Bildschirmfotos", "Private"]);
    }
}
