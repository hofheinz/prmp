//! Internet radio: stations from the radio-browser.info community
//! directory (searched by the player when an app asks, and only with
//! `[downloads] enabled`) or added by their stream address, and the
//! favourites (in the user's order), station logos and recently played
//! stations that all apps share (`state_dir/radio.db`). Playback is in
//! `player_radio.rs`: mpv receives and decodes the stream, the music
//! engine plays it.

use crate::net::{Net, NetError, encode};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;
use std::sync::Mutex;

/// Longest stream or web address accepted.
pub const MAX_URL: usize = 2048;
/// Favourites kept at most.
pub const MAX_FAVORITES: usize = 500;
/// Stations kept in the recently played list.
pub const RECENT_LEN: usize = 20;
/// Results of a search at most.
pub const MAX_RESULTS: u32 = 200;
/// Largest logo downloaded; larger PNG/JPEG pictures are made smaller.
const MAX_LOGO_DOWNLOAD: u64 = 2_000_000;
const MAX_LOGO_STORED: usize = 256 * 1024;
const LOGO_SIZE: u32 = 256;

/// The directory's servers when they cannot be looked up.
const FALLBACK_SERVERS: &[&str] =
    &["de1.api.radio-browser.info", "de2.api.radio-browser.info", "fi1.api.radio-browser.info"];
/// The name whose addresses are all the directory's servers.
const ALL_SERVERS: &str = "all.api.radio-browser.info";

fn is_false(b: &bool) -> bool {
    !*b
}

/// A directory id (a UUID): hex digits and dashes.
pub fn valid_uuid(uuid: &str) -> bool {
    (32..=36).contains(&uuid.len()) && uuid.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// An http(s) address.
pub fn valid_url(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https")
        && !host.is_empty()
        && !host.starts_with('-')
        && url.len() <= MAX_URL
        && !url.chars().any(|c| c.is_control() || c.is_whitespace())
}

fn clip(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(max).collect::<String>().trim().to_string()
}

fn clip_opt(s: Option<&str>, max: usize) -> Option<String> {
    s.map(|s| clip(s, max)).filter(|s| !s.is_empty())
}

/// A radio station as lists show it (search results, favourites, recent).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Station {
    #[serde(default)]
    pub name: String,
    /// The stream address (for directory stations the resolved one).
    pub url: String,
    /// The directory's id of the station (`stationuuid`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uuid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    /// The station's logo on the web (the player fetches it for favourites).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favicon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    /// ISO 3166-1 alpha-2, upper case.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub countrycode: Option<String>,
    /// Languages, comma-separated as the directory has them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// As the directory says (e.g. "MP3", "AAC+").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
    /// kbit/s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitrate: Option<u32>,
    /// An HLS stream.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hls: bool,
    /// The favourite's id (filled in by the player; ignored when sent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fav_id: Option<i64>,
    /// The player has the logo (`GET /radio/stations/{fav_id}/logo`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub has_logo: bool,
    /// When it was played last (recent list; unix seconds).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub played: Option<i64>,
}

impl Station {
    /// Checked and trimmed: an http(s) stream address, texts of sane
    /// length, web addresses only if http(s). The player's own fields are
    /// cleared. The name defaults to the address.
    pub fn clean(mut self) -> Option<Station> {
        self.url = self.url.trim().to_string();
        if !valid_url(&self.url) {
            return None;
        }
        self.name = clip(&self.name, 200);
        if self.name.is_empty() {
            self.name = self.url.clone();
        }
        self.uuid = clip_opt(self.uuid.as_deref(), 64)
            .filter(|u| u.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
            .map(|u| u.to_ascii_lowercase());
        let web = |u: Option<String>| u.map(|u| u.trim().to_string()).filter(|u| valid_url(u));
        self.homepage = web(self.homepage);
        self.favicon = web(self.favicon);
        self.country = clip_opt(self.country.as_deref(), 100);
        self.countrycode = clip_opt(self.countrycode.as_deref(), 2)
            .filter(|c| c.len() == 2 && c.chars().all(|c| c.is_ascii_alphabetic()))
            .map(|c| c.to_ascii_uppercase());
        self.language = clip_opt(self.language.as_deref(), 100);
        self.tags = self.tags.iter().map(|t| clip(t, 40)).filter(|t| !t.is_empty()).take(12).collect();
        self.codec = clip_opt(self.codec.as_deref(), 20);
        self.bitrate = self.bitrate.filter(|&b| b > 0 && b < 100_000);
        self.fav_id = None;
        self.has_logo = false;
        self.played = None;
        Some(self)
    }
}

// ---- the directory (radio-browser.info) ----

/// What to search for; empty fields do not filter.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Search {
    /// Part of the station's name.
    pub q: String,
    /// ISO 3166-1 country code.
    pub country: String,
    pub language: String,
    /// A genre (exact tag).
    pub tag: String,
    pub limit: Option<u32>,
    /// One station by its directory id instead.
    pub uuid: String,
}

