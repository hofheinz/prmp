//! The TLS server the API is reached through.

use super::*;

/// Connections at a time, in all and from one address (an app needs a few:
/// requests, the events, the touchpad, pictures).
const MAX_CONNECTIONS: usize = 128;
const MAX_CONNECTIONS_PER_ADDRESS: usize = 24;

/// Accept TCP connections, filter by source network, then serve TLS.
/// At most [`MAX_CONNECTIONS`] connections at a time and
/// [`MAX_CONNECTIONS_PER_ADDRESS`] from one address (more are closed at
/// once); a TLS handshake has 10 s, a request's head 30 s (also the most a
/// HTTP/1.1 connection may sit idle between requests). HTTP/1.1 and
/// HTTP/2 (ALPN; pings every 30 s find dead peers), with upgrades for the
/// WebSockets; the peer address is passed to handlers as `ConnectInfo`.
/// Refusals are logged at most once a minute each.
pub async fn serve_tls(
    listener: tokio::net::TcpListener,
    filter: Arc<NetFilter>,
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
        if !filter.allowed(peer.ip(), local.ip()) {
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
struct PerAddress(std::sync::Mutex<std::collections::HashMap<std::net::IpAddr, usize>>);

/// One connection counted in [`PerAddress`] until dropped.
struct AddressSlot(Arc<PerAddress>, std::net::IpAddr);

impl PerAddress {
    /// A slot for one more connection from `ip`, if it has fewer than
    /// [`MAX_CONNECTIONS_PER_ADDRESS`].
    fn take(self: &Arc<Self>, ip: std::net::IpAddr) -> Option<AddressSlot> {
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

    /// One address gets at most its share of connections; closing one
    /// frees a place.
    #[test]
    fn connections_per_address() {
        let per = Arc::new(PerAddress::default());
        let (a, b): (std::net::IpAddr, std::net::IpAddr) =
            ("192.168.1.2".parse().unwrap(), "192.168.1.3".parse().unwrap());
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
