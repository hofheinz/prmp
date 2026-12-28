//! The interface as a whole, on a player with everything switched on that
//! works without devices: who may do what, and what is refused.

use super::*;
use axum::body::Body as HttpBody;
use std::sync::atomic::{AtomicU32, Ordering};
use tower::ServiceExt;

/// The sources with the routes, by file.
const SOURCES: &[&str] = &[
    include_str!("devices.rs"),
    include_str!("status.rs"),
    include_str!("player.rs"),
    include_str!("keys.rs"),
    include_str!("music.rs"),
    include_str!("playlists.rs"),
    include_str!("videos.rs"),
    include_str!("tv.rs"),
    include_str!("info.rs"),
    include_str!("online.rs"),
    include_str!("radio.rs"),
    include_str!("web.rs"),
    include_str!("lights.rs"),
];

struct Route {
    method: String,
    path: String,
    /// The handler's arguments, as they are written.
    args: String,
}

/// What stands in `s` between a bracket (already read) and its partner.
fn inside(s: &str) -> &str {
    let mut open = 1;
    for (i, c) in s.char_indices() {
        match c {
            '(' => open += 1,
            ')' => open -= 1,
            _ => {}
        }
        if open == 0 {
            return &s[..i];
        }
    }
    s
}

/// Every route there is, read from the sources: none can be forgotten here.
fn all_routes() -> Vec<Route> {
    let mut out = Vec::new();
    for src in SOURCES {
        for route in src.split(".route(").skip(1).map(inside) {
            let path = route.split('"').nth(1).unwrap().to_string();
            for method in ["get", "post", "put", "delete"] {
                let Some((_, h)) = route.split_once(&format!("{method}(")) else { continue };
                let handler = inside(h);
                let (_, args) = src.split_once(&format!("async fn {handler}(")).unwrap_or_else(|| panic!("{handler}"));
                out.push(Route { method: method.to_uppercase(), path: path.clone(), args: inside(args).to_string() });
            }
        }
    }
    out
}

impl Route {
    /// The address with something in place of its variable parts.
    fn url(&self) -> String {
        let parts = self.path.split('/').map(|p| if p.starts_with('{') { "1" } else { p });
        format!("{BASE}{}", parts.collect::<Vec<_>>().join("/"))
    }
    fn name(&self) -> String {
        format!("{} {}", self.method, self.path)
    }
}

struct World {
    player: Arc<Player>,
    network: Router,
    socket: Router,
    admin: String,
    control: String,
    _dir: tempfile::TempDir,
}

/// A player with nothing in its libraries, which reaches nothing.
fn world() -> World {
    world_with("/bin/false")
}

