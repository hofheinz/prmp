//! Teletext for live TV (0.8.16): pages for the channel playing, shown
//! in the app and drawn on the TV over the picture.
//!
//! Two sources, chosen per channel:
//! - **the stream**: a second connection to the channel's stream (ffmpeg
//!   copies only its subtitle and teletext tracks as MPEG-TS to us), decoded
//!   by `prmp-teletext` as the pages come by (a full cycle of a magazine
//!   takes about 20–30 s). A FRITZ!Box names the PIDs it sends in the URL
//!   (`pids=`): ffprobe looks at the channel once for a few seconds, and
//!   the session then asks for the PAT, the PMT and the teletext PIDs only
//!   (a few kB/s instead of a second copy of the channel, 0.8.17). Streams
//!   from the internet (HLS) carry no teletext and get no session.
//! - **the broadcaster's web site** for the channels that have one
//!   ([`Site`]: Das Erste, WDR, NDR, SWR BW and RP, SR, ORF 1, 2, III and
//!   Sport +; 0.8.17
//!   added all but Das Erste): pages fetched as asked (with
//!   `[downloads] enabled`), kept a minute. Used whatever the channel's
//!   source, as a page costs a few kB where the stream costs a second
//!   copy of the channel.
//!
//! One channel at a time. A session starts when teletext is asked for and
//! runs while it is used or while its channel plays (see [`Teletext::sweep`]).

use crate::screen_guide::{esc, rect};
use crate::tv::Channel;
use prmp_teletext::page::{BELOW, CONCEAL, DOUBLE, text_row};
use prmp_teletext::web::{Site, WebPage};
use prmp_teletext::{COLUMNS, Cell, Decoder, ROWS, Row, RowJson};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A session no one asked for this long stops (unless its channel plays).
pub const IDLE: Duration = Duration::from_secs(180);
/// No teletext from the stream this long: look for a PID to add.
const PID_WAIT: Duration = Duration::from_secs(12);
/// A stream that ended is not opened again sooner than this.
const RETRY: Duration = Duration::from_secs(30);
/// Web pages are fetched again after this; pages that do not exist after
/// [`WEB_MISSING`].
const WEB_FRESH: Duration = Duration::from_secs(60);
const WEB_MISSING: Duration = Duration::from_secs(600);
const WEB_MAX_ENTRIES: usize = 400;
const WEB_MAX_BYTES: u64 = 1 << 20;
/// Pages tried below a missing one when stepping down on the web.
const WEB_STEPS_DOWN: u16 = 12;

/// Where a channel's pages come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Stream,
    Web,
}

/// How a session is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Connecting, or no page yet.
    Starting,
    /// Pages come in (stream) or can be fetched (web).
    Receiving,
    /// The stream runs but carries no teletext.
    NoTeletext,
    /// The stream ended or could not be opened (`message` says why).
    Ended,
}

#[derive(Debug, thiserror::Error)]
pub enum TtxError {
    #[error("teletext is switched off ([live_tv] teletext = false)")]
    Disabled,
    #[error("teletext needs ffmpeg on the player (apk add ffmpeg)")]
    NoFfmpeg,
    #[error("this channel's teletext comes from the web: downloads are switched off ([downloads] enabled = false)")]
    NoDownloads,
    #[error("this channel comes from the internet (HLS), and such streams carry no teletext")]
    NotInStream,
}

/// What the web view answered for a page.
#[derive(Debug, Clone)]
enum WebEntry {
    Page(WebPage),
    /// No such page; the next one there is, if the site said.
    Missing(Option<u16>),
}

/// The teletext of one channel.
pub struct Session {
    pub channel: i64,
    pub name: String,
    pub source: Source,
    /// The web site, for [`Source::Web`].
    pub site: Option<Site>,
    url: String,
    decoder: Mutex<Decoder>,
    web: Mutex<HashMap<(u16, u16), (Instant, WebEntry)>>,
    state: Mutex<(State, Option<String>)>,
    used: Mutex<Instant>,
    ended_at: Mutex<Option<Instant>>,
    stop: tokio::sync::watch::Sender<bool>,
}

impl Session {
    fn new(ch: &Channel, source: Source, site: Option<Site>) -> Session {
        let state = if source == Source::Web { State::Receiving } else { State::Starting };
        Session {
            channel: ch.id,
            name: ch.name.clone(),
            source,
            site,
            url: ch.url.clone(),
            decoder: Mutex::new(Decoder::new()),
            web: Mutex::new(HashMap::new()),
            state: Mutex::new((state, None)),
            used: Mutex::new(Instant::now()),
            ended_at: Mutex::new(None),
            stop: tokio::sync::watch::channel(false).0,
        }
    }

    pub fn state(&self) -> (State, Option<String>) {
        self.state.lock().unwrap().clone()
    }

    fn set_state(&self, s: State, message: Option<String>) {
        if s == State::Ended {
            *self.ended_at.lock().unwrap() = Some(Instant::now());
        }
        *self.state.lock().unwrap() = (s, message);
    }

    /// The page after (`up`) or before `from` as the site links it, if
    /// `from` was fetched lately.
    fn web_link(&self, from: u16, up: bool) -> Option<u16> {
        let web = self.web.lock().unwrap();
        web.iter().find_map(|((n, _), (at, e))| match e {
            WebEntry::Page(p) if *n == from && at.elapsed() < WEB_FRESH => {
                if up {
                    p.next
                } else {
                    p.prev
                }
            }
            _ => None,
        })
    }

    pub fn touch(&self) {
        *self.used.lock().unwrap() = Instant::now();
    }

    fn idle(&self) -> bool {
        self.unused_for(IDLE)
    }

    fn unused_for(&self, time: Duration) -> bool {
        self.used.lock().unwrap().elapsed() >= time
    }

    fn stop(&self) {
        let _ = self.stop.send(true);
    }

