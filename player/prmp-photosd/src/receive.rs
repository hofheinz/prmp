//! Photos from a phone in the same network, without the player: on a trip
//! (DESIGN §8.23).
//!
//! prmp Photos shows a QR code, the [link] of this door, which the app reads.
//! The door is the only thing of the service that the network reaches. It is
//! open while the program shows the code ([`Receiver::keep_open`], again and
//! again), and a minute more at most: with a certificate and a key made for
//! the occasion, and with the few routes a phone needs, none of which shows a
//! photo of the library or changes one.
//!
//! [link]: Receiver::open

use crate::service::Service;
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{get, put};
use axum::{Json, Router};
use prmp_serve::api::{ApiError, ApiResult, Body, ok};
use prmp_serve::photos::api::Who;
use prmp_serve::photos::plain_name;
use prmp_serve::{system, tls};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use tokio::net::TcpListener;

/// Always the same if it is free, so that a firewall can be told
/// (desktop/data/prmp-photos.ufw).
const PORT: u16 = 7444;
/// So long it stays open without the program.
const OPEN: Duration = Duration::from_secs(60);
/// A phone that has not reported for so long, in the middle of its photos, is
/// no longer there.
const GONE: Duration = Duration::from_secs(20);

/// The door for phones.
#[derive(Default)]
pub struct Receiver {
    open: Mutex<Option<Open>>,
}

struct Open {
    key: String,
    /// Behind the addresses in the link.
    rest: String,
    until: Instant,
    phones: BTreeMap<String, Phone>,
    listening: tokio::task::AbortHandle,
}

/// What a phone says about itself.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    /// What it is called.
    name: String,
    /// So many photos it sends; none: it is still comparing.
    photos: Option<usize>,
    /// So many of them are still to come.
    #[serde(default)]
    left: usize,
}

struct Phone {
    says: Report,
    at: Instant,
}

/// Why there is no door.
#[derive(Debug, thiserror::Error)]
pub enum Closed {
    #[error("there is no library to take photos into, or its folder cannot be written to")]
    NoLibrary,
    #[error("this computer is not in a network")]
    NoNetwork,
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

impl From<Closed> for ApiError {
    fn from(e: Closed) -> Self {
        match e {
            Closed::NoLibrary => ApiError::new(StatusCode::NOT_FOUND, "no_library", e.to_string()),
            Closed::NoNetwork => ApiError::conflict("no_network", e.to_string()),
            Closed::Other(e) => prmp_serve::api::internal(e),
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.listening.abort();
    }
}

impl Receiver {
    /// Open the door, or keep it open: `{link, phones: [{name, photos, left,
    /// state}]}`. The link has the addresses of now: someone may join another
    /// network meanwhile.
    pub async fn keep_open(&self, s: &Arc<Service>) -> Result<Value, Closed> {
        if let Some(o) = self.open.lock().unwrap().as_mut() {
            o.until = Instant::now() + OPEN;
            return o.json();
        }
        let ph = s.photos.clone().filter(|p| p.takes_uploads()).ok_or(Closed::NoLibrary)?;
        if addresses().is_empty() {
            return Err(Closed::NoNetwork);
        }
        let identity = tls::Identity::new("prmp Photos")?;
        let key = system::hex(&system::random_bytes::<16>());
        let listener = listen().await.map_err(anyhow::Error::from)?;
        let port = listener.local_addr().map_err(anyhow::Error::from)?.port();
        let name = crate::remote::encoded(&s.settings().name);
        let rest = format!("p={port}&fp={}&k={key}&n={name}", identity.fingerprint);
        let app = router(s, ph);
        let config = identity.server_config()?;
        // The key is all it takes: whoever is in the network may knock.
        let listening = tokio::spawn(tls::serve(listener, |_, _| true, config, app)).abort_handle();
        let open = Open { key, rest, until: Instant::now() + OPEN, phones: BTreeMap::new(), listening };
        let json = open.json();
        *self.open.lock().unwrap() = Some(open);
        tracing::info!("phones can send photos here, port {port}");
        tokio::spawn(close_in_time(Arc::downgrade(s)));
        json
    }