/// The same with another yt-dlp.
fn world_with(yt_dlp: &str) -> World {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    for f in ["music", "films", "recordings"] {
        std::fs::create_dir(d.join(f)).unwrap();
    }
    let at = d.display();
    let (cfg, _) = crate::config::Config::parse(&format!(
        r#"
version = {}
[music]
path = "{at}/music"
[video]
enabled = true
path = "{at}/films"
[live_tv]
enabled = true
tcp_ports = [554]
[recordings]
path = "{at}/recordings"
[radio]
enabled = true
[online_video]
enabled = true
yt_dlp = "{yt_dlp}"
[downloads]
enabled = false
[cec]
enabled = false
[mpv]
program = "/bin/false"
[state]
dir = "{at}/state"
cache_dir = "{at}/cache"
"#,
        crate::config::CONFIG_VERSION
    ))
    .unwrap();
    std::fs::create_dir(&cfg.state.dir).unwrap();
    std::fs::create_dir(&cfg.state.cache_dir).unwrap();
    let db = Arc::new(crate::state::StateDb::open(&cfg.state.dir.join("state.db")).unwrap());
    let lib = Arc::new(prmp_library::Library::open(&cfg.music.path, cfg.state.cache_dir.join("library.db")).unwrap());
    let meta = Arc::new(crate::metadata::MetaStore::open(&cfg.metadata_dir()).unwrap());
    let net = crate::net::Net::new(&cfg.downloads);
    let display = Arc::new(crate::display::Display::new(false, cfg.display.connector.clone()));
    let videos = Arc::new(crate::video::Videos::new(&cfg, meta.clone()).unwrap());
    let radio = Arc::new(crate::radio::Radio::open(&cfg.radio, net.clone(), &cfg.state.dir).unwrap());
    let power = crate::power::Power::new(None, cfg.cec.clone(), display.clone(), 0);
    let (player, _) = Player::new(
        &cfg,
        lib,
        Arc::new(power),
        db.clone(),
        Arc::new(prmp_audio::NullFactory),
        display,
        Some(videos),
        None,
        Some(radio),
    );
    let auth = Arc::new(Auth::new(db.clone()));
    let paired = |role| {
        let (code, _) = auth.start_pairing(1, Some(role)).unwrap();
        auth.pair(&code, "test").unwrap().1
    };
    let (admin, control) = (paired(Role::Admin), paired(Role::Control));
    let app = AppState {
        player,
        auth,
        covers: Arc::new(Covers::new(cfg.state.cache_dir.join("covers")).unwrap()),
        scan: Arc::default(),
        artist_images: Arc::new(crate::artist_images::ArtistImages::open(meta.root(), &cfg.state.cache_dir)),
        guide_images: Arc::new(crate::guide_images::GuideImages::new(&cfg.state.cache_dir, net.clone())),
        meta,
        net,
    };
    let socket = local(AdminState {
        app: app.clone(),
        identity: Arc::new(crate::tls::Identity::load_or_create(&cfg.state.dir).unwrap()),
        filter: Arc::new(NetFilter::new("lo", &[])),
        port: 7443,
        pairing_minutes: 1,
    });
    World { player: app.player.clone(), network: router(app), socket, admin, control, _dir: dir }
}

/// A player whose yt-dlp notes what it is asked for, and never answers.
struct Asked {
    world: World,
    dir: tempfile::TempDir,
}

impl Asked {
    fn new() -> Asked {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let (program, log) = (dir.path().join("yt-dlp"), dir.path().join("asked"));
        let script =
            format!("#!/bin/sh\nfor a; do last=$a; done\necho \"$last\" >> {}\nexec sleep 60\n", log.display());
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        Asked { world: world_with(program.to_str().unwrap()), dir }
    }

    fn list(n: usize) -> crate::player::online_ctl::OnlineNow {
        let item = |i| crate::online::Item {
            url: format!("https://example.org/{i}"),
            title: format!("Video {i}"),
            ..Default::default()
        };
        let one = crate::player::online_ctl::OnlineNow::single(item(0));
        crate::player::online_ctl::OnlineNow { items: Arc::new((0..n).map(item).collect()), ..one }
    }

    /// Play video `i` of the list, not waiting for it.
    fn play(&self, i: usize) -> tokio::task::JoinHandle<bool> {
        let (p, now) = (self.world.player.clone(), Self::list(4).at(i).unwrap());
        tokio::spawn(async move { p.online_play(now, true, true).await.is_ok() })
    }