impl Search {
    /// The query string for `/json/stations/search`: the most listened to
    /// first, broken stations left out.
    pub fn query(&self) -> String {
        let mut q = vec![
            "hidebroken=true".to_string(),
            "order=clickcount".into(),
            "reverse=true".into(),
            format!("limit={}", self.limit.unwrap_or(50).clamp(1, MAX_RESULTS)),
        ];
        for (k, v) in
            [("name", &self.q), ("countrycode", &self.country), ("language", &self.language), ("tag", &self.tag)]
        {
            let v = clip(v, 100);
            if !v.is_empty() {
                q.push(format!("{k}={}", encode(&v)));
            }
        }
        if !self.tag.trim().is_empty() {
            q.push("tagExact=true".into());
        }
        q.join("&")
    }
}

fn text(v: &Value, k: &str) -> Option<String> {
    v[k].as_str().map(str::to_string)
}

/// A station as the directory describes it.
pub fn parse_station(v: &Value) -> Option<Station> {
    let url = text(v, "url_resolved").filter(|u| valid_url(u.trim())).or_else(|| text(v, "url"))?;
    let tags = v["tags"].as_str().unwrap_or("").split(',').map(str::to_string).collect();
    let bitrate = v["bitrate"].as_u64().map(|b| b as u32);
    Station {
        name: text(v, "name").unwrap_or_default(),
        url,
        uuid: text(v, "stationuuid"),
        homepage: text(v, "homepage"),
        favicon: text(v, "favicon"),
        country: text(v, "country"),
        countrycode: text(v, "countrycode"),
        language: text(v, "language"),
        tags,
        codec: text(v, "codec"),
        bitrate,
        hls: v["hls"].as_i64() == Some(1) || v["hls"].as_bool() == Some(true),
        ..Default::default()
    }
    .clean()
}

/// The stations of a directory answer (a JSON array), one per stream
/// address.
pub fn parse_stations(v: &Value) -> Vec<Station> {
    let mut out: Vec<Station> = Vec::new();
    for s in v.as_array().map(Vec::as_slice).unwrap_or_default().iter().filter_map(parse_station) {
        if !out.iter().any(|o| o.url == s.url) {
            out.push(s);
        }
    }
    out
}

/// The directory's servers by name: those `all.api.radio-browser.info`
/// points to (as their docs ask), each named by its reverse lookup.
fn discover() -> Vec<String> {
    use std::net::ToSocketAddrs;
    let mut names: Vec<String> = Vec::new();
    if let Ok(addrs) = (ALL_SERVERS, 443).to_socket_addrs() {
        for a in addrs {
            if let Some(n) = reverse_name(a) {
                let n = n.trim_end_matches('.').to_ascii_lowercase();
                if n.ends_with(".api.radio-browser.info") && !names.contains(&n) {
                    names.push(n);
                }
            }
        }
    }
    names
}

/// The host name of an address (reverse DNS), if it has one.
fn reverse_name(addr: std::net::SocketAddr) -> Option<String> {
    let (storage, len) = match addr {
        std::net::SocketAddr::V4(a) => {
            // SAFETY: sockaddr_in is plain data; all fields are set below.
            let mut sa: libc::sockaddr_in = unsafe { std::mem::zeroed() };
            sa.sin_family = libc::AF_INET as libc::sa_family_t;
            sa.sin_port = a.port().to_be();
            sa.sin_addr = libc::in_addr { s_addr: u32::from_ne_bytes(a.ip().octets()) };
            let mut st: libc::sockaddr_storage = unsafe { std::mem::zeroed() };
            // SAFETY: sockaddr_storage is large enough for sockaddr_in.
            unsafe { std::ptr::write(&mut st as *mut _ as *mut libc::sockaddr_in, sa) };
            (st, std::mem::size_of::<libc::sockaddr_in>())
        }
        std::net::SocketAddr::V6(a) => {
            // SAFETY: as above.
            let mut sa: libc::sockaddr_in6 = unsafe { std::mem::zeroed() };
            sa.sin6_family = libc::AF_INET6 as libc::sa_family_t;
            sa.sin6_port = a.port().to_be();
            sa.sin6_addr = libc::in6_addr { s6_addr: a.ip().octets() };
            let mut st: libc::sockaddr_storage = unsafe { std::mem::zeroed() };
            // SAFETY: sockaddr_storage is large enough for sockaddr_in6.
            unsafe { std::ptr::write(&mut st as *mut _ as *mut libc::sockaddr_in6, sa) };
            (st, std::mem::size_of::<libc::sockaddr_in6>())
        }
    };
    let mut host = [0 as libc::c_char; 256];
    // SAFETY: the address and buffer are valid for the lengths given.
    let r = unsafe {
        libc::getnameinfo(
            &storage as *const _ as *const libc::sockaddr,
            len as libc::socklen_t,
            host.as_mut_ptr(),
            host.len() as libc::socklen_t,
            std::ptr::null_mut(),
            0,
            libc::NI_NAMEREQD,
        )
    };
    if r != 0 {
        return None;
    }
    // SAFETY: getnameinfo wrote a NUL-terminated string.
    let s = unsafe { std::ffi::CStr::from_ptr(host.as_ptr()) };
    s.to_str().ok().map(str::to_string)
}

