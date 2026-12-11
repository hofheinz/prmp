//! Pictures of artists that the player downloads when asked (never on its
//! own): from Wikimedia Commons, the picture (P18) of the artist's
//! Wikidata item, found by the artist's MusicBrainz ID (P434). The ID is
//! the one in the tags (`MUSICBRAINZ_ALBUMARTISTID`), one picked in the app,
//! or the only MusicBrainz artist of exactly that name. Pictures on Commons
//! are under free licences; author, licence and page are stored with the
//! picture and shown in the app.
//!
//! Stored in the metadata folder, one folder per artist (named by the
//! MusicBrainz ID in the tags, else by the name):
//!
//! ```text
//! artists/<MBID or name>/info.json    name, state, source, licence, author
//! artists/<MBID or name>/image.jpg|png
//! ```
//!
//! `info.json` also records "looked up, nothing found" and "removed by the
//! user", so that fetching all missing pictures does not ask again.
//! A downloaded picture is shown instead of one in the music folders (it
//! was asked for); removing it brings the folder's back.
//!
//! The services' rules: MusicBrainz at most one request a second (all
//! requests to it go one after the other, with a pause); Wikimedia with
//! requests one after the other. Both get the player's User-Agent.

use crate::net::{Net, NetError, encode};
use crate::video::lookup::{plain_text, search_hits};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// Largest picture downloaded.
pub const MAX_IMAGE: u64 = 8 << 20;
/// Width of stored pictures (Commons scales them; smaller ones stay).
/// Both widths are among the thumbnail sizes Wikimedia keeps ready.
const WIDTH: u32 = 960;
/// Width of the pictures to choose from.
const PREVIEW_WIDTH: u32 = 330;
const MAX_CANDIDATES: usize = 8;
/// MusicBrainz's special artist for compilations.
const VARIOUS_ARTISTS: &str = "89ad4ac3-39f7-470e-963a-56509c546377";
/// Wikidata: image, MusicBrainz artist ID.
const IMAGE: &str = "P18";
const MB_ARTIST: &str = "P434";

/// Where the answers come from (other addresses only in tests).
#[derive(Clone)]
pub struct Sources {
    /// The MusicBrainz web service (`…/ws/2`).
    pub musicbrainz: String,
    /// The Wikidata API (`…/w/api.php`).
    pub wikidata: String,
    /// The Wikimedia Commons API (`…/w/api.php`).
    pub commons: String,
    /// Pause between requests to MusicBrainz.
    pub mb_gap: Duration,
}

impl Default for Sources {
    fn default() -> Self {
        Sources {
            musicbrainz: "https://musicbrainz.org/ws/2".into(),
            wikidata: "https://www.wikidata.org/w/api.php".into(),
            commons: "https://commons.wikimedia.org/w/api.php".into(),
            mb_gap: Duration::from_millis(1100),
        }
    }
}

/// A MusicBrainz ID: 36 characters, hex digits and dashes.
pub fn is_mbid(s: &str) -> bool {
    s.len() == 36
        && s.chars()
            .enumerate()
            .all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { c == '-' } else { c.is_ascii_hexdigit() })
}

/// The artist's own MBID from the library (not a list of several).
pub fn single_mbid(m: Option<&str>) -> Option<String> {
    m.map(str::trim).filter(|m| is_mbid(m)).map(str::to_ascii_lowercase)
}

/// A Commons file title from the app: `File:…`, one title, nothing odd.
pub fn file_title(f: &str) -> Option<String> {
    let f = f.trim();
    let name = f.strip_prefix("File:").unwrap_or(f).trim();
    let ok = !name.is_empty() && name.len() <= 240 && !name.chars().any(|c| c.is_control() || "|#<>[]{}".contains(c));
    ok.then(|| format!("File:{name}"))
}

fn normal(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Nobody's picture: compilations.
pub fn is_various(name: &str, mbid: Option<&str>) -> bool {
    mbid == Some(VARIOUS_ARTISTS)
        || ["various artists", "various", "va", "verschiedene interpreten", "diverse", "diverse interpreten"]
            .contains(&normal(name).as_str())
}

// ---- what is stored ----

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// A picture is stored.
    #[default]
    Image,
    /// Looked up, nothing (or several artists of the name) found.
    None,
    /// The user removed the picture.
    Removed,
}

/// `info.json`.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Info {
    /// The artist's name in the library.
    pub name: String,
    pub state: State,
    /// The MusicBrainz artist the picture is of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mbid: Option<String>,
    /// Why nothing was found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wikidata: Option<String>,
    /// The file on Wikimedia Commons (`File:…`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Its page there (author, licence, history).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// When (seconds since 1970).
    #[serde(default)]
    pub fetched: i64,
}

pub struct Entry {
    dir: PathBuf,
    /// The folder is named by this MBID (from the tags).
    key_mbid: Option<String>,
    pub info: Info,
    pub image: Option<PathBuf>,
}

#[derive(Default)]
struct Index {
    by_mbid: HashMap<String, Arc<Entry>>,
    by_name: HashMap<String, Vec<Arc<Entry>>>,
}

pub struct ArtistImages {
    root: PathBuf,
    previews: PathBuf,
    index: Mutex<Index>,
    /// Fetching all missing pictures.
    pub job: Job,
}

