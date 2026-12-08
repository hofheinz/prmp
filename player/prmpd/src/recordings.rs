//! Live TV recordings: the channel's stream stored as it arrives (MPEG-TS,
//! no transcoding), so recording costs little more than writing a file.
//! Multicast channels (udp://, rtp://, the usual IPTV) are received here;
//! others (http, rtsp) are dumped by mpv. Recordings are planned from the
//! guide or started now, kept within a space quota, and played like videos.

use crate::config::RecordingsConfig;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::collections::HashMap;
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
}

pub struct Recorder {
    cfg: RecordingsConfig,
    dir: PathBuf,
    conn: Mutex<Connection>,
    channels: Arc<crate::tv::Channels>,
    mpv: PathBuf,
    running: Mutex<HashMap<i64, Running>>,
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
fn local_stamp(t: i64) -> String {
    let tt = t as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: tt and tm are valid; localtime_r is thread-safe.
    if unsafe { libc::localtime_r(&tt, &mut tm) }.is_null() {
        return t.to_string();
    }
    format!("{:04}-{:02}-{:02} {:02}.{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min)
}

/// A file name from a title: no slashes or control characters, not too long.
fn clean_name(s: &str) -> String {
    let s: String =
        s.chars().map(|c| if c == '/' || c == '\\' || c.is_control() || c == ':' { '-' } else { c }).take(80).collect();
    s.trim().trim_start_matches('.').to_string()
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
        let Some(dir) = cfg.path.clone() else { return Ok(None) };
        std::fs::create_dir_all(&dir).map_err(|e| anyhow::anyhow!("recordings folder {}: {e}", dir.display()))?;
        let conn = Connection::open(state_dir.join("recordings.db"))?;
        conn.execute_batch(SCHEMA)?;
        // Interrupted by a restart: what was written is kept.
        conn.execute(
            "UPDATE recordings SET state = 'done', ended = ?1, error = 'interrupted (prmpd restarted)' WHERE state = 'recording'",
            [now()],
        )?;
        let r = Recorder {
            cfg: cfg.clone(),
            dir,
            conn: Mutex::new(conn),
            channels,
            mpv,
            running: Mutex::default(),
            notify: Mutex::default(),
        };
        r.adopt_files()?;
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
        let running = self.running.lock().unwrap();
        for r in &mut list {
            if let Some(run) = running.get(&r.id) {
                r.bytes = run.bytes.load(Ordering::Relaxed);
            }
        }
        Ok(list)
    }

    pub fn get(&self, id: i64) -> anyhow::Result<Option<Recording>> {
        let conn = self.conn.lock().unwrap();
        Ok(conn
            .query_row(&format!("SELECT {} FROM recordings WHERE id = ?1", Self::COLS), [id], Self::row)
            .optional()?)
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
            // The same programme twice: keep the first.
            let dup: Option<i64> = conn
                .query_row(
                    "SELECT id FROM recordings WHERE channel_id = ?1 AND start = ?2 AND state IN ('scheduled', 'recording')",
                    params![channel_id, start],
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
        if let Some(p) = self.path(&r) {
            let _ = std::fs::remove_file(&p);
            let _ = std::fs::remove_file(self.dir.join(format!("{}.json", r.file.as_deref().unwrap_or(""))));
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
                self.set_state(r.id, "failed", Some("missed (prmpd was not running)"));
                continue;
            }
            if self.running.lock().unwrap().len() >= self.cfg.max_parallel.max(1) {
                continue; // waits for a free slot while the programme lasts
            }
            if let Some(why) = self.space_problem() {
                self.set_state(r.id, "failed", Some(&why));
                continue;
            }
            self.start(r)?;
        }
        // Space running out: stop everything.
        if !self.running.lock().unwrap().is_empty() {
            if let Some(why) = self.space_problem() {
                tracing::warn!("recordings: {why}; stopping");
                let ids: Vec<i64> = self.running.lock().unwrap().keys().copied().collect();
                for id in ids {
                    self.set_state(id, "recording", Some(&why));
                    let _ = self.stop(id);
                }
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
        let _ = std::fs::write(self.dir.join(format!("{file}.json")), serde_json::to_vec_pretty(&note)?);
        self.conn.lock().unwrap().execute(
            "UPDATE recordings SET state = 'recording', file = ?2, began = ?3, error = NULL WHERE id = ?1",
            params![r.id, file, now()],
        )?;
        let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
        let bytes = Arc::new(AtomicU64::new(0));
        self.running.lock().unwrap().insert(r.id, Running { stop: stop_tx, bytes: bytes.clone() });
        tracing::info!("recording \"{}\" on {} to {}", r.title, r.channel, path.display());
        self.changed();
        let me = self.clone();
        let end = r.stop + self.cfg.end_late_minutes as i64 * 60;
        tokio::spawn(async move {
            let result = me.capture(&channel.url, &path, end, stop_rx, bytes.clone()).await;
            let n = bytes.load(Ordering::Relaxed);
            me.running.lock().unwrap().remove(&r.id);
            let (state, error) = match result {
                Ok(()) if n > 0 => ("done", None),
                Ok(()) => ("failed", Some("no data from the channel".to_string())),
                Err(e) if n > 0 => ("done", Some(e.to_string())),
                Err(e) => ("failed", Some(e.to_string())),
            };
            if n == 0 {
                let _ = std::fs::remove_file(&path);
            }
            tracing::info!("recording \"{}\": {state}, {} MB", r.title, n / 1_000_000);
            let _ = me.conn.lock().unwrap().execute(
                "UPDATE recordings SET state = ?2, bytes = ?3, ended = ?4, error = coalesce(?5, error) WHERE id = ?1",
                params![r.id, state, n as i64, now(), error],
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
                                tracing::warn!("recording {url}: no data for {} s", NO_DATA.as_secs());
                                warned = true;
                            }
                        }
                    },
                }
            }
            out.flush().await?;
            return Ok(());
        }
        // Other streams: mpv writes them as they come.
        let mut child = tokio::process::Command::new(&self.mpv)
            .arg("--no-config")
            .arg("--really-quiet")
            .arg("--vo=null")
            .arg("--ao=null")
            .arg(format!("--stream-dump={}", path.display()))
            .arg("--")
            .arg(url)
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let mut size = tokio::time::interval(Duration::from_secs(2));
        loop {
            tokio::select! {
                _ = tokio::time::sleep_until(until) => break,
                _ = stop.changed() => break,
                st = child.wait() => {
                    let n = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
                    bytes.store(n, Ordering::Relaxed);
                    let st = st?;
                    anyhow::ensure!(st.success(), "the stream ended ({st})");
                    return Ok(());
                }
                _ = size.tick() => bytes.store(std::fs::metadata(path).map(|m| m.len()).unwrap_or(0), Ordering::Relaxed),
            }
        }
        let _ = child.kill().await;
        bytes.store(std::fs::metadata(path).map(|m| m.len()).unwrap_or(0), Ordering::Relaxed);
        Ok(())
    }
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
        channels.import(&e, skipped).unwrap();
        let ch = channels.list().unwrap()[0].clone();
        let cfg =
            RecordingsConfig { path: Some(dir.path().join("rec")), keep_free_gb: 0, max_gb: 0, ..Default::default() };
        let rec = Recorder::open(&cfg, dir.path(), channels, "mpv".into()).unwrap().unwrap();
        let r = rec.add(ch.id, now() - 10, now() + 60, Some("News".into()), None).unwrap();
        assert_eq!(r.state, "scheduled");
        rec.step().unwrap();
        assert_eq!(rec.get(r.id).unwrap().unwrap().state, "recording");
        let tx = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        for _ in 0..50 {
            tx.send_to(&[0x47; 188], ("127.0.0.1", port)).unwrap();
            tokio::time::sleep(Duration::from_millis(10)).await;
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
        assert!(done.bytes > 0 && done.bytes % 188 == 0);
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
}