    /// The pages received (stream) or fetched (web).
    pub fn pages(&self) -> Vec<u16> {
        match self.source {
            Source::Stream => self.decoder.lock().unwrap().pages(),
            Source::Web => {
                let mut v: Vec<u16> = self
                    .web
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|(_, (_, e))| matches!(e, WebEntry::Page(_)))
                    .map(|((n, _), _)| *n)
                    .collect();
                v.sort_unstable();
                v.dedup();
                v
            }
        }
    }

    /// The page the broadcaster starts with (100 if it does not say).
    pub fn initial_page(&self) -> u16 {
        match self.source {
            Source::Stream => self.decoder.lock().unwrap().info().initial_page.unwrap_or(100),
            Source::Web => 100,
        }
    }

    /// The session as `GET /tv/teletext` answers it.
    pub fn json(&self) -> Value {
        let (state, message) = self.state();
        json!({
            "channel": self.channel,
            "name": self.name,
            "source": self.source,
            "site": self.site.map(Site::name),
            "state": state,
            "message": message,
            "initial_page": self.initial_page(),
            "pages": self.pages(),
        })
    }
}

/// A page to show: found, or the header while it is looked for.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub number: u16,
    pub found: bool,
    pub sub: u16,
    pub subpages: Vec<u16>,
    pub rows: Vec<Row>,
    /// Fastext: red, green, yellow, blue, index.
    pub links: [Option<u16>; 5],
    pub version: u64,
    /// Not found on the web: the next page there is.
    pub next: Option<u16>,
}

impl View {
    fn waiting(number: u16, header: Option<Row>) -> View {
        let mut rows = vec![[Cell::default(); COLUMNS]; ROWS];
        rows[0] = header.unwrap_or_else(|| text_row(&format!(" {number:03}"), 2));
        View { number, found: false, sub: 0, subpages: vec![], rows, links: [None; 5], version: 0, next: None }
    }

    pub fn json(&self) -> Value {
        json!({
            "number": self.number,
            "found": self.found,
            "sub": self.sub,
            "subpages": self.subpages,
            "rows": self.rows.iter().map(RowJson::of).collect::<Vec<_>>(),
            "links": self.links,
            "version": self.version,
            "next": self.next,
        })
    }
}

/// Teletext on the player.
pub struct Teletext {
    enabled: bool,
    downloads: bool,
    ffmpeg: Option<PathBuf>,
    ffprobe: Option<PathBuf>,
    agent: ureq::Agent,
    current: Mutex<Option<Arc<Session>>>,
    /// What ffprobe found per channel URL (kept while prmpd runs).
    probed: Arc<Mutex<HashMap<String, Probe>>>,
}

