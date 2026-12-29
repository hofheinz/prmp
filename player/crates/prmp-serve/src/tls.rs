//! HTTPS for people's devices on the local network, without certificates that
//! anybody signs: the service has a self-signed one ([`Identity`]), and
//! whoever pairs with it is told its fingerprint and accepts no other, so no
//! CA or host name is involved. The player keeps its certificate for good, a
//! computer that receives photos from a phone makes one for the occasion.
//!
//! The fingerprint ([`Identity::fingerprint`]: lower-case hex of the
//! SHA-256 of the DER certificate) is what the link's `fp=` carries. TLS 1.3
//! only, with ALPN `h2` and `http/1.1`.

use crate::files::{self, Keep};
use axum::Router;
use axum::extract::ConnectInfo;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use std::net::IpAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// Connections at a time, in all and from one address (an app needs a few:
/// requests, the events, the touchpad, pictures).
const MAX_CONNECTIONS: usize = 128;
const MAX_CONNECTIONS_PER_ADDRESS: usize = 24;

/// A certificate with its key.
pub struct Identity {
    cert_der: Vec<u8>,
    key_der: Vec<u8>,
    /// SHA-256 of the DER certificate, lower-case hex.
    pub fingerprint: String,
}

impl Identity {
    /// A new one, named after `host`: ECDSA P-256, valid 2025 to 2075.
    pub fn new(host: &str) -> anyhow::Result<Self> {
        let mut params = rcgen::CertificateParams::new(vec![host.to_string(), format!("{host}.local")])?;
        params.distinguished_name.push(rcgen::DnType::CommonName, format!("prmp on {host}"));
        params.not_before = rcgen::date_time_ymd(2025, 1, 1);
        params.not_after = rcgen::date_time_ymd(2075, 1, 1);
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)?;
        let cert = params.self_signed(&key)?;
        Ok(Self::of(cert.der().to_vec(), key.serialize_der()))
    }

    fn of(cert_der: Vec<u8>, key_der: Vec<u8>) -> Self {
        let fingerprint = crate::system::sha256_hex(&cert_der);
        Identity { cert_der, key_der, fingerprint }
    }

    /// The one kept in `tls/cert.der` and `key.der` (PKCS#8, mode 0600, the
    /// folder 0700) of the folder `dir`, made when there is none. It is kept
    /// for good; without it every app must be paired again.
    pub fn load_or_create(dir: &Path, host: &str) -> anyhow::Result<Self> {
        let tls = dir.join("tls");
        let cert_path = tls.join("cert.der");
        let key_path = tls.join("key.der");
        // The certificate is written last: without it no app was paired yet.
        if !cert_path.exists() {
            std::fs::create_dir_all(&tls)?;
            set_mode(&tls, 0o700)?;
            let new = Self::new(host)?;
            files::write(&key_path, &new.key_der, Keep::Secret)?;
            files::write(&cert_path, &new.cert_der, Keep::Settings)?;
            tracing::info!("created TLS certificate for {host}");
        }
        anyhow::ensure!(
            key_path.exists(),
            "{} is missing: put it back from a backup, or remove {} too for a new certificate (every app must then be paired again)",
            key_path.display(),
            cert_path.display()
        );
        Ok(Self::of(std::fs::read(&cert_path)?, std::fs::read(&key_path)?))
    }

    /// For [`serve`].
    pub fn server_config(&self) -> anyhow::Result<Arc<rustls::ServerConfig>> {
        // ring keeps the build simple on the Pi (no cmake/clang for aws-lc).
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let mut cfg = rustls::ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])?
            .with_no_client_auth()
            .with_single_cert(
                vec![CertificateDer::from(self.cert_der.clone())],
                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.key_der.clone())),
            )?;
        cfg.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        Ok(Arc::new(cfg))
    }

    /// Fingerprint grouped for reading aloud/comparing: "AB12 CD34 …" (first 16 bytes).
    pub fn fingerprint_short(&self) -> String {
        self.fingerprint[..32]
            .to_uppercase()
            .as_bytes()
            .chunks(4)
            .map(|c| std::str::from_utf8(c).unwrap())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn set_mode(p: &Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode))
}

