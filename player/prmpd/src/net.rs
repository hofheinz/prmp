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

/// Longest time for a large download (a TV guide).
const TIMEOUT: Duration = Duration::from_secs(120);
/// Longest time for anything someone waits for (0.8.57; before, as long as
/// for a TV guide): the app gives up after 40 s.
const WAIT: Duration = Duration::from_secs(30);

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
    /// Another answer than the one asked for: the address (without its
    /// query) and the HTTP status.
    #[error("{0}: HTTP {1}")]
    Status(String, u16),
    /// No answer, or one of no use.
    #[error("{0}")]
    Failed(String),
}

impl NetError {
    /// Refused for good: asking again would bring the same.
    pub fn refused(&self) -> bool {
        match self {
            NetError::NotFound => true,
            NetError::Status(_, s) => (400..500).contains(s) && !matches!(s, 408 | 425 | 429),
            _ => false,
        }
    }
}

/// An address as messages and the log show it: without the parts that may
/// hold a key or a password (the query, but for the `v` that names a video,
/// the fragment, the user).
pub fn short_url(url: &str) -> String {
    let url = url.split('#').next().unwrap_or(url);
    let (head, query) = url.split_once('?').unwrap_or((url, ""));
    let (scheme, rest) = head.split_once("://").map_or(("", head), |(s, r)| (s, r));
    let (host, path) = rest.find('/').map_or((rest, ""), |i| rest.split_at(i));
    let host = host.rsplit('@').next().unwrap_or(host);
    let sep = if scheme.is_empty() { "" } else { "://" };
    let video = query.split('&').find(|p| p.starts_with("v=")).map(|v| format!("?{v}")).unwrap_or_default();
    format!("{scheme}{sep}{host}{path}{video}")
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
        self.get_within(url, max, WAIT)
    }

    /// As [`Net::get`], but it has to be there within `timeout`.
    pub fn get_within(&self, url: &str, max: u64, timeout: Duration) -> Result<Vec<u8>, NetError> {
        let short = short_url(url);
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
        let short = short_url(url);
        let req = self.agent.get(url).config().timeout_global(Some(timeout)).build();
        let resp = req.call().map_err(|e| NetError::Failed(format!("{short}: {e}")))?;
        let status = resp.status().as_u16();
        if status == 404 {
            return Err(NetError::NotFound);
        }
        if !(200..300).contains(&status) {
            return Err(NetError::Status(short.to_string(), status));
        }
        Ok(resp.into_body().into_reader())
    }

    /// `url` as JSON (at most 20 MB).
    pub fn get_json(&self, url: &str) -> Result<serde_json::Value, NetError> {
        let b = self.get(url, 20_000_000)?;
        serde_json::from_slice(&b).map_err(|e| NetError::Failed(format!("{}: {e}", short_url(url))))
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
    fn addresses_without_secrets() {
        for (url, short) in [
            ("https://example.org/a/b.m3u8?token=x#t=3", "https://example.org/a/b.m3u8"),
            ("rtsp://me:pass@192.0.2.1:554/?avm=1&freq=1", "rtsp://192.0.2.1:554/"),
            ("https://www.youtube.com/watch?list=1&v=abc", "https://www.youtube.com/watch?v=abc"),
            ("udp://@239.0.0.1:1234", "udp://239.0.0.1:1234"),
            ("https://example.org/@name", "https://example.org/@name"),
            ("", ""),
        ] {
            assert_eq!(short_url(url), short);
        }
    }

    #[test]
    fn what_is_refused() {
        let status = |s| NetError::Status("https://example.org/a".into(), s);
        assert!(NetError::NotFound.refused() && status(403).refused() && status(410).refused());
        assert!(!status(429).refused() && !status(503).refused() && !NetError::Failed("x".into()).refused());
        assert_eq!(status(403).to_string(), "https://example.org/a: HTTP 403");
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
