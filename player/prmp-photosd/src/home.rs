//! Where the service keeps what it has to remember, and what that is.
//!
//! - `~/.local/share/prmp-photos/library.json`: the [`Settings`], readable by
//!   their owner alone, since the token for the player is among them.
//! - `~/.local/share/prmp-photos/state.db`: how slideshows look, and which files
//!   were taken in.
//! - `~/.cache/prmp-photos/library/`: the index and the small pictures.
//! - `$XDG_RUNTIME_DIR/prmp-photos/service.json`: how the service is reached
//!   ([`Door`]), for prmp Photos.

use crate::remote::Pairing;
use prmp_serve::files::{self, Keep};
use prmp_serve::system;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The version of the format of [`Settings`].
const FORMAT: u32 = 1;

/// The folders of the service.
#[derive(Debug, Clone)]
pub struct Home {
    /// The user's own.
    pub user: PathBuf,
    pub data: PathBuf,
    pub cache: PathBuf,
    pub runtime: PathBuf,
    /// The user's trash.
    pub trash: PathBuf,
}

impl Home {
    pub fn of_user() -> anyhow::Result<Home> {
        let var = |k: &str| std::env::var_os(k).map(PathBuf::from).filter(|p| p.is_absolute());
        let user = var("HOME").ok_or_else(|| anyhow::anyhow!("HOME is not set"))?;
        // SAFETY: getuid cannot fail.
        let uid = unsafe { libc::getuid() };
        let runtime = var("XDG_RUNTIME_DIR").unwrap_or_else(|| format!("/run/user/{uid}").into());
        let data = var("XDG_DATA_HOME").unwrap_or_else(|| user.join(".local/share"));
        Ok(Home {
            data: data.join("prmp-photos"),
            trash: data.join("Trash"),
            cache: var("XDG_CACHE_HOME").unwrap_or_else(|| user.join(".cache")).join("prmp-photos/library"),
            runtime: runtime.join("prmp-photos"),
            user,
        })
    }

    /// The user's folder for pictures, whatever it is called in their
    /// language.
    pub fn pictures(&self) -> PathBuf {
        let config = std::env::var_os("XDG_CONFIG_HOME").map_or_else(|| self.user.join(".config"), PathBuf::from);
        let dirs = std::fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
        pictures_in(&dirs, &self.user).unwrap_or_else(|| self.user.join("Pictures"))
    }

    pub fn state_db(&self) -> PathBuf {
        self.data.join("state.db")
    }

    fn settings(&self) -> PathBuf {
        self.data.join("library.json")
    }

    fn door(&self) -> PathBuf {
        self.runtime.join("service.json")
    }
}

/// `XDG_PICTURES_DIR="$HOME/Bilder"` of the file `user-dirs.dirs`.
fn pictures_in(dirs: &str, home: &Path) -> Option<PathBuf> {
    let value = dirs.lines().find_map(|l| l.trim().strip_prefix("XDG_PICTURES_DIR="))?.trim().trim_matches('"');
    let path = match value.strip_prefix("$HOME") {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => PathBuf::from(value),
    };
    // The home folder itself: there is none for pictures.
    (path.is_absolute() && path.as_path() != home).then_some(path)
}

/// What the user decided about their library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub format: u32,
    /// The folder of the library; none: it is not set up yet.
    pub library: Option<PathBuf>,
    /// What it is called on the player: as its owner.
    pub name: String,
    /// The secret that makes the copy on the player this library's.
    pub id: String,
    /// Folders that are not copied.
    pub here_only: Vec<String>,
    /// The player, if there is one.
    pub player: Option<Pairing>,
    /// The library is copied to the player.
    pub copying: bool,
    /// Files the player has and this computer does not are fetched, not
    /// removed there: a new computer, until all are here.
    pub restore: bool,
    /// A copy that is not this library's is taken over: the user said it is
    /// theirs.
    pub take_over: bool,
}

/// Pictures of the screen are not photos to show around: KDE puts them into
/// these folders among the pictures.
const SCREENSHOTS: [&str; 2] = ["Screenshots", "Bildschirmfotos"];

