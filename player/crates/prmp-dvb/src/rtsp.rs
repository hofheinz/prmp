//! A SAT>IP client: RTSP 1.0 for the session, the transport stream in
//! RTP over UDP (a FRITZ!Box Cable refuses RTP over TCP). The steps are
//! those of ffmpeg, which such boxes are known to work with: OPTIONS,
//! DESCRIBE (the control address from the SDP), SETUP, PLAY, OPTIONS now
//! and then to keep the session, TEARDOWN. Which PIDs come is said in the
//! address (`pids=0,17,18`).

use std::fmt;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

/// How long to wait for the box's answers.
const ANSWER: Duration = Duration::from_secs(10);
/// No data this long after PLAY: none comes.
const FIRST_DATA: Duration = Duration::from_secs(8);
/// The end of a session is not waited for longer than this: someone may be
/// waiting for the tuner.
const GOODBYE: Duration = Duration::from_secs(2);
const MAX_LINE: usize = 8192;
const MAX_BODY: usize = 64 * 1024;

#[derive(Debug)]
pub enum Error {
    Address(String),
    Io(std::io::Error),
    Refused { method: &'static str, status: u16, reason: String },
    Protocol(String),
    NoData,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Address(u) => write!(f, "not an rtsp:// address: {u}"),
            Error::Io(e) => write!(f, "{e}"),
            Error::Refused { method, status: 503, .. } => write!(f, "no free tuner on the box (RTSP 503 to {method})"),
            Error::Refused { method, status: 404, .. } => {
                write!(f, "the box does not know this channel (RTSP 404 to {method})")
            }
            Error::Refused { method, status, reason } => write!(f, "the box answered {method} with {status} {reason}"),
            Error::Protocol(s) => write!(f, "{s}"),
            Error::NoData => write!(f, "no data came over UDP (does a firewall on the player block it?)"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error::Io(e)
    }
}

/// Go on receiving or stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    More,
    Stop,
}

/// What came.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    pub datagrams: u64,
    pub bytes: u64,
    /// Stopped by the receiver (else the time ran out).
    pub stopped: bool,
}

/// `rtsp://host[:port]/…`: the address to connect to and the authority.
fn split(url: &str) -> Option<(String, u16, String)> {
    let rest = url.get(..7).filter(|s| s.eq_ignore_ascii_case("rtsp://")).map(|_| &url[7..])?;
    let authority = rest.split(['/', '?']).next()?;
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let (host, port) = if let Some(h) = authority.strip_prefix('[') {
        let (h, p) = h.split_once(']')?;
        (h.to_string(), p.strip_prefix(':').map_or(Some(554), |p| p.parse().ok())?)
    } else {
        match authority.rsplit_once(':') {
            Some((h, p)) => (h.to_string(), p.parse().ok()?),
            None => (authority.to_string(), 554),
        }
    };
    Some((host, port, authority.to_string()))
}

struct Response {
    status: u16,
    reason: String,
    headers: Vec<(String, String)>,
    body: String,
}