    /// Wait until yt-dlp was asked for these, and nothing else.
    async fn until(&self, videos: &[usize]) {
        let want: String = videos.iter().map(|i| format!("https://example.org/{i}\n")).collect();
        let mut got = String::new();
        for _ in 0..200 {
            got = std::fs::read_to_string(self.dir.path().join("asked")).unwrap_or_default();
            if got == want {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        panic!("asked for {got:?}, not {want:?}");
    }

    fn starting(&self) -> Value {
        self.world.player.status()["starting"]["id"].clone()
    }
}

/// Taps on one video after the other while the first is still looked up:
/// only the last one is started, and the site is not asked for the others.
#[tokio::test]
async fn only_the_newest_start_counts() {
    let a = Asked::new();
    let first = a.play(0);
    a.until(&[0]).await;
    assert_eq!(a.starting(), "https://example.org/0");
    // The same again: on its way.
    assert!(tokio::time::timeout(std::time::Duration::from_secs(1), a.play(0)).await.unwrap().unwrap());
    let others = [a.play(1), a.play(2), a.play(3)];
    a.until(&[0, 3]).await;
    assert_eq!(a.starting(), "https://example.org/3");
    // Stopped: at once, not once it plays.
    let asked = std::time::Instant::now();
    a.world.player.stop("a test").await;
    assert!(asked.elapsed() < std::time::Duration::from_secs(2), "{:?}", asked.elapsed());
    assert!(a.world.player.status()["starting"].is_null() && a.world.player.status()["video"].is_null());
    assert!(first.await.unwrap());
    for o in others {
        assert!(o.await.unwrap());
    }
    a.until(&[0, 3]).await;
}

/// "Next" while a video of a list is looked up goes on from that one, and
/// several presses are gone in one; at the end of the list nothing changes.
#[tokio::test]
async fn steps_while_a_video_is_looked_up() {
    let a = Asked::new();
    let playing = a.play(0);
    a.until(&[0]).await;
    let p = &a.world.player;
    p.next().await.unwrap();
    p.next().await.unwrap();
    a.until(&[0, 2]).await;
    assert_eq!(a.starting(), "https://example.org/2");
    for _ in 0..5 {
        p.next().await.unwrap();
    }
    a.until(&[0, 2, 3]).await;
    p.next().await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    a.until(&[0, 2, 3]).await;
    p.previous().await.unwrap();
    a.until(&[0, 2, 3, 2]).await;
    p.stop("a test").await;
    assert!(playing.await.unwrap());
}

/// The answer's status and, if it is JSON, its body.
async fn ask(r: &Router, method: &str, url: &str, token: Option<&str>, body: &str) -> (u16, Value) {
    let mut req = Request::builder().method(method).uri(url);
    if let Some(t) = token {
        req = req.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    let mut req = req.body(HttpBody::from(body.to_string())).unwrap();
    // Each from an address of its own: failures count per address.
    static FROM: AtomicU32 = AtomicU32::new(0);
    let from = std::net::Ipv6Addr::from(FROM.fetch_add(1, Ordering::Relaxed) as u128 + (0xfd << 120));
    req.extensions_mut().insert(ConnectInfo(SocketAddr::from((from, 40000))));
    let res = r.clone().oneshot(req).await.unwrap();
    let status = res.status().as_u16();
    let bytes = axum::body::to_bytes(res.into_body(), 1 << 24).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

/// What only admin devices may do (docs/API.md says so for each).
const ADMIN: &[&str] = &[
    "PUT /devices/{id}",
    "DELETE /devices/{id}", // others than itself
    "PUT /info",
    "POST /tv/channels",
    "PUT /tv/channels/{id}",
    "DELETE /tv/channels/{id}",
    "POST /tv/channels/{id}/move",
    "POST /tv/channels/import",
    "DELETE /tv/guide",
    "GET /tv/guide/channels",
    "GET /tv/guide/dvb",
    "PUT /tv/guide/source",
    "POST /tv/guide/update",
    "POST /lights/permit-join",
    "PUT /lights/devices/{ieee}",
    "DELETE /lights/devices/{ieee}",
    "POST /lights/devices/{ieee}/bind",
    "POST /lights/groups",
    "PUT /lights/groups/{id}",
    "DELETE /lights/groups/{id}",
];

/// Things as the player listed them may come back with whatever they have.
const AS_LISTED: &[&str] = &["POST /online/favorites", "PUT /videos/{id}/details"];

/// Each route: 401 without a token, 403 for control devices exactly where
/// only admins may, and 400 for a field or parameter that does not exist
/// (which also keeps this test from doing anything).
#[tokio::test(flavor = "multi_thread")]
async fn access_and_strictness() {
    let w = world();
    let routes = all_routes();
    assert!(routes.len() > 150, "{} routes read", routes.len());
    let (mut admin, mut lenient) = (Vec::new(), Vec::new());
    for r in routes.iter().filter(|r| r.path != "/pair") {
        let (name, url) = (r.name(), format!("{}?no_such=1", r.url()));
        let (st, v) = ask(&w.network, &r.method, &url, None, "").await;
        assert_eq!((st, &v["error"]), (401, &json!("unauthorized")), "{name} without a token");
        // Those that take neither body nor query would do their work here.
        let (body, query) = (r.args.contains("Body<"), r.args.contains("Query<"));
        let refuses = r.args.contains(": Admin") || r.path == "/devices/{id}";
        if !body && !query && !refuses {
            continue;
        }
        let (st, v) = ask(&w.network, &r.method, &url, Some(&w.control), r#"{"no_such": 1}"#).await;
        if st == 403 {
            assert_eq!(v["error"], "forbidden", "{name}");
            admin.push(name.clone());
        }
        if (body || query) && !AS_LISTED.contains(&name.as_str()) {
            let (st, v) = ask(&w.socket, &r.method, &url, None, r#"{"no_such": 1}"#).await;
            if (st, &v["error"]) != (400, &json!("bad_request")) {
                lenient.push(format!("{name}: {st} {v}"));
            }
        }
    }
    assert!(lenient.is_empty(), "takes something unknown: {lenient:#?}");
    let mut expected: Vec<_> = ADMIN.iter().map(|s| s.to_string()).collect();
    admin.sort();
    expected.sort();
    assert_eq!(admin, expected);
}

/// `docs/API.md` has every route, and none that does not exist.
#[test]
fn documented() {
    let doc = include_str!("../../../../docs/API.md");
    // "| `PUT /a/{id}`, `DELETE /a/{id}` …": the first column of a table.
    let mut listed = Vec::new();
    for line in doc.lines().filter(|l| l.starts_with("| `")) {
        let cell = line[1..].split(" | ").next().unwrap();
        for (i, code) in cell.split('`').enumerate().filter(|(i, _)| i % 2 == 1) {
            let Some((method, path)) = code.split_once(' ') else { continue };
            if ["GET", "POST", "PUT", "DELETE"].contains(&method) && path.starts_with('/') {
                listed.push((i, format!("{method} {}", path.split('?').next().unwrap())));
            }
        }
    }
    let mut routes: Vec<String> = all_routes().iter().map(Route::name).collect();
    routes.extend(["GET /pairing".to_string(), "POST /pairing".to_string()]);
    let missing: Vec<_> = routes.iter().filter(|r| !listed.iter().any(|(_, l)| l == *r)).collect();
    assert!(missing.is_empty(), "not in docs/API.md: {missing:#?}");
    let gone: Vec<_> = listed.iter().map(|(_, l)| l).filter(|l| !routes.contains(l)).collect();
    assert!(gone.is_empty(), "only in docs/API.md: {gone:#?}");
}

/// Errors are JSON, whatever the reason.
#[tokio::test(flavor = "multi_thread")]
async fn errors() {
    let w = world();
    let to = |p: &str| format!("{BASE}{p}");
    let admin = Some(w.admin.as_str());
    // An app or prmpctl of another version.
    let (st, v) = ask(&w.network, "GET", &to("/no/such/thing"), admin, "").await;
    assert_eq!((st, &v["error"]), (404, &json!("no_route")));
    assert!(v["message"].as_str().unwrap().contains(env!("CARGO_PKG_VERSION")));
    let (st, v) = ask(&w.network, "PATCH", &to("/status"), admin, "").await;
    assert_eq!((st, &v["error"]), (404, &json!("no_route")));
    let (st, v) = ask(&w.network, "GET", "/api/v1/status", admin, "").await;
    assert_eq!((st, &v["error"]), (410, &json!("old_app")));
    // Requests that cannot be read.
    let (st, v) = ask(&w.network, "PUT", &to("/player/options"), admin, "{").await;
    assert_eq!((st, &v["error"]), (400, &json!("bad_request")));
    let (st, v) = ask(&w.network, "DELETE", &to("/music/playlists/one"), admin, "").await;
    assert_eq!((st, &v["error"]), (400, &json!("bad_request")));
    let large = format!(r#"{{"a": "{}"}}"#, "x".repeat(1 << 20));
    let (st, v) = ask(&w.network, "PUT", &to("/player/options"), admin, &large).await;
    assert_eq!((st, &v["error"]), (413, &json!("too_large")));
    // A part that is switched off.
    let (st, v) = ask(&w.network, "GET", &to("/lights"), admin, "").await;
    assert_eq!((st, &v["error"]), (404, &json!("no_lights")));
    // Pairing needs no token, and has not started.
    let body = r#"{"code": "AAAAAAAAAA", "device_name": "a"}"#;
    let (st, v) = ask(&w.network, "POST", &to("/pair"), None, body).await;
    assert_eq!((st, &v["error"]), (403, &json!("no_pairing")));
}

/// `prmpctl` pairs, and may take the admin role from the last device.
#[tokio::test(flavor = "multi_thread")]
async fn admin_socket() {
    let w = world();
    let (st, v) = ask(&w.socket, "GET", &format!("{BASE}/pairing"), None, "").await;
    assert_eq!((st, &v["active"], &v["port"]), (200, &json!(false), &json!(7443)));
    // Only there.
    let (st, v) = ask(&w.network, "POST", &format!("{BASE}/pairing"), Some(&w.admin), "").await;
    assert_eq!((st, &v["error"]), (404, &json!("no_route")));

    let (_, v) = ask(&w.socket, "GET", &format!("{BASE}/devices"), None, "").await;
    let id = v["devices"].as_array().unwrap().iter().find(|d| d["role"] == "admin").unwrap()["id"].clone();
    let me = format!("{BASE}/devices/{id}");
    let (st, v) = ask(&w.network, "PUT", &me, Some(&w.admin), r#"{"role": "control"}"#).await;
    assert_eq!((st, &v["error"]), (409, &json!("last_admin")));
    let (st, _) = ask(&w.socket, "PUT", &me, None, r#"{"role": "control"}"#).await;
    assert_eq!(st, 200);
    let (_, v) = ask(&w.network, "GET", &format!("{BASE}/devices/me"), Some(&w.admin), "").await;
    assert_eq!(v["role"], "control");
}

/// A revoked device or one with a new role is let go of its connections;
/// others keep theirs.
#[test]
fn ends_with_access() {
    use tokio::sync::broadcast::error::RecvError;
    let device = Device { id: 3, name: "a".into(), role: Role::Control, created: 0, last_seen: None };
    let who = Caller::Device(device);
    assert!(who.ended_by(Ok(3)) && !who.ended_by(Ok(4)));
    assert!(who.ended_by(Err(RecvError::Lagged(1))), "the change might have been its own");
    assert!(!Caller::Local.ended_by(Ok(3)));
}

/// A request with an open part refuses what is in neither.
#[test]
fn nothing_left_over() {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Inner {
        a: Option<i32>,
    }
    #[derive(Deserialize)]
    struct Outer {
        b: i32,
        #[serde(flatten)]
        inner: Inner,
        #[serde(flatten)]
        _more: NoMore,
    }
    let o: Outer = read(br#"{"a": 1, "b": 2}"#).ok().unwrap();
    assert_eq!((o.inner.a, o.b), (Some(1), 2));
    let e = read::<Outer>(br#"{"a": 1, "b": 2, "c": 3}"#).err().unwrap();
    assert!(e.2.contains("unknown field `c`"), "{}", e.2);
}