/// A folder name for an artist without MBID (FAT/exFAT-safe).
fn dir_name(name: &str) -> String {
    let mut s: String =
        name.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect();
    s = s.trim_matches(|c: char| c == '.' || c.is_whitespace()).to_string();
    while s.len() > 120 {
        s.pop();
    }
    if s.is_empty() || is_mbid(&s) { format!("_{s}") } else { s }
}

fn image_kind(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("jpg")
    } else if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else {
        None
    }
}

impl ArtistImages {
    /// The pictures in `<metadata>/artists`; previews to choose from in
    /// `<cache>/artist-previews`.
    pub fn open(meta_root: &Path, cache_dir: &Path) -> ArtistImages {
        let a = ArtistImages {
            root: meta_root.join("artists"),
            previews: cache_dir.join("artist-previews"),
            index: Mutex::new(Index::default()),
            job: Job::default(),
        };
        a.reload();
        a
    }

    fn load(dir: &Path) -> Option<Entry> {
        let info: Info = serde_json::from_slice(&std::fs::read(dir.join("info.json")).ok()?).ok()?;
        let image = ["image.jpg", "image.png"].iter().map(|n| dir.join(n)).find(|p| p.is_file());
        let key = dir.file_name()?.to_str()?;
        Some(Entry { dir: dir.to_path_buf(), key_mbid: is_mbid(key).then(|| key.to_string()), info, image })
    }

    /// Read the folder again.
    pub fn reload(&self) {
        let mut idx = Index::default();
        for e in std::fs::read_dir(&self.root).into_iter().flatten().flatten() {
            if let Some(entry) = Self::load(&e.path()) {
                idx.add(Arc::new(entry));
            }
        }
        *self.index.lock().unwrap() = idx;
    }

    /// What was stored for an artist (by the MBID in the tags, else the name).
    pub fn find(&self, name: &str, mbid: Option<&str>) -> Option<Arc<Entry>> {
        let idx = self.index.lock().unwrap();
        if let Some(e) = mbid.and_then(|m| idx.by_mbid.get(m)) {
            return Some(e.clone());
        }
        let list = idx.by_name.get(&normal(name))?;
        list.iter().find(|e| e.key_mbid.is_none()).or_else(|| list.iter().find(|_| mbid.is_none())).cloned()
    }

    /// The downloaded picture and its version.
    pub fn image(&self, name: &str, mbid: Option<&str>) -> Option<(PathBuf, i64)> {
        let e = self.find(name, mbid)?;
        if e.info.state != State::Image {
            return None;
        }
        Some((e.image.clone()?, e.info.fetched))
    }

    fn dir_for(&self, name: &str, mbid: Option<&str>) -> PathBuf {
        match mbid {
            Some(m) => self.root.join(m),
            None => self.root.join(dir_name(name)),
        }
    }

    /// Store what a lookup found (`data`: the picture) or that nothing was.
    pub fn store(&self, name: &str, mbid: Option<&str>, info: Info, data: Option<&[u8]>) -> anyhow::Result<()> {
        // The artist's folder, as found before (the name may differ in case).
        let dir = match self.find(name, mbid) {
            Some(e) if e.key_mbid.as_deref() == mbid => e.dir.clone(),
            _ => self.dir_for(name, mbid),
        };
        self.store_in(&dir, name, info, data)
    }

    fn store_in(&self, dir: &Path, name: &str, mut info: Info, data: Option<&[u8]>) -> anyhow::Result<()> {
        info.name = name.to_string();
        info.fetched = crate::tv_guide::now();
        if let Some(d) = data {
            anyhow::ensure!(d.len() as u64 <= MAX_IMAGE, "picture too large");
            let ext = image_kind(d).ok_or_else(|| anyhow::anyhow!("the picture is neither JPEG nor PNG"))?;
            crate::metadata::write(&dir.join(format!("image.{ext}")), d)?;
            let other = if ext == "jpg" { "image.png" } else { "image.jpg" };
            let _ = std::fs::remove_file(dir.join(other));
            info.state = State::Image;
        } else {
            for n in ["image.jpg", "image.png"] {
                let _ = std::fs::remove_file(dir.join(n));
            }
        }
        crate::metadata::write(&dir.join("info.json"), &serde_json::to_vec_pretty(&info)?)?;
        let entry = Self::load(dir).ok_or_else(|| anyhow::anyhow!("{}: not readable", dir.display()))?;
        self.index.lock().unwrap().replace(Arc::new(entry));
        Ok(())
    }

    /// The user removed the downloaded picture: it stays away (also from
    /// "fetch all missing") until looked up again.
    pub fn remove(&self, name: &str, mbid: Option<&str>) -> anyhow::Result<bool> {
        // Nothing was ever stored: nothing to remember.
        let Some(old) = self.find(name, mbid) else { return Ok(false) };
        let had = old.info.state == State::Image && old.image.is_some();
        let info = Info { state: State::Removed, mbid: old.info.mbid.clone(), ..Default::default() };
        // Where it was stored (perhaps by name, before the tags had an MBID).
        self.store_in(&old.dir.clone(), name, info, None)?;
        Ok(had)
    }

    // ---- previews to choose from ----

    fn preview_base(&self, file: &str) -> PathBuf {
        self.previews.join(&crate::auth::sha256_hex(file.as_bytes())[..20])
    }

    pub fn preview(&self, file: &str) -> Option<PathBuf> {
        let base = self.preview_base(file);
        ["jpg", "png"].iter().map(|e| base.with_extension(e)).find(|p| p.is_file())
    }