impl Response {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

fn read_line(r: &mut impl BufRead) -> Result<String, Error> {
    let mut buf = Vec::new();
    let n = r.by_ref().take(MAX_LINE as u64).read_until(b'\n', &mut buf)?;
    if n == 0 {
        return Err(Error::Protocol("the box closed the connection".into()));
    }
    Ok(String::from_utf8_lossy(&buf).trim_end().to_string())
}

fn read_response(r: &mut impl BufRead) -> Result<Response, Error> {
    let mut line = read_line(r)?;
    while line.is_empty() {
        line = read_line(r)?;
    }
    let mut parts = line.splitn(3, ' ');
    let (Some(proto), Some(status)) = (parts.next(), parts.next()) else {
        return Err(Error::Protocol(format!("not an RTSP answer: {line:.80}")));
    };
    let status: u16 = status.parse().map_err(|_| Error::Protocol(format!("not an RTSP answer: {line:.80}")))?;
    if !proto.starts_with("RTSP/") {
        return Err(Error::Protocol(format!("not an RTSP answer: {line:.80}")));
    }
    let reason = parts.next().unwrap_or("").to_string();
    let mut headers = Vec::new();
    loop {
        let l = read_line(r)?;
        if l.is_empty() {
            break;
        }
        if headers.len() > 100 {
            return Err(Error::Protocol("too many header lines".into()));
        }
        if let Some((k, v)) = l.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    let mut resp = Response { status, reason, headers, body: String::new() };
    let len: usize = resp.header("Content-Length").and_then(|l| l.parse().ok()).unwrap_or(0);
    if len > MAX_BODY {
        return Err(Error::Protocol("answer too long".into()));
    }
    let mut body = vec![0; len];
    r.read_exact(&mut body)?;
    resp.body = String::from_utf8_lossy(&body).into_owned();
    Ok(resp)
}

struct Conn {
    reader: BufReader<TcpStream>,
    cseq: u32,
    session: Option<String>,
}

impl Conn {
    fn request(&mut self, method: &'static str, url: &str, extra: &[(&str, &str)]) -> Result<Response, Error> {
        self.cseq += 1;
        let mut req = format!("{method} {url} RTSP/1.0\r\nCSeq: {}\r\nUser-Agent: prmp\r\n", self.cseq);
        if let Some(s) = &self.session {
            req.push_str(&format!("Session: {s}\r\n"));
        }
        for (k, v) in extra {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str("\r\n");
        self.reader.get_mut().write_all(req.as_bytes())?;
        // Answers to earlier requests (a keep-alive's) are passed over.
        for _ in 0..4 {
            let r = read_response(&mut self.reader)?;
            match r.header("CSeq").and_then(|c| c.parse::<u32>().ok()) {
                Some(n) if n != self.cseq => continue,
                _ => {}
            }
            if r.status != 200 {
                return Err(Error::Refused { method, status: r.status, reason: r.reason });
            }
            return Ok(r);
        }
        Err(Error::Protocol(format!("no answer to {method}")))
    }
}

/// The media's control address in an SDP (else the session's).
fn sdp_control(sdp: &str) -> Option<String> {
    let mut session = None;
    let mut in_media = false;
    for l in sdp.lines().map(str::trim) {
        if l.starts_with("m=") {
            if in_media {
                break;
            }
            in_media = true;
        } else if let Some(c) = l.strip_prefix("a=control:") {
            if in_media {
                return Some(c.trim().to_string());
            }
            session = Some(c.trim().to_string());
        }
    }
    session
}

/// `control` against `base`, as ffmpeg joins them.
fn resolve(base: &str, control: &str) -> String {
    if control.is_empty() || control == "*" {
        base.to_string()
    } else if control.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("rtsp://")) {
        control.to_string()
    } else if base.ends_with('/') {
        format!("{base}{control}")
    } else {
        format!("{base}/{control}")
    }
}

/// Two UDP sockets on neighbouring ports, the first even (RTP, RTCP).
fn bind_pair(v6: bool) -> Result<(UdpSocket, UdpSocket, u16), Error> {
    let any: IpAddr = if v6 { "::".parse().expect("an address") } else { "0.0.0.0".parse().expect("an address") };
    for _ in 0..50 {
        let a = UdpSocket::bind(SocketAddr::new(any, 0))?;
        let port = a.local_addr()?.port();
        if port % 2 != 0 || port == u16::MAX {
            continue;
        }
        if let Ok(b) = UdpSocket::bind(SocketAddr::new(any, port + 1)) {
            return Ok((a, b, port));
        }
    }
    Err(Error::Protocol("no two free UDP ports".into()))
}

/// An RTP packet's payload.
fn rtp_payload(d: &[u8]) -> Option<&[u8]> {
    if d.len() < 12 || d[0] >> 6 != 2 {
        return None;
    }
    let mut start = 12 + 4 * usize::from(d[0] & 0x0f);
    if d[0] & 0x10 != 0 {
        let ext = d.get(start + 2..start + 4)?;
        start += 4 + 4 * usize::from(u16::from_be_bytes([ext[0], ext[1]]));
    }
    let pad = if d[0] & 0x20 != 0 { usize::from(*d.last()?) } else { 0 };
    d.get(start..d.len().checked_sub(pad)?)
}

/// Ask the server at `url` for its stream and pass on what comes (the
/// transport stream bytes of each RTP packet) for at most `max`, or until
/// `on_data` says to stop. It is also asked with nothing (an empty slice):
/// before a tuner is taken, and twice a second while nothing comes.
pub fn receive(url: &str, max: Duration, on_data: &mut dyn FnMut(&[u8]) -> Flow) -> Result<Summary, Error> {
    let (host, port, authority) = split(url).ok_or_else(|| Error::Address(url.chars().take(80).collect()))?;
    let addrs: Vec<SocketAddr> = (host.as_str(), port).to_socket_addrs()?.collect();
    let mut last_err = None;
    let mut stream = None;
    for a in &addrs {
        match TcpStream::connect_timeout(a, Duration::from_secs(5)) {
            Ok(s) => {
                stream = Some(s);
                break;
            }
            Err(e) => last_err = Some(e),
        }
    }
    let stream = match stream {
        Some(s) => s,
        None => return Err(last_err.map_or_else(|| Error::Address(host.clone()), Error::Io)),
    };
    stream.set_read_timeout(Some(ANSWER))?;
    stream.set_write_timeout(Some(ANSWER))?;
    let server = stream.peer_addr()?.ip();
    let mut c = Conn { reader: BufReader::new(stream), cseq: 0, session: None };
    // OPTIONS is a courtesy; some servers want it first.
    match c.request("OPTIONS", url, &[]) {
        Ok(_) | Err(Error::Refused { .. }) => {}
        Err(e) => return Err(e),
    }
    let (base, control, described) = match c.request("DESCRIBE", url, &[("Accept", "application/sdp")]) {
        Ok(r) => {
            let base = r.header("Content-Base").or(r.header("Content-Location")).unwrap_or(url).to_string();
            let control = resolve(&base, &sdp_control(&r.body).unwrap_or_default());
            (base, control, true)
        }
        Err(Error::Refused { .. }) => (url.to_string(), url.to_string(), false),
        Err(e) => return Err(e),
    };
    if on_data(&[]) == Flow::Stop {
        return Ok(Summary { stopped: true, ..Default::default() });
    }
    let (rtp, _rtcp, rtp_port) = bind_pair(server.is_ipv6())?;
    let transport = format!("RTP/AVP;unicast;client_port={}-{}", rtp_port, rtp_port + 1);
    let r = c.request("SETUP", &control, &[("Transport", &transport)])?;
    let session = r.header("Session").ok_or_else(|| Error::Protocol("no session from the box".into()))?;
    let mut parts = session.split(';');
    c.session = parts.next().map(|s| s.trim().to_string());
    let timeout = parts
        .find_map(|p| p.trim().strip_prefix("timeout="))
        .and_then(|t| t.parse::<u64>().ok())
        .unwrap_or(60)
        .clamp(10, 600);
    let play = match r.header("com.ses.streamID") {
        Some(id) if !described => format!("rtsp://{authority}/stream={id}"),
        _ => base.clone(),
    };
    let res = (|| {
        c.request("PLAY", &play, &[("Range", "npt=0.000-")])?;
        rtp.set_read_timeout(Some(Duration::from_millis(500)))?;
        let started = Instant::now();
        let keep = Duration::from_secs(timeout / 2);
        let mut kept = Instant::now();
        let mut sum = Summary::default();
        let mut buf = vec![0u8; 65536];
        while started.elapsed() < max {
            if sum.datagrams == 0 && started.elapsed() >= FIRST_DATA {
                return Err(Error::NoData);
            }
            if kept.elapsed() >= keep {
                c.request("OPTIONS", &play, &[])?;
                kept = Instant::now();
            }
            let (n, from) = match rtp.recv_from(&mut buf) {
                Ok(x) => x,
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                    if on_data(&[]) == Flow::Stop {
                        sum.stopped = true;
                        break;
                    }
                    continue;
                }
                Err(e) => return Err(e.into()),
            };
            if from.ip().to_canonical() != server.to_canonical() {
                continue;
            }
            let Some(payload) = rtp_payload(&buf[..n]) else { continue };
            sum.datagrams += 1;
            sum.bytes += payload.len() as u64;
            if on_data(payload) == Flow::Stop {
                sum.stopped = true;
                break;
            }
        }
        Ok(sum)
    })();
    let _ = c.reader.get_ref().set_read_timeout(Some(GOODBYE));
    let _ = c.request("TEARDOWN", &play, &[]);
    res
}

/// Builders of test streams and a fake SAT>IP box (for tests here and
/// in prmpd: feature `test-support`).
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    #[test]
    fn addresses() {
        assert_eq!(
            split("rtsp://192.168.178.1:554/?freq=450&pids=0"),
            Some(("192.168.178.1".into(), 554, "192.168.178.1:554".into()))
        );
        assert_eq!(split("RTSP://box/?x"), Some(("box".into(), 554, "box".into())));
        assert_eq!(split("rtsp://[fd00::1]:8554/x").map(|s| (s.0, s.1)), Some(("fd00::1".into(), 8554)));
        assert_eq!(split("http://box/"), None);
        assert_eq!(split("rtsp://u:p@box/"), None);
        assert_eq!(resolve("rtsp://b/?f=1", "stream=1"), "rtsp://b/?f=1/stream=1");
        assert_eq!(resolve("rtsp://b/", "stream=1"), "rtsp://b/stream=1");
        assert_eq!(resolve("rtsp://b/?f=1", "*"), "rtsp://b/?f=1");
        assert_eq!(resolve("rtsp://b/", "rtsp://c/s"), "rtsp://c/s");
        let sdp = "v=0\r\na=control:*\r\nm=video 0 RTP/AVP 33\r\na=control:stream=3\r\n";
        assert_eq!(sdp_control(sdp).as_deref(), Some("stream=3"));
        assert_eq!(sdp_control("v=0\na=control:*\n").as_deref(), Some("*"));
        let mut rtp = vec![0x80, 33, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0];
        rtp.extend_from_slice(&[0x47; 4]);
        assert_eq!(rtp_payload(&rtp), Some(&[0x47u8; 4][..]));
        assert_eq!(rtp_payload(&[0x40; 20]), None);
    }