/// The radio-browser.info directory, asked through the player's
/// [`Net`] (so only with `[downloads] enabled`).
pub struct Directory {
    net: Net,
    /// "auto" or a server's host name.
    server: String,
    /// The servers to try, the one that answered last first.
    servers: Mutex<Vec<String>>,
}

impl Directory {
    pub fn new(net: Net, server: &str) -> Self {
        Directory { net, server: server.trim().to_string(), servers: Mutex::new(Vec::new()) }
    }

    fn servers(&self) -> Vec<String> {
        if self.server != "auto" {
            return vec![self.server.clone()];
        }
        let mut s = self.servers.lock().unwrap();
        if s.is_empty() {
            let mut found = discover();
            // Spread the load, as the directory asks.
            for i in (1..found.len()).rev() {
                let r = u64::from_le_bytes(crate::auth::random_bytes::<8>());
                found.swap(i, (r % (i as u64 + 1)) as usize);
            }
            for f in FALLBACK_SERVERS {
                if !found.iter().any(|x| x == f) {
                    found.push(f.to_string());
                }
            }
            *s = found;
        }
        s.clone()
    }

    /// `path` (with its query) from the first server that answers.
    fn get(&self, path: &str) -> Result<Value, NetError> {
        if !self.net.enabled() {
            return Err(NetError::Disabled);
        }
        let mut last = NetError::Failed("no directory server".into());
        for server in self.servers() {
            match self.net.get_json(&format!("https://{server}{path}")) {
                Ok(v) => {
                    // This one first from now on.
                    let mut s = self.servers.lock().unwrap();
                    if let Some(i) = s.iter().position(|x| *x == server) {
                        let x = s.remove(i);
                        s.insert(0, x);
                    }
                    return Ok(v);
                }
                Err(e @ NetError::NotFound) => return Err(e),
                Err(e) => {
                    tracing::info!("radio directory {server}: {e}");
                    last = e;
                }
            }
        }
        Err(last)
    }

    /// Search the directory (blocking).
    pub fn search(&self, s: &Search) -> Result<Vec<Station>, NetError> {
        if !s.uuid.is_empty() {
            return Ok(self.by_uuid(&s.uuid)?.into_iter().collect());
        }
        Ok(parse_stations(&self.get(&format!("/json/stations/search?{}", s.query()))?))
    }

    /// One station by its directory id (blocking).
    pub fn by_uuid(&self, uuid: &str) -> Result<Option<Station>, NetError> {
        if !valid_uuid(uuid) {
            return Ok(None);
        }
        Ok(parse_stations(&self.get(&format!("/json/stations/byuuid/{uuid}"))?).into_iter().next())
    }

    /// Tell the directory a station was played (its popularity counts;
    /// the directory asks apps to do this). Blocking; errors are only logged.
    pub fn count_click(&self, uuid: &str) {
        if !valid_uuid(uuid) {
            return;
        }
        if let Err(e) = self.get(&format!("/json/url/{uuid}")) {
            tracing::debug!("radio directory: counting a click: {e}");
        }
    }

    /// A station's logo, ready to store (blocking): a picture of a kind
    /// the apps show, made smaller if it is large.
    pub fn fetch_logo(&self, url: &str) -> Result<Vec<u8>, NetError> {
        let data = self.net.get(url, MAX_LOGO_DOWNLOAD)?;
        logo_data(data)
            .ok_or_else(|| NetError::Failed(format!("{}: not a picture", url.split('?').next().unwrap_or(url))))
    }
}

/// The picture kind by its first bytes: PNG, JPEG, GIF, WebP, ICO, BMP.
pub fn image_mime(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if data.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if data.len() > 12 && data.starts_with(b"RIFF") && &data[8..12] == b"WEBP" {
        Some("image/webp")
    } else if data.starts_with(&[0, 0, 1, 0]) && data.len() > 6 {
        Some("image/x-icon")
    } else if data.starts_with(b"BM") && data.len() > 26 {
        Some("image/bmp")
    } else {
        None
    }
}

/// A downloaded logo as kept: a picture (not a web page or SVG), at most
/// [`MAX_LOGO_STORED`] (larger PNG and JPEG pictures are made smaller).
pub fn logo_data(data: Vec<u8>) -> Option<Vec<u8>> {
    let mime = image_mime(&data)?;
    if data.len() <= MAX_LOGO_STORED {
        return Some(data);
    }
    if mime == "image/png" || mime == "image/jpeg" {
        return prmp_library::thumbnail(&data, LOGO_SIZE).ok().filter(|d| d.len() <= MAX_LOGO_STORED);
    }
    None
}