    fn put_preview(&self, file: &str, data: &[u8]) -> bool {
        let Some(ext) = image_kind(data) else { return false };
        crate::metadata::write(&self.preview_base(file).with_extension(ext), data).is_ok()
    }

    /// Forget previews older than a day.
    fn clean_previews(&self) {
        let old = SystemTime::now() - Duration::from_secs(86_400);
        for e in std::fs::read_dir(&self.previews).into_iter().flatten().flatten() {
            if e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t < old) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

impl Index {
    fn add(&mut self, e: Arc<Entry>) {
        if let Some(m) = &e.key_mbid {
            self.by_mbid.insert(m.clone(), e.clone());
        }
        self.by_name.entry(normal(&e.info.name)).or_default().push(e);
    }

    fn replace(&mut self, e: Arc<Entry>) {
        for list in self.by_name.values_mut() {
            list.retain(|o| o.dir != e.dir);
        }
        self.by_name.retain(|_, l| !l.is_empty());
        self.add(e);
    }
}

// ---- looking up ----

/// A MusicBrainz artist.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MbArtist {
    pub mbid: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disambiguation: Option<String>,
    pub score: i64,
}

/// A picture on Commons.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Picture {
    pub file: String,
    /// Where to download it (scaled).
    #[serde(skip)]
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
}

/// A picture to choose from.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Candidate {
    pub mbid: String,
    /// The MusicBrainz artist's name and disambiguation.
    pub artist: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disambiguation: Option<String>,
    pub wikidata: String,
    #[serde(flatten)]
    pub picture: Picture,
}

#[derive(Debug, thiserror::Error)]
pub enum ArtistError {
    #[error("{0}")]
    NotFound(String),
    #[error("several MusicBrainz artists are called {0}: choose one")]
    Ambiguous(String),
    #[error("{0}")]
    Net(NetError),
    #[error("{0}")]
    Store(String),
}

impl From<NetError> for ArtistError {
    fn from(e: NetError) -> Self {
        ArtistError::Net(e)
    }
}

/// What a lookup found: the picture and what to store with it.
pub struct Found {
    pub info: Info,
    pub data: Vec<u8>,
}

/// When MusicBrainz was last asked (by anyone in this process).
static MB_LAST: Mutex<Option<Instant>> = Mutex::new(None);

pub struct Finder<'a> {
    net: &'a Net,
    src: Sources,
}

fn s(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string).filter(|s| !s.is_empty())
}

impl<'a> Finder<'a> {
    pub fn new(net: &'a Net, src: Sources) -> Self {
        Finder { net, src }
    }

    /// JSON; a 404 is a failure here.
    fn json(&self, url: &str) -> Result<Value, NetError> {
        self.net.get_json(url).map_err(|e| match e {
            NetError::NotFound => NetError::Failed(format!("{}: HTTP 404", url.split('?').next().unwrap_or(url))),
            e => e,
        })
    }

    /// MusicBrainz, one request at a time with a pause in between.
    fn musicbrainz(&self, path_query: &str) -> Result<Value, NetError> {
        if !self.net.enabled() {
            return Err(NetError::Disabled);
        }
        let mut last = MB_LAST.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = *last {
            let since = t.elapsed();
            if since < self.src.mb_gap {
                std::thread::sleep(self.src.mb_gap - since);
            }
        }
        let r = self.json(&format!("{}/{path_query}", self.src.musicbrainz));
        *last = Some(Instant::now());
        r
    }

    fn api(&self, base: &str, params: &[(&str, &str)]) -> Result<Value, NetError> {
        let mut url = base.to_string() + "?";
        for (k, v) in params {
            url += &format!("{k}={}&", encode(v));
        }
        url += "format=json";
        self.json(&url)
    }

    /// MusicBrainz artists called `name` (or similar), best first.
    pub fn search(&self, name: &str) -> Result<Vec<MbArtist>, NetError> {
        let q = name.replace(['"', '\\'], " ");
        let q = q.trim();
        if q.is_empty() {
            return Ok(vec![]);
        }
        let v = self.musicbrainz(&format!("artist?query={}&limit=10&fmt=json", encode(&format!("artist:\"{q}\""))))?;
        Ok(mb_artists(&v))
    }

    /// The artist to look up: given, else the only one called exactly `name`.
    pub fn resolve(&self, name: &str) -> Result<MbArtist, ArtistError> {
        let hits = self.search(name)?;
        let exact: Vec<MbArtist> =
            hits.into_iter().filter(|a| a.score >= 90 && normal(&a.name) == normal(name)).collect();
        match exact.len() {
            0 => Err(ArtistError::NotFound(format!("MusicBrainz knows no artist called {name}"))),
            1 => Ok(exact.into_iter().next().unwrap()),
            _ => Err(ArtistError::Ambiguous(name.to_string())),
        }
    }

    /// The Wikidata item with this MusicBrainz artist ID, and its pictures.
    pub fn wikidata(&self, mbid: &str) -> Result<Option<(String, Vec<String>)>, NetError> {
        let q = format!("haswbstatement:{MB_ARTIST}={mbid}");
        let search = self
            .api(&self.src.wikidata, &[("action", "query"), ("list", "search"), ("srsearch", &q), ("srlimit", "1")])?;
        let Some(qid) = search_hits(&search).into_iter().next() else { return Ok(None) };
        let e = self.api(&self.src.wikidata, &[("action", "wbgetentities"), ("ids", &qid), ("props", "claims")])?;
        let files = images(&e["entities"][&qid]);
        Ok(Some((qid, files)))
    }

