//! Live TV recordings: the channel's stream stored as it arrives (MPEG-TS,
//! no transcoding), so recording costs little more than writing a file.
//! Multicast channels (udp://, rtp://, the usual IPTV) are received here;
//! others (http, HLS, rtsp) are copied by ffmpeg, or by mpv without it. Recordings are planned from the
//! guide or started now, kept within a space quota, and played like videos.
//!
//! The list is in `state_dir/recordings.db`; each recording's file in
//! `[recordings] path` has a `.json` note beside it, so the list can be
//! rebuilt from the folder (after a reinstall). At start-up, recordings
//! cut off by a restart are finished with what was written.

use crate::config::RecordingsConfig;
use crate::net::short_url;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::AsyncWriteExt;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS recordings(
    id INTEGER PRIMARY KEY,
    channel_id INTEGER NOT NULL,
    channel TEXT NOT NULL,
    title TEXT NOT NULL,
    descr TEXT,
    start INTEGER NOT NULL,
    stop INTEGER NOT NULL,
    state TEXT NOT NULL,
    file TEXT,
    bytes INTEGER NOT NULL DEFAULT 0,
    began INTEGER,
    ended INTEGER,
    error TEXT,
    resume_ms INTEGER
);";

/// Longest recording (also for "record now" without an end).
const MAX_LENGTH_S: i64 = 8 * 3600;
/// Without data this long, a recording reports a problem.
const NO_DATA: Duration = Duration::from_secs(20);
/// A stream whose file does not grow this long is opened again.
const STALLED: Duration = Duration::from_secs(60);
/// A recording smaller than this holds no programme (an error page, or the
/// HLS playlist that 0.6.12 and older stored), and is not kept.
const MIN_BYTES: u64 = 64 * 1024;
/// Attempts in a row that give (almost) nothing before a recording fails.
const MAX_FAILURES: u32 = 5;
const EMPTY: &str = "nothing usable came from the channel";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Recording {
    pub id: i64,
    pub channel_id: i64,
    pub channel: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub desc: Option<String>,
    /// Planned (unix seconds), without the extra minutes.
    pub start: i64,
    pub stop: i64,
    /// scheduled, recording, done or failed.
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub began: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume_ms: Option<i64>,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Space {
    /// Bytes all recordings take.
    pub used: u64,
    /// Free bytes on the disk.
    pub free: u64,
    pub max: u64,
    pub keep_free: u64,
}

struct Running {
    stop: tokio::sync::watch::Sender<bool>,
    bytes: Arc<AtomicU64>,
    /// Its channel comes from a box with tuners.
    from_box: bool,
}

pub struct Recorder {
    cfg: RecordingsConfig,
    dir: PathBuf,
    conn: Mutex<Connection>,
    channels: Arc<crate::tv::Channels>,
    mpv: PathBuf,
    /// ffmpeg, if installed: preferred for streams that are not multicast.
    ffmpeg: Option<PathBuf>,
    running: Mutex<HashMap<i64, Running>>,
    /// Those that waited for others to end (`max_parallel`).
    waited: Mutex<HashSet<i64>>,
    notify: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
}

fn now() -> i64 {
    crate::tv_guide::now()
}

/// Free bytes on the file system holding `dir`.
fn free_bytes(dir: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: c is a valid C string and s a valid statvfs to fill.
    (unsafe { libc::statvfs(c.as_ptr(), &mut s) } == 0).then(|| s.f_bavail as u64 * s.f_frsize as u64)
}

/// Local date and time for file names: "2026-12-08 20.15".
pub fn local_stamp(t: i64) -> String {
    let tt = t as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: tt and tm are valid; localtime_r is thread-safe.
    if unsafe { libc::localtime_r(&tt, &mut tm) }.is_null() {
        return t.to_string();
    }
    format!("{:04}-{:02}-{:02} {:02}.{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min)
}

/// A file name from a title: nothing that a file system refuses (exFAT and
/// NTFS disks more than others), not too long.
fn clean_name(s: &str) -> String {
    let s: String = s
        .chars()
        .filter(|c| *c != '?')
        .map(|c| match c {
            '"' => '\'',
            '/' | '\\' | ':' | '*' | '<' | '>' | '|' => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .take(80)
        .collect();
    s.trim().trim_matches('.').trim_end().to_string()
}

/// `udp://@239.1.2.3:5000` and friends: the group (or local address) and port.
fn udp_target(url: &str) -> Option<(std::net::Ipv4Addr, u16)> {
    let rest = url.strip_prefix("udp://").or_else(|| url.strip_prefix("rtp://"))?;
    let rest = rest.trim_start_matches('@');
    let hostport = rest.split(['/', '?']).next()?;
    let (host, port) = hostport.rsplit_once(':')?;
    let host = if host.is_empty() { std::net::Ipv4Addr::UNSPECIFIED } else { host.parse().ok()? };
    Some((host, port.parse().ok()?))
}

/// The MPEG-TS payload of a datagram: as it is, or inside RTP.
fn ts_payload(p: &[u8]) -> &[u8] {
    if p.first() == Some(&0x47) || p.len() < 12 || p[0] >> 6 != 2 {
        return p;
    }
    let cc = (p[0] & 0x0f) as usize;
    let mut off = 12 + 4 * cc;
    if p[0] & 0x10 != 0 && p.len() >= off + 4 {
        off += 4 + 4 * u16::from_be_bytes([p[off + 2], p[off + 3]]) as usize;
    }
    let mut end = p.len();
    if p[0] & 0x20 != 0 {
        end = end.saturating_sub(*p.last().unwrap_or(&0) as usize);
    }
    if off < end { &p[off..end] } else { &[] }
}

fn multicast_socket(group: std::net::Ipv4Addr, port: u16) -> std::io::Result<tokio::net::UdpSocket> {
    use socket2::{Domain, Protocol, Socket, Type};
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    // mpv may watch the same channel: share the port.
    s.set_reuse_address(true)?;
    s.set_reuse_port(true)?;
    s.set_recv_buffer_size(4 << 20)?;
    let bind = if group.is_multicast() { group } else { std::net::Ipv4Addr::UNSPECIFIED };
    s.bind(&std::net::SocketAddrV4::new(bind, port).into())?;
    if group.is_multicast() {
        s.join_multicast_v4(&group, &std::net::Ipv4Addr::UNSPECIFIED)?;
    }
    s.set_nonblocking(true)?;
    tokio::net::UdpSocket::from_std(s.into())
}

impl Recorder {
    pub fn open(
        cfg: &RecordingsConfig,
        state_dir: &Path,
        channels: Arc<crate::tv::Channels>,
        mpv: PathBuf,
    ) -> anyhow::Result<Option<Arc<Self>>> {
        let Some(dir) = cfg.dir().cloned() else { return Ok(None) };
        std::fs::create_dir_all(&dir).map_err(|e| anyhow::anyhow!("recordings folder {}: {e}", dir.display()))?;
        let conn = Connection::open(state_dir.join("recordings.db"))?;
        conn.execute_batch(SCHEMA)?;
        let r = Recorder {
            cfg: cfg.clone(),
            dir,
            conn: Mutex::new(conn),
            channels,
            mpv,
            ffmpeg: find_program("ffmpeg"),
            running: Mutex::default(),
            waited: Mutex::default(),
            notify: Mutex::default(),
        };
        r.finish_interrupted()?;
        r.adopt_files()?;
        r.drop_empty()?;
        Ok(Some(Arc::new(r)))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn set_notify(&self, f: impl Fn() + Send + Sync + 'static) {
        *self.notify.lock().unwrap() = Some(Box::new(f));
    }

    fn changed(&self) {
        if let Some(f) = &*self.notify.lock().unwrap() {
            f();
        }
    }

    /// Recordings interrupted by a restart: what was written is kept.
    fn finish_interrupted(&self) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        let rows: Vec<(i64, Option<String>)> = conn
            .prepare("SELECT id, file FROM recordings WHERE state = 'recording'")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (id, file) in rows {
            let path = file.map(|f| self.dir.join(f));
            if let Some(p) = &path {
                let part = p.with_extension("ts.part");
                if let (Ok(mut src), Ok(mut dst)) =
                    (std::fs::File::open(&part), std::fs::OpenOptions::new().append(true).create(true).open(p))
                {
                    let _ = std::io::copy(&mut src, &mut dst);
                }
                let _ = std::fs::remove_file(&part);
            }
            let n = path.and_then(|p| std::fs::metadata(p).ok()).map(|m| m.len()).unwrap_or(0);
            conn.execute(
                "UPDATE recordings SET state = 'done', bytes = ?2, ended = ?3, error = 'interrupted (prmpd restarted)' WHERE id = ?1",
                params![id, n as i64, now()],
            )?;
        }
        Ok(())
    }

    /// Finished recordings too small to hold a programme (0.6.12 and older
    /// stored only the playlist of HLS channels, about 1 kB): their files
    /// are removed and they are listed as failed.
    fn drop_empty(&self) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        let rows: Vec<(i64, String)> = conn
            .prepare("SELECT id, file FROM recordings WHERE state = 'done' AND file IS NOT NULL")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (id, file) in rows {
            let path = self.dir.join(&file);
            let Ok(md) = std::fs::metadata(&path) else { continue };
            if md.len() >= MIN_BYTES {
                continue;
            }
            tracing::info!("recordings: removing {} ({} bytes, no programme)", path.display(), md.len());
            remove_files(&self.dir, &file);
            conn.execute(
                "UPDATE recordings SET state = 'failed', file = NULL, bytes = 0, error = ?2 WHERE id = ?1",
                params![id, EMPTY],
            )?;
        }
        Ok(())
    }

    /// Recordings in the folder that the database does not know (after a
    /// reinstall): listed again from their `.json` notes.
    fn adopt_files(&self) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        let Ok(rd) = std::fs::read_dir(&self.dir) else { return Ok(()) };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.ends_with(".ts") {
                continue;
            }
            let known: bool = conn.prepare("SELECT 1 FROM recordings WHERE file = ?1")?.exists([&name])?;
            if known {
                continue;
            }
            let note: serde_json::Value = std::fs::read(self.dir.join(format!("{name}.json")))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default();
            let md = e.metadata()?;
            let s = |k: &str| note[k].as_str().map(str::to_string);
            let i = |k: &str| note[k].as_i64();
            let mtime = md
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64);
            conn.execute(
                "INSERT INTO recordings(channel_id, channel, title, descr, start, stop, state, file, bytes, began, ended)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, 'done', ?7, ?8, ?5, ?6)",
                params![
                    i("channel_id").unwrap_or(0),
                    s("channel").unwrap_or_default(),
                    s("title").unwrap_or_else(|| name.trim_end_matches(".ts").to_string()),
                    s("desc"),
                    i("start").or(mtime).unwrap_or(0),
                    i("stop").or(mtime).unwrap_or(0),
                    name,
                    md.len() as i64
                ],
            )?;
        }
        Ok(())
    }

    fn row(r: &rusqlite::Row) -> rusqlite::Result<Recording> {
        Ok(Recording {
            id: r.get(0)?,
            channel_id: r.get(1)?,
            channel: r.get(2)?,
            title: r.get(3)?,
            desc: r.get(4)?,
            start: r.get(5)?,
            stop: r.get(6)?,
            state: r.get(7)?,
            file: r.get(8)?,
            bytes: r.get::<_, i64>(9)? as u64,
            began: r.get(10)?,
            ended: r.get(11)?,
            error: r.get(12)?,
            resume_ms: r.get(13)?,
        })
    }

    const COLS: &'static str =
        "id, channel_id, channel, title, descr, start, stop, state, file, bytes, began, ended, error, resume_ms";

    pub fn list(&self) -> anyhow::Result<Vec<Recording>> {
        let conn = self.conn.lock().unwrap();
        let mut q = conn.prepare(&format!("SELECT {} FROM recordings ORDER BY start DESC, id DESC", Self::COLS))?;
        let mut list = q.query_map([], Self::row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        self.count(&mut list);
        Ok(list)
    }

    pub fn get(&self, id: i64) -> anyhow::Result<Option<Recording>> {
        let conn = self.conn.lock().unwrap();
        let mut r = conn
            .query_row(&format!("SELECT {} FROM recordings WHERE id = ?1", Self::COLS), [id], Self::row)
            .optional()?;
        self.count(r.as_mut_slice());
        Ok(r)
    }

    /// What the running ones have written so far.
    fn count(&self, list: &mut [Recording]) {
        let running = self.running.lock().unwrap();
        for r in list {
            if let Some(run) = running.get(&r.id) {
                r.bytes = run.bytes.load(Ordering::Relaxed);
            }
        }
    }

    pub fn path(&self, r: &Recording) -> Option<PathBuf> {
        r.file.as_ref().map(|f| self.dir.join(f))
    }

    pub fn space(&self) -> Space {
        let used = std::fs::read_dir(&self.dir)
            .map(|rd| rd.flatten().filter_map(|e| e.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum())
            .unwrap_or(0);
        Space {
            used,
            free: free_bytes(&self.dir).unwrap_or(0),
            max: self.cfg.max_gb * 1_000_000_000,
            keep_free: self.cfg.keep_free_gb * 1_000_000_000,
        }
    }

    /// Why a recording cannot run now (space), if so.
    fn space_problem(&self) -> Option<String> {
        let s = self.space();
        if s.free < s.keep_free {
            return Some(format!("less than {} GB free on the disk", self.cfg.keep_free_gb));
        }
        if s.max > 0 && s.used >= s.max {
            return Some(format!("the recordings take their quota of {} GB", self.cfg.max_gb));
        }
        None
    }

    /// Plan a recording of channel `channel_id` from `start` to `stop`
    /// (unix seconds; start in the past: from now).
    pub fn add(
        &self,
        channel_id: i64,
        start: i64,
        stop: i64,
        title: Option<String>,
        desc: Option<String>,
    ) -> anyhow::Result<Recording> {
        let channel = self
            .channels
            .list()?
            .into_iter()
            .find(|c| c.id == channel_id)
            .ok_or_else(|| anyhow::anyhow!("no such channel"))?;
        let at = now();
        let start = start.max(at - 60);
        anyhow::ensure!(stop > start && stop > at, "the programme is over");
        anyhow::ensure!(stop - start <= MAX_LENGTH_S, "at most {} hours", MAX_LENGTH_S / 3600);
        let title = title.map(|t| t.trim().chars().take(200).collect::<String>()).filter(|t| !t.is_empty());
        let title = title.unwrap_or_else(|| channel.name.clone());
        let desc = desc.map(|d| d.chars().take(4000).collect::<String>());
        let id = {
            let conn = self.conn.lock().unwrap();
            // The same programme twice: keep the first. One that is on
            // starts "now", so its end tells (0.8.57).
            let dup: Option<i64> = conn
                .query_row(
                    "SELECT id FROM recordings WHERE channel_id = ?1 AND (start = ?2 OR stop = ?3)
                     AND state IN ('scheduled', 'recording')",
                    params![channel_id, start, stop],
                    |r| r.get(0),
                )
                .optional()?;
            match dup {
                Some(id) => id,
                None => {
                    conn.execute(
                        "INSERT INTO recordings(channel_id, channel, title, descr, start, stop, state) VALUES(?1, ?2, ?3, ?4, ?5, ?6, 'scheduled')",
                        params![channel_id, channel.name, title, desc, start, stop],
                    )?;
                    conn.last_insert_rowid()
                }
            }
        };
        self.changed();
        self.get(id)?.ok_or_else(|| anyhow::anyhow!("lost"))
    }

    /// Stop a running recording now (it is kept) or cancel a planned one.
    pub fn stop(&self, id: i64) -> anyhow::Result<()> {
        if let Some(run) = self.running.lock().unwrap().get(&id) {
            let _ = run.stop.send(true);
            return Ok(());
        }
        self.conn.lock().unwrap().execute("DELETE FROM recordings WHERE id = ?1 AND state = 'scheduled'", [id])?;
        self.changed();
        Ok(())
    }

    /// Remove a recording and its file.
    pub fn delete(&self, id: i64) -> anyhow::Result<bool> {
        let Some(r) = self.get(id)? else { return Ok(false) };
        anyhow::ensure!(r.state != "recording", "stop the recording first");
        if let Some(f) = &r.file {
            remove_files(&self.dir, f);
        }
        self.conn.lock().unwrap().execute("DELETE FROM recordings WHERE id = ?1", [id])?;
        self.changed();
        Ok(true)
    }

    pub fn set_resume(&self, id: i64, ms: Option<i64>) {
        let _ =
            self.conn.lock().unwrap().execute("UPDATE recordings SET resume_ms = ?2 WHERE id = ?1", params![id, ms]);
    }

    fn set_state(&self, id: i64, state: &str, error: Option<&str>) {
        let _ = self.conn.lock().unwrap().execute(
            "UPDATE recordings SET state = ?2, error = coalesce(?3, error) WHERE id = ?1",
            params![id, state, error],
        );
        self.changed();
    }

    /// Whether a recording gets its channel from a box with tuners now.
    pub fn at_box(&self) -> bool {
        self.running.lock().unwrap().values().any(|r| r.from_box)
    }

    /// Start planned recordings when due, end running ones, watch the space.
    pub async fn run(self: Arc<Self>) {
        let mut tick = tokio::time::interval(Duration::from_secs(2));
        loop {
            tick.tick().await;
            if let Err(e) = self.step() {
                tracing::warn!("recordings: {e}");
            }
        }
    }

    fn step(self: &Arc<Self>) -> anyhow::Result<()> {
        let at = now();
        let early = self.cfg.start_early_minutes as i64 * 60;
        let late = self.cfg.end_late_minutes as i64 * 60;
        let due: Vec<Recording> = {
            let conn = self.conn.lock().unwrap();
            let mut q = conn.prepare(&format!(
                "SELECT {} FROM recordings WHERE state = 'scheduled' AND start - ?1 <= ?2 ORDER BY start",
                Self::COLS
            ))?;
            q.query_map(params![early, at], Self::row)?.collect::<rusqlite::Result<Vec<_>>>()?
        };
        for r in due {
            if at >= r.stop + late {
                let why = match self.waited.lock().unwrap().remove(&r.id) {
                    true => format!(
                        "missed: as many recordings as are allowed at the same time ([recordings] max_parallel = {}) were running",
                        self.cfg.max_parallel
                    ),
                    false => "missed (prmpd was not running)".into(),
                };
                self.set_state(r.id, "failed", Some(&why));
                continue;
            }
            if self.running.lock().unwrap().len() >= self.cfg.max_parallel.max(1) {
                // It waits for one to end while the programme lasts.
                if self.waited.lock().unwrap().insert(r.id) {
                    tracing::warn!("recordings: \"{}\" waits: {} are running", r.title, self.cfg.max_parallel);
                }
                continue;
            }
            if let Some(why) = self.space_problem() {
                self.set_state(r.id, "failed", Some(&why));
                continue;
            }
            self.start(r)?;
        }
        // Space running out: stop everything.
        if !self.running.lock().unwrap().is_empty()
            && let Some(why) = self.space_problem()
        {
            tracing::warn!("recordings: {why}; stopping");
            let ids: Vec<i64> = self.running.lock().unwrap().keys().copied().collect();
            for id in ids {
                self.set_state(id, "recording", Some(&why));
                let _ = self.stop(id);
            }
        }
        Ok(())
    }

    fn start(self: &Arc<Self>, r: Recording) -> anyhow::Result<()> {
        let channel = self.channels.list()?.into_iter().find(|c| c.id == r.channel_id);
        let Some(channel) = channel else {
            self.set_state(r.id, "failed", Some("the channel is gone"));
            return Ok(());
        };
        let mut file = format!("{} {} - {}.ts", local_stamp(r.start), clean_name(&r.channel), clean_name(&r.title));
        if self.dir.join(&file).exists() {
            file =
                format!("{} {} - {} ({}).ts", local_stamp(r.start), clean_name(&r.channel), clean_name(&r.title), r.id);
        }
        let path = self.dir.join(&file);
        let note = serde_json::json!({"channel_id": r.channel_id, "channel": r.channel, "title": r.title,
                                      "desc": r.desc, "start": r.start, "stop": r.stop, "url": channel.url});
        let _ = crate::files::write_json(&self.dir.join(format!("{file}.json")), &note, crate::files::Keep::Settings);
        self.conn.lock().unwrap().execute(
            "UPDATE recordings SET state = 'recording', file = ?2, began = ?3, error = NULL WHERE id = ?1",
            params![r.id, file, now()],
        )?;
        let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
        let bytes = Arc::new(AtomicU64::new(0));
        self.running.lock().unwrap().insert(
            r.id,
            Running { stop: stop_tx, bytes: bytes.clone(), from_box: crate::dvb_guide::from_box(&channel.url) },
        );
        tracing::info!("recording \"{}\" on {} to {}", r.title, r.channel, path.display());
        self.changed();
        let me = self.clone();
        let end = r.stop + self.cfg.end_late_minutes as i64 * 60;
        tokio::spawn(async move {
            let result = me.capture(&channel.url, &path, end, stop_rx, bytes.clone()).await;
            let n = bytes.load(Ordering::Relaxed);
            me.running.lock().unwrap().remove(&r.id);
            let usable = n >= MIN_BYTES;
            let (state, error) = match result {
                Ok(()) if usable => ("done", None),
                Ok(()) => ("failed", Some(EMPTY.to_string())),
                Err(e) if usable => ("done", Some(e.to_string())),
                Err(e) => ("failed", Some(e.to_string())),
            };
            if !usable {
                remove_files(&me.dir, &file);
            }
            match &error {
                Some(e) => tracing::warn!("recording \"{}\": {state}, {} MB: {e}", r.title, n / 1_000_000),
                None => tracing::info!("recording \"{}\": {state}, {} MB", r.title, n / 1_000_000),
            }
            let _ = me.conn.lock().unwrap().execute(
                "UPDATE recordings SET state = ?2, bytes = ?3, ended = ?4, error = coalesce(?5, error),
                 file = CASE WHEN ?6 THEN file ELSE NULL END WHERE id = ?1",
                params![r.id, state, if usable { n as i64 } else { 0 }, now(), error, usable],
            );
            me.changed();
        });
        Ok(())
    }

    /// Store the stream until `end` (unix seconds) or a stop.
    async fn capture(
        &self,
        url: &str,
        path: &Path,
        end: i64,
        mut stop: tokio::sync::watch::Receiver<bool>,
        bytes: Arc<AtomicU64>,
    ) -> anyhow::Result<()> {
        let until = tokio::time::Instant::now() + Duration::from_secs((end - now()).max(1) as u64);
        if let Some((group, port)) = udp_target(url) {
            let sock = multicast_socket(group, port)?;
            let file = tokio::fs::File::create(path).await?;
            let mut out = tokio::io::BufWriter::with_capacity(1 << 20, file);
            let mut buf = vec![0u8; 65536];
            let mut quiet_since = tokio::time::Instant::now();
            let mut warned = false;
            loop {
                tokio::select! {
                    _ = tokio::time::sleep_until(until) => break,
                    _ = stop.changed() => break,
                    r = tokio::time::timeout(Duration::from_secs(2), sock.recv(&mut buf)) => match r {
                        Ok(Ok(n)) => {
                            let ts = ts_payload(&buf[..n]);
                            out.write_all(ts).await?;
                            bytes.fetch_add(ts.len() as u64, Ordering::Relaxed);
                            quiet_since = tokio::time::Instant::now();
                        }
                        Ok(Err(e)) => return Err(e.into()),
                        Err(_) => {
                            if !warned && quiet_since.elapsed() > NO_DATA {
                                tracing::warn!("recording {}: no data for {} s", short_url(url), NO_DATA.as_secs());
                                warned = true;
                            }
                        }
                    },
                }
            }
            out.flush().await?;
            return Ok(());
        }
        copy_stream(self.ffmpeg.as_deref(), &self.mpv, url, path, until, stop, bytes).await
    }
}

/// Streams that are not multicast (http, HLS, rtsp): ffmpeg copies them
/// as they come, or mpv where ffmpeg is not installed. A stream that
/// breaks off or stalls is opened again while the programme lasts; the
/// pieces are appended (MPEG-TS files can be joined).
async fn copy_stream(
    ffmpeg: Option<&Path>,
    mpv: &Path,
    url: &str,
    path: &Path,
    until: tokio::time::Instant,
    mut stop: tokio::sync::watch::Receiver<bool>,
    bytes: Arc<AtomicU64>,
) -> anyhow::Result<()> {
    use tokio::time::Instant;
    let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    // Without stopping the channel on TV.
    let url = &crate::dvb_guide::alongside(url);
    let name = short_url(url);
    let part = path.with_extension("ts.part");
    let mut failures = 0u32;
    let mut tracks = Tracks { usable: true, subtitles: true };
    let mut breaks = 0u32;
    let mut last_error: String;
    loop {
        // The first piece goes into the file itself (it can be watched
        // while it grows), later ones into a part appended at its end.
        let target = if size(path) == 0 { path } else { part.as_path() };
        let _ = std::fs::remove_file(&part);
        let base = if target == path { 0 } else { size(path) };
        let mut child = copier(ffmpeg, mpv, url, target, tracks)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let errors = last_lines(child.stderr.take());
        let mut tick = tokio::time::interval(Duration::from_secs(2));
        let (mut grown, mut last) = (Instant::now(), 0u64);
        // None: the time is up or the recording was stopped.
        let ended = loop {
            tokio::select! {
                _ = tokio::time::sleep_until(until) => break None,
                _ = stop.changed() => break None,
                st = child.wait() => break Some(st.map(|s| s.to_string()).unwrap_or_else(|e| e.to_string())),
                _ = tick.tick() => {
                    let n = size(target);
                    bytes.store(base + n, Ordering::Relaxed);
                    if n != last {
                        (grown, last) = (Instant::now(), n);
                    } else if grown.elapsed() > STALLED {
                        break Some(format!("no data for {} s", STALLED.as_secs()));
                    }
                }
            }
        };
        if let Ok(Some(_)) = child.try_wait() {
        } else {
            end_child(&mut child, ffmpeg.is_some()).await;
        }
        let got = size(target);
        if target != path {
            append(&part, path).await?;
        }
        bytes.store(size(path), Ordering::Relaxed);
        let Some(why) = ended else { return Ok(()) };
        // The stream ended before the programme did.
        let said = errors.await.unwrap_or_default();
        let msg = telling(&said);
        if ffmpeg.is_some() && got == 0 {
            if tracks.usable && said.iter().any(|l| l.contains("matches no streams")) {
                tracing::info!("recording {name}: no sound track sends anything");
                tracks.usable = false;
                continue;
            }
            tracks.usable = true;
            if tracks.subtitles && said.iter().any(|l| unsupported_subtitles(l)) {
                tracing::info!("recording {name}: without subtitles ({msg})");
                tracks.subtitles = false;
                continue;
            }
        }
        last_error = if msg.is_empty() { why } else { format!("{why}: {msg}") };
        tracing::warn!("recording {name}: the stream ended early ({last_error})");
        breaks += 1;
        failures = if got < MIN_BYTES { failures + 1 } else { 0 };
        if failures >= MAX_FAILURES {
            anyhow::bail!("the channel's stream could not be recorded ({last_error})");
        }
        let wait = Duration::from_secs((5 * failures.max(1) as u64).min(30));
        if Instant::now() + wait + Duration::from_secs(5) >= until {
            break;
        }
        tokio::select! {
            _ = tokio::time::sleep(wait) => {}
            _ = stop.changed() => break,
        }
    }
    let times = if breaks == 1 { "once".to_string() } else { format!("{breaks} times") };
    anyhow::ensure!(breaks == 0, "the stream broke off {times} ({last_error})");
    Ok(())
}

/// How ffmpeg and ffprobe are told to give up on a stream that sends
/// nothing for 15 s. Their RTSP input has an option of its own and refuses
/// the general one ("Option not found"; up to 0.8.48 no channel of a
/// FRITZ!Box could be recorded).
pub fn stream_timeout(url: &str) -> [&'static str; 2] {
    let rtsp = url.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("rtsp://"));
    [if rtsp { "-timeout" } else { "-rw_timeout" }, "15000000"]
}

/// Which tracks ffmpeg copies.
#[derive(Debug, Clone, Copy)]
struct Tracks {
    /// Only sound tracks that send something. A DVB channel announces some
    /// that do not (audio description between programmes, a track not asked
    /// for from the box), and with one of these ffmpeg writes no file at
    /// all. False: all tracks, for a stream without any such sound.
    usable: bool,
    /// Subtitles that MPEG-TS cannot hold (text, as in HLS or Matroska) can
    /// make ffmpeg give up at once: then without them.
    subtitles: bool,
}

/// The program that stores a stream as MPEG-TS in `file`.
fn copier(ffmpeg: Option<&Path>, mpv: &Path, url: &str, file: &Path, tracks: Tracks) -> tokio::process::Command {
    match ffmpeg {
        // All programmes, video, audio and subtitle tracks, copied as they are.
        Some(ffmpeg) => {
            let mut c = tokio::process::Command::new(ffmpeg);
            c.args(["-nostdin", "-hide_banner", "-loglevel", "error"]).args(stream_timeout(url)).args(["-i", url]);
            if tracks.usable {
                c.args(["-map", "0:v?", "-map", "0:a:u", "-map", "0:s?"]);
            } else {
                c.args(["-map", "0"]);
            }
            c.args(["-dn", "-ignore_unknown"]);
            if !tracks.subtitles {
                c.arg("-sn");
            }
            c.args(["-c", "copy", "-f", "mpegts", "-y"]).arg(file);
            c
        }
        // mpv stores what it plays (the chosen audio track); of the picture
        // only key frames are decoded (none at all and mpv misses the end of
        // the stream). Not --stream-dump: for HLS that is the playlist.
        None => {
            let mut c = tokio::process::Command::new(mpv);
            c.args(["--no-config", "--really-quiet", "--vo=null", "--ao=null", "--vd-lavc-skipframe=nonkey"])
                .arg(format!("--rtsp-transport={}", crate::video::mpv::RTSP_TRANSPORT))
                .arg(format!("--stream-record={}", file.display()))
                .arg("--")
                .arg(url);
            c
        }
    }
}

/// ffmpeg's complaint about a subtitle track MPEG-TS cannot hold.
fn unsupported_subtitles(msg: &str) -> bool {
    let m = msg.to_ascii_lowercase();
    m.contains("subtitle")
        || m.contains("could not find tag for codec")
        || m.contains("not currently supported in container")
        || ["subrip", "webvtt", "mov_text", "ass", "ttml"].iter().any(|c| m.contains(c))
}

/// The last lines a child writes to stderr (read until it closes).
fn last_lines(err: Option<tokio::process::ChildStderr>) -> tokio::task::JoinHandle<Vec<String>> {
    tokio::spawn(async move {
        use tokio::io::AsyncBufReadExt;
        let mut last = Vec::new();
        let Some(err) = err else { return last };
        let mut lines = tokio::io::BufReader::new(err).lines();
        while let Ok(Some(l)) = lines.next_line().await {
            // ffmpeg 8 and later say the first for `0:a:u`: not an error.
            // The second stands for a line that is there already.
            let l = l.trim();
            if !l.is_empty() && !l.starts_with("Parsed '") && !l.starts_with("Last message repeated") {
                if last.len() == 12 {
                    last.remove(0);
                }
                last.push(l.chars().take(200).collect());
            }
        }
        last
    })
}

/// The line that says most about a failure: ffmpeg's last ones only repeat
/// that the input or output could not be opened.
fn telling(said: &[String]) -> String {
    let general = ["Error opening input", "Error opening output", "Error parsing options for", "Conversion failed"];
    // "[in#0 @ 0x7f55] Error opening input: …": without the module.
    let bare = |l: &String| match l.split_once(" @ 0x").and_then(|(_, r)| r.split_once("] ")) {
        Some((_, text)) => text.to_string(),
        None => l.clone(),
    };
    let lines: Vec<String> = said.iter().map(bare).collect();
    lines.iter().rev().find(|l| !general.iter().any(|g| l.starts_with(g))).or(lines.last()).cloned().unwrap_or_default()
}

/// Ask the copier to finish its file and leave the server (ffmpeg: SIGINT,
/// mpv: SIGTERM), then kill it.
pub(crate) async fn end_child(child: &mut tokio::process::Child, ffmpeg: bool) {
    if let Some(pid) = child.id() {
        // SAFETY: plain signal to our own child.
        unsafe { libc::kill(pid as libc::pid_t, if ffmpeg { libc::SIGINT } else { libc::SIGTERM }) };
        if tokio::time::timeout(Duration::from_secs(5), child.wait()).await.is_ok() {
            return;
        }
    }
    let _ = child.kill().await;
}

/// Append `part` to `file` and remove it.
async fn append(part: &Path, file: &Path) -> anyhow::Result<()> {
    if let Ok(mut src) = tokio::fs::File::open(part).await {
        let mut dst = tokio::fs::OpenOptions::new().append(true).create(true).open(file).await?;
        tokio::io::copy(&mut src, &mut dst).await?;
        dst.flush().await?;
    }
    let _ = tokio::fs::remove_file(part).await;
    Ok(())
}

/// Remove a recording's file, its note and a leftover part.
fn remove_files(dir: &Path, file: &str) {
    for name in [file.to_string(), format!("{file}.json"), format!("{file}.part")] {
        let _ = std::fs::remove_file(dir.join(name));
    }
}

/// A program on the PATH.
pub(crate) fn find_program(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_and_payloads() {
        assert_eq!(udp_target("udp://@239.77.0.1:5000"), Some(("239.77.0.1".parse().unwrap(), 5000)));
        assert_eq!(udp_target("rtp://239.1.1.1:1234?x"), Some(("239.1.1.1".parse().unwrap(), 1234)));
        assert_eq!(udp_target("udp://@:5000"), Some((std::net::Ipv4Addr::UNSPECIFIED, 5000)));
        assert_eq!(udp_target("http://x/y"), None);
        let ts = [0x47u8, 1, 2, 3];
        assert_eq!(ts_payload(&ts), &ts);
        // RTP: version 2, one CSRC, then the TS packet.
        let mut rtp = vec![0x81, 33, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 9, 9, 9, 9];
        rtp.extend_from_slice(&ts);
        assert_eq!(ts_payload(&rtp), &ts);
        assert_eq!(clean_name("a/b: c\n"), "a-b- c-");
        assert_eq!(clean_name("Wer? Was? \"Wo\"?"), "Wer Was 'Wo'");
        assert_eq!(clean_name("...und dann..."), "und dann");
    }

    #[tokio::test]
    async fn record_udp() {
        let dir = tempfile::tempdir().unwrap();
        let channels = Arc::new(crate::tv::Channels::open(dir.path(), &dir.path().join("tv")).unwrap());
        // A "channel" on a local UDP port.
        let port = {
            let s = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
            s.local_addr().unwrap().port()
        };
        let url = format!("udp://@127.0.0.1:{port}");
        let (e, skipped) = crate::tv::parse_m3u(&format!("#EXTM3U\n#EXTINF:-1,Test\n{url}\n"));
        channels.import(&e, skipped, crate::tv::ImportMode::Replace).unwrap();
        let ch = channels.list().unwrap()[0].clone();
        let cfg = RecordingsConfig {
            enabled: true,
            path: Some(dir.path().join("rec")),
            keep_free_gb: 0,
            max_gb: 0,
            ..Default::default()
        };
        let rec = Recorder::open(&cfg, dir.path(), channels, "mpv".into()).unwrap().unwrap();
        let r = rec.add(ch.id, now() - 10, now() + 60, Some("News".into()), None).unwrap();
        assert_eq!(r.state, "scheduled");
        rec.step().unwrap();
        assert_eq!(rec.get(r.id).unwrap().unwrap().state, "recording");
        // The same programme asked for again a little later.
        assert_eq!(rec.add(ch.id, now(), r.stop, None, None).unwrap().id, r.id);
        let tx = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        for _ in 0..100 {
            tx.send_to(&[0x47; 188 * 7], ("127.0.0.1", port)).unwrap();
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        rec.stop(r.id).unwrap();
        for _ in 0..100 {
            if rec.get(r.id).unwrap().unwrap().state != "recording" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let done = rec.get(r.id).unwrap().unwrap();
        assert_eq!(done.state, "done", "{done:?}");
        assert!(done.bytes > 0 && done.bytes.is_multiple_of(188));
        let file = rec.path(&done).unwrap();
        assert_eq!(std::fs::metadata(&file).unwrap().len(), done.bytes);
        // After a reinstall the folder's recordings are listed again.
        std::fs::remove_file(dir.path().join("recordings.db")).unwrap();
        let again = Recorder::open(&cfg, dir.path(), rec.channels.clone(), "mpv".into()).unwrap().unwrap();
        let list = again.list().unwrap();
        assert_eq!((list.len(), list[0].title.as_str()), (1, "News"));
        assert!(again.delete(list[0].id).unwrap());
        assert!(!file.exists());
    }

    /// HLS (a playlist and its segments) is stored as video, not as the
    /// playlist; by ffmpeg and by mpv, where installed.
    #[tokio::test]
    async fn record_hls() {
        let Some(ffmpeg) = find_program("ffmpeg") else {
            eprintln!("ffmpeg not installed; skipped");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let ok = std::process::Command::new(&ffmpeg)
            .args(["-loglevel", "error", "-f", "lavfi", "-i", "testsrc=size=640x360:rate=25:duration=6"])
            .args(["-f", "lavfi", "-i", "sine=f=440:duration=6", "-c:v", "mpeg2video", "-b:v", "2M", "-c:a", "mp2"])
            .args(["-f", "hls", "-hls_time", "2", "-hls_playlist_type", "vod"])
            .arg(dir.path().join("live.m3u8"))
            .status()
            .unwrap();
        assert!(ok.success());
        let url = dir.path().join("live.m3u8").display().to_string();
        let mut tools = vec![Some(ffmpeg.as_path())];
        let mpv = find_program("mpv");
        if mpv.is_some() {
            tools.push(None);
        }
        for tool in tools {
            let out = dir.path().join(format!("rec-{}.ts", tool.is_some()));
            let (_tx, rx) = tokio::sync::watch::channel(false);
            let bytes = Arc::new(AtomicU64::new(0));
            let until = tokio::time::Instant::now() + Duration::from_secs(12);
            let mpv = mpv.clone().unwrap_or_else(|| "mpv".into());
            // The stream ends before the programme: noted, the file is kept.
            let r = copy_stream(tool, &mpv, &url, &out, until, rx, bytes.clone()).await;
            let n = std::fs::metadata(&out).unwrap().len();
            assert!(n >= MIN_BYTES, "{tool:?}: {n} bytes, {r:?}");
            assert_eq!(bytes.load(Ordering::Relaxed), n);
            assert_eq!(std::fs::read(&out).unwrap()[0], 0x47, "{tool:?}: not MPEG-TS");
            assert!(r.as_ref().is_err_and(|e| e.to_string().contains("broke off")), "{tool:?}: {r:?}");
            assert!(!out.with_extension("ts.part").exists());
        }
    }

    /// A channel of a FRITZ!Box (RTSP) that announces a sound track which
    /// sends nothing; and what is said when the box has no free tuner.
    #[tokio::test]
    async fn record_rtsp() {
        let (Some(ffmpeg), Some(ffprobe)) = (find_program("ffmpeg"), find_program("ffprobe")) else {
            eprintln!("ffmpeg not installed; skipped");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let clip = dir.path().join("clip.ts");
        let ok = std::process::Command::new(&ffmpeg)
            .args(["-loglevel", "error", "-f", "lavfi", "-i", "testsrc=size=640x360:rate=25:duration=12"])
            .args(["-f", "lavfi", "-i", "sine=f=440:duration=12", "-map", "0", "-map", "1", "-map", "1"])
            .args(["-c:v", "mpeg2video", "-b:v", "2M", "-c:a:0", "mp2", "-c:a:1", "ac3", "-f", "mpegts"])
            .arg(&clip)
            .status()
            .unwrap();
        assert!(ok.success());
        // The second sound track (PID 0x102) stays in the programme map only.
        let ts = std::fs::read(&clip).unwrap();
        let sent: Vec<u8> = ts.chunks(188).filter(|p| (p[1] & 0x1f, p[2]) != (1, 2)).flatten().copied().collect();
        assert!(sent.len() < ts.len());
        let data: Vec<Vec<u8>> = sent.chunks(188 * 7).map(<[u8]>::to_vec).collect();
        let run = |refuse: bool, secs: u64, name: &str| {
            let box_ = prmp_dvb::rtsp::tests::fake(data.clone(), refuse);
            let (ffmpeg, out) = (ffmpeg.clone(), dir.path().join(name));
            async move {
                let (_tx, rx) = tokio::sync::watch::channel(false);
                let until = tokio::time::Instant::now() + Duration::from_secs(secs);
                let r = copy_stream(Some(&ffmpeg), Path::new("mpv"), &box_.url, &out, until, rx, Arc::default()).await;
                // Without stopping the channel on TV.
                assert!(box_.url.contains("avm=1"));
                let asked = box_.requests.lock().unwrap().join("\n");
                assert!(asked.contains("DESCRIBE") && !asked.contains("avm=1"), "{asked}");
                (r, out)
            }
        };
        let ((r, out), (refused, _)) = tokio::join!(run(false, 9, "a.ts"), run(true, 4, "b.ts"));
        assert!(r.is_ok(), "{r:?}");
        assert!(std::fs::metadata(&out).unwrap().len() >= MIN_BYTES);
        let o = std::process::Command::new(ffprobe)
            .args(["-v", "error", "-show_entries", "stream=codec_name", "-of", "csv=p=0"])
            .arg(&out)
            .output()
            .unwrap();
        let tracks: std::collections::BTreeSet<_> = String::from_utf8(o.stdout)
            .unwrap()
            .split([',', '\n'])
            .filter(|t| !t.is_empty())
            .map(String::from)
            .collect();
        assert_eq!(tracks.into_iter().collect::<Vec<_>>(), ["mp2", "mpeg2video"]);
        let e = refused.unwrap_err().to_string();
        assert!(e.contains("503"), "{e}");
    }

    #[tokio::test]
    async fn the_lines_that_say_something() {
        let mut child = tokio::process::Command::new("sh")
            .args(["-c", "printf \"a reason\\n    Last message repeated 1 times\\n\\nParsed 'x'\\n\" >&2"])
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let lines = last_lines(child.stderr.take()).await.unwrap();
        child.wait().await.unwrap();
        assert_eq!(lines, ["a reason"]);
    }

    #[test]
    fn what_ffmpeg_says() {
        assert_eq!(stream_timeout("RTSP://box/?freq=1")[0], "-timeout");
        assert_eq!(stream_timeout("https://x/live.m3u8")[0], "-rw_timeout");
        let said = |l: &[&str]| telling(&l.iter().map(|l| l.to_string()).collect::<Vec<_>>());
        assert_eq!(
            said(&[
                "[rtsp @ 0x7f55] method SETUP failed: 503 Service Unavailable",
                "[in#0 @ 0x7f56] Error opening input: Server returned 5XX Server Error reply",
                "Error opening input file rtsp://box/.",
                "Error opening input files: Server returned 5XX Server Error reply",
            ]),
            "method SETUP failed: 503 Service Unavailable"
        );
        assert_eq!(
            said(&["Error opening input files: Option not found"]),
            "Error opening input files: Option not found"
        );
        assert_eq!(said(&[]), "");
    }

    /// Recordings of 0.6.12 that hold only a playlist are dropped on start.
    #[test]
    fn drops_empty_recordings() {
        let dir = tempfile::tempdir().unwrap();
        let channels = Arc::new(crate::tv::Channels::open(dir.path(), &dir.path().join("tv")).unwrap());
        let rec_dir = dir.path().join("rec");
        std::fs::create_dir_all(&rec_dir).unwrap();
        std::fs::write(rec_dir.join("a.ts"), "#EXTM3U\n#EXTINF:2.0,\nseg0.ts\n").unwrap();
        std::fs::write(rec_dir.join("a.ts.json"), r#"{"title": "Playlist"}"#).unwrap();
        std::fs::write(rec_dir.join("b.ts"), vec![0x47u8; MIN_BYTES as usize]).unwrap();
        let cfg = RecordingsConfig {
            enabled: true,
            path: Some(rec_dir.clone()),
            keep_free_gb: 0,
            max_gb: 0,
            ..Default::default()
        };
        let rec = Recorder::open(&cfg, dir.path(), channels, "mpv".into()).unwrap().unwrap();
        let mut list = rec.list().unwrap();
        list.sort_by_key(|r| r.title.clone());
        assert_eq!(list.len(), 2);
        assert_eq!((list[0].title.as_str(), list[0].state.as_str()), ("Playlist", "failed"));
        assert_eq!((list[0].file.as_deref(), list[0].bytes), (None, 0));
        assert_eq!(list[1].state, "done");
        assert!(!rec_dir.join("a.ts").exists() && !rec_dir.join("a.ts.json").exists());
        assert!(rec_dir.join("b.ts").exists());
    }
}