/// Accept TCP connections, those `allowed` (from an address, to one of this
/// computer), then serve TLS until this is dropped; connections that are open
/// then go on. At most `MAX_CONNECTIONS` connections at a time and
/// `MAX_CONNECTIONS_PER_ADDRESS` from one address (more are closed at
/// once); a TLS handshake has 10 s, a request's head 30 s (also the most a
/// HTTP/1.1 connection may sit idle between requests). HTTP/1.1 and
/// HTTP/2 (ALPN; pings every 30 s find dead peers), with upgrades for the
/// WebSockets; the peer address is passed to handlers as `ConnectInfo`.
/// Refusals are logged at most once a minute each.
pub async fn serve(
    listener: tokio::net::TcpListener,
    allowed: impl Fn(IpAddr, IpAddr) -> bool,
    tls: Arc<rustls::ServerConfig>,
    app: Router,
) {
    use hyper_util::rt::{TokioExecutor, TokioIo, TokioTimer};
    use tower::ServiceExt;
    let acceptor = tokio_rustls::TlsAcceptor::from(tls);
    let conns = Arc::new(tokio::sync::Semaphore::new(MAX_CONNECTIONS));
    let per_address = Arc::new(PerAddress::default());
    let (mut refused_net, mut refused_busy) = (Hush::default(), Hush::default());
    loop {
        let (tcp, peer) = match listener.accept().await {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!("accept failed: {e}");
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let local = match tcp.local_addr() {
            Ok(a) => a,
            Err(_) => continue,
        };
        if !allowed(peer.ip(), local.ip()) {
            if let Some(more) = refused_net.speak() {
                tracing::info!("refused connection from {peer} (not on an allowed network){more}");
            }
            continue;
        }
        let Some(slot) = per_address.take(peer.ip()) else {
            if let Some(more) = refused_busy.speak() {
                tracing::warn!("too many connections from {}; refusing more{more}", peer.ip());
            }
            continue;
        };
        let Ok(permit) = conns.clone().try_acquire_owned() else {
            if let Some(more) = refused_busy.speak() {
                tracing::warn!("too many connections; refusing {peer}{more}");
            }
            continue;
        };
        let acceptor = acceptor.clone();
        let app = app.clone();
        tokio::spawn(async move {
            let _permit = (permit, slot);
            let _ = tcp.set_nodelay(true);
            let tls = match tokio::time::timeout(Duration::from_secs(10), acceptor.accept(tcp)).await {
                Ok(Ok(s)) => s,
                Ok(Err(e)) => {
                    tracing::debug!("TLS handshake with {peer} failed: {e}");
                    return;
                }
                Err(_) => return,
            };
            let svc = hyper::service::service_fn(move |mut req: hyper::Request<hyper::body::Incoming>| {
                req.extensions_mut().insert(ConnectInfo(peer));
                app.clone().oneshot(req)
            });
            let mut builder = hyper_util::server::conn::auto::Builder::new(TokioExecutor::new());
            builder.http1().timer(TokioTimer::new()).header_read_timeout(Duration::from_secs(30));
            builder
                .http2()
                .timer(TokioTimer::new())
                .keep_alive_interval(Some(Duration::from_secs(30)))
                .keep_alive_timeout(Duration::from_secs(20))
                .max_concurrent_streams(64);
            if let Err(e) = builder.serve_connection_with_upgrades(TokioIo::new(tls), svc).await {
                tracing::debug!("connection {peer}: {e}");
            }
        });
    }
}

/// Open connections per client address.
#[derive(Default)]
struct PerAddress(std::sync::Mutex<std::collections::HashMap<IpAddr, usize>>);

/// One connection counted in [`PerAddress`] until dropped.
struct AddressSlot(Arc<PerAddress>, IpAddr);

impl PerAddress {
    /// A slot for one more connection from `ip`, if it has fewer than
    /// [`MAX_CONNECTIONS_PER_ADDRESS`].
    fn take(self: &Arc<Self>, ip: IpAddr) -> Option<AddressSlot> {
        let mut m = self.0.lock().unwrap();
        let n = m.entry(ip).or_insert(0);
        if *n >= MAX_CONNECTIONS_PER_ADDRESS {
            return None;
        }
        *n += 1;
        Some(AddressSlot(self.clone(), ip))
    }
}

impl Drop for AddressSlot {
    fn drop(&mut self) {
        let mut m = self.0.0.lock().unwrap();
        if let Some(n) = m.get_mut(&self.1) {
            *n -= 1;
            if *n == 0 {
                m.remove(&self.1);
            }
        }
    }
}

/// A log message at most once a minute, telling how many were left out.
#[derive(Default)]
struct Hush {
    last: Option<std::time::Instant>,
    quiet: u64,
}

impl Hush {
    /// `Some(suffix)` when it may be logged now (the suffix counts the
    /// ones left out since), else `None`.
    fn speak(&mut self) -> Option<String> {
        if self.last.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
            self.quiet += 1;
            return None;
        }
        self.last = Some(std::time::Instant::now());
        let more = match std::mem::take(&mut self.quiet) {
            0 => String::new(),
            n => format!(" ({n} more in the last minute)"),
        };
        Some(more)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_is_created_once() {
        let dir = tempfile::tempdir().unwrap();
        let a = Identity::load_or_create(dir.path(), "pi").unwrap();
        let b = Identity::load_or_create(dir.path(), "pi").unwrap();
        assert_eq!(a.fingerprint, b.fingerprint);
        assert_eq!(a.fingerprint.len(), 64);
        assert_eq!(a.fingerprint_short().len(), 39);
        a.server_config().unwrap();
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(dir.path().join("tls/key.der")).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        // A key without its certificate (the power went in between): both
        // are made again. The other way round, say so.
        std::fs::remove_file(dir.path().join("tls/cert.der")).unwrap();
        let c = Identity::load_or_create(dir.path(), "pi").unwrap();
        assert_ne!(a.fingerprint, c.fingerprint);
        c.server_config().unwrap();
        std::fs::remove_file(dir.path().join("tls/key.der")).unwrap();
        assert!(
            Identity::load_or_create(dir.path(), "pi").is_err_and(|e| e.to_string().contains("key.der is missing"))
        );
    }

    /// One address gets at most its share of connections; closing one
    /// frees a place.
    #[test]
    fn connections_per_address() {
        let per = Arc::new(PerAddress::default());
        let (a, b): (IpAddr, IpAddr) = ("192.168.1.2".parse().unwrap(), "192.168.1.3".parse().unwrap());
        let mut held: Vec<AddressSlot> = (0..MAX_CONNECTIONS_PER_ADDRESS).map(|_| per.take(a).unwrap()).collect();
        assert!(per.take(a).is_none(), "one more from the same address");
        assert!(per.take(b).is_some(), "another address");
        held.pop();
        assert!(per.take(a).is_some(), "a place became free");
        drop(held);
        // The address that took the last place above still holds it.
        assert_eq!(per.0.lock().unwrap().get(&a), None, "slots dropped with their connections");
    }

    /// Refusals are logged once a minute, then with how many were left out.
    #[test]
    fn hushed_logging() {
        let mut h = Hush::default();
        assert_eq!(h.speak().as_deref(), Some(""));
        assert_eq!(h.speak(), None);
        assert_eq!(h.speak(), None);
        h.last = Some(std::time::Instant::now() - Duration::from_secs(61));
        assert_eq!(h.speak().as_deref(), Some(" (2 more in the last minute)"));
    }
}