    /// Commons' description of files (author, licence, scaled to `width`).
    pub fn pictures(&self, files: &[String], width: u32) -> Result<Vec<Picture>, NetError> {
        if files.is_empty() {
            return Ok(vec![]);
        }
        let v = self.api(
            &self.src.commons,
            &[
                ("action", "query"),
                ("titles", &files.join("|")),
                ("prop", "imageinfo"),
                ("iiprop", "url|mime|extmetadata"),
                ("iiurlwidth", &width.to_string()),
                ("iiextmetadatafilter", "LicenseShortName|LicenseUrl|Artist|NonFree"),
            ],
        )?;
        Ok(pictures(&v, files))
    }

    fn download(&self, url: &str) -> Result<Vec<u8>, ArtistError> {
        let data = match self.net.get(url, MAX_IMAGE) {
            Err(NetError::NotFound) => return Err(ArtistError::NotFound("the picture is gone".into())),
            r => r?,
        };
        if image_kind(&data).is_none() {
            return Err(ArtistError::NotFound("the picture is neither JPEG nor PNG".into()));
        }
        Ok(data)
    }

    /// Look the artist's picture up: by `mbid` (picked or from the tags),
    /// else the only MusicBrainz artist of the name; `file`: a picture
    /// picked from [`Finder::candidates`].
    pub fn lookup(&self, name: &str, mbid: Option<&str>, file: Option<&str>) -> Result<Found, ArtistError> {
        if is_various(name, mbid) {
            return Err(ArtistError::NotFound("no pictures of compilations".into()));
        }
        let mbid = match mbid {
            Some(m) => m.to_string(),
            None => self.resolve(name)?.mbid,
        };
        let (wikidata, files) = match file {
            Some(f) => (None, vec![f.to_string()]),
            None => {
                let (qid, files) = self
                    .wikidata(&mbid)?
                    .ok_or_else(|| ArtistError::NotFound("the artist has no Wikidata item".into()))?;
                if files.is_empty() {
                    return Err(ArtistError::NotFound("Wikidata has no picture of the artist".into()));
                }
                (Some(qid), files.into_iter().take(3).collect())
            }
        };
        let p = self
            .pictures(&files, WIDTH)?
            .into_iter()
            .next()
            .ok_or_else(|| ArtistError::NotFound(format!("{} is not on Wikimedia Commons", files[0])))?;
        let data = self.download(&p.url)?;
        let info = Info {
            name: name.to_string(),
            state: State::Image,
            mbid: Some(mbid),
            wikidata,
            file: Some(p.file),
            page: p.page,
            license: p.license,
            license_url: p.license_url,
            author: p.author,
            ..Default::default()
        };
        Ok(Found { info, data })
    }

    /// Pictures to choose from: of the MusicBrainz artist `mbid`, else of
    /// those called like `name`; small copies are kept in `store`'s previews.
    pub fn candidates(
        &self,
        name: &str,
        mbid: Option<&str>,
        store: &ArtistImages,
    ) -> Result<Vec<Candidate>, ArtistError> {
        let artists = match mbid {
            Some(m) => vec![MbArtist { mbid: m.to_string(), name: name.to_string(), disambiguation: None, score: 100 }],
            None => self.search(name)?.into_iter().filter(|a| a.score >= 70).take(5).collect(),
        };
        let mut found: Vec<(&MbArtist, String, String)> = Vec::new();
        for a in &artists {
            if a.mbid == VARIOUS_ARTISTS {
                continue;
            }
            if let Some((qid, files)) = self.wikidata(&a.mbid)? {
                found.extend(files.into_iter().take(3).map(|f| (a, qid.clone(), f)));
            }
            if found.len() >= MAX_CANDIDATES {
                break;
            }
        }
        found.truncate(MAX_CANDIDATES);
        let files: Vec<String> = found.iter().map(|(_, _, f)| f.clone()).collect();
        let pics = self.pictures(&files, PREVIEW_WIDTH)?;
        store.clean_previews();
        let mut out = Vec::new();
        for (a, qid, f) in found {
            let Some(p) = pics.iter().find(|p| p.file == f) else { continue };
            match self.download(&p.url) {
                Ok(d) if store.put_preview(&p.file, &d) => {}
                Err(ArtistError::Net(NetError::Disabled)) => return Err(NetError::Disabled.into()),
                _ => continue,
            }
            out.push(Candidate {
                mbid: a.mbid.clone(),
                artist: a.name.clone(),
                disambiguation: a.disambiguation.clone(),
                wikidata: qid,
                picture: p.clone(),
            });
        }
        Ok(out)
    }
}

// ---- reading the answers ----

/// Artists of a MusicBrainz search (`/ws/2/artist?query=…&fmt=json`).
pub fn mb_artists(v: &Value) -> Vec<MbArtist> {
    v["artists"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let mbid = s(&a["id"]).filter(|m| is_mbid(m))?;
            Some(MbArtist {
                mbid,
                name: s(&a["name"])?,
                disambiguation: s(&a["disambiguation"]),
                score: a["score"].as_i64().or_else(|| a["score"].as_str()?.parse().ok()).unwrap_or(0),
            })
        })
        .collect()
}

