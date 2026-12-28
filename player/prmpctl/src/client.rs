//! Asks prmpd over its local admin socket.
//!
//! One plain HTTP/1.1 request per connection (`Connection: close`, 120 s to
//! answer), to the same interface as the app's (`docs/API.md`), without a
//! token: whoever may open the socket is trusted.

use anyhow::{Context, bail};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

/// Where the interface is.
const BASE: &str = "/api/v2";

/// The player: its prmpd's admin socket.
pub struct Player {
    pub socket: PathBuf,
}

/// prmpd's refusal: the status, and what it says (`{"error": code,
/// "message": text}`; both are empty if there is nothing).
#[derive(Debug)]
pub struct Refused {
    pub status: u16,
    pub code: String,
    pub message: String,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mine = env!("CARGO_PKG_VERSION");
        match (self.code.as_str(), self.status) {
            // Every command that can meet it has the option.
            ("tv_in_use", _) => f.write_str("the TV shows another source; add --force to switch it to the player"),
            ("no_route", _) => write!(f, "{}, and this is prmpctl {mine}: restart prmpd after an update", self.message),
            // prmpd before 0.8.59 has another interface.
            ("", 404) => write!(f, "the prmpd that runs is older than this prmpctl ({mine}): restart it"),
            ("", s) => write!(f, "{s}: {}", self.message),
            (code, s) => write!(f, "{} ({code}, {s})", self.message),
        }
    }
}

impl std::error::Error for Refused {}

/// Whether prmpd refused with this code.
pub fn refused(e: &anyhow::Error, code: &str) -> bool {
    e.downcast_ref::<Refused>().is_some_and(|r| r.code == code)
}

impl Player {
    pub fn get(&self, path: &str) -> anyhow::Result<Value> {
        self.json("GET", path, b"")
    }

    pub fn post(&self, path: &str, body: Value) -> anyhow::Result<Value> {
        self.json("POST", path, body.to_string().as_bytes())
    }

    pub fn put(&self, path: &str, body: Value) -> anyhow::Result<Value> {
        self.json("PUT", path, body.to_string().as_bytes())
    }

    pub fn delete(&self, path: &str) -> anyhow::Result<Value> {
        self.json("DELETE", path, b"")
    }

    /// Post a file.
    pub fn send(&self, path: &str, data: &[u8]) -> anyhow::Result<Value> {
        self.json("POST", path, data)
    }

    pub fn status(&self) -> anyhow::Result<Value> {
        self.get("/status")
    }

    /// Follow a job of the player ("all missing …", at `path`), started
    /// here: say every second how far it is, and how it ends. An error if
    /// it stopped early. With `cancel`, stop the running one instead, which
    /// happens after the current `one` (a video, an artist).
    pub fn job(&self, path: &str, body: Value, cancel: bool, one: &str, doing: &str) -> anyhow::Result<()> {
        if cancel {
            self.delete(path)?;
            println!("Stopping after the current {one}.");
            return Ok(());
        }
        let mut st = self.post(path, body)?;
        println!("{doing} (the same command with --cancel stops it)…");
        let mut last = String::new();
        loop {
            let without = match st["not_found"].as_u64() {
                Some(n) if n > 0 => format!(", {n} without"),
                _ => String::new(),
            };
            let line = format!(
                "  {} of {} ({} found{without}, {} failed)",
                st["done"], st["total"], st["found"], st["failed"]
            );
            if line != last {
                println!("{line}");
                last = line;
            }
            if st["running"] != true {
                break;
            }
            std::thread::sleep(Duration::from_secs(1));
            st = self.get(path)?;
        }
        for f in crate::text::list(&st, "failures") {
            let name = f["name"].as_str().or(f["title"].as_str()).unwrap_or("?");
            let id = f["id"].as_i64().map(|i| format!(" ({i})")).unwrap_or_default();
            println!("  {name}{id}: {}", f["error"].as_str().unwrap_or("?"));
        }
        if let Some(e) = st["error"].as_str() {
            bail!("stopped: {e}");
        }
        println!("{}", if st["cancelled"] == true { "Cancelled." } else { "Done." });
        Ok(())
    }

    fn json(&self, method: &str, path: &str, body: &[u8]) -> anyhow::Result<Value> {
        let body = String::from_utf8_lossy(&self.request(method, path, body)?).into_owned();
        // An export is text.
        Ok(serde_json::from_str(&body).unwrap_or(Value::String(body)))
    }

    /// The answer as it came (a picture).
    pub fn bytes(&self, path: &str) -> anyhow::Result<Vec<u8>> {
        self.request("GET", path, b"")
    }