    /// A server that speaks like a SAT>IP box: what it was asked, and the
    /// RTP it sends after PLAY (`data`, over and over).
    pub struct Fake {
        pub url: String,
        pub requests: Arc<Mutex<Vec<String>>>,
    }

    pub fn fake(data: Vec<Vec<u8>>, refuse_setup: bool) -> Fake {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let url = format!("rtsp://127.0.0.1:{port}/?avm=1&freq=450&msys=dvbc&pids=0,17,18");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let reqs = requests.clone();
        std::thread::spawn(move || {
            let (s, _) = l.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut w = s;
            let sending = Arc::new(AtomicBool::new(false));
            let mut client_port = 0u16;
            loop {
                let mut head = Vec::new();
                loop {
                    let mut line = String::new();
                    if r.read_line(&mut line).unwrap_or(0) == 0 {
                        sending.store(false, Ordering::SeqCst);
                        return;
                    }
                    if line.trim().is_empty() {
                        break;
                    }
                    head.push(line.trim().to_string());
                }
                let cseq = head.iter().find_map(|h| h.strip_prefix("CSeq: ")).unwrap_or("0").to_string();
                let method = head[0].split(' ').next().unwrap().to_string();
                reqs.lock().unwrap().push(head.join("|"));
                let mut extra = String::new();
                let mut body = String::new();
                let mut status = "200 OK";
                match method.as_str() {
                    "DESCRIBE" => {
                        body = "v=0\r\ns=SatIPServer:1 0,0,4\r\nm=video 0 RTP/AVP 33\r\na=control:stream=1\r\n".into();
                        let base = head[0].split(' ').nth(1).unwrap();
                        extra = format!("Content-Base: {base}\r\nContent-Type: application/sdp\r\n");
                    }
                    "SETUP" if refuse_setup => status = "503 Service Unavailable",
                    "SETUP" => {
                        let t = head.iter().find_map(|h| h.strip_prefix("Transport: ")).unwrap();
                        let p = t.split("client_port=").nth(1).unwrap().split('-').next().unwrap();
                        client_port = p.parse().unwrap();
                        extra = format!(
                            "Session: 0123ABCD;timeout=30\r\nTransport: {t};server_port=6970-6971\r\ncom.ses.streamID: 1\r\n"
                        );
                    }
                    "PLAY" => {
                        sending.store(true, Ordering::SeqCst);
                        let (go, data) = (sending.clone(), data.clone());
                        std::thread::spawn(move || {
                            let u = UdpSocket::bind("127.0.0.1:0").unwrap();
                            let mut seq = 0u16;
                            while go.load(Ordering::SeqCst) {
                                for d in &data {
                                    let mut p = vec![0x80, 33];
                                    p.extend_from_slice(&seq.to_be_bytes());
                                    p.extend_from_slice(&[0; 8]);
                                    p.extend_from_slice(d);
                                    seq = seq.wrapping_add(1);
                                    let _ = u.send_to(&p, ("127.0.0.1", client_port));
                                    std::thread::sleep(Duration::from_millis(2));
                                }
                            }
                        });
                    }
                    "TEARDOWN" => sending.store(false, Ordering::SeqCst),
                    _ => {}
                }
                let resp =
                    format!("RTSP/1.0 {status}\r\nCSeq: {cseq}\r\n{extra}Content-Length: {}\r\n\r\n{body}", body.len());
                if w.write_all(resp.as_bytes()).is_err() {
                    return;
                }
            }
        });
        Fake { url, requests }
    }