impl Teletext {
    pub fn new(enabled: bool, downloads: bool, ffmpeg: Option<PathBuf>, ffprobe: Option<PathBuf>) -> Teletext {
        let agent = ureq::Agent::config_builder()
            .user_agent(crate::net::user_agent())
            .timeout_global(Some(Duration::from_secs(15)))
            .timeout_connect(Some(Duration::from_secs(10)))
            .http_status_as_error(false)
            // A missing page redirects to the next one: we want to know.
            .max_redirects(0)
            .build()
            .new_agent();
        Teletext { enabled, downloads, ffmpeg, ffprobe, agent, current: Mutex::new(None), probed: Arc::default() }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Where `ch`'s teletext would come from; `also`: the names of the
    /// guide channel it is paired with (0.8.24).
    pub fn source_for(&self, ch: &Channel, also: &[String]) -> Result<Source, TtxError> {
        if !self.enabled {
            return Err(TtxError::Disabled);
        }
        // The web site where there is one; without downloads, the stream
        // where it can carry teletext.
        if site_for(ch, also).is_some() {
            if self.downloads {
                return Ok(Source::Web);
            }
            if !may_carry_teletext(&ch.url) || self.ffmpeg.is_none() {
                return Err(TtxError::NoDownloads);
            }
        }
        if !may_carry_teletext(&ch.url) {
            return Err(TtxError::NotInStream);
        }
        if self.ffmpeg.is_none() {
            return Err(TtxError::NoFfmpeg);
        }
        Ok(Source::Stream)
    }

    /// The session running, if any.
    pub fn current(&self) -> Option<Arc<Session>> {
        self.current.lock().unwrap().clone()
    }

    /// The session for `ch`: the one running, or a new one (which stops
    /// the one before). A stream that ended is opened again after [`RETRY`].
    pub fn session(&self, ch: &Channel, also: impl FnOnce() -> Vec<String>) -> Result<Arc<Session>, TtxError> {
        let mut cur = self.current.lock().unwrap();
        if let Some(s) = cur.as_ref()
            && s.channel == ch.id
            && s.url == ch.url
        {
            let ended = s.ended_at.lock().unwrap().is_some_and(|t| t.elapsed() >= RETRY);
            if !ended {
                s.touch();
                return Ok(s.clone());
            }
        }
        let also = also();
        let source = match self.source_for(ch, &also) {
            Ok(s) => s,
            Err(e) => {
                tracing::info!("teletext for \"{}\": none ({e})", ch.name);
                return Err(e);
            }
        };
        if let Some(old) = cur.take() {
            old.stop();
        }
        let found = site_for(ch, &also);
        let site = if source == Source::Web { found.as_ref().map(|f| f.0) } else { None };
        let s = Arc::new(Session::new(ch, source, site));
        // Which source, and why (0.8.24).
        match (&found, source) {
            (Some((site, by)), Source::Web) => {
                tracing::info!("teletext for \"{}\": from the web ({}, found by {by})", ch.name, site.name())
            }
            (Some((site, _)), _) => tracing::info!(
                "teletext for \"{}\": from the stream (DVB teletext; {} not used: downloads are off)",
                ch.name,
                site.name()
            ),
            (None, _) => tracing::info!(
                "teletext for \"{}\": from the stream (DVB teletext; no teletext web site for this channel)",
                ch.name
            ),
        }
        if source == Source::Stream
            && let Some(ffmpeg) = self.ffmpeg.clone()
        {
            tokio::spawn(run_stream(s.clone(), ffmpeg, self.ffprobe.clone(), self.probed.clone()));
        }
        *cur = Some(s.clone());
        Ok(s)
    }

    /// Whether whoever reads from `s` should ask for a new session: its
    /// stream ended a while ago, or another channel took its place and is
    /// not looked at any more.
    pub fn renew(&self, s: &Arc<Session>) -> bool {
        match self.current.lock().unwrap().as_ref() {
            Some(c) if Arc::ptr_eq(c, s) => s.ended_at.lock().unwrap().is_some_and(|t| t.elapsed() >= RETRY),
            Some(c) => c.unused_for(RETRY),
            None => true,
        }
    }

    /// Stop the session unless it was used lately or its channel plays.
    pub fn sweep(&self, playing: Option<i64>) {
        let mut cur = self.current.lock().unwrap();
        if cur.as_ref().is_some_and(|s| s.idle() && Some(s.channel) != playing) {
            let s = cur.take().unwrap();
            tracing::info!("teletext: {} no longer used", s.name);
            s.stop();
        }
    }

    /// Stop the session (live TV switched off).
    pub fn stop(&self) {
        if let Some(s) = self.current.lock().unwrap().take() {
            s.stop();
        }
    }

    /// Page `number` (subpage `sub`, or the newest).
    pub async fn page(&self, s: &Arc<Session>, number: u16, sub: Option<u16>) -> View {
        s.touch();
        match s.source {
            Source::Stream => {
                let d = s.decoder.lock().unwrap();
                match d.page(number, sub) {
                    Some(p) => View {
                        number,
                        found: true,
                        sub: p.sub,
                        subpages: p.subpages,
                        rows: p.rows,
                        links: p.links,
                        version: p.version,
                        next: None,
                    },
                    None => View::waiting(number, d.rolling_header(&format!("{number:03}"))),
                }
            }
            Source::Web => {
                let sub = sub.unwrap_or(1).max(1);
                match self.web_entry(s, number, sub).await {
                    Ok(WebEntry::Page(p)) => web_view(s.site.map_or("", Site::name), number, p),
                    Ok(WebEntry::Missing(next)) => View { next, ..View::waiting(number, None) },
                    Err(e) => {
                        tracing::info!("teletext for \"{}\": the web site failed: {e}", s.name);
                        s.set_state(State::Ended, Some(e));
                        View::waiting(number, None)
                    }
                }
            }
        }
    }

    /// The page after (`up`) or before `from` that there is.
    pub async fn step(&self, s: &Arc<Session>, from: u16, up: bool) -> Option<u16> {
        s.touch();
        match s.source {
            Source::Stream => s.decoder.lock().unwrap().step(from, up),
            // The site's own links, where the page was fetched and has them.
            Source::Web if s.web_link(from, up).is_some() => s.web_link(from, up),
            Source::Web if up => {
                let n = if from >= 899 { 100 } else { from + 1 };
                match self.web_entry(s, n, 1).await.ok()? {
                    WebEntry::Page(_) => Some(n),
                    WebEntry::Missing(next) => next,
                }
            }
            Source::Web => {
                for i in 1..=WEB_STEPS_DOWN {
                    let n = from.checked_sub(i).filter(|n| *n >= 100)?;
                    if let WebEntry::Page(_) = self.web_entry(s, n, 1).await.ok()? {
                        return Some(n);
                    }
                }
                None
            }
        }
    }

    /// A web page, from the cache or fetched.
    async fn web_entry(&self, s: &Arc<Session>, number: u16, sub: u16) -> Result<WebEntry, String> {
        if let Some((at, e)) = s.web.lock().unwrap().get(&(number, sub)) {
            let fresh = match e {
                WebEntry::Page(_) => WEB_FRESH,
                WebEntry::Missing(_) => WEB_MISSING,
            };
            if at.elapsed() < fresh {
                return Ok(e.clone());
            }
        }
        let agent = self.agent.clone();
        let site = s.site.ok_or("no web site for this channel")?;
        let e = tokio::task::spawn_blocking(move || fetch_web(&agent, site, number, sub))
            .await
            .map_err(|e| e.to_string())??;
        s.set_state(State::Receiving, None);
        let mut web = s.web.lock().unwrap();
        if web.len() >= WEB_MAX_ENTRIES {
            web.retain(|_, (at, _)| at.elapsed() < WEB_FRESH);
        }
        web.insert((number, sub), (Instant::now(), e.clone()));
        Ok(e)
    }
}

/// One page from a web site.
fn fetch_web(agent: &ureq::Agent, site: Site, number: u16, sub: u16) -> Result<WebEntry, String> {
    use std::io::Read;
    let url = site.url(number, sub);
    let name = site.name();
    let resp = agent.get(&url).call().map_err(|e| format!("{name}: {e}"))?;
    let status = resp.status().as_u16();
    if (300..400).contains(&status) && site.redirects_missing() {
        let next = resp.headers().get("location").and_then(|l| l.to_str().ok()).and_then(page_in_url);
        return Ok(WebEntry::Missing(next.filter(|n| *n != number)));
    }
    if status == 404 || status == 410 {
        return Ok(WebEntry::Missing(None));
    }
    if status != 200 {
        return Err(format!("{name}: HTTP {status}"));
    }
    let mut body = Vec::new();
    resp.into_body().into_reader().take(WEB_MAX_BYTES).read_to_end(&mut body).map_err(|e| format!("{name}: {e}"))?;
    Ok(match site.parse(&String::from_utf8_lossy(&body), number) {
        Some(p) => WebEntry::Page(p),
        None => WebEntry::Missing(None),
    })
}

/// `page=N` in a URL.
fn page_in_url(l: &str) -> Option<u16> {
    l.split(['?', '&']).find_map(|kv| kv.strip_prefix("page=")?.parse().ok()).filter(|n| (100..=899).contains(n))
}

/// A web page as a view, with a header row of our own; red and green go
/// to the pages before and after where the site says.
fn web_view(name: &str, number: u16, p: WebPage) -> View {
    let mut rows = p.rows;
    let now = crate::tv_guide::now();
    let mut head = format!(" {number:03}  {name}");
    while head.chars().count() < 34 {
        head.push(' ');
    }
    head.push_str(&crate::screen_guide::local_hm(now));
    rows[0] = text_row(&head, 7);
    for c in rows[0].iter_mut().take(4) {
        c.fg = 2;
    }
    let subpages = if p.subpages > 1 { (1..=p.subpages).collect() } else { vec![] };
    let sub = if p.subpages > 1 { p.sub } else { 0 };
    // The page changes with the minute (the clock) and its contents.
    let version = (now / 60) as u64;
    View { number, found: true, sub, subpages, rows, links: [p.prev, p.next, None, None, None], version, next: None }
}

/// Whether a channel's stream can carry teletext: DVB as MPEG-TS (rtsp,
/// rtp, udp, http without a playlist). HLS and DASH from the internet
/// carry none.
pub fn may_carry_teletext(url: &str) -> bool {
    let l = url.to_ascii_lowercase();
    if ["rtsp://", "rtp://", "udp://"].iter().any(|p| l.starts_with(p)) {
        return true;
    }
    let path = l.split(['?', '#']).next().unwrap_or("");
    (l.starts_with("http://") || l.starts_with("https://"))
        && ![".m3u8", ".m3u", ".mpd"].iter().any(|e| path.ends_with(e))
        && !l.contains("m3u8")
}

/// A channel's PMT and teletext PIDs, as ffprobe found them.
#[derive(Debug, Clone, PartialEq)]
pub struct Probe {
    pmt: u16,
    teletext: Vec<u16>,
}

/// ffprobe's `-show_programs` JSON: the program with teletext (else the
/// first one, with none).
fn parse_probe(v: &Value) -> Option<Probe> {
    let pid = |s: &Value| -> Option<u16> {
        let t = s.as_str()?;
        u16::from_str_radix(t.trim_start_matches("0x"), 16).ok()
    };
    let programs = v["programs"].as_array()?;
    let found: Vec<Probe> = programs
        .iter()
        .filter_map(|p| {
            let pmt = u16::try_from(p["pmt_pid"].as_u64()?).ok()?;
            let teletext = p["streams"]
                .as_array()
                .map(|st| {
                    st.iter()
                        .filter(|s| s["codec_name"].as_str() == Some("dvb_teletext"))
                        .filter_map(|s| pid(&s["id"]))
                        .collect()
                })
                .unwrap_or_default();
            Some(Probe { pmt, teletext })
        })
        .collect();
    found.iter().find(|p| !p.teletext.is_empty()).or(found.first()).cloned()
}

/// `url` with its `pids=` replaced by `pids`; `None` if it has none (or
/// asks for all).
fn only_pids(url: &str, pids: &[u16]) -> Option<String> {
    let (base, query) = url.split_once('?')?;
    let list = pids.iter().map(u16::to_string).collect::<Vec<_>>().join(",");
    let mut found = false;
    let parts: Vec<String> = query
        .split('&')
        .map(|kv| match kv.strip_prefix("pids=") {
            Some(old) if !old.eq_ignore_ascii_case("all") => {
                found = true;
                format!("pids={list}")
            }
            _ => kv.to_string(),
        })
        .collect();
    found.then(|| format!("{base}?{}", parts.join("&")))
}

/// Ask ffprobe for the channel's programs (a few seconds of the stream).
async fn probe(ffprobe: &Path, url: &str) -> Result<Probe, String> {
    let mut c = tokio::process::Command::new(ffprobe);
    c.args(["-v", "error"])
        .args(crate::recordings::stream_timeout(url))
        .args(["-analyzeduration", "3000000", "-show_programs"])
        .args(["-show_entries", "program=pmt_pid:stream=id,codec_name", "-of", "json", url])
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    let out = tokio::time::timeout(Duration::from_secs(20), c.output())
        .await
        .map_err(|_| "ffprobe took too long".to_string())?
        .map_err(|e| format!("ffprobe: {e}"))?;
    let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
    parse_probe(&v).ok_or_else(|| {
        let err = String::from_utf8_lossy(&out.stderr);
        format!("ffprobe: {}", err.lines().last().unwrap_or("no programs found").trim())
    })
}

/// The stream's teletext: ffmpeg copies the channel's subtitle and
/// teletext tracks to us; restarted once with the teletext PID added if
/// the URL leaves it out.
async fn run_stream(
    s: Arc<Session>,
    ffmpeg: PathBuf,
    ffprobe: Option<PathBuf>,
    probed: Arc<Mutex<HashMap<String, Probe>>>,
) {
    use tokio::io::AsyncReadExt;
    let mut stop = s.stop.subscribe();
    // The channel itself is on at the same time.
    let address = crate::dvb_guide::alongside(&s.url);
    let mut url = address.clone();
    let mut added = false;
    // A URL that names its PIDs (a FRITZ!Box): only the teletext ones.
    let mut narrowed = false;
    if let (Some(fp), Some(_)) = (&ffprobe, only_pids(&s.url, &[])) {
        let known = probed.lock().unwrap().get(&s.url).cloned();
        let found = match known {
            Some(p) => Ok(p),
            None => {
                // Not killed when no longer needed: it ends by itself, and
                // then gives the box its tuner back.
                let (fp, address) = (fp.clone(), address.clone());
                let asked = tokio::spawn(async move { probe(&fp, &address).await });
                tokio::select! {
                    _ = stop.changed() => return,
                    r = asked => r.unwrap_or_else(|e| Err(e.to_string())),
                }
            }
        };
        match found {
            Ok(p) if p.teletext.is_empty() => {
                tracing::info!("teletext for \"{}\": the channel's program map lists no teletext", s.name);
                probed.lock().unwrap().insert(s.url.clone(), p);
                s.set_state(State::NoTeletext, None);
                return;
            }
            Ok(p) => {
                let mut pids = vec![0, p.pmt];
                pids.extend(&p.teletext);
                if let Some(u) = only_pids(&address, &pids) {
                    tracing::info!(
                        "teletext for \"{}\": teletext on PID {:?}; asking the box for PIDs {pids:?} only",
                        s.name,
                        p.teletext
                    );
                    url = u;
                    narrowed = true;
                    added = true;
                }
                probed.lock().unwrap().insert(s.url.clone(), p);
            }
            Err(e) => tracing::info!("teletext: {}: {e}; the whole stream then", s.name),
        }
    }
    loop {
        if *stop.borrow() {
            return;
        }
        let mut child = match ffmpeg_command(&ffmpeg, &url).spawn() {
            Ok(c) => c,
            Err(e) => {
                s.set_state(State::Ended, Some(format!("ffmpeg: {e}")));
                return;
            }
        };
        let mut out = child.stdout.take().expect("piped");
        let seen = Arc::new(Mutex::new(Stderr::default()));
        let reader = tokio::spawn(read_stderr(child.stderr.take(), seen.clone()));
        let started = Instant::now();
        let mut buf = vec![0u8; 64 * 1024];
        let mut restart = false;
        loop {
            tokio::select! {
                _ = stop.changed() => {
                    leave(&mut child, &mut out).await;
                    return;
                }
                r = out.read(&mut buf) => match r {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let mut d = s.decoder.lock().unwrap();
                        d.push_ts(&buf[..n]);
                        if d.packets > 0 && s.state().0 != State::Receiving {
                            tracing::info!(
                                "teletext for \"{}\": receiving from the stream (after {:.1} s)",
                                s.name,
                                started.elapsed().as_secs_f64()
                            );
                            s.set_state(State::Receiving, None);
                        }
                    }
                },
                _ = tokio::time::sleep(Duration::from_secs(2)) => {}
            }
            let none_yet = s.decoder.lock().unwrap().packets == 0;
            if none_yet && started.elapsed() >= PID_WAIT && s.state().0 == State::Starting {
                let pids = seen.lock().unwrap().teletext.clone();
                match with_pids(&url, &pids) {
                    Some(u) if !added => {
                        tracing::info!("teletext: {}: asking the stream for PID {:?} too", s.name, pids);
                        url = u;
                        added = true;
                        restart = true;
                        leave(&mut child, &mut out).await;
                        break;
                    }
                    _ => {
                        if narrowed {
                            // The channel may have changed its PIDs.
                            probed.lock().unwrap().remove(&s.url);
                        }
                        tracing::info!(
                            "teletext for \"{}\": no teletext packets within {} s (teletext PIDs in the stream: {pids:?})",
                            s.name,
                            PID_WAIT.as_secs()
                        );
                        s.set_state(State::NoTeletext, None)
                    }
                }
            }
        }
        if restart {
            continue;
        }
        let _ = child.wait().await;
        let _ = reader.await;
        let msg = seen.lock().unwrap().error.clone();
        let msg = if msg.contains("does not contain any stream") || msg.contains("matches no streams") {
            "this channel's stream carries no teletext".to_string()
        } else if msg.is_empty() {
            "the stream ended".to_string()
        } else {
            msg
        };
        tracing::info!("teletext for \"{}\": {msg}", s.name);
        s.set_state(State::Ended, Some(msg));
        return;
    }
}

