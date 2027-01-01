//! Downloads the player makes itself: the TV guide and details of films and
//! series. Each happens only when an app asks for it (the guide also on a
//! schedule, and its pictures ahead of time, once an admin device switches
//! that on), and none at all with `[downloads] enabled = false`. Plain
//! blocking HTTPS (ureq, rustls with the Mozilla roots built in, so no
//! system certificates are needed); callers run it with `spawn_blocking`.

use crate::config::DownloadsConfig;
use std::io::Read;
use std::time::Duration;

/// Longest time for a large download (a TV guide).
const TIMEOUT: Duration = Duration::from_secs(120);
/// Longest time for anything someone waits for: the app gives up after 40
/// s.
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

/// What is asked for, besides the address ([`Net::ask`]).
#[derive(Debug, Clone, Copy)]
pub struct Ask<'a> {
    /// The largest body, in bytes.
    pub max: u64,
    pub timeout: Duration,
    /// Go where a redirect leads; otherwise that is the answer.
    pub follow: bool,
    /// Sent as a POST: its type and text.
    pub post: Option<(&'a str, &'a str)>,
}

impl Default for Ask<'_> {
    fn default() -> Self {
        Ask { max: 20_000_000, timeout: WAIT, follow: true, post: None }
    }
}

/// An answer, whatever its status.
#[derive(Debug, Clone, Default)]
pub struct Answer {
    pub status: u16,
    /// The `Content-Type`, without its parameters, in lower case.
    pub mime: Option<String>,
    /// Where a redirect leads.
    pub location: Option<String>,
    pub headers: ureq::http::HeaderMap,
    pub body: Vec<u8>,
}

impl Answer {
    /// The body of a success.
    pub fn good(self, url: &str) -> Result<Vec<u8>, NetError> {
        match self.status {
            200..300 => Ok(self.body),
            404 => Err(NetError::NotFound),
            s => Err(NetError::Status(short_url(url), s)),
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
        self.ask(url, &Ask { max, timeout, ..Ask::default() })?.good(url)
    }

    /// The answer to `ask` at `url`, whatever its status.
    pub fn ask(&self, url: &str, ask: &Ask) -> Result<Answer, NetError> {
        let failed = |e: String| NetError::Failed(format!("{}: {e}", short_url(url)));
        let resp = self.send(url, ask)?;
        let headers = resp.headers().clone();
        let header = |k: &str| headers.get(k).and_then(|v| v.to_str().ok()).map(str::to_string);
        let mime = header("content-type").map(|m| m.split(';').next().unwrap_or("").trim().to_ascii_lowercase());
        let (status, location) = (resp.status().as_u16(), header("location"));
        let mut body = Vec::new();
        resp.into_body().into_reader().take(ask.max + 1).read_to_end(&mut body).map_err(|e| failed(e.to_string()))?;
        if body.len() as u64 > ask.max {
            return Err(failed(format!("larger than {} kB", ask.max / 1000)));
        }
        Ok(Answer { status, mime, location, headers, body })
    }

    /// The status `url` is answered with when its first byte is asked for;
    /// nothing of the answer is read.
    pub fn first_byte(&self, url: &str, timeout: Duration) -> Result<u16, NetError> {
        if !self.enabled {
            return Err(NetError::Disabled);
        }
        let r = self.agent.get(url).header("Range", "bytes=0-0").config().timeout_global(Some(timeout)).build();
        let r = r.call().map_err(|e| NetError::Failed(format!("{}: {e}", short_url(url))))?;
        Ok(r.status().as_u16())
    }

    fn send(&self, url: &str, ask: &Ask) -> Result<ureq::http::Response<ureq::Body>, NetError> {
        if !self.enabled {
            return Err(NetError::Disabled);
        }
        let failed = |e: ureq::Error| NetError::Failed(format!("{}: {e}", short_url(url)));
        // As the agent's own, or none.
        let redirects = if ask.follow { 10 } else { 0 };
        match ask.post {
            None => {
                let r = self.agent.get(url).config().timeout_global(Some(ask.timeout));
                r.max_redirects(redirects).build().call().map_err(failed)
            }
            Some((mime, text)) => {
                let r = self.agent.post(url).header("Content-Type", mime).config().timeout_global(Some(ask.timeout));
                r.max_redirects(redirects).build().send(text).map_err(failed)
            }
        }
    }

    /// The body of `url` to read as it arrives (a large TV guide); the
    /// caller limits how much it reads. 404 is [`NetError::NotFound`].
    pub fn open(&self, url: &str) -> Result<ureq::BodyReader<'static>, NetError> {
        let resp = self.send(url, &Ask { timeout: TIMEOUT, ..Ask::default() })?;
        match resp.status().as_u16() {
            200..300 => Ok(resp.into_body().into_reader()),
            status => Err(Answer { status, ..Answer::default() }.good(url).unwrap_err()),
        }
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