/// The pictures (P18) of a Wikidata entity, preferred ones first, as
/// Commons file titles.
pub fn images(entity: &Value) -> Vec<String> {
    let claims = entity["claims"][IMAGE].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let mut ranked: Vec<(u8, String)> = claims
        .iter()
        .filter_map(|c| {
            let rank = match c["rank"].as_str() {
                Some("preferred") => 0,
                Some("deprecated") => return None,
                _ => 1,
            };
            let f = s(&c["mainsnak"]["datavalue"]["value"])?;
            Some((rank, format!("File:{f}")))
        })
        .collect();
    ranked.sort_by_key(|(r, _)| *r);
    ranked.into_iter().map(|(_, f)| f).collect()
}

/// Commons' answer to `prop=imageinfo`, in the order of `asked`.
pub fn pictures(v: &Value, asked: &[String]) -> Vec<Picture> {
    let q = &v["query"];
    let normalized: HashMap<String, String> =
        q["normalized"].as_array().into_iter().flatten().filter_map(|n| Some((s(&n["from"])?, s(&n["to"])?))).collect();
    let pages: Vec<&Value> = q["pages"].as_object().map(|o| o.values().collect()).unwrap_or_default();
    asked
        .iter()
        .filter_map(|f| {
            let title = normalized.get(f).unwrap_or(f);
            let page = pages.iter().find(|p| p["title"].as_str() == Some(title))?;
            let ii = &page["imageinfo"][0];
            let url = s(&ii["thumburl"]).or_else(|| s(&ii["url"]))?;
            let meta = &ii["extmetadata"];
            if meta["NonFree"]["value"].as_str().is_some_and(|v| v == "true" || v == "1") {
                return None;
            }
            let text = |k: &str| {
                s(&meta[k]["value"]).map(|h| plain_text(&h)).filter(|t| !t.is_empty()).map(|mut t| {
                    if t.len() > 300 {
                        let mut n = 300;
                        while !t.is_char_boundary(n) {
                            n -= 1;
                        }
                        t.truncate(n);
                        t.push('…');
                    }
                    t
                })
            };
            Some(Picture {
                file: f.clone(),
                url,
                page: s(&ii["descriptionurl"]),
                license: text("LicenseShortName"),
                license_url: s(&meta["LicenseUrl"]["value"]),
                author: text("Artist").map(|a| a.replace('\n', " ")),
            })
        })
        .collect()
}

// ---- "fetch all missing": one job at a time, in the background ----

#[derive(Debug, Clone, Default, Serialize)]
pub struct JobFailure {
    pub name: String,
    pub error: String,
}

/// Progress (`GET /library/artists/images_missing`, `artist_images` events).
#[derive(Debug, Clone, Default, Serialize)]
pub struct JobState {
    pub running: bool,
    /// Artists handled so far, of `total`.
    pub done: usize,
    pub total: usize,
    /// Pictures stored.
    pub found: usize,
    /// Nothing found, or several artists of the name.
    pub not_found: usize,
    /// Downloads that failed (tried again next time).
    pub failed: usize,
    pub finished: bool,
    pub cancelled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The first failures (at most 50).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<JobFailure>,
}

#[derive(Default)]
pub struct Job {
    state: Mutex<JobState>,
    cancel: AtomicBool,
}

impl Job {
    pub fn state(&self) -> JobState {
        self.state.lock().unwrap().clone()
    }

    /// Mark the job as running; false if one already is.
    pub fn begin(&self) -> bool {
        let mut s = self.state.lock().unwrap();
        if s.running {
            return false;
        }
        *s = JobState { running: true, ..Default::default() };
        self.cancel.store(false, Ordering::SeqCst);
        true
    }

    pub fn update(&self, f: impl FnOnce(&mut JobState)) -> JobState {
        let mut s = self.state.lock().unwrap();
        f(&mut s);
        s.clone()
    }