// ---- the store ----

/// Schema steps; `PRAGMA user_version` counts those applied.
const MIGRATIONS: &[&str] = &[
    // v1
    r#"
    CREATE TABLE favorites(
        id INTEGER PRIMARY KEY,
        position INTEGER NOT NULL,
        url TEXT NOT NULL UNIQUE,
        station TEXT NOT NULL,
        added INTEGER NOT NULL
    );
    CREATE TABLE logos(
        favorite INTEGER PRIMARY KEY REFERENCES favorites(id) ON DELETE CASCADE,
        data BLOB NOT NULL,
        fetched INTEGER NOT NULL
    );
    CREATE TABLE recent(
        url TEXT PRIMARY KEY,
        station TEXT NOT NULL,
        played INTEGER NOT NULL
    );
    "#,
];

#[derive(Debug, thiserror::Error)]
pub enum EditError {
    #[error("not found")]
    NotFound,
    #[error("{0}")]
    Bad(String),
    #[error(transparent)]
    Db(#[from] rusqlite::Error),
}

fn to_json(s: &Station) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

fn from_json(s: &str) -> Option<Station> {
    serde_json::from_str::<Station>(s).ok()
}

/// A change to a favourite (`PUT /radio/stations/{id}`).
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Change {
    pub name: Option<String>,
    pub url: Option<String>,
}

pub struct RadioStore {
    conn: Mutex<Connection>,
}

impl RadioStore {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let version = conn.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? as usize;
        anyhow::ensure!(version <= MIGRATIONS.len(), "radio.db is from a newer prmp version");
        for (i, m) in MIGRATIONS.iter().enumerate().skip(version) {
            conn.execute_batch(&format!("BEGIN; {m}; PRAGMA user_version = {}; COMMIT;", i + 1))?;
        }
        Ok(RadioStore { conn: Mutex::new(conn) })
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn row(r: &rusqlite::Row) -> rusqlite::Result<Option<Station>> {
        let (id, json, logo): (i64, String, bool) = (r.get(0)?, r.get(1)?, r.get(2)?);
        Ok(from_json(&json).map(|s| Station { fav_id: Some(id), has_logo: logo, ..s }))
    }

    const SELECT: &'static str =
        "SELECT f.id, f.station, EXISTS(SELECT 1 FROM logos l WHERE l.favorite = f.id) FROM favorites f";

    /// The favourites in the user's order.
    pub fn favorites(&self) -> rusqlite::Result<Vec<Station>> {
        let conn = self.conn();
        let mut q = conn.prepare(&format!("{} ORDER BY f.position, f.id", Self::SELECT))?;
        let rows = q.query_map([], Self::row)?;
        rows.filter_map(|r| r.transpose()).collect()
    }

    pub fn favorite(&self, id: i64) -> rusqlite::Result<Option<Station>> {
        let conn = self.conn();
        conn.query_row(&format!("{} WHERE f.id = ?1", Self::SELECT), [id], Self::row).optional().map(Option::flatten)
    }

    /// The favourite with this stream address (or directory id).
    pub fn find(&self, url: &str, uuid: Option<&str>) -> rusqlite::Result<Option<Station>> {
        let all = self.favorites()?;
        // The address first: the station of that id may have moved to the
        // address of another favourite.
        let same = |f: &&Station| uuid.is_some() && f.uuid.as_deref() == uuid;
        Ok(all.iter().find(|f| f.url == url).or_else(|| all.iter().find(same)).cloned())
    }

    /// Add a favourite at `index` (default: at the end). A station already
    /// there (same address or directory id) is updated and keeps its place.
    pub fn add_favorite(&self, station: Station, index: Option<usize>) -> Result<Station, EditError> {
        let s = station.clean().ok_or_else(|| EditError::Bad("an http(s) stream address is needed".into()))?;
        if let Some(old) = self.find(&s.url, s.uuid.as_deref())? {
            let id = old.fav_id.unwrap_or_default();
            // The user's own name stays.
            let s = Station { name: old.name, ..s };
            self.conn().execute(
                "UPDATE favorites SET url = ?2, station = ?3 WHERE id = ?1",
                params![id, s.url, to_json(&s)],
            )?;
            return self.favorite(id)?.ok_or(EditError::NotFound);
        }
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let n: i64 = tx.query_row("SELECT COUNT(*) FROM favorites", [], |r| r.get(0))?;
        if n as usize >= MAX_FAVORITES {
            return Err(EditError::Bad(format!("at most {MAX_FAVORITES} favourites")));
        }
        tx.execute(
            "INSERT INTO favorites(position, url, station, added) VALUES(?1, ?2, ?3, ?4)",
            params![n, s.url, to_json(&s), crate::state::now()],
        )?;
        let id = tx.last_insert_rowid();
        let mut ids: Vec<i64> = Self::order(&tx)?;
        ids.retain(|&x| x != id);
        ids.insert(index.unwrap_or(ids.len()).min(ids.len()), id);
        Self::renumber(&tx, &ids)?;
        tx.commit()?;
        drop(conn);
        self.favorite(id)?.ok_or(EditError::NotFound)
    }

