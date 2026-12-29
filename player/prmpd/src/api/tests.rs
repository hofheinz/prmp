//! The interface as a whole, on a player with everything switched on that
//! works without devices: who may do what, and what is refused.

use super::*;
use axum::body::{Body as HttpBody, Bytes};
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
    include_str!("../../../crates/prmp-serve/src/photos/api.rs"),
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
    SOURCES.iter().flat_map(|src| routes_in(src)).collect()
}

fn routes_in(src: &str) -> Vec<Route> {
    let mut out = Vec::new();
    for route in src.split(".route(").skip(1).map(inside) {
        let path = route.split('"').nth(1).unwrap().to_string();
        for method in ["get", "post", "put", "delete"] {
            let Some((_, h)) = route.split_once(&format!("{method}(")) else { continue };
            let handler = inside(h);
            let (_, args) = src.split_once(&format!("async fn {handler}(")).unwrap_or_else(|| panic!("{handler}"));
            out.push(Route { method: method.to_uppercase(), path: path.clone(), args: inside(args).to_string() });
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
    for f in ["music", "films", "recordings", "photos"] {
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
[photos]
enabled = true
path = "{at}/photos"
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
    let paired = |role, name| {
        let (code, _) = auth.start_pairing(1, Some(role)).unwrap();
        auth.pair(&code, name).unwrap().1
    };
    let (admin, control) = (paired(Role::Admin, "tablet"), paired(Role::Control, "test"));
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
        identity: Arc::new(crate::tls::Identity::load_or_create(&cfg.state.dir, "pi").unwrap()),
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
    let (status, bytes) = send(r, method, url, token, body.as_bytes().to_vec()).await;
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

/// The same with any body, and the answer as it is.
async fn send(r: &Router, method: &str, url: &str, token: Option<&str>, body: Vec<u8>) -> (u16, Bytes) {
    let mut req = Request::builder().method(method).uri(url);
    if let Some(t) = token {
        req = req.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    let mut req = req.body(HttpBody::from(body)).unwrap();
    // Each from an address of its own: failures count per address.
    static FROM: AtomicU32 = AtomicU32::new(0);
    let from = std::net::Ipv6Addr::from(FROM.fetch_add(1, Ordering::Relaxed) as u128 + (0xfd << 120));
    req.extensions_mut().insert(ConnectInfo(SocketAddr::from((from, 40000))));
    let res = r.clone().oneshot(req).await.unwrap();
    let status = res.status().as_u16();
    (status, axum::body::to_bytes(res.into_body(), 1 << 24).await.unwrap())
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

/// `docs/API.md` has every route, also those of the service on people's
/// computers, and none that does not exist.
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
    let own = routes_in(include_str!("../../../prmp-photosd/src/server.rs"));
    assert!(own.iter().any(|r| r.path == "/library"));
    routes.extend(own.iter().map(Route::name));
    let door = routes_in(include_str!("../../../prmp-photosd/src/receive.rs"));
    assert!(door.iter().any(|r| r.path == "/phone"));
    routes.extend(door.iter().map(Route::name));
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

/// A picture file, each shade its own.
fn jpeg(width: u32, height: u32, shade: u8) -> Vec<u8> {
    let data = vec![shade; (width * height * 3) as usize];
    prmp_photos::picture::Rgb { width, height, data }.jpeg(80).unwrap()
}

/// From the folder to the album and its slideshow, and a phone's uploads.
#[tokio::test(flavor = "multi_thread")]
async fn photos() {
    let w = world();
    let root = w._dir.path().join("photos");
    std::fs::create_dir(root.join("Trip")).unwrap();
    for (i, name) in ["b", "a", "c"].iter().enumerate() {
        std::fs::write(root.join(format!("Trip/{name}.jpg")), jpeg(60, 40, 20 * i as u8)).unwrap();
    }
    std::fs::write(root.join("Trip/broken.jpg"), "x").unwrap();
    let to = |p: &str| format!("{BASE}/photos{p}");
    let token = Some(w.control.as_str());
    let of = async |method: &str, path: &str, body: &str| ask(&w.network, method, &to(path), token, body).await;
    let scan = async || {
        let (st, v) = of("POST", "/rescan", "").await;
        assert_eq!(st, 200, "{v}");
        for _ in 0..200 {
            tokio::time::sleep(Duration::from_millis(20)).await;
            let v = of("GET", "", "").await.1;
            if v["scan"]["scanning"] == false {
                return v;
            }
        }
        panic!("the scan does not end")
    };
    let v = scan().await;
    assert_eq!((&v["photos"], &v["loose"], &v["scan"]["last"]["added"]), (&json!(3), &json!(3), &json!(4)));
    assert_eq!(v["unreadable"][0]["file"], "Trip/broken.jpg");
    assert_eq!((&v["settings"]["seconds"], &v["uploads"]), (&json!(8), &json!("Uploads")));
    let (st, v) = of("PUT", "", r#"{"seconds": 1, "order": "name"}"#).await;
    assert_eq!((st, &v["settings"]["seconds"], &v["settings"]["order"]), (200, &json!(3), &json!("name")));

    let (_, v) = of("GET", "/folder", "").await;
    assert_eq!((&v["folders"][0]["name"], &v["folders"][0]["photos"]), (&json!("Trip"), &json!(3)));
    let (_, v) = of("GET", "/folder?folder=Trip", "").await;
    assert_eq!((&v["photos"][0]["file"], &v["photos"][0]["width"]), (&json!("Trip/a.jpg"), &json!(60)));
    assert_eq!(of("GET", "/folder?folder=No", "").await.0, 404);
    let (st, pic) = send(&w.network, "GET", &to("/image?file=Trip/a.jpg&size=240&rotate=90"), token, vec![]).await;
    assert!(st == 200 && pic.starts_with(&[0xff, 0xd8]));
    for (q, st) in [("file=Trip/a.jpg&size=300", 400), ("file=../state/state.db", 404), ("file=Trip/broken.jpg", 404)] {
        assert_eq!(of("GET", &format!("/image?{q}"), "").await.0, st, "{q}");
    }

    let file = async |q: &str| send(&w.network, "GET", &to(&format!("/file?{q}")), token, vec![]).await;
    let here = std::fs::read(root.join("Trip/a.jpg")).unwrap();
    assert_eq!(file("file=Trip/a.jpg&common=true").await, (200, here.clone().into()), "its own file");
    let (st, turned) = file("file=Trip/a.jpg&rotate=90").await;
    assert!(st == 200 && turned.starts_with(&[0xff, 0xd8]) && turned[..] != here[..]);
    for (q, st) in [("file=../state/state.db", 404), ("file=Trip/broken.jpg", 404), ("file=Trip/a.jpg&crop=1,2", 400)] {
        assert_eq!(file(q).await.0, st, "{q}");
    }

    // An album of the folder, changed step by step.
    let (st, a) = of("POST", "/albums", r#"{"title": "Our trip", "folder": "Trip"}"#).await;
    assert_eq!((st, &a["id"], &a["photos"], &a["new"]), (200, &json!("Our trip"), &json!(3), &json!(0)));
    let one = "/albums/Our%20trip";
    let (st, a) = of("PUT", &format!("{one}/photos"), r#"{"order": [2, 0]}"#).await;
    assert_eq!((st, &a["photos"], &a["new"]), (200, &json!(2), &json!(0)), "what was taken out is not new");
    let (st, _) = of("PUT", &format!("{one}/photos/1"), r#"{"rotate": 90, "caption": "Sea"}"#).await;
    assert_eq!(st, 200);
    std::fs::write(root.join("Trip/d.jpg"), jpeg(30, 30, 99)).unwrap();
    assert_eq!(scan().await["loose"], 2);
    let (_, v) = of("GET", one, "").await;
    assert_eq!((&v["photos"][0]["file"], &v["photos"][1]["caption"]), (&json!("Trip/c.jpg"), &json!("Sea")));
    assert_eq!((&v["photos"][1]["rotate"], &v["new"][0]["file"]), (&json!(90), &json!("Trip/d.jpg")));
    let (_, a) = of("POST", &format!("{one}/photos"), r#"{"new": true, "index": 0}"#).await;
    assert_eq!((&a["photos"], &a["new"], &a["cover"]["file"]), (&json!(3), &json!(0), &json!("Trip/d.jpg")));
    let (_, a) = of("POST", &format!("{one}/photos"), r#"{"folder": "Trip", "unique": true}"#).await;
    assert_eq!(a["photos"], 4, "only the one that was taken out");
    let old = Request::builder().method("DELETE").uri(to(one)).header("if-match", "\"5\"");
    let old = old.header(header::AUTHORIZATION, format!("Bearer {}", w.control)).body(HttpBody::empty()).unwrap();
    assert_eq!(w.network.clone().oneshot(old).await.unwrap().status(), 412);
    // This player has no black screen to show it on.
    let show = r#"{"kind": "photos", "album": "Our trip"}"#;
    let (st, v) = ask(&w.network, "PUT", &format!("{BASE}/player/overlay"), token, show).await;
    assert!(st == 400 && v["message"].as_str().unwrap().contains("black_screen"), "{v}");
    assert_eq!(of("DELETE", one, "").await.0, 200);
    assert_eq!(of("GET", one, "").await.0, 404);

    // A phone's photos: taken once.
    let file = jpeg(50, 50, 200);
    let hash = crate::system::sha256_hex(&file);
    let ask_for = json!({"photos": [{"sha256": hash, "bytes": file.len()}]}).to_string();
    assert_eq!(of("POST", "/uploads/wanted", &ask_for).await.1["wanted"], json!([hash]));
    let up = to(&format!("/uploads/{hash}?name=x%2Fnew.jpg&taken=2026-07-01T10:00:00"));
    let (st, v) = send(&w.network, "PUT", &up, token, file.clone()).await;
    let v: Value = serde_json::from_slice(&v).unwrap();
    assert_eq!((st, &v), (200, &json!({"file": "Uploads/test/2026-07/x_new.jpg", "stored": true})));
    assert_eq!(std::fs::read(root.join("Uploads/test/2026-07/x_new.jpg")).unwrap(), file);
    assert_eq!(of("POST", "/uploads/wanted", &ask_for).await.1["wanted"], json!([]));
    std::fs::remove_file(root.join("Uploads/test/2026-07/x_new.jpg")).unwrap();
    let (_, v) = send(&w.network, "PUT", &up, token, file.clone()).await;
    assert!(String::from_utf8_lossy(&v).contains("\"stored\":false"), "deleted here: it does not come again");
    // Another one with that name; one that did not arrive whole; no photo.
    let other = jpeg(51, 50, 10);
    std::fs::write(root.join("Uploads/test/2026-07/x_new.jpg"), "in the way").unwrap();
    let up = |hash: &str| to(&format!("/uploads/{hash}?name=x_new.jpg&taken=2026-07-01T10:00:00"));
    let (_, v) = send(&w.network, "PUT", &up(&crate::system::sha256_hex(&other)), token, other.clone()).await;
    assert!(String::from_utf8_lossy(&v).contains("x_new (2).jpg"), "{v:?}");
    let short = jpeg(52, 50, 10);
    let (st, _) = send(&w.network, "PUT", &up(&crate::system::sha256_hex(&short)), token, short[..99].to_vec()).await;
    assert_eq!(st, 400);
    let (st, _) = send(&w.network, "PUT", &up(&crate::system::sha256_hex(b"text")), token, b"text".to_vec()).await;
    assert_eq!(st, 422);
    let left = std::fs::read_dir(root.join("Uploads")).unwrap().count();
    assert_eq!(left, 1, "nothing half done stays");

    // A memory card: what is known by the start of its files.
    let print = |data: &[u8]| {
        let p = w._dir.path().join("card");
        std::fs::write(&p, data).unwrap();
        prmp_photos::library::fingerprint_of(&p).unwrap()
    };
    let put = async |data: &[u8], q: &str| {
        let up = to(&format!("/uploads/{}?{q}", crate::system::sha256_hex(data)));
        let (st, v) = send(&w.network, "PUT", &up, token, data.to_vec()).await;
        (st, serde_json::from_slice::<Value>(&v).unwrap())
    };
    let here = std::fs::read(root.join("Trip/a.jpg")).unwrap();
    let (new, film) = (jpeg(53, 50, 10), b"a film".to_vec());
    let prints = json!({"fingerprints": [print(&here), print(&file), print(&new), print(&film)]}).to_string();
    let (_, v) = of("POST", "/uploads/known", &prints).await;
    let known = [
        json!({"fingerprint": print(&here), "file": "Trip/a.jpg"}),
        json!({"fingerprint": print(&file), "file": null}),
    ];
    assert_eq!(v["known"], json!(known));
    // One the library has does not come twice; one deleted comes if it is wanted.
    let (_, v) = put(&here, "name=IMG_1.JPG").await;
    assert_eq!(v, json!({"file": "Trip/a.jpg", "stored": false}));
    let (_, v) = put(&file, "name=IMG_2.JPG&folder=Trip%202%2F..%2Fday%201&again=true").await;
    assert_eq!(v, json!({"file": "Uploads/Trip 2/day 1/IMG_2.JPG", "stored": true}));
    // A film is kept, and not shown.
    let (st, v) = put(&film, "name=MVI_3.MP4&folder=Trip%202").await;
    assert_eq!((st, &v["file"]), (200, &json!("Uploads/Trip 2/MVI_3.MP4")), "{v}");
    assert_eq!(put(&film, "name=MVI_3.EXE").await.0, 422);
    let (_, v) = put(b"a raw file", "name=DSC_4.NEF&folder=anna&monthly=true&taken=2026-07-12T12:39:10").await;
    assert_eq!(v["file"], "Uploads/anna/2026-07/DSC_4.NEF");
    let (_, v) = of("POST", "/uploads/known", &prints).await;
    assert_eq!(
        (&v["known"][1]["file"], &v["known"][2]["file"]),
        (&json!("Uploads/Trip 2/day 1/IMG_2.JPG"), &json!("Uploads/Trip 2/MVI_3.MP4"))
    );
    scan().await;
    let (_, v) = of("GET", "/folder?folder=Uploads", "").await;
    assert_eq!(
        (&v["folders"][0]["name"], &v["folders"][0]["photos"], &v["folders"][0]["folders"]),
        (&json!("test"), &json!(1), &json!(1))
    );
    assert_eq!(
        (&v["folders"][1]["name"], &v["folders"][1]["photos"], &v["folders"][1]["folders"]),
        (&json!("Trip 2"), &json!(1), &json!(1))
    );
}

/// Someone's library is copied to the player: its photos and albums are there
/// for everyone, and only its owner's devices change them.
#[tokio::test(flavor = "multi_thread")]
async fn copies_of_libraries() {
    let w = world();
    let root = w._dir.path().join("photos");
    let to = |p: &str| format!("{BASE}/photos{p}");
    let token = Some(w.control.as_str());
    let of = async |method: &str, path: &str, body: &str| ask(&w.network, method, &to(path), token, body).await;
    let id = "0123456789abcdef";
    let put = async |id: &str, file: &str, data: &[u8]| {
        let hash = crate::system::sha256_hex(data);
        let url = to(&format!("/libraries/anna/file?id={id}&file={file}&sha256={hash}&modified=1780000000"));
        let (st, v) = send(&w.network, "PUT", &url, token, data.to_vec()).await;
        (st, serde_json::from_slice::<Value>(&v).unwrap())
    };
    let (st, v) = of("GET", "/libraries", "").await;
    assert_eq!((st, &v["libraries"]), (200, &json!([])));
    assert!(v["free"].as_u64().unwrap() > 0);
    assert_eq!(put(id, "a.jpg", b"x").await.0, 404, "it has to be begun");
    let claim = json!({"id": id}).to_string();
    let (st, v) = of("PUT", "/libraries/anna", &claim).await;
    assert_eq!((st, &v["device"], &v["complete"]), (200, &json!("test"), &json!(0)));
    let (st, v) = of("PUT", "/libraries/anna", r#"{"id": "another-computer"}"#).await;
    assert_eq!((st, &v["error"]), (409, &json!("library_taken")));

    let (a, b) = (jpeg(60, 40, 10), jpeg(40, 60, 20));
    assert_eq!(put(id, "Sea/a.jpg", &a).await.0, 200);
    assert_eq!(put(id, "Sea/b.jpg", &b).await.0, 200);
    assert_eq!(put("another-computer", "Sea/c.jpg", &b).await.0, 409);
    assert_eq!(put(id, "Sea/c.exe", &b).await.0, 422);
    assert_eq!(put(id, "..%2Fb.jpg", &b).await.0, 400);
    let album = "format = 1\ntitle = \"Summer\"\n\n[[photos]]\nfile = \"Sea/b.jpg\"\ncaption = \"Sea\"\n";
    assert_eq!(put(id, "Albums/Summer.toml", album.as_bytes()).await.0, 200);
    let (_, v) = of("GET", "/libraries/anna/files", "").await;
    let mut files: Vec<_> = v["files"].as_array().unwrap().iter().map(|f| f.to_string()).collect();
    files.sort();
    assert_eq!(files[1], format!(r#"["Sea/a.jpg",{},1780000000]"#, a.len()));
    let (st, got) = send(&w.network, "GET", &to("/libraries/anna/file?file=Sea%2Fa.jpg"), token, vec![]).await;
    assert!(st == 200 && got == a);
    for no in ["Sea%2Fno.jpg", "..%2F..%2Fstate%2Fstate.db", ".prmp-library.json"] {
        assert_eq!(of("GET", &format!("/libraries/anna/file?file={no}"), "").await.0, 404, "{no}");
    }

    // At once in the player's library, and the album with them.
    let (_, v) = of("GET", "/folder?folder=Libraries/anna/Sea", "").await;
    assert_eq!(v["photos"].as_array().unwrap().len(), 2);
    let (_, v) = of("GET", "/albums", "").await;
    let summer = &v["albums"][0];
    assert_eq!(
        (&summer["id"], &summer["title"], &summer["library"], &summer["photos"], &summer["missing"]),
        (&json!("anna:Summer"), &json!("Summer"), &json!("anna"), &json!(1), &json!(0))
    );
    let (_, v) = of("GET", "/albums/anna:Summer", "").await;
    assert_eq!(
        (&v["photos"][0]["file"], &v["photos"][0]["caption"]),
        (&json!("Libraries/anna/Sea/b.jpg"), &json!("Sea"))
    );
    let (_, v) = of("GET", "", "").await;
    assert_eq!((&v["photos"], &v["loose"]), (&json!(2), &json!(0)), "whoever has them puts them in albums");
    // It is changed by its owner; the player's own albums may have its photos.
    let other =
        async |method: &str, path: &str, body: &str| ask(&w.network, method, &to(path), Some(&w.admin), body).await;
    for (method, path, body) in [
        ("PUT", "/albums/anna:Summer", r#"{"title": "Mine"}"#),
        ("POST", "/albums/anna:Summer/photos", r#"{"files": ["Libraries/anna/Sea/a.jpg"]}"#),
        ("PUT", "/albums/anna:Summer/photos", r#"{"order": []}"#),
        ("PUT", "/albums/anna:Summer/photos/0", r#"{"rotate": 90}"#),
        ("DELETE", "/albums/anna:Summer", ""),
        ("POST", "/albums", r#"{"title": "Mine", "library": "anna"}"#),
    ] {
        let (st, v) = other(method, path, body).await;
        assert_eq!((st, &v["error"]), (409, &json!("library_album")), "{method} {path}");
    }
    let changeable =
        async |t: &str| ask(&w.network, "GET", &to("/albums"), Some(t), "").await.1["albums"][0]["changeable"].clone();
    assert_eq!((changeable(&w.admin).await, changeable(&w.control).await), (json!(false), json!(true)));
    assert_eq!(other("GET", "/libraries", "").await.1["libraries"][0]["yours"], false);
    // A phone of theirs: its uploads belong to that library.
    assert_eq!(other("PUT", "/uploads/senders/tablet", r#"{"library": "anna"}"#).await.0, 200);
    let (st, v) = other("PUT", "/albums/anna:Summer/photos/0", r#"{"rotate": 90, "caption": "Waves"}"#).await;
    assert_eq!((st, &v["id"], &v["changeable"]), (200, &json!("anna:Summer"), &json!(true)), "{v}");
    let add = r#"{"files": ["Libraries/anna/Sea/a.jpg", "Libraries/anna/Sea/b.jpg"], "unique": true}"#;
    assert_eq!(other("POST", "/albums/anna:Summer/photos", add).await.1["photos"], 2);
    // Only with photos of that library.
    let (st, v) = other("POST", "/albums/anna:Summer/photos", r#"{"files": ["Trip/a.jpg"]}"#).await;
    assert_eq!((st, &v["error"]), (404, &json!("not_found")));
    std::fs::create_dir_all(root.join("Trip")).unwrap();
    std::fs::write(root.join("Trip/z.jpg"), jpeg(33, 33, 9)).unwrap();
    w.player.photos().unwrap().scan();
    while w.player.photos().unwrap().all().get("Trip/z.jpg").is_none() {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    for (method, path, body) in [
        ("POST", "/albums/anna:Summer/photos", r#"{"files": ["Trip/z.jpg"]}"#),
        ("POST", "/albums/anna:Summer/photos", r#"{"folder": "Trip"}"#),
        ("POST", "/albums", r#"{"title": "Mine", "library": "anna", "folder": "Trip"}"#),
    ] {
        let (st, v) = other(method, path, body).await;
        assert_eq!((st, &v["error"]), (409, &json!("not_in_library")), "{method} {path}");
    }
    let new = r#"{"title": "Mine", "library": "anna", "folder": "Libraries/anna/Sea"}"#;
    let (st, v) = other("POST", "/albums", new).await;
    assert_eq!((st, &v["id"], &v["folder"]), (200, &json!("anna:Mine"), &json!("Libraries/anna/Sea")), "{v}");
    assert_eq!(of("GET", "/libraries", "").await.1["libraries"][0]["changed"], 2);
    // Her computer is told, and takes it over; until then it does not replace it.
    let (_, v) = of("GET", "/libraries/anna/albums", "").await;
    let (mine, summer) = (&v["albums"][0], &v["albums"][1]);
    assert_eq!((&mine["album"], &mine["before"], &summer["before"]), (&json!("Mine"), &json!(null), &json!(album)));
    assert!(summer["now"].as_str().unwrap().contains("caption = \"Waves\""));
    let (st, v) = put(id, "Albums/Summer.toml", album.as_bytes()).await;
    assert_eq!((st, &v["error"]), (423, &json!("album_changed")));
    for a in [mine, summer] {
        let seen = json!({"id": id, "album": a["album"], "now": a["now"]}).to_string();
        assert_eq!(of("PUT", "/libraries/anna/albums", &seen).await.0, 200);
    }
    assert_eq!(of("GET", "/libraries/anna/albums", "").await.1["albums"], json!([]));
    assert_eq!(put(id, "Albums/Summer.toml", album.as_bytes()).await.0, 200);
    assert_eq!(of("DELETE", "/albums/anna:Mine", "").await.0, 200);
    let gone = json!({"id": id, "album": "Mine", "now": null}).to_string();
    assert_eq!(of("PUT", "/libraries/anna/albums", &gone).await.0, 200);
    assert_eq!(other("PUT", "/uploads/senders/tablet", r#"{"library": null}"#).await.0, 200);
    std::fs::remove_dir_all(root.join("Trip")).unwrap();
    w.player.photos().unwrap().scan();
    while w.player.photos().unwrap().all().get("Trip/z.jpg").is_some() {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }

    let ours = r#"{"title": "All of us", "files": ["Libraries/anna/Sea/a.jpg"]}"#;
    assert_eq!(of("POST", "/albums", ours).await.0, 200);
    let names = w.player.photos().unwrap().all_albums().0;
    assert_eq!(names.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["All of us", "anna:Summer"]);

    // Moved and removed on the computer.
    let print = prmp_photos::library::fingerprint_of(&root.join("Libraries/anna/Sea/b.jpg")).unwrap();
    let change = json!({"id": id, "moves": [{"from": "Sea/b.jpg", "to": "Beach/b.jpg", "fingerprint": print}],
        "remove": ["Sea/a.jpg"], "complete": true});
    let (st, v) = of("PUT", "/libraries/anna/files", &change.to_string()).await;
    assert_eq!((st, &v["refused"]), (200, &json!([])));
    assert!(root.join("Libraries/anna/Beach/b.jpg").exists() && !root.join("Libraries/anna/Sea").exists());
    let (_, v) = of("GET", "/libraries", "").await;
    assert_eq!((&v["libraries"][0]["name"], &v["libraries"][0]["albums"]), (&json!("anna"), &json!(1)));
    assert!(v["libraries"][0]["complete"].as_i64().unwrap() > 0);

    // What a phone uploads waits for its owner's library. (The device here is
    // called "test".)
    let (file, more) = (jpeg(60, 40, 30), jpeg(61, 40, 30));
    let hash = |d: &[u8]| crate::system::sha256_hex(d);
    let up = async |data: &[u8], name: &str| {
        let url = to(&format!("/uploads/{}?name={name}&taken=2026-07-01T10:00:00", hash(data)));
        send(&w.network, "PUT", &url, token, data.to_vec()).await.0
    };
    assert_eq!((up(&file, "a.jpg").await, up(&more, "b.jpg").await), (200, 200));
    let whose = json!([{"name": "test", "photos": 2, "library": null, "you": true}]);
    assert_eq!(of("GET", "/uploads/senders", "").await.1["senders"], whose);
    assert_eq!(of("GET", "/libraries/anna/inbox", "").await.1["files"], json!([]));
    assert_eq!(of("PUT", "/uploads/senders/test", r#"{"library": "carl"}"#).await.0, 404);
    assert_eq!(of("PUT", "/uploads/senders/test", r#"{"library": "anna"}"#).await.0, 200);
    let (_, v) = of("GET", "/libraries/anna/inbox", "").await;
    let print = v["files"][0][3].as_str().unwrap().to_string();
    assert_eq!(
        (&v["files"][0][0], &v["files"][0][1], v["files"].as_array().unwrap().len()),
        (&json!("test/2026-07/a.jpg"), &json!(file.len()), 2)
    );
    let url = to("/libraries/anna/inbox/file?file=test%2F2026-07%2Fa.jpg");
    assert_eq!(send(&w.network, "GET", &url, token, vec![]).await, (200, file.clone().into()));
    let url = to("/libraries/anna/inbox/file?file=..%2FLibraries%2Fanna%2FBeach%2Fb.jpg");
    assert_eq!(send(&w.network, "GET", &url, token, vec![]).await.0, 404);
    let settled = json!({"id": id, "remove": ["test/2026-07/b.jpg"], "arrived": [
        {"file": "test/2026-07/a.jpg", "to": "2026/2026-07/a.jpg", "fingerprint": print, "modified": 1780000000}]});
    let (st, v) = of("PUT", "/libraries/anna/inbox", &settled.to_string()).await;
    assert_eq!((st, &v["refused"]), (200, &json!([])));
    assert_eq!(std::fs::read(root.join("Libraries/anna/2026/2026-07/a.jpg")).unwrap(), file);
    assert!(!root.join("Uploads/test").exists());
    // The phone is told that both are known, and the new one is found.
    let prints = json!({"fingerprints": [print]}).to_string();
    let (_, v) = of("POST", "/uploads/known", &prints).await;
    assert_eq!(v["known"][0]["file"], "Libraries/anna/2026/2026-07/a.jpg");
    while w.player.photos().unwrap().all().get("Uploads/test/2026-07/a.jpg").is_some() {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let (_, v) = of("GET", "/new", "").await;
    assert_eq!(v["photos"].as_array().unwrap().len(), 1, "{v}");
    assert_eq!((&v["photos"][0]["file"], &v["days"]), (&json!("Libraries/anna/2026/2026-07/a.jpg"), &json!(30)));
    assert_eq!(of("GET", "", "").await.1["new"], 1);

    let (st, _) = of("DELETE", &format!("/libraries/anna?id={id}"), "").await;
    assert_eq!((st, of("GET", "/libraries", "").await.1["libraries"].clone()), (200, json!([])));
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
    let o: Outer = prmp_serve::api::read(br#"{"a": 1, "b": 2}"#).ok().unwrap();
    assert_eq!((o.inner.a, o.b), (Some(1), 2));
    let e = prmp_serve::api::read::<Outer>(br#"{"a": 1, "b": 2, "c": 3}"#).err().unwrap();
    assert!(e.message().contains("unknown field `c`"), "{}", e.message());
}