    fn request(&self, method: &str, path: &str, body: &[u8]) -> anyhow::Result<Vec<u8>> {
        let mut s = UnixStream::connect(&self.socket).with_context(|| {
            format!("cannot connect to {} (is prmpd running? are you root or the prmp user?)", self.socket.display())
        })?;
        // Exports read the titles of discs not read before; yt-dlp (online
        // videos) may also take a while.
        s.set_read_timeout(Some(Duration::from_secs(120)))?;
        // In one go: prmpd may answer and close before it has read a body it
        // does not need, and the answer would be lost with the connection.
        s.write_all(&message(method, path, body))?;
        let mut resp = Vec::new();
        s.read_to_end(&mut resp)?;
        answer(&resp)
    }
}

/// A request, head and body.
fn message(method: &str, path: &str, body: &[u8]) -> Vec<u8> {
    let head = format!(
        "{method} {BASE}{path} HTTP/1.1\r\nHost: prmpd\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    [head.as_bytes(), body].concat()
}

/// The body of an HTTP answer, or prmpd's [`Refused`].
fn answer(resp: &[u8]) -> anyhow::Result<Vec<u8>> {
    let at = resp.windows(4).position(|w| w == b"\r\n\r\n").context("malformed response")?;
    let head = String::from_utf8_lossy(&resp[..at]);
    let body = &resp[at + 4..];
    let status: u16 = head.split_whitespace().nth(1).and_then(|c| c.parse().ok()).context("malformed status line")?;
    let body =
        if head.to_ascii_lowercase().contains("transfer-encoding: chunked") { dechunk(body) } else { body.to_vec() };
    if (200..300).contains(&status) {
        return Ok(body);
    }
    let e = serde_json::from_slice::<Value>(&body).unwrap_or(json!({}));
    let said = String::from_utf8_lossy(&body);
    Err(Refused {
        status,
        code: e["error"].as_str().unwrap_or("").into(),
        message: e["message"].as_str().unwrap_or(said.trim()).into(),
    }
    .into())
}

fn dechunk(mut s: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(i) = s.windows(2).position(|w| w == b"\r\n") {
        let len = std::str::from_utf8(&s[..i]).unwrap_or("");
        let len = len.split(';').next().unwrap_or("");
        let Ok(n) = usize::from_str_radix(len.trim(), 16) else { break };
        let rest = &s[i + 2..];
        if n == 0 || rest.len() < n {
            break;
        }
        out.extend_from_slice(&rest[..n]);
        s = rest[n..].strip_prefix(b"\r\n").unwrap_or(&rest[n..]);
    }
    out
}

/// `path?name=value&…` of what is given.
pub fn query(path: &str, values: &[(&str, Option<String>)]) -> String {
    let given: Vec<String> =
        values.iter().filter_map(|(k, v)| v.as_ref().map(|v| format!("{k}={}", percent_encode(v)))).collect();
    if given.is_empty() { path.into() } else { format!("{path}?{}", given.join("&")) }
}

pub fn percent_encode(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests() {
        let m = String::from_utf8(message("POST", "/stop", b"{}")).unwrap();
        assert!(m.starts_with("POST /api/v2/stop HTTP/1.1\r\n") && m.contains("\r\nContent-Length: 2\r\n"), "{m}");
        assert!(m.ends_with("\r\n\r\n{}"), "{m}");
    }

    #[test]
    fn answers() {
        let ok = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2;x=1\r\nde\r\n0\r\n\r\n";
        assert_eq!(answer(ok).unwrap(), b"abcde");
        let say = |code: u16, body: &str| {
            let e = answer(format!("HTTP/1.1 {code} X\r\nA: b\r\n\r\n{body}").as_bytes()).unwrap_err();
            (e.to_string(), e)
        };
        let (text, e) = say(409, r#"{"error": "busy", "message": "a scan is already running"}"#);
        assert_eq!(text, "a scan is already running (busy, 409)");
        assert!(refused(&e, "busy") && !refused(&e, "no_tv"));
        assert!(say(409, r#"{"error": "tv_in_use", "message": "x"}"#).0.contains("--force"));
        assert!(say(404, "").0.contains("older than this prmpctl"));
        assert!(
            say(404, r#"{"error": "no_route", "message": "GET /x does not exist here (prmpd 9)"}"#)
                .0
                .contains("restart")
        );
        assert_eq!(say(500, "oh").0, "500: oh");
        assert!(answer(b"nonsense").is_err());
    }

    #[test]
    fn queries() {
        assert_eq!(query("/a", &[("q", None)]), "/a");
        assert_eq!(
            query("/a", &[("q", Some("Ä b&c".into())), ("n", None), ("m", Some("1".into()))]),
            "/a?q=%C3%84%20b%26c&m=1"
        );
    }
}