impl Default for Settings {
    fn default() -> Self {
        Settings {
            format: FORMAT,
            library: None,
            name: String::new(),
            id: String::new(),
            here_only: SCREENSHOTS.map(str::to_string).to_vec(),
            player: None,
            copying: true,
            restore: false,
            take_over: false,
        }
    }
}

impl Settings {
    /// Those kept, or new ones for the user called `login`.
    pub fn load(home: &Home, login: &str) -> anyhow::Result<Settings> {
        let mut s = match std::fs::read(home.settings()) {
            Ok(data) => {
                #[derive(Deserialize)]
                struct Format {
                    format: u32,
                }
                let f = serde_json::from_slice::<Format>(&data)?.format;
                anyhow::ensure!(f <= FORMAT, "{} is from a newer version of prmp", home.settings().display());
                serde_json::from_slice(&data)?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
            Err(e) => return Err(e.into()),
        };
        if s.id.is_empty() {
            s.id = system::hex(&system::random_bytes::<16>());
        }
        if s.name.is_empty() {
            s.name = login.to_string();
        }
        Ok(s)
    }

    pub fn save(&self, home: &Home) -> std::io::Result<()> {
        files::write_json(&home.settings(), self, Keep::Secret)
    }

    /// Whether a file of the library belongs to its copy.
    pub fn is_copied(&self, file: &str) -> bool {
        prmp_serve::photos::copies::belongs(file)
            && !self.here_only.iter().any(|f| prmp_photos::library::within(file, f))
    }
}

/// How the running service is reached: on this computer, by its user.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Door {
    pub port: u16,
    pub token: String,
    pub version: String,
    pub pid: u32,
}

impl Door {
    pub fn read(home: &Home) -> Option<Door> {
        serde_json::from_slice(&std::fs::read(home.door()).ok()?).ok()
    }

    pub fn write(&self, home: &Home) -> std::io::Result<()> {
        use std::os::unix::fs::DirBuilderExt;
        let _ = std::fs::DirBuilder::new().mode(0o700).recursive(true).create(&home.runtime);
        files::write_json(&home.door(), self, Keep::Secret)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Everything in one folder.
    pub fn home(dir: &Path) -> Home {
        let of = |n: &str| dir.join(n);
        Home { user: of("home"), data: of("data"), cache: of("cache"), runtime: of("run"), trash: of("trash") }
    }

    #[test]
    fn the_folder_for_pictures() {
        let home = Path::new("/home/anna");
        let dirs = "# comment\nXDG_DESKTOP_DIR=\"$HOME/Schreibtisch\"\nXDG_PICTURES_DIR=\"$HOME/Bilder\"\n";
        assert_eq!(pictures_in(dirs, home), Some("/home/anna/Bilder".into()));
        assert_eq!(pictures_in("XDG_PICTURES_DIR=\"/data/pictures\"", home), Some("/data/pictures".into()));
        assert_eq!(pictures_in("XDG_PICTURES_DIR=\"$HOME/\"", home), None);
        assert_eq!(pictures_in("", home), None);
    }

    #[test]
    fn settings_are_kept_for_their_owner_alone() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let home = home(d.path());
        let mut s = Settings::load(&home, "anna").unwrap();
        assert!(s.library.is_none() && s.name == "anna" && s.id.len() == 32 && s.copying);
        s.here_only = vec!["Private".into()];
        s.save(&home).unwrap();
        assert_eq!(Settings::load(&home, "someone").unwrap(), s);
        let mode = std::fs::metadata(home.settings()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert!(s.is_copied("2026/a.jpg") && s.is_copied("Private 2/a.jpg") && s.is_copied("Albums/x.toml"));
        assert!(!s.is_copied("Private/x/a.jpg") && !s.is_copied("notes.txt"));
        // One of a version to come is left alone.
        std::fs::write(home.settings(), r#"{"format": 2, "new": true}"#).unwrap();
        assert!(Settings::load(&home, "anna").unwrap_err().to_string().contains("newer version"));
    }
}