    pub fn close(&self) {
        if self.open.lock().unwrap().take().is_some() {
            tracing::info!("phones can no longer send photos here");
        }
    }

    /// Whether the door with this key is open.
    fn lets_in(&self, key: &str) -> bool {
        let open = self.open.lock().unwrap();
        // Of their hashes, so that the time says nothing about the key.
        open.as_ref().is_some_and(|o| system::sha256_hex(o.key.as_bytes()) == system::sha256_hex(key.as_bytes()))
    }
}

/// Close it when the program no longer asks for it.
async fn close_in_time(s: Weak<Service>) {
    loop {
        tokio::time::sleep(Duration::from_secs(5)).await;
        let Some(s) = s.upgrade() else { return };
        let until = s.receiver.open.lock().unwrap().as_ref().map(|o| o.until);
        match until {
            None => return,
            Some(t) if t < Instant::now() => return s.receiver.close(),
            Some(_) => {}
        }
    }
}

impl Open {
    fn json(&self) -> Result<Value, Closed> {
        let hosts: Vec<String> = addresses().iter().map(IpAddr::to_string).collect();
        if hosts.is_empty() {
            return Err(Closed::NoNetwork);
        }
        let link = format!("prmp://photos?h={}&{}", hosts.join(","), self.rest);
        Ok(json!({"link": link, "phones": self.phones()}))
    }