    fn order(conn: &Connection) -> rusqlite::Result<Vec<i64>> {
        conn.prepare("SELECT id FROM favorites ORDER BY position, id")?.query_map([], |r| r.get(0))?.collect()
    }

    fn renumber(conn: &Connection, ids: &[i64]) -> rusqlite::Result<()> {
        let mut q = conn.prepare("UPDATE favorites SET position = ?2 WHERE id = ?1")?;
        for (i, id) in ids.iter().enumerate() {
            q.execute(params![id, i as i64])?;
        }
        Ok(())
    }

    /// Rename a favourite or change its stream address.
    pub fn change(&self, id: i64, c: Change) -> Result<Station, EditError> {
        let mut s = self.favorite(id)?.ok_or(EditError::NotFound)?;
        if let Some(n) = c.name {
            let n = clip(&n, 200);
            if n.is_empty() {
                return Err(EditError::Bad("a name is needed".into()));
            }
            s.name = n;
        }
        if let Some(u) = c.url {
            let u = u.trim().to_string();
            if !valid_url(&u) {
                return Err(EditError::Bad("an http(s) stream address is needed".into()));
            }
            if u != s.url && self.find(&u, None)?.is_some() {
                return Err(EditError::Bad("this address is already a favourite".into()));
            }
            if u != s.url {
                // Another stream: no longer the directory's station.
                s.uuid = None;
            }
            s.url = u;
        }
        let s = s.clean().ok_or_else(|| EditError::Bad("an http(s) stream address is needed".into()))?;
        self.conn()
            .execute("UPDATE favorites SET url = ?2, station = ?3 WHERE id = ?1", params![id, s.url, to_json(&s)])?;
        self.favorite(id)?.ok_or(EditError::NotFound)
    }

    pub fn remove_favorite(&self, id: i64) -> rusqlite::Result<bool> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let n = tx.execute("DELETE FROM favorites WHERE id = ?1", [id])?;
        let ids = Self::order(&tx)?;
        Self::renumber(&tx, &ids)?;
        tx.commit()?;
        Ok(n > 0)
    }

    /// Move a favourite to `to` (an index in the list without it).
    pub fn move_favorite(&self, id: i64, to: usize) -> Result<Vec<Station>, EditError> {
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let mut ids = Self::order(&tx)?;
            let from = ids.iter().position(|&x| x == id).ok_or(EditError::NotFound)?;
            ids.remove(from);
            ids.insert(to.min(ids.len()), id);
            Self::renumber(&tx, &ids)?;
            tx.commit()?;
        }
        Ok(self.favorites()?)
    }

    /// The favourite `step` places from `from` (wrapping around); from a
    /// station that is not a favourite: the first (or last).
    pub fn step(&self, from: Option<i64>, step: i32) -> rusqlite::Result<Option<Station>> {
        let all = self.favorites()?;
        if all.is_empty() {
            return Ok(None);
        }
        let n = all.len() as i64;
        let i = match from.and_then(|id| all.iter().position(|s| s.fav_id == Some(id))) {
            Some(i) => (i as i64 + step as i64).rem_euclid(n),
            None if step >= 0 => 0,
            None => n - 1,
        };
        Ok(all.into_iter().nth(i as usize))
    }

    pub fn set_logo(&self, id: i64, data: &[u8]) -> rusqlite::Result<bool> {
        let conn = self.conn();
        if conn.query_row("SELECT COUNT(*) FROM favorites WHERE id = ?1", [id], |r| r.get::<_, i64>(0))? == 0 {
            return Ok(false);
        }
        conn.execute(
            "INSERT INTO logos(favorite, data, fetched) VALUES(?1, ?2, ?3)
             ON CONFLICT(favorite) DO UPDATE SET data = excluded.data, fetched = excluded.fetched",
            params![id, data, crate::state::now()],
        )?;
        Ok(true)
    }

    /// A favourite's logo and when it was fetched.
    pub fn logo(&self, id: i64) -> rusqlite::Result<Option<(Vec<u8>, i64)>> {
        self.conn()
            .query_row("SELECT data, fetched FROM logos WHERE favorite = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
    }

    /// A station was played: first in the recent list (at most [`RECENT_LEN`]).
    pub fn played(&self, station: &Station) -> rusqlite::Result<()> {
        let Some(s) = station.clone().clean() else { return Ok(()) };
        let conn = self.conn();
        conn.execute(
            "INSERT INTO recent(url, station, played) VALUES(?1, ?2, ?3)
             ON CONFLICT(url) DO UPDATE SET station = excluded.station, played = excluded.played",
            params![s.url, to_json(&s), crate::state::now()],
        )?;
        conn.execute(
            "DELETE FROM recent WHERE url NOT IN (SELECT url FROM recent ORDER BY played DESC, rowid DESC LIMIT ?1)",
            [RECENT_LEN as i64],
        )?;
        Ok(())
    }

    /// Recently played stations, newest first, with their favourite's id
    /// (and name) where they are one.
    pub fn recent(&self) -> rusqlite::Result<Vec<Station>> {
        let favs = self.favorites()?;
        let conn = self.conn();
        let mut q = conn.prepare("SELECT station, played FROM recent ORDER BY played DESC, rowid DESC")?;
        let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        let mut out = Vec::new();
        for r in rows {
            let (json, played) = r?;
            if let Some(s) = from_json(&json) {
                out.push(Self::mark(&favs, Station { played: Some(played), ..s }));
            }
        }
        Ok(out)
    }

    pub fn clear_recent(&self, url: Option<&str>) -> rusqlite::Result<usize> {
        let conn = self.conn();
        match url {
            Some(u) => conn.execute("DELETE FROM recent WHERE url = ?1", [u]),
            None => conn.execute("DELETE FROM recent", []),
        }
    }

    /// A station with its favourite's id, name and logo, if it is one.
    fn mark(favs: &[Station], s: Station) -> Station {
        match favs.iter().find(|f| f.url == s.url || (s.uuid.is_some() && f.uuid == s.uuid)) {
            Some(f) => Station { fav_id: f.fav_id, has_logo: f.has_logo, name: f.name.clone(), ..s },
            None => s,
        }
    }

    /// Stations (search results) marked as favourites where they are.
    pub fn annotate(&self, list: Vec<Station>) -> Vec<Station> {
        let favs = self.favorites().unwrap_or_default();
        list.into_iter().map(|s| Self::mark(&favs, s)).collect()
    }
}