/// The teletext web site for `ch`: by its name, else by a name of the
/// guide channel it is paired with ("WDR" for a channel named otherwise);
/// with how it was found.
fn site_for(ch: &Channel, also: &[String]) -> Option<(Site, String)> {
    if let Some(s) = Site::for_channel(&ch.name) {
        return Some((s, "the channel's name".into()));
    }
    also.iter().find_map(|n| Site::for_channel(n).map(|s| (s, format!("its guide channel \"{n}\""))))
}

/// Have ffmpeg say goodbye to the box and end. What it still writes is read:
/// since version 7 it goes on for up to half a second, and with nobody
/// reading it would hang there, until it is killed without a goodbye.
async fn leave(child: &mut tokio::process::Child, out: &mut tokio::process::ChildStdout) {
    let read = async {
        let _ = tokio::io::copy(out, &mut tokio::io::sink()).await;
        std::future::pending::<()>().await
    };
    tokio::select! {
        _ = crate::recordings::end_child(child, true) => {}
        _ = read => {}
    }
}

fn ffmpeg_command(ffmpeg: &Path, url: &str) -> tokio::process::Command {
    let mut c = tokio::process::Command::new(ffmpeg);
    c.args(["-nostdin", "-hide_banner", "-nostats", "-loglevel", "level+info"])
        .args(crate::recordings::stream_timeout(url))
        .args(["-i", url, "-map", "0:s?", "-c", "copy", "-f", "mpegts", "pipe:1"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    c
}

/// What ffmpeg said: the input's teletext PIDs and its last error.
#[derive(Debug, Default)]
struct Stderr {
    teletext: Vec<u16>,
    error: String,
    output: bool,
}

impl Stderr {
    fn line(&mut self, l: &str) {
        // "[rtsp @ 0x5555] [error] message": context and level first.
        let mut body = l.trim();
        let mut error = false;
        while let Some((group, rest)) = body.strip_prefix('[').and_then(|r| r.split_once("] ")) {
            error |= group == "error" || group == "fatal";
            body = rest.trim_start();
        }
        if body.starts_with("Output #") {
            self.output = true;
        }
        if error {
            self.error = body.chars().take(200).collect();
        }
        // "Stream #0:4[0x2a](deu): Subtitle: dvb_teletext ..." (inputs only)
        if !self.output
            && body.contains("dvb_teletext")
            && let Some(rest) = body.strip_prefix("Stream #")
            && let Some(hex) = rest.split_once("[0x").and_then(|(_, r)| r.split_once(']')).map(|(h, _)| h)
            && let Ok(pid) = u16::from_str_radix(hex, 16)
            && !self.teletext.contains(&pid)
        {
            self.teletext.push(pid);
        }
    }
}

async fn read_stderr(err: Option<tokio::process::ChildStderr>, seen: Arc<Mutex<Stderr>>) {
    use tokio::io::AsyncBufReadExt;
    let Some(err) = err else { return };
    let mut lines = tokio::io::BufReader::new(err).lines();
    while let Ok(Some(l)) = lines.next_line().await {
        seen.lock().unwrap().line(&l);
    }
}

/// The URL with `pids` added to its `pids=` list (a FRITZ!Box's), if it
/// has one that lacks them.
fn with_pids(url: &str, pids: &[u16]) -> Option<String> {
    let (base, query) = url.split_once('?')?;
    let mut changed = false;
    let parts: Vec<String> = query
        .split('&')
        .map(|kv| match kv.strip_prefix("pids=") {
            Some(list) if !list.eq_ignore_ascii_case("all") => {
                let mut have: Vec<String> = list.split(',').filter(|p| !p.is_empty()).map(String::from).collect();
                for p in pids {
                    if !have.iter().any(|h| h.parse::<u16>().ok() == Some(*p)) {
                        have.push(p.to_string());
                        changed = true;
                    }
                }
                format!("pids={}", have.join(","))
            }
            _ => kv.to_string(),
        })
        .collect();
    changed.then(|| format!("{base}?{}", parts.join("&")))
}

/// Drawing a page on the TV: the canvas of the on-screen guide.
pub mod draw {
    use super::*;

    pub const WIDTH: i32 = crate::screen_guide::WIDTH;
    pub const HEIGHT: i32 = crate::screen_guide::HEIGHT;
    /// A cell; the page (40 × 25 cells) is centred.
    pub const CW: i32 = 32;
    pub const RH: i32 = 40;
    pub const X0: i32 = (WIDTH - CW * COLUMNS as i32) / 2;
    pub const Y0: i32 = (HEIGHT - RH * ROWS as i32) / 2;
    /// Glyphs as large as the cells allow (bold, slightly wide).
    const FONT: u32 = 46;

    /// How the page is shown.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
    #[serde(rename_all = "lowercase")]
    pub enum Mode {
        /// On black, over the whole picture.
        Page,
        /// Over the picture, without the black.
        Mix,
    }

    /// The teletext colours (BGR for ASS).
    pub fn colour(c: u8) -> &'static str {
        ["000000", "0000FF", "00FF00", "00FFFF", "FF0000", "FF00FF", "FFFF00", "FFFFFF"][usize::from(c & 7)]
    }

    /// The ASS events of a page.
    pub fn render(rows: &[Row], mode: Mode, reveal: bool) -> String {
        let mut out: Vec<String> = Vec::new();
        if mode == Mode::Page {
            out.push(rect(0, 0, WIDTH, HEIGHT, "000000", "00"));
        }
        for (r, row) in rows.iter().enumerate().take(ROWS) {
            let y = Y0 + r as i32 * RH;
            // Backgrounds, in runs of one colour.
            let mut c = 0;
            while c < COLUMNS {
                let bg = row[c].bg;
                let start = c;
                while c < COLUMNS && row[c].bg == bg {
                    c += 1;
                }
                let alpha = match (mode, bg) {
                    (Mode::Page, 0) => continue,
                    (Mode::Page, _) => "00",
                    (Mode::Mix, 0) => continue,
                    (Mode::Mix, _) => "40",
                };
                out.push(rect(X0 + start as i32 * CW, y, X0 + c as i32 * CW, y + RH, colour(bg), alpha));
            }
            for (col, cell) in row.iter().enumerate() {
                if cell.flags & BELOW != 0 || (cell.flags & CONCEAL != 0 && !reveal) {
                    continue;
                }
                let x = X0 + col as i32 * CW;
                let tall = cell.flags & DOUBLE != 0;
                let h = if tall { 2 * RH } else { RH };
                if let Some((mask, separated)) = prmp_teletext::page::mosaic_cells(cell.ch) {
                    if mask != 0 {
                        out.push(mosaic(x, y, h, mask, separated, colour(cell.fg)));
                    }
                    continue;
                }
                if cell.ch == ' ' {
                    continue;
                }
                let (border, scale) = (if mode == Mode::Mix { 2 } else { 0 }, if tall { 200 } else { 100 });
                out.push(format!(
                    "{{\\an5\\pos({},{})\\fs{FONT}\\b1\\fscx108\\fscy{scale}\\q2\\bord{border}\\shad0\\3c&H000000&\\1c&H{}&\\1a&H00&}}{}",
                    x + CW / 2,
                    y + h / 2,
                    colour(cell.fg),
                    esc(&cell.ch.to_string())
                ));
            }
        }
        out.join("\n")
    }

    /// A mosaic character: 2 × 3 blocks (bit 0 top left … bit 5 bottom
    /// right), separated ones with a gap.
    fn mosaic(x: i32, y: i32, h: i32, mask: u8, separated: bool, c: &str) -> String {
        let ys = [y, y + h / 3, y + 2 * h / 3, y + h];
        let xs = [x, x + CW / 2, x + CW];
        let gap = if separated { 3 } else { 0 };
        let mut path = String::new();
        for bit in 0..6 {
            if mask & (1 << bit) == 0 {
                continue;
            }
            let (cx, ry) = (bit % 2, bit / 2);
            let (x0, x1) = (xs[cx] + gap, xs[cx + 1]);
            let (y0, y1) = (ys[ry] + gap, ys[ry + 1]);
            path.push_str(&format!("m {x0} {y0} l {x1} {y0} l {x1} {y1} l {x0} {y1} "));
        }
        format!("{{\\an7\\pos(0,0)\\bord0\\shad0\\1c&H{c}&\\1a&H00&\\p1}}{}{{\\p0}}", path.trim_end())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prmp_teletext::testdata::{header, row, stream};

    fn channel(name: &str, url: &str) -> Channel {
        Channel {
            id: 7,
            number: 1,
            name: name.into(),
            url: url.into(),
            logo: None,
            group: None,
            epg_id: None,
            hidden: false,
        }
    }

    #[test]
    fn sources() {
        let t = Teletext::new(true, true, Some("/usr/bin/ffmpeg".into()), None);
        assert_eq!(t.source_for(&channel("Das Erste HD", "rtsp://x/"), &[]).unwrap(), Source::Web);
        assert_eq!(t.source_for(&channel("WDR HD Köln", "https://x/master.m3u8"), &[]).unwrap(), Source::Web);
        assert_eq!(t.source_for(&channel("ZDF HD", "rtsp://x/"), &[]).unwrap(), Source::Stream);
        // Without downloads, a site's channel falls back to its stream.
        let t = Teletext::new(true, false, Some("/usr/bin/ffmpeg".into()), None);
        assert_eq!(t.source_for(&channel("NDR FS HH HD", "rtsp://x/"), &[]).unwrap(), Source::Stream);
        assert!(matches!(t.source_for(&channel("ORF2", "https://x/a.m3u8"), &[]), Err(TtxError::NoDownloads)));
        let t = Teletext::new(true, false, None, None);
        assert!(matches!(t.source_for(&channel("Das Erste", "rtsp://x/"), &[]), Err(TtxError::NoDownloads)));
        assert!(matches!(t.source_for(&channel("ZDF", "rtsp://x/"), &[]), Err(TtxError::NoFfmpeg)));
        let t = Teletext::new(false, true, None, None);
        assert!(matches!(t.source_for(&channel("ZDF", "rtsp://x/"), &[]), Err(TtxError::Disabled)));
        // Internet streams (HLS) carry none: no second session for them.
        let t = Teletext::new(true, true, Some("/usr/bin/ffmpeg".into()), None);
        let hls = channel("ZDF", "https://zdf-hls-15.akamaized.net/hls/live/2016498/de/high/master.m3u8");
        assert!(matches!(t.source_for(&hls, &[]), Err(TtxError::NotInStream)));
        // A channel named otherwise finds its site by its guide channel
        // (0.8.24).
        let odd = channel("Lokal 7", "https://x/");
        assert_eq!(site_for(&odd, &[]), None);
        assert_eq!(site_for(&odd, &["WDR".into(), "WDR.de".into()]).map(|f| f.0), Some(Site::Wdr));
        assert!(may_carry_teletext("rtsp://192.168.178.1:554/?avm=1&freq=450&pids=0,16,17"));
        assert!(may_carry_teletext("udp://@239.0.0.1:5000"));
        assert!(may_carry_teletext("http://tvh.local:9981/stream/channel/abc"));
        assert!(!may_carry_teletext("https://example.org/live/index.m3u8?token=1"));
        assert!(!may_carry_teletext("https://example.org/live/manifest.mpd"));
    }

    #[test]
    fn only_the_teletext_pids() {
        let url = "rtsp://192.168.178.1:554/?avm=1&freq=450&bw=8&msys=dvbc&pids=0,16,17,18,20,100,101,102,104";
        assert_eq!(
            only_pids(url, &[0, 100, 104]).as_deref(),
            Some("rtsp://192.168.178.1:554/?avm=1&freq=450&bw=8&msys=dvbc&pids=0,100,104")
        );
        assert_eq!(only_pids("rtsp://x/?freq=1&pids=all", &[0]), None);
        assert_eq!(only_pids("rtsp://x/?freq=1", &[0]), None);
        let v: Value = serde_json::from_str(
            r#"{"programs": [
                {"pmt_pid": 99, "streams": []},
                {"pmt_pid": 100, "streams": [
                    {"codec_name": "mpeg2video", "id": "0x65"},
                    {"codec_name": "dvb_teletext", "id": "0x68"}]}]}"#,
        )
        .unwrap();
        assert_eq!(parse_probe(&v), Some(Probe { pmt: 100, teletext: vec![0x68] }));
        let none: Value = serde_json::from_str(
            r#"{"programs": [{"pmt_pid": 99, "streams": [{"codec_name": "h264", "id": "0x65"}]}]}"#,
        )
        .unwrap();
        assert_eq!(parse_probe(&none), Some(Probe { pmt: 99, teletext: vec![] }));
        assert_eq!(parse_probe(&json!({})), None);
    }

    #[test]
    fn pids_for_a_fritzbox_url() {
        let u = "rtsp://192.168.178.1:554/?avm=1&freq=450&pids=0,16,17,18,20,100,101";
        assert_eq!(
            with_pids(u, &[104]).unwrap(),
            "rtsp://192.168.178.1:554/?avm=1&freq=450&pids=0,16,17,18,20,100,101,104"
        );
        assert_eq!(with_pids(u, &[101]), None);
        assert_eq!(with_pids("rtsp://x/?pids=all", &[104]), None);
        assert_eq!(with_pids("udp://@239.1.1.1:5000", &[104]), None);
    }

    #[test]
    fn what_ffmpeg_says() {
        let mut s = Stderr::default();
        for l in [
            "[info] Input #0, rtsp, from 'rtsp://x/':",
            "[info]   Stream #0:0[0x65]: Video: h264 (High) ([27][0][0][0] / 0x001B), yuv420p",
            "[info]   Stream #0:3[0x68](deu): Subtitle: dvb_teletext ([6][0][0][0] / 0x0006)",
            "[info] Output #0, mpegts, to 'pipe:1':",
            "[info]   Stream #0:0[0x100](deu): Subtitle: dvb_teletext",
            "[rtsp @ 0x5555] [error] rtsp://x/: Server returned 453 Not Enough Bandwidth",
        ] {
            s.line(l);
        }
        assert_eq!(s.teletext, [0x68]);
        assert_eq!(s.error, "rtsp://x/: Server returned 453 Not Enough Bandwidth");
    }

    #[test]
    fn web_urls() {
        assert_eq!(page_in_url("/index.php?page=200"), Some(200));
        assert_eq!(page_in_url("https://www.ard-text.de/index.php?page=300&sub=2"), Some(300));
        assert_eq!(page_in_url("/index.php"), None);
    }

    /// A page from the stream, and one looked for.
    #[tokio::test]
    async fn stream_pages() {
        let t = Teletext::new(true, true, None, None);
        let s = Arc::new(Session::new(&channel("ZDF", "udp://@239.1.1.1:5000"), Source::Stream, None));
        let packets = vec![
            header(1, 0, 0, 0, "ZDFtext"),
            row(1, 1, b"Hallo"),
            header(1, 0, 1, 0, "ZDFtext"),
            header(1, 0, 2, 0, "ZDFtext"),
        ];
        s.decoder.lock().unwrap().push_ts(&stream(&packets, Some(100), 1));
        let v = t.page(&s, 100, None).await;
        assert!(v.found);
        let text: String = v.rows[1].iter().map(|c| c.ch).collect();
        assert!(text.starts_with("Hallo"));
        let w = t.page(&s, 555, None).await;
        assert!(!w.found);
        let head: String = w.rows[0].iter().map(|c| c.ch).collect();
        assert!(head.starts_with(" 555"), "{head}");
        assert_eq!(t.step(&s, 100, true).await, Some(101));
        assert_eq!(s.json()["pages"], json!([100, 101]));
        assert_eq!(v.json()["rows"].as_array().unwrap().len(), ROWS);
    }

    /// The stream through the real ffmpeg (skipped where it is missing):
    /// a file stands in for the channel.
    #[tokio::test]
    async fn through_ffmpeg() {
        let Some(ffmpeg) = crate::recordings::find_program("ffmpeg") else { return };
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("channel.ts");
        let mut packets = vec![];
        for i in 0..3u8 {
            packets.push(header(1, 0, i, 0, "ZDFtext"));
            packets.push(row(1, 1, format!("Seite {i}").as_bytes()));
        }
        packets.push(header(1, 0, 9, 0, "ZDFtext"));
        std::fs::write(&file, stream(&packets, Some(100), 1)).unwrap();
        let s = Arc::new(Session::new(&channel("ZDF", file.to_str().unwrap()), Source::Stream, None));
        tokio::time::timeout(Duration::from_secs(30), run_stream(s.clone(), ffmpeg, None, Arc::default()))
            .await
            .unwrap();
        {
            let d = s.decoder.lock().unwrap();
            assert_eq!(d.pages(), [100, 101, 102]);
            assert_eq!(d.info().initial_page, Some(100));
            let text: String = d.page(102, None).unwrap().rows[1].iter().map(|c| c.ch).collect();
            assert!(text.starts_with("Seite 2"), "{text}");
        }
        assert_eq!(s.state(), (State::Ended, Some("the stream ended".into())));
        // ffprobe finds the PMT and the teletext PID in it.
        if let Some(ffprobe) = crate::recordings::find_program("ffprobe") {
            let p = probe(&ffprobe, file.to_str().unwrap()).await.unwrap();
            assert!(!p.teletext.is_empty(), "{p:?}");
            assert_ne!(p.pmt, 0);
        }
    }

    /// The same from a box over RTSP, which has options of its own.
    #[tokio::test]
    async fn through_ffmpeg_from_a_box() {
        let Some(ffmpeg) = crate::recordings::find_program("ffmpeg") else { return };
        let packets = vec![header(1, 0, 0, 0, "ZDFtext"), row(1, 1, b"Hallo"), header(1, 0, 1, 0, "ZDFtext")];
        let ts = stream(&packets, Some(100), 1);
        let box_ = prmp_dvb::rtsp::tests::fake(ts.chunks(188 * 7).map(<[u8]>::to_vec).collect(), false);
        let s = Arc::new(Session::new(&channel("ZDF", &box_.url), Source::Stream, None));
        let run = tokio::spawn(run_stream(s.clone(), ffmpeg, None, Arc::default()));
        for _ in 0..100 {
            if s.state().0 != State::Starting {
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        assert_eq!(s.state(), (State::Receiving, None));
        assert!(s.decoder.lock().unwrap().pages().contains(&100));
        s.stop();
        tokio::time::timeout(Duration::from_secs(5), run).await.unwrap().unwrap();
        // Without stopping the channel on TV; and the tuner is given back.
        let asked = box_.requests.lock().unwrap().join("\n");
        assert!(asked.contains("DESCRIBE") && !asked.contains("avm=1"), "{asked}");
        assert!(asked.contains("TEARDOWN"), "{asked}");
    }

    /// A local server stands in for the web view: a page, a redirect.
    #[test]
    fn web_pages() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            use std::io::{Read, Write};
            for (i, s) in l.incoming().enumerate().take(2) {
                let mut s = s.unwrap();
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf);
                let r = if i == 0 {
                    let body = "<div id='page_1'><div><span class='fgy bgb'><nobr>Wetter</nobr></span></div></div>";
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                } else {
                    "HTTP/1.1 302 Found\r\nLocation: /index.php?page=200\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        .to_string()
                };
                s.write_all(r.as_bytes()).unwrap();
            }
        });
        let t = Teletext::new(true, true, None, None);
        let get = |path: &str| {
            let resp = t.agent.get(format!("http://127.0.0.1:{port}{path}")).call().unwrap();
            let status = resp.status().as_u16();
            let loc = resp.headers().get("location").map(|l| l.to_str().unwrap().to_string());
            let body = resp.into_body().read_to_string().unwrap_or_default();
            (status, loc, body)
        };
        let (status, _, body) = get("/index.php?page=170");
        assert_eq!(status, 200);
        let p = web_view("ARD Text", 170, Site::Ard.parse(&body, 170).unwrap());
        let text: String = p.rows[1][1..7].iter().map(|c| c.ch).collect();
        assert_eq!(text, "Wetter");
        assert!(p.rows[0].iter().map(|c| c.ch).collect::<String>().starts_with(" 170  ARD Text"));
        let (status, loc, _) = get("/index.php?page=199");
        assert_eq!((status, loc.as_deref().and_then(page_in_url)), (302, Some(200)));
    }

    /// Stepping on the web follows the site's links where a page has them.
    #[tokio::test]
    async fn web_steps() {
        let t = Teletext::new(true, true, None, None);
        let s =
            Arc::new(Session::new(&channel("WDR HD Köln", "rtsp://x/"), Source::Web, Site::for_channel("WDR HD Köln")));
        assert_eq!(s.site, Some(Site::Wdr));
        let mut p =
            WebPage { rows: vec![[Cell::default(); COLUMNS]; ROWS], sub: 1, subpages: 1, next: Some(215), prev: None };
        s.web.lock().unwrap().insert((210, 1), (Instant::now(), WebEntry::Page(p.clone())));
        assert_eq!(t.step(&s, 210, true).await, Some(215));
        p.prev = Some(209);
        let v = web_view("WDR Text", 210, p);
        assert_eq!(v.links[..2], [Some(209), Some(215)], "red and green");
        assert!(v.rows[0].iter().map(|c| c.ch).collect::<String>().starts_with(" 210  WDR Text"));
        assert_eq!(s.json()["site"], "WDR Text");
    }

    #[test]
    fn drawing() {
        use draw::{Mode, render};
        let mut rows = vec![[Cell::default(); COLUMNS]; ROWS];
        rows[1] = text_row(" Hallo", 3);
        rows[2][0] = Cell { ch: prmp_teletext::page::mosaic(0x7f, false), fg: 1, bg: 4, flags: 0 };
        rows[3][1] = Cell { ch: 'X', fg: 7, bg: 0, flags: CONCEAL };
        let page = render(&rows, Mode::Page, false);
        assert!(page.starts_with("{\\an7\\pos(0,0)"), "black backdrop first");
        assert!(page.contains("\\1c&H00FFFF&\\1a&H00&}H"), "yellow text");
        assert!(page.contains("\\1c&HFF0000&\\1a&H00&\\p1}m"), "blue background");
        assert!(!page.contains("}X"), "concealed");
        assert!(render(&rows, Mode::Page, true).contains("}X"));
        let mix = render(&rows, Mode::Mix, false);
        assert!(!mix.contains("\\1c&H000000&\\1a&H00&\\p1"), "no black in mix");
        assert_eq!(mix.matches("\\p1}").count(), 2, "the blue background and the mosaic");
    }
}