    #[test]
    fn receives_until_told_to_stop() {
        let f = fake(vec![vec![0x47; 188 * 7]], false);
        let mut got = 0;
        let sum = receive(&f.url, Duration::from_secs(10), &mut |d| {
            got += d.len();
            if got >= 188 * 70 { Flow::Stop } else { Flow::More }
        })
        .unwrap();
        assert!(sum.stopped && sum.datagrams >= 10, "{sum:?}");
        let reqs = f.requests.lock().unwrap().clone();
        let methods: Vec<&str> = reqs.iter().map(|r| r.split(' ').next().unwrap()).collect();
        assert_eq!(methods, ["OPTIONS", "DESCRIBE", "SETUP", "PLAY", "TEARDOWN"]);
        assert!(reqs[2].starts_with(&format!("SETUP {}/stream=1 ", f.url)), "{}", reqs[2]);
        assert!(reqs[3].contains("Session: 0123ABCD") && reqs[3].starts_with(&format!("PLAY {} ", f.url)));
    }

    #[test]
    fn no_tuner() {
        let f = fake(vec![], true);
        let e = receive(&f.url, Duration::from_secs(5), &mut |_| Flow::More).unwrap_err();
        assert_eq!(e.to_string(), "no free tuner on the box (RTSP 503 to SETUP)");
    }
}