/// Internet radio: the directory and the store.
pub struct Radio {
    pub directory: Directory,
    pub store: RadioStore,
}

impl Radio {
    pub fn open(cfg: &crate::config::RadioConfig, net: Net, state_dir: &Path) -> anyhow::Result<Self> {
        Ok(Radio {
            directory: Directory::new(net, &cfg.directory),
            store: RadioStore::open(&state_dir.join("radio.db"))?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Two stations as `/json/stations/search` answers (2025), and two
    /// unusable ones.
    const SEARCH: &str = r#"[
      {"changeuuid":"4f7c1a32-6e2b-4b8a-a1a5-0d5f3c8e9a11","stationuuid":"960E57C5-0601-11E8-AE97-52543BE04C81",
       "serveruuid":"b6a3b2e8-58b1-4e0a-9d2c-2a3f5c7d8e90","name":"\tSWR3 ",
       "url":"https://liveradio.swr.de/sw282p3/swr3/play.m3u",
       "url_resolved":"https://liveradio.swr.de/sw282p3/swr3/play.mp3",
       "homepage":"https://www.swr3.de/","favicon":"https://www.swr3.de/assets/swr3/icons/apple-touch-icon.png",
       "tags":"pop,rock,news,","country":"Germany","countrycode":"DE","iso_3166_2":"DE-BW","state":"Baden-Württemberg",
       "language":"german","languagecodes":"de","votes":4512,"lastchangetime":"2025-05-01 10:00:00",
       "lastchangetime_iso8601":"2025-05-01T10:00:00Z","codec":"MP3","bitrate":128,"hls":0,"lastcheckok":1,
       "lastchecktime":"2025-06-01 08:00:00","clickcount":3120,"clicktrend":12,"ssl_error":0,
       "geo_lat":null,"geo_long":null,"geo_distance":null,"has_extended_info":false},
      {"stationuuid":"a1b2c3d4-0000-1111-2222-333344445555","name":"Jazz HLS","url":"http://example.org/jazz.m3u8",
       "url_resolved":"","homepage":"javascript:alert(1)","favicon":"","tags":"","country":"","countrycode":"",
       "language":"","codec":"AAC+","bitrate":0,"hls":1},
      {"stationuuid":"dup","name":"SWR3 again","url_resolved":"https://liveradio.swr.de/sw282p3/swr3/play.mp3"},
      {"stationuuid":"bad","name":"Not http","url":"file:///etc/passwd","url_resolved":"rtsp://x"}
    ]"#;

    #[test]
    fn directory_answer() {
        let v: Value = serde_json::from_str(SEARCH).unwrap();
        let s = parse_stations(&v);
        assert_eq!(s.len(), 2, "{s:?}");
        let swr3 = &s[0];
        assert_eq!(swr3.name, "SWR3");
        assert_eq!(swr3.url, "https://liveradio.swr.de/sw282p3/swr3/play.mp3", "the resolved address");
        assert_eq!(swr3.uuid.as_deref(), Some("960e57c5-0601-11e8-ae97-52543be04c81"));
        assert_eq!(swr3.tags, ["pop", "rock", "news"]);
        assert_eq!(
            (swr3.countrycode.as_deref(), swr3.codec.as_deref(), swr3.bitrate),
            (Some("DE"), Some("MP3"), Some(128))
        );
        assert!(!swr3.hls && swr3.favicon.is_some() && swr3.homepage.is_some());
        let jazz = &s[1];
        assert_eq!(jazz.url, "http://example.org/jazz.m3u8", "the plain address without a resolved one");
        assert!(jazz.hls && jazz.bitrate.is_none() && jazz.homepage.is_none() && jazz.favicon.is_none());
        assert!(jazz.tags.is_empty() && jazz.country.is_none());
        // As the API sends it: compact.
        let j = serde_json::to_value(jazz).unwrap();
        assert_eq!(
            j,
            json!({"name": "Jazz HLS", "url": "http://example.org/jazz.m3u8",
                   "uuid": "a1b2c3d4-0000-1111-2222-333344445555", "codec": "AAC+", "hls": true})
        );
        assert!(parse_stations(&json!({"error": "x"})).is_empty());
    }

    #[test]
    fn search_query() {
        assert!(valid_uuid("960e57c5-0601-11e8-ae97-52543be04c81"));
        assert!(!valid_uuid("960e57c5/../x") && !valid_uuid(""));
        let s = Search { q: "SWR 3".into(), country: "de".into(), tag: "pop".into(), ..Default::default() };
        assert_eq!(
            s.query(),
            "hidebroken=true&order=clickcount&reverse=true&limit=50&name=SWR%203&countrycode=de&tag=pop&tagExact=true"
        );
        let all = Search { limit: Some(1000), ..Default::default() };
        assert_eq!(all.query(), "hidebroken=true&order=clickcount&reverse=true&limit=200");
    }

    #[test]
    fn logos() {
        assert_eq!(image_mime(b"\x89PNG\r\n\x1a\n...."), Some("image/png"));
        assert_eq!(image_mime(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(image_mime(b"<svg xmlns=..."), None);
        assert_eq!(image_mime(b"<!DOCTYPE html>"), None);
        assert!(logo_data(b"GIF89a\x01\x00\x01\x00".to_vec()).is_some());
        assert!(logo_data(b"<html>".to_vec()).is_none());
        // A large GIF is not kept; a large PNG is made smaller.
        let mut big = b"GIF89a".to_vec();
        big.resize(MAX_LOGO_STORED + 1, 0);
        assert!(logo_data(big).is_none());
        let img = image::RgbImage::from_fn(1200, 1200, |x, y| {
            image::Rgb([(x * 7 % 256) as u8, (y * 13 % 256) as u8, ((x ^ y) % 256) as u8])
        });
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        assert!(png.len() > MAX_LOGO_STORED);
        let small = logo_data(png).unwrap();
        assert!(small.len() <= MAX_LOGO_STORED && image_mime(&small) == Some("image/jpeg"));
    }

    fn st(name: &str, url: &str) -> Station {
        Station { name: name.into(), url: url.into(), ..Default::default() }
    }

    #[test]
    fn store() {
        let d = tempfile::tempdir().unwrap();
        let store = RadioStore::open(&d.path().join("radio.db")).unwrap();
        let a = store.add_favorite(st("A", "http://a.example/stream"), None).unwrap();
        let b = store.add_favorite(st("B", "https://b.example/live"), None).unwrap();
        let c = store.add_favorite(st("C", "http://c.example:8000/"), Some(0)).unwrap();
        let names = |s: &RadioStore| s.favorites().unwrap().iter().map(|f| f.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&store), ["C", "A", "B"]);
        // The same address again: updated in place, the user's name stays.
        let again = Station {
            uuid: Some("ABC-1".into()),
            codec: Some("MP3".into()),
            ..st("A (directory)", "http://a.example/stream")
        };
        let a2 = store.add_favorite(again, None).unwrap();
        assert_eq!(
            (a2.fav_id, a2.name.as_str(), a2.codec.as_deref(), a2.uuid.as_deref()),
            (a.fav_id, "A", Some("MP3"), Some("abc-1"))
        );
        assert_eq!(names(&store), ["C", "A", "B"]);
        assert!(store.add_favorite(st("x", "ftp://nope"), None).is_err());
        // Rename, new address, move, remove.
        let (ia, ib, ic) = (a.fav_id.unwrap(), b.fav_id.unwrap(), c.fav_id.unwrap());
        let r = store.change(ia, Change { name: Some("  Alpha ".into()), url: None }).unwrap();
        assert_eq!(r.name, "Alpha");
        assert!(store.change(ia, Change { name: Some("".into()), url: None }).is_err());
        assert!(store.change(ia, Change { name: None, url: Some("https://b.example/live".into()) }).is_err(), "taken");
        let r = store.change(ia, Change { name: None, url: Some("https://a.example/new".into()) }).unwrap();
        assert_eq!((r.url.as_str(), r.uuid.as_deref()), ("https://a.example/new", None));
        let moved = store.move_favorite(ic, 2).unwrap();
        assert_eq!(moved.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Alpha", "B", "C"]);
        assert!(matches!(store.move_favorite(999, 0), Err(EditError::NotFound)));
        // Next and previous wrap around.
        assert_eq!(store.step(Some(ic), 1).unwrap().unwrap().fav_id, Some(ia));
        assert_eq!(store.step(Some(ia), -1).unwrap().unwrap().fav_id, Some(ic));
        assert_eq!(store.step(None, 1).unwrap().unwrap().fav_id, Some(ia));
        assert_eq!(store.step(None, -1).unwrap().unwrap().fav_id, Some(ic));
        // Logos go with their favourite.
        assert!(store.set_logo(ib, b"GIF89a").unwrap());
        assert!(store.favorite(ib).unwrap().unwrap().has_logo);
        assert_eq!(store.logo(ib).unwrap().unwrap().0, b"GIF89a");
        assert!(store.remove_favorite(ib).unwrap());
        assert!(!store.remove_favorite(ib).unwrap());
        assert!(store.logo(ib).unwrap().is_none());
        assert!(!store.set_logo(ib, b"GIF89a").unwrap());
        assert_eq!(names(&store), ["Alpha", "C"]);
        assert_eq!(store.favorites().unwrap().iter().map(|f| f.fav_id.unwrap()).collect::<Vec<_>>(), [ia, ic]);
        // Recently played: newest first, at most RECENT_LEN, favourites marked.
        for i in 0..25 {
            store.played(&st(&format!("S{i}"), &format!("http://s{i}.example/"))).unwrap();
        }
        store.played(&st("whatever", "http://c.example:8000/")).unwrap();
        let recent = store.recent().unwrap();
        assert_eq!(recent.len(), RECENT_LEN);
        assert_eq!((recent[0].name.as_str(), recent[0].fav_id), ("C", Some(ic)));
        assert!(recent[0].played.is_some());
        assert_eq!(store.clear_recent(Some("http://c.example:8000/")).unwrap(), 1);
        assert_eq!(store.clear_recent(None).unwrap(), RECENT_LEN - 1);
        // Search results marked.
        let marked = store.annotate(vec![st("C?", "http://c.example:8000/"), st("new", "http://new.example/")]);
        assert_eq!((marked[0].fav_id, marked[1].fav_id), (Some(ic), None));
        // Reopened: all there.
        drop(store);
        let store = RadioStore::open(&d.path().join("radio.db")).unwrap();
        assert_eq!(names(&store), ["Alpha", "C"]);
    }

    #[test]
    fn switched_off_downloads_ask_nothing() {
        let net = Net::new(&crate::config::DownloadsConfig { enabled: false, ..Default::default() });
        let d = Directory::new(net, "auto");
        assert!(matches!(d.search(&Search::default()), Err(NetError::Disabled)));
        assert!(matches!(d.fetch_logo("https://example.invalid/x.png"), Err(NetError::Disabled)));
    }

    /// The directory through a local server standing in for it.
    #[test]
    fn directory_from_a_local_server() {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let s2 = seen.clone();
        std::thread::spawn(move || {
            for s in l.incoming().take(2) {
                let mut s = s.unwrap();
                let mut buf = [0u8; 4096];
                let n = s.read(&mut buf).unwrap();
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                s2.lock().unwrap().push(req.lines().next().unwrap_or("").to_string());
                let body = if req.starts_with("GET /json/url/") { "{\"ok\":true}" } else { SEARCH };
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                s.write_all(head.as_bytes()).unwrap();
                s.write_all(body.as_bytes()).unwrap();
            }
        });
        let net = Net::new(&crate::config::DownloadsConfig::default());
        // http to the local stand-in: the same requests as to the directory.
        let base = format!("http://127.0.0.1:{port}");
        let found = parse_stations(
            &net.get_json(&format!(
                "{base}/json/stations/search?{}",
                Search { q: "swr".into(), ..Default::default() }.query()
            ))
            .unwrap(),
        );
        assert_eq!(found.len(), 2);
        net.get_json(&format!("{base}/json/url/{}", found[0].uuid.as_deref().unwrap())).unwrap();
        let seen = seen.lock().unwrap();
        assert!(
            seen[0].starts_with(
                "GET /json/stations/search?hidebroken=true&order=clickcount&reverse=true&limit=50&name=swr "
            ),
            "{seen:?}"
        );
        assert_eq!(seen[1], "GET /json/url/960e57c5-0601-11e8-ae97-52543be04c81 HTTP/1.1");
    }
}
