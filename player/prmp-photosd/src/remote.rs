//! The player, as this computer reaches it (docs/API.md): HTTPS, with the
//! certificate that was pinned when prmp Photos was paired, and its token.
//!
//! One request after the other on one connection, which is opened again when
//! it is gone.

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use futures_util::StreamExt;
use http_body_util::BodyExt;
use hyper::body::Incoming;
use hyper::client::conn::http1::SendRequest;
use hyper_util::rt::TokioIo;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Where the interface is.
const BASE: &str = "/api/v2";
/// So long a connection may take to come about.
const REACH: Duration = Duration::from_secs(6);
/// So long the player may take for an answer: it may have to look through a
/// large folder, or write a long film to its disk.
const PATIENCE: Duration = Duration::from_secs(600);
/// So long a file may stand still on its way.
const STANDSTILL: Duration = Duration::from_secs(60);
/// So much of a file is read and sent at a time.
const PIECE: usize = 256 * 1024;

/// How the player is reached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pairing {
    /// Its address.
    pub host: String,
    pub port: u16,
    /// The SHA-256 of its certificate, 64 hex digits.
    pub fingerprint: String,
    pub token: String,
}

/// Why something did not work.
#[derive(Debug, thiserror::Error)]
pub enum Trouble {
    /// It does not answer: not at home, or the player is off.
    #[error("the player does not answer: {0}")]
    Away(String),
    /// Something answers with another certificate.
    #[error("another player answers at this address")]
    Stranger,
    /// It said no; `code` as in docs/API.md.
    #[error("{message}")]
    Refused { status: u16, code: String, message: String },
    /// A file of this computer could not be read or written.
    #[error("{0}")]
    Here(#[from] std::io::Error),
    /// The folder of the library is not there, or not all of it can be read.
    #[error("{0}")]
    Library(String),
}

fn away(e: impl std::fmt::Display) -> Trouble {
    Trouble::Away(e.to_string())
}

type Result<T> = std::result::Result<T, Trouble>;

/// The cryptography, as in prmpd: ring needs no cmake or clang to build.
#[allow(deprecated)]
fn provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

/// Accepts the one certificate with this fingerprint, whoever signed it.
#[derive(Debug)]
struct Pinned {
    fingerprint: String,
    /// Another one was shown.
    stranger: Mutex<bool>,
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> std::result::Result<ServerCertVerified, rustls::Error> {
        if prmp_serve::system::sha256_hex(end_entity) == self.fingerprint.to_ascii_lowercase() {
            return Ok(ServerCertVerified::assertion());
        }
        *self.stranger.lock().unwrap() = true;
        Err(rustls::Error::General("another certificate than at pairing".into()))
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &rustls::DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General("TLS 1.3 only".into()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        let known = provider().signature_verification_algorithms;
        rustls::crypto::verify_tls13_signature(message, cert, dss, &known)
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        provider().signature_verification_algorithms.supported_schemes()
    }
}

/// `text` for an address, with everything encoded that may mean something.
pub fn encoded(text: &str) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"-_.~".contains(&b);
    text.bytes().map(|b| if plain(b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// The connection to the player.
pub struct Remote {
    at: Pairing,
    conn: Option<SendRequest<Body>>,
}

impl Remote {
    pub fn new(at: Pairing) -> Remote {
        Remote { at, conn: None }
    }

    async fn connect(&mut self) -> Result<&mut SendRequest<Body>> {
        if self.conn.as_ref().is_none_or(|c| c.is_closed()) {
            self.conn = None;
            let c = tokio::time::timeout(REACH, self.open()).await.map_err(|_| away("no answer in time"))??;
            self.conn = Some(c);
        }
        let c = self.conn.as_mut().expect("just made");
        c.ready().await.map_err(away)?;
        Ok(c)
    }

    async fn open(&self) -> Result<SendRequest<Body>> {
        let host = self.at.host.trim_start_matches('[').trim_end_matches(']');
        let tcp = tokio::net::TcpStream::connect((host, self.at.port)).await.map_err(away)?;
        let _ = tcp.set_nodelay(true);
        let pinned = Arc::new(Pinned { fingerprint: self.at.fingerprint.clone(), stranger: Mutex::default() });
        let config = rustls::ClientConfig::builder_with_provider(Arc::new(provider()))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(away)?
            .dangerous()
            .with_custom_certificate_verifier(pinned.clone())
            .with_no_client_auth();
        // The name does not matter: the certificate is known.
        let name = ServerName::try_from("prmp").expect("a valid name");
        let tls = tokio_rustls::TlsConnector::from(Arc::new(config)).connect(name, tcp).await;
        let tls = tls.map_err(|e| if *pinned.stranger.lock().unwrap() { Trouble::Stranger } else { away(e) })?;
        let (send, conn) = hyper::client::conn::http1::handshake(TokioIo::new(tls)).await.map_err(away)?;
        tokio::spawn(async move {
            if let Err(e) = conn.await {
                tracing::debug!("the connection to the player ended: {e}");
            }
        });
        Ok(send)
    }

    /// Send a request; an answer that is no success is a [`Trouble::Refused`].
    async fn ask(
        &mut self,
        method: Method,
        path: &str,
        query: &[(&str, &str)],
        length: Option<u64>,
        body: Body,
        sent: Arc<AtomicU64>,
    ) -> Result<hyper::Response<Incoming>> {
        let q: Vec<String> = query.iter().map(|(k, v)| format!("{k}={}", encoded(v))).collect();
        let q = if q.is_empty() { String::new() } else { format!("?{}", q.join("&")) };
        let mut r = Request::builder()
            .method(method)
            .uri(format!("{BASE}{path}{q}"))
            .header(header::HOST, "prmp")
            .header(header::USER_AGENT, concat!("prmp-photosd/", env!("CARGO_PKG_VERSION")))
            .header(header::AUTHORIZATION, format!("Bearer {}", self.at.token));
        if let Some(l) = length {
            r = r.header(header::CONTENT_LENGTH, l);
        }
        let r = r.body(body).map_err(away)?;
        let c = self.connect().await?;
        let mut answer = std::pin::pin!(c.send_request(r));
        let (mut before, mut since) = (0, Instant::now());
        let res = loop {
            match tokio::time::timeout(REACH, &mut answer).await {
                Ok(r) => break r.map_err(away),
                Err(_) => {
                    let now = sent.load(Ordering::Relaxed);
                    if now != before {
                        (before, since) = (now, Instant::now());
                    }
                    let all = length.is_none_or(|l| now >= l);
                    if since.elapsed() > if all { PATIENCE } else { STANDSTILL } {
                        break Err(away("no answer in time"));
                    }
                }
            }
        };
        let res = match res {
            Ok(r) => r,
            Err(e) => {
                self.conn = None;
                return Err(e);
            }
        };
        if res.status().is_success() {
            return Ok(res);
        }
        let status = res.status();
        let v: Value = serde_json::from_slice(&self.body(res).await?).unwrap_or_default();
        // The rest of the file was not taken: nothing else fits on this
        // connection.
        if length.is_some() {
            self.conn = None;
        }
        let text = |k: &str| v[k].as_str().map(str::to_string);
        Err(Trouble::Refused {
            status: status.as_u16(),
            code: text("error").unwrap_or_default(),
            message: text("message").unwrap_or_else(|| status.to_string()),
        })
    }

    async fn body(&mut self, res: hyper::Response<Incoming>) -> Result<Vec<u8>> {
        match tokio::time::timeout(PATIENCE, res.into_body().collect()).await {
            Ok(Ok(b)) => Ok(b.to_bytes().to_vec()),
            Ok(Err(e)) => {
                self.conn = None;
                Err(away(e))
            }
            Err(_) => {
                self.conn = None;
                Err(away("the answer broke off"))
            }
        }
    }

    /// A request and its answer in JSON.
    pub async fn json(&mut self, method: Method, path: &str, body: Option<&impl Serialize>) -> Result<Value> {
        let data = match body {
            Some(b) => serde_json::to_vec(b).map_err(away)?,
            None => Vec::new(),
        };
        let res = self
            .ask(method, path, &[], Some(data.len() as u64), Body::from(data), Arc::new(AtomicU64::new(u64::MAX)))
            .await?;
        serde_json::from_slice(&self.body(res).await?).map_err(away)
    }

    /// Send a file of `bytes`; `sent` counts them.
    pub async fn send(
        &mut self,
        path: &str,
        query: &[(&str, &str)],
        file: &Path,
        bytes: u64,
        sent: Arc<AtomicU64>,
    ) -> Result<()> {
        sent.store(0, Ordering::Relaxed);
        let mut f = std::fs::File::open(file)?;
        let (tx, rx) = tokio::sync::mpsc::channel::<std::io::Result<Vec<u8>>>(4);
        tokio::task::spawn_blocking(move || {
            // No more than was said, should it grow meanwhile.
            let mut left = bytes;
            while left > 0 {
                let mut piece = vec![0; PIECE.min(left.min(PIECE as u64) as usize)];
                let piece = match std::io::Read::read(&mut f, &mut piece) {
                    Ok(0) => Err(std::io::Error::other("the file became shorter")),
                    Ok(n) => {
                        left -= n as u64;
                        piece.truncate(n);
                        Ok(piece)
                    }
                    Err(e) => Err(e),
                };
                let over = piece.is_err();
                if tx.blocking_send(piece).is_err() || over {
                    return;
                }
            }
        });
        let count = sent.clone();
        let stream = futures_util::stream::unfold(rx, |mut rx| async { Some((rx.recv().await?, rx)) });
        let stream = stream.inspect(move |p| {
            count.fetch_add(p.as_ref().map_or(0, |p| p.len() as u64), Ordering::Relaxed);
        });
        let res = self.ask(Method::PUT, path, query, Some(bytes), Body::from_stream(stream), sent).await?;
        self.body(res).await?;
        Ok(())
    }

    /// Get a file; `piece` takes it bit by bit. How long it was.
    pub async fn fetch(
        &mut self,
        path: &str,
        query: &[(&str, &str)],
        mut piece: impl FnMut(&[u8]) -> std::io::Result<()>,
    ) -> Result<u64> {
        let res = self.ask(Method::GET, path, query, None, Body::empty(), Arc::default()).await?;
        let mut body = res.into_body().into_data_stream();
        let mut all = 0;
        loop {
            match tokio::time::timeout(STANDSTILL, body.next()).await {
                Ok(None) => return Ok(all),
                Ok(Some(Ok(data))) => {
                    all += data.len() as u64;
                    if let Err(e) = piece(&data) {
                        self.conn = None;
                        return Err(e.into());
                    }
                }
                Ok(Some(Err(e))) => {
                    self.conn = None;
                    return Err(away(e));
                }
                Err(_) => {
                    self.conn = None;
                    return Err(away("the file broke off"));
                }
            }
        }
    }
}

impl Trouble {
    /// Whether the player's disk is full.
    pub fn is_full(&self) -> bool {
        matches!(self, Trouble::Refused { status, .. } if *status == StatusCode::INSUFFICIENT_STORAGE.as_u16())
    }

    /// Whether this computer or its library is no longer known there.
    pub fn is_rejection(&self) -> bool {
        matches!(self, Trouble::Refused { status: 401 | 403 | 409, .. })
    }

    /// A word for a program and a text for people.
    pub fn told(&self) -> (&str, String) {
        let code = match self {
            Trouble::Away(_) => "away",
            Trouble::Stranger => "stranger",
            Trouble::Library(_) => "library_missing",
            Trouble::Here(e) if e.kind() == std::io::ErrorKind::StorageFull => "disk_full_here",
            Trouble::Here(_) => "unreadable_here",
            Trouble::Refused { code, .. } => code,
        };
        (code, self.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(encoded("Sea & sun/ä 1+2.jpg"), "Sea%20%26%20sun%2F%C3%A4%201%2B2.jpg");
    }
}
