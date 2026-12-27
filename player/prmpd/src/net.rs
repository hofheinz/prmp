//! Downloads the player makes itself (since 0.6.14): the TV guide and
//! details of films and series. Each happens only when an app asks for it
//! (the guide also on a schedule, and its pictures ahead of time, once an
//! admin device switches that on), and none at all with `[downloads]
//! enabled = false`. Plain blocking HTTPS (ureq, rustls with the Mozilla
//! roots built in, so no system certificates are needed); callers run it
//! with `spawn_blocking`.

use crate::config::DownloadsConfig;
use std::io::Read;
use std::time::Duration;

/// Longest time for a download.
const TIMEOUT: Duration = Duration::from_secs(120);

/// What the player sends as User-Agent (Wikimedia asks for a contact).
pub fn user_agent() -> String {
    format!("prmp/{} ( https://github.com/hofheinz/prmp )", env!("CARGO_PKG_VERSION"))
}

#[derive(Clone)]
pub struct Net {
    enabled: bool,
    agent: ureq::Agent,
}

#[derive(Debug, thiserror::Error)]
pub enum NetError {
    #[error("downloads are switched off on the player ([downloads] enabled = false)")]
    Disabled,
    #[error("not found")]
    NotFound,
    #[error("{0}")]
    Failed(String),
}

impl Net {
    pub fn new(cfg: &DownloadsConfig) -> Net {
        let agent = ureq::Agent::config_builder()
            .user_agent(user_agent())
            .timeout_connect(Some(Duration::from_secs(15)))
            .http_status_as_error(false)
            .build()
            .new_agent();
        Net { enabled: cfg.enabled, agent }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// The body of `url`, at most `max` bytes (after any gzip transfer
    /// encoding; a `.gz` file stays compressed). 404 is [`NetError::NotFound`].
    pub fn get(&self, url: &str, max: u64) -> Result<Vec<u8>, NetError> {
        self.get_within(url, max, TIMEOUT)
    }

    /// As [`Net::get`], but it has to be there within `timeout`.
    pub fn get_within(&self, url: &str, max: u64, timeout: Duration) -> Result<Vec<u8>, NetError> {
        let short = url.split('?').next().unwrap_or(url);
        let mut body = Vec::new();
        self.open_within(url, timeout)?
            .take(max + 1)
            .read_to_end(&mut body)
            .map_err(|e| NetError::Failed(format!("{short}: {e}")))?;
        if body.len() as u64 > max {
            return Err(NetError::Failed(format!("{short}: larger than {} MB", max / 1_000_000)));
        }
        Ok(body)
    }

    /// The body of `url` to read as it arrives (a large TV guide); the
    /// caller limits how much it reads. 404 is [`NetError::NotFound`].
    pub fn open(&self, url: &str) -> Result<ureq::BodyReader<'static>, NetError> {
        self.open_within(url, TIMEOUT)
    }

    fn open_within(&self, url: &str, timeout: Duration) -> Result<ureq::BodyReader<'static>, NetError> {
        if !self.enabled {
            return Err(NetError::Disabled);
        }
        let short = url.split('?').next().unwrap_or(url);
        let req = self.agent.get(url).config().timeout_global(Some(timeout)).build();
        let resp = req.call().map_err(|e| NetError::Failed(format!("{short}: {e}")))?;
        let status = resp.status().as_u16();
        if status == 404 {
            return Err(NetError::NotFound);
        }
        if !(200..300).contains(&status) {
            return Err(NetError::Failed(format!("{short}: HTTP {status}")));
        }
        Ok(resp.into_body().into_reader())
    }

    /// `url` as JSON (at most 20 MB).
    pub fn get_json(&self, url: &str) -> Result<serde_json::Value, NetError> {
        let b = self.get(url, 20_000_000)?;
        serde_json::from_slice(&b)
            .map_err(|e| NetError::Failed(format!("{}: {e}", url.split('?').next().unwrap_or(url))))
    }
}

/// A query string value, percent-encoded.
pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switched_off_makes_no_request() {
        let net = Net::new(&DownloadsConfig { enabled: false, ..Default::default() });
        assert!(matches!(net.get("https://example.invalid/", 10), Err(NetError::Disabled)));
    }

    #[test]
    fn encoding() {
        assert_eq!(encode("Star Trek: TOS"), "Star%20Trek%3A%20TOS");
    }

    /// A local HTTP server: status, size limit.
    #[test]
    fn get_from_local_server() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for (i, s) in l.incoming().enumerate().take(3) {
                use std::io::Write;
                let mut s = s.unwrap();
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf);
                let r: &[u8] = match i {
                    0 => b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"a\": true}",
                    1 => b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    _ => b"HTTP/1.1 200 OK\r\nContent-Length: 20\r\nConnection: close\r\n\r\n01234567890123456789",
                };
                s.write_all(r).unwrap();
            }
        });
        let net = Net::new(&DownloadsConfig::default());
        let base = format!("http://127.0.0.1:{port}/");
        assert_eq!(net.get_json(&base).unwrap()["a"], true);
        assert!(matches!(net.get(&base, 100), Err(NetError::NotFound)));
        assert!(matches!(net.get(&base, 10), Err(NetError::Failed(_))));
    }
}