    fn phones(&self) -> Value {
        let phones = self.phones.values().map(|p| {
            let state = match p.says.photos {
                Some(_) if p.says.left == 0 => "done",
                _ if p.at.elapsed() > GONE => "gone",
                None => "comparing",
                Some(_) => "sending",
            };
            json!({"name": p.says.name, "photos": p.says.photos, "left": p.says.left, "state": state})
        });
        phones.collect()
    }
}

async fn listen() -> std::io::Result<TcpListener> {
    let all = [(IpAddr::from(Ipv6Addr::UNSPECIFIED), PORT), (Ipv4Addr::UNSPECIFIED.into(), PORT)];
    let any = [(IpAddr::from(Ipv6Addr::UNSPECIFIED), 0), (Ipv4Addr::UNSPECIFIED.into(), 0)];
    let mut last = std::io::Error::other("no address");
    for at in all.into_iter().chain(any) {
        match TcpListener::bind(at).await {
            Ok(l) => return Ok(l),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// The addresses a phone may reach this computer at, the likeliest first.
fn addresses() -> Vec<IpAddr> {
    let route = std::fs::read_to_string("/proc/net/route").unwrap_or_default();
    let main = main_interface(&route);
    let mut all: Vec<(bool, String, IpAddr)> = Vec::new();
    for a in nix::ifaddrs::getifaddrs().into_iter().flatten() {
        use nix::net::if_::InterfaceFlags as F;
        // (Tunnels lead elsewhere; bridges of virtual machines and containers
        // end in this computer.)
        let real = a.flags.contains(F::IFF_UP | F::IFF_BROADCAST) && !a.flags.contains(F::IFF_LOOPBACK);
        let inside = ["docker", "br-", "virbr", "veth", "vnet"].iter().any(|p| a.interface_name.starts_with(p));
        let Some(addr) = a.address.filter(|_| real && !inside) else { continue };
        let ip = match (addr.as_sockaddr_in(), addr.as_sockaddr_in6()) {
            (Some(v4), _) if !v4.ip().is_link_local() => IpAddr::V4(v4.ip()),
            (_, Some(v6)) if !v6.ip().is_unicast_link_local() => IpAddr::V6(v6.ip()),
            _ => continue,
        };
        all.push((main.as_deref() != Some(&a.interface_name), a.interface_name, ip));
    }
    // IPv6 only where there is nothing else: a code with less in it is read
    // more easily.
    let has_v4 = all.iter().any(|(_, _, ip)| ip.is_ipv4());
    all.retain(|(_, _, ip)| ip.is_ipv4() == has_v4);
    all.sort();
    all.dedup_by(|a, b| a.2 == b.2);
    all.into_iter().map(|(_, _, ip)| ip).take(4).collect()
}

/// The interface that leads to the internet, of `/proc/net/route`.
fn main_interface(route: &str) -> Option<String> {
    let lines = route.lines().skip(1).map(|l| l.split_whitespace().collect::<Vec<_>>());
    let ways = lines.filter(|f| f.len() > 7 && f[1] == "00000000" && f[7] == "00000000");
    ways.min_by_key(|f| f[6].parse::<u32>().unwrap_or(u32::MAX)).map(|f| f[0].to_string())
}

/// What a phone may do.
fn router(s: &Arc<Service>, ph: Arc<prmp_serve::photos::Photos>) -> Router {
    let api = Router::new()
        .route("/status", get(status))
        .route("/phone", put(report))
        .with_state(s.clone())
        .merge(prmp_serve::photos::api::taking().with_state(ph))
        .fallback(|| async { ApiError::new(StatusCode::NOT_FOUND, "no_route", "there is no such address") });
    let s = Arc::downgrade(s);
    Router::new().nest("/api/v2", api).layer(middleware::from_fn(move |mut r: Request, next: Next| {
        let s = s.clone();
        async move {
            let given = r.headers().get(header::AUTHORIZATION).and_then(|h| h.to_str().ok());
            let given = given.and_then(|h| h.strip_prefix("Bearer ")).unwrap_or_default().to_string();
            // (A connection may outlast its door.)
            if !s.upgrade().is_some_and(|s| s.receiver.lets_in(&given)) {
                let why = "this computer no longer takes photos with this code";
                return Err(ApiError::new(StatusCode::UNAUTHORIZED, "unauthorized", why));
            }
            r.extensions_mut().insert(Who("phone".into()));
            Ok::<Response, ApiError>(next.run(r).await)
        }
    }))
}

async fn status(State(s): State<Arc<Service>>) -> ApiResult {
    Ok(Json(json!({
        "type": "status",
        "server": {
            "name": s.settings().name,
            "version": env!("CARGO_PKG_VERSION"),
            "api_version": crate::server::API_VERSION,
            "capabilities": ["photo_uploads"],
        },
    })))
}

/// A phone says who it is and how it is getting on.
async fn report(State(s): State<Arc<Service>>, Body(mut r): Body<Report>) -> ApiResult {
    r.name = plain_name(&r.name);
    if r.name.is_empty() {
        return Err(ApiError::bad("the name of the phone"));
    }
    let phones = {
        let mut open = s.receiver.open.lock().unwrap();
        let Some(o) = open.as_mut() else { return ok() };
        if o.phones.len() >= 20 && !o.phones.contains_key(&r.name) {
            return Err(ApiError::bad("too many phones"));
        }
        o.phones.insert(r.name.clone(), Phone { says: r, at: Instant::now() });
        o.phones()
    };
    let _ = s.events.send(json!({"type": "receive", "phones": phones}));
    ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::{Pairing, Remote, Trouble};
    use axum::http::Method;

    #[test]
    fn the_way_to_the_internet() {
        let route = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
                     wlan0\t00000000\t01B2A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0\n\
                     eth0\t00000000\t01B2A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0\n\
                     eth0\t00B2A8C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\t0\t0\t0\n";
        assert_eq!(main_interface(route).as_deref(), Some("eth0"));
        assert_eq!(main_interface("Iface\tDestination\n"), None);
    }

    /// The parts of a link, as the app reads them.
    fn part(link: &str, name: &str) -> String {
        let q = link.strip_prefix("prmp://photos?").unwrap();
        let v = q.split('&').find_map(|p| p.strip_prefix(&format!("{name}=")));
        v.unwrap().to_string()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_phone_sends_a_photo() {
        let d = tempfile::tempdir().unwrap();
        let home = crate::home::tests::home(d.path());
        std::fs::create_dir_all(&home.user).unwrap();
        let s = Service::open(home.clone(), "anna").unwrap();
        assert!(matches!(s.receiver.keep_open(&s).await, Err(Closed::NoLibrary)));
        let lib = home.user.join("Pictures");
        s.set_library(&lib, |_| ()).unwrap();
        let s = Service::open(home, "anna").unwrap();
        let v = match s.receiver.keep_open(&s).await {
            Ok(v) => v,
            Err(Closed::NoNetwork) => return eprintln!("not tried: no network here"),
            Err(e) => panic!("{e}"),
        };
        let link = v["link"].as_str().unwrap().to_string();
        assert_eq!((part(&link, "n"), &v["phones"]), ("anna".into(), &json!([])));
        let at = |token: String| Pairing {
            host: part(&link, "h").split(',').next().unwrap().into(),
            port: part(&link, "p").parse().unwrap(),
            fingerprint: part(&link, "fp"),
            token,
        };
        // Without the key, or with something that is not a phone's business.
        let get = async |r: &mut Remote, path: &str| match r.json(Method::GET, path, None::<&()>).await {
            Ok(v) => (200, v),
            Err(Trouble::Refused { status, .. }) => (status, Value::Null),
            Err(e) => panic!("{e}"),
        };
        assert_eq!(get(&mut Remote::new(at("wrong".into())), "/status").await.0, 401);
        let mut phone = Remote::new(at(part(&link, "k")));
        assert_eq!(get(&mut phone, "/status").await.1["server"]["name"], "anna");
        for no in
            ["/photos", "/photos/folder", "/library", "/photos/image?file=a.jpg&size=240", "/photos/file?file=a.jpg"]
        {
            assert_eq!(get(&mut phone, no).await.0, 404, "{no}");
        }
        // A photo, as the app sends it.
        let says = json!({"name": "Phone", "photos": 1, "left": 1});
        phone.json(Method::PUT, "/phone", Some(&says)).await.unwrap();
        let file = d.path().join("IMG_1.jpg");
        let data = prmp_photos::picture::Rgb { width: 20, height: 10, data: vec![90; 600] }.jpeg(90).unwrap();
        std::fs::write(&file, &data).unwrap();
        let print = prmp_photos::library::fingerprint_of(&file).unwrap();
        let ask = json!({"fingerprints": [print]});
        let known = phone.json(Method::POST, "/photos/uploads/known", Some(&ask)).await.unwrap();
        assert_eq!(known["known"], json!([]));
        let to = format!("/photos/uploads/{}", system::sha256_hex(&data));
        let about = [("name", "IMG_1.jpg"), ("taken", "2026-07-12T12:39:10")];
        phone.send(&to, &about, &file, data.len() as u64, Arc::default()).await.unwrap();
        assert_eq!(std::fs::read(lib.join("2026/2026-07/IMG_1.jpg")).unwrap(), data);
        let known = phone.json(Method::POST, "/photos/uploads/known", Some(&ask)).await.unwrap();
        assert_eq!(known["known"][0]["file"], "2026/2026-07/IMG_1.jpg");
        let v = s.receiver.keep_open(&s).await.unwrap();
        assert_eq!(
            (&v["link"], &v["phones"]),
            (&json!(link), &json!([{"name": "Phone", "photos": 1, "left": 1, "state": "sending"}]))
        );
        // Closed: also for the connection that is open. The next one has
        // another key, and another certificate.
        s.receiver.close();
        assert_eq!(get(&mut phone, "/status").await.0, 401);
        let v = s.receiver.keep_open(&s).await.unwrap();
        assert_ne!(part(v["link"].as_str().unwrap(), "k"), part(&link, "k"));
        assert!(matches!(phone.json(Method::GET, "/status", None::<&()>).await, Err(Trouble::Stranger)));
    }
}