    pub fn cancel(&self) {
        if self.state.lock().unwrap().running {
            self.cancel.store(true, Ordering::SeqCst);
        }
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
}

/// Look one artist up and store the outcome; blocking. Nothing found (or
/// an ambiguous name) is stored too, so that "fetch all missing" skips the
/// artist next time.
pub fn fetch(
    net: &Net,
    src: Sources,
    store: &ArtistImages,
    name: &str,
    lib_mbid: Option<&str>,
    pick: Option<&str>,
    file: Option<&str>,
) -> Result<Info, ArtistError> {
    let f = Finder::new(net, src);
    match f.lookup(name, pick.or(lib_mbid), file) {
        Ok(found) => {
            store
                .store(name, lib_mbid, found.info, Some(&found.data))
                .map_err(|e| ArtistError::Store(e.to_string()))?;
        }
        Err(e @ (ArtistError::NotFound(_) | ArtistError::Ambiguous(_))) => {
            let info = Info { state: State::None, reason: Some(e.to_string()), ..Default::default() };
            store.store(name, lib_mbid, info, None).map_err(|e| ArtistError::Store(e.to_string()))?;
            return Err(e);
        }
        Err(e) => return Err(e),
    }
    store
        .find(name, lib_mbid)
        .map(|e| e.info.clone())
        .ok_or_else(|| ArtistError::Store("stored picture not found".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A MusicBrainz search answer (format: https://musicbrainz.org/doc/MusicBrainz_API/Search,
    /// recorded from `/ws/2/artist?query=artist:"Nirvana"&fmt=json`, shortened).
    fn mb_search() -> Value {
        json!({
            "created": "2026-12-01T10:00:00.000Z", "count": 3, "offset": 0,
            "artists": [
                {"id": "5b11f4ce-a62d-471e-81fc-a69a8278c7da", "type": "Group", "score": 100, "name": "Nirvana",
                 "sort-name": "Nirvana", "country": "US", "disambiguation": "1980s–1990s US grunge band",
                 "life-span": {"begin": "1987", "end": "1994-04-05", "ended": true}},
                {"id": "9282c8b4-ca0b-4c6b-b7e3-4f7762dfc4d6", "type": "Group", "score": 100, "name": "Nirvana",
                 "sort-name": "Nirvana", "country": "GB", "disambiguation": "60s band from the UK"},
                {"id": "f1c8da15-b408-4149-b863-f1cbe9971f19", "type": "Person", "score": 72, "name": "Nirvana Savoury",
                 "sort-name": "Savoury, Nirvana"}
            ]
        })
    }

    /// `wbgetentities&props=claims` (https://www.wikidata.org/w/api.php?action=help&modules=wbgetentities),
    /// one deprecated and one preferred picture.
    fn entity() -> Value {
        let claim = |file: &str, rank: &str| {
            json!({"mainsnak": {"snaktype": "value", "property": "P18",
                    "datavalue": {"value": file, "type": "string"}, "datatype": "commonsMedia"},
                   "type": "statement", "rank": rank})
        };
        json!({"entities": {"Q11649": {"type": "item", "id": "Q11649", "claims": {
            "P18": [claim("Nirvana old.jpg", "deprecated"), claim("Nirvana around 1992.jpg", "normal"),
                    claim("Nirvana best.png", "preferred")],
            "P434": [{"mainsnak": {"datavalue": {"value": "5b11f4ce-a62d-471e-81fc-a69a8278c7da", "type": "string"}}, "rank": "normal"}]
        }}}, "success": 1})
    }

    /// Commons `prop=imageinfo&iiprop=url|mime|extmetadata&iiurlwidth=…`
    /// (https://www.mediawiki.org/wiki/API:Imageinfo), with a title the
    /// API normalised and a missing file.
    fn imageinfo(base: &str) -> Value {
        json!({"batchcomplete": "", "query": {
        "normalized": [{"from": "File:Nirvana_around_1992.jpg", "to": "File:Nirvana around 1992.jpg"}],
        "pages": {
            "-1": {"ns": 6, "title": "File:Gone.jpg", "missing": "", "known": ""},
            "8213": {"pageid": 8213, "ns": 6, "title": "File:Nirvana around 1992.jpg", "imagerepository": "local",
                "imageinfo": [{
                    "thumburl": format!("{base}/thumb/960px-Nirvana_around_1992.jpg"), "thumbwidth": 960, "thumbheight": 640,
                    "url": format!("{base}/Nirvana_around_1992.jpg"),
                    "descriptionurl": "https://commons.wikimedia.org/wiki/File:Nirvana_around_1992.jpg",
                    "mime": "image/jpeg",
                    "extmetadata": {
                        "LicenseShortName": {"value": "CC BY 2.0", "source": "commons-desc-page", "hidden": ""},
                        "LicenseUrl": {"value": "https://creativecommons.org/licenses/by/2.0", "source": "commons-desc-page", "hidden": ""},
                        "Artist": {"value": "<a href=\"https://www.flickr.com/people/x\" class=\"extiw\">P.B. Rage</a> from USA", "source": "commons-desc-page"}
                    }
                }]}
        }}})
    }

    #[test]
    fn reading_answers() {
        let a = mb_artists(&mb_search());
        assert_eq!(a.len(), 3);
        assert_eq!((a[0].name.as_str(), a[0].score), ("Nirvana", 100));
        assert_eq!(a[1].disambiguation.as_deref(), Some("60s band from the UK"));
        assert_eq!(images(&entity()["entities"]["Q11649"]), ["File:Nirvana best.png", "File:Nirvana around 1992.jpg"]);
        let p = pictures(
            &imageinfo("https://upload"),
            &["File:Nirvana_around_1992.jpg".to_string(), "File:Gone.jpg".to_string()],
        );
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].file, "File:Nirvana_around_1992.jpg");
        assert_eq!(p[0].url, "https://upload/thumb/960px-Nirvana_around_1992.jpg");
        assert_eq!(p[0].license.as_deref(), Some("CC BY 2.0"));
        assert_eq!(p[0].author.as_deref(), Some("P.B. Rage from USA"));
        assert!(p[0].page.as_deref().unwrap().starts_with("https://commons.wikimedia.org/wiki/File:"));
    }

    #[test]
    fn names_and_ids() {
        assert!(is_mbid("5b11f4ce-a62d-471e-81fc-a69a8278c7da"));
        assert!(!is_mbid("5b11f4ce-a62d-471e-81fc-a69a8278c7d"));
        assert_eq!(
            single_mbid(Some("5B11F4CE-A62D-471E-81FC-A69A8278C7DA")).as_deref(),
            Some("5b11f4ce-a62d-471e-81fc-a69a8278c7da")
        );
        assert_eq!(
            single_mbid(Some("5b11f4ce-a62d-471e-81fc-a69a8278c7da; 9282c8b4-ca0b-4c6b-b7e3-4f7762dfc4d6")),
            None
        );
        assert_eq!(file_title("Nirvana 1992.jpg").as_deref(), Some("File:Nirvana 1992.jpg"));
        assert_eq!(file_title("File:A.jpg").as_deref(), Some("File:A.jpg"));
        assert_eq!(file_title("File:A.jpg|File:B.jpg"), None);
        assert_eq!(file_title("  "), None);
        assert_eq!(dir_name("AC/DC"), "AC_DC");
        assert_eq!(dir_name("..Hidden?"), "Hidden_");
        assert_eq!(dir_name("5b11f4ce-a62d-471e-81fc-a69a8278c7da"), "_5b11f4ce-a62d-471e-81fc-a69a8278c7da");
        assert!(is_various("Various  Artists", None));
        assert!(is_various("x", Some(VARIOUS_ARTISTS)));
        assert!(!is_various("Nirvana", None));
    }

    #[test]
    fn storing() {
        let d = tempfile::tempdir().unwrap();
        let st = ArtistImages::open(&d.path().join("meta"), &d.path().join("cache"));
        let mbid = "5b11f4ce-a62d-471e-81fc-a69a8278c7da";
        let jpeg = [0xff, 0xd8, 0xff, 0xe0, 1, 2];
        let info = Info { license: Some("CC BY 2.0".into()), ..Default::default() };
        st.store("Nirvana", Some(mbid), info, Some(&jpeg)).unwrap();
        assert!(d.path().join(format!("meta/artists/{mbid}/image.jpg")).is_file());
        assert!(st.image("Nirvana", Some(mbid)).is_some());
        assert!(st.image("NIRVANA", None).is_some(), "by name too, without an MBID");
        assert!(st.image("Nirvana", Some("9282c8b4-ca0b-4c6b-b7e3-4f7762dfc4d6")).is_none(), "another Nirvana");
        // By name: AC/DC.
        st.store("AC/DC", None, Info::default(), Some(b"\x89PNG\r\n\x1a\nxx")).unwrap();
        assert!(d.path().join("meta/artists/AC_DC/image.png").is_file());
        assert!(st.store("AC/DC", None, Info::default(), Some(b"GIF89a")).is_err());
        // Found again after a restart.
        let st = ArtistImages::open(&d.path().join("meta"), &d.path().join("cache"));
        assert_eq!(st.find("ac/dc", None).unwrap().info.name, "AC/DC");
        assert_eq!(st.find("Nirvana", Some(mbid)).unwrap().info.license.as_deref(), Some("CC BY 2.0"));
        // Removed: no picture, and it says so.
        assert!(st.remove("AC/DC", None).unwrap());
        assert!(st.image("AC/DC", None).is_none());
        assert_eq!(st.find("AC/DC", None).unwrap().info.state, State::Removed);
        assert!(!d.path().join("meta/artists/AC_DC/image.png").exists());
        assert!(!st.remove("Nobody", None).unwrap());
        assert!(st.find("Nobody", None).is_none(), "nothing remembered");
        // The same folder, whatever the case of the name.
        st.store("ac/dc", None, Info::default(), Some(&jpeg)).unwrap();
        assert_eq!(std::fs::read_dir(d.path().join("meta/artists")).unwrap().count(), 2);
        assert_eq!(st.find("AC/DC", None).unwrap().info.state, State::Image);
    }

    /// A local HTTP server standing in for MusicBrainz, Wikidata, Commons
    /// and the image host: answers by path and query (`BASE` in an answer
    /// becomes the server's address).
    fn serve(routes: Vec<(&'static str, String, Vec<u8>)>) -> (String, Arc<Mutex<Vec<String>>>) {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let me = base.clone();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(mut s) = s else { continue };
                let mut buf = vec![0u8; 8192];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let target = req.split_whitespace().nth(1).unwrap_or("").to_string();
                log.lock().unwrap().push(target.clone());
                let hit = routes.iter().find(|(p, q, _)| {
                    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
                    path == *p && query.contains(q.as_str())
                });
                let (status, body) = match hit {
                    Some((_, _, b)) => match std::str::from_utf8(b) {
                        Ok(t) => ("200 OK", t.replace("BASE", &me).into_bytes()),
                        Err(_) => ("200 OK", b.clone()),
                    },
                    None => ("404 Not Found", vec![]),
                };
                let _ = write!(s, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(&body);
            }
        });
        (base, seen)
    }

    fn sources(base: &str) -> Sources {
        Sources {
            musicbrainz: format!("{base}/ws/2"),
            wikidata: format!("{base}/wikidata/api.php"),
            commons: format!("{base}/commons/api.php"),
            mb_gap: Duration::ZERO,
        }
    }

    #[test]
    fn lookup_from_local_server() {
        let jpeg = vec![0xff, 0xd8, 0xff, 0xe0, 9, 9, 9];
        let png = b"\x89PNG\r\n\x1a\npreview".to_vec();
        let nirvana = "5b11f4ce-a62d-471e-81fc-a69a8278c7da";
        let queen =
            json!({"artists": [{"id": "0383dadf-2a4e-4d10-a46a-e9e041da8eb3", "score": "100", "name": "Queen"}]});
        let (base, seen) = serve(vec![
            ("/ws/2/artist", "Nirvana".into(), mb_search().to_string().into_bytes()),
            ("/ws/2/artist", "Queen".into(), queen.to_string().into_bytes()),
            (
                "/wikidata/api.php",
                format!("srsearch=haswbstatement%3AP434%3D{nirvana}"),
                br#"{"batchcomplete": "", "query": {"searchinfo": {"totalhits": 1}, "search": [{"ns": 0, "title": "Q11649", "pageid": 12931}]}}"#.to_vec(),
            ),
            ("/wikidata/api.php", "srsearch=haswbstatement".into(), br#"{"query": {"search": []}}"#.to_vec()),
            ("/wikidata/api.php", "action=wbgetentities&ids=Q11649&props=claims".into(), entity().to_string().into_bytes()),
            ("/commons/api.php", "iiurlwidth=960".into(), imageinfo("BASE").to_string().into_bytes()),
            (
                "/commons/api.php",
                "iiurlwidth=330".into(),
                imageinfo("BASE").to_string().replace("960px", "330px").into_bytes(),
            ),
            ("/thumb/960px-Nirvana_around_1992.jpg", String::new(), jpeg.clone()),
            ("/thumb/330px-Nirvana_around_1992.jpg", String::new(), png.clone()),
        ]);
        let net = Net::new(&crate::config::DownloadsConfig::default());
        let f = Finder::new(&net, sources(&base));

        // Two bands are called Nirvana: the user has to choose.
        assert!(matches!(f.lookup("Nirvana", None, None), Err(ArtistError::Ambiguous(_))));
        // By the MBID in the tags: the preferred picture is not on Commons, the next one is.
        let found = f.lookup("Nirvana", Some(nirvana), None).unwrap();
        assert_eq!(found.data, jpeg);
        assert_eq!(found.info.wikidata.as_deref(), Some("Q11649"));
        assert_eq!(found.info.file.as_deref(), Some("File:Nirvana around 1992.jpg"));
        assert_eq!(found.info.license.as_deref(), Some("CC BY 2.0"));
        {
            let log = seen.lock().unwrap();
            let commons = log.iter().find(|t| t.starts_with("/commons/")).unwrap();
            assert!(
                commons.contains("titles=File%3ANirvana%20best.png%7CFile%3ANirvana%20around%201992.jpg"),
                "{commons}"
            );
            assert!(
                log.iter().any(|t| t.starts_with("/ws/2/artist?query=artist%3A%22Nirvana%22&limit=10&fmt=json")),
                "{log:?}"
            );
        }
        // The only Queen: no Wikidata item.
        assert!(matches!(f.lookup("Queen", None, None), Err(ArtistError::NotFound(_))));
        assert!(matches!(f.lookup("Various Artists", None, None), Err(ArtistError::NotFound(_))));

        // Pictures to choose from: one band has a Wikidata item with two pictures, one on Commons.
        let d = tempfile::tempdir().unwrap();
        let store = ArtistImages::open(&d.path().join("meta"), &d.path().join("cache"));
        let c = f.candidates("Nirvana", None, &store).unwrap();
        assert_eq!(c.len(), 1, "{c:?}");
        assert_eq!((c[0].mbid.as_str(), c[0].wikidata.as_str()), (nirvana, "Q11649"));
        assert_eq!(c[0].disambiguation.as_deref(), Some("1980s–1990s US grunge band"));
        assert_eq!(std::fs::read(store.preview(&c[0].picture.file).unwrap()).unwrap(), png);
        let v = serde_json::to_value(&c[0]).unwrap();
        assert_eq!((v["file"].as_str(), v.get("url")), (Some("File:Nirvana around 1992.jpg"), None));

        // Picked, and stored; a failed lookup is stored as such.
        let info =
            fetch(&net, sources(&base), &store, "Nirvana", None, Some(nirvana), Some("File:Nirvana around 1992.jpg"))
                .unwrap();
        assert_eq!((info.state, info.mbid.as_deref()), (State::Image, Some(nirvana)));
        assert!(store.image("Nirvana", None).is_some());
        assert!(fetch(&net, sources(&base), &store, "Queen", None, None, None).is_err());
        assert_eq!(store.find("Queen", None).unwrap().info.state, State::None);

        // Switched off: nothing is asked.
        let off = Net::new(&crate::config::DownloadsConfig { enabled: false, ..Default::default() });
        let n = seen.lock().unwrap().len();
        assert!(matches!(
            Finder::new(&off, sources(&base)).lookup("Nirvana", Some(nirvana), None),
            Err(ArtistError::Net(NetError::Disabled))
        ));
        assert!(matches!(Finder::new(&off, sources(&base)).search("Nirvana"), Err(NetError::Disabled)));
        assert_eq!(seen.lock().unwrap().len(), n);
    }

    #[test]
    fn musicbrainz_is_asked_once_a_second_at_most() {
        let (base, seen) = serve(vec![("/ws/2/artist", "query".into(), br#"{"artists": []}"#.to_vec())]);
        let net = Net::new(&crate::config::DownloadsConfig::default());
        let src = Sources { mb_gap: Duration::from_millis(300), ..sources(&base) };
        let f = Finder::new(&net, src);
        let t = Instant::now();
        for _ in 0..3 {
            assert!(f.search("x").unwrap().is_empty());
        }
        assert!(t.elapsed() >= Duration::from_millis(600), "{:?}", t.elapsed());
        assert_eq!(seen.lock().unwrap().len(), 3);
    }
}
