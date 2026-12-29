//! Copying to a player's interface over TLS.

use super::*;
use crate::home::tests::home;
use crate::remote::Pairing;
use axum::extract::Request;
use axum::middleware::{self, Next};
use prmp_serve::photos::{Arrivals, Setup, UPLOADS, api::Who};
use std::path::Path;
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};

/// A player as far as photos go: its library with copies of others.
struct Player {
    dir: PathBuf,
    photos: Arc<Photos>,
    pairing: Pairing,
}

struct Tls(TcpListener, tokio_rustls::TlsAcceptor);

impl axum::serve::Listener for Tls {
    type Io = tokio_rustls::server::TlsStream<TcpStream>;
    type Addr = std::net::SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            let (tcp, addr) = self.0.accept().await.unwrap();
            if let Ok(s) = self.1.accept(tcp).await {
                return (s, addr);
            }
        }
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        self.0.local_addr()
    }
}

async fn player(dir: &Path) -> Player {
    let library = dir.join("player");
    std::fs::create_dir_all(&library).unwrap();
    let steps: Vec<&str> = std::iter::once(prmp_serve::db::VALUES).chain(UPLOADS).collect();
    let photos = Arc::new(
        Photos::open(Setup {
            library: library.clone(),
            albums: dir.join("albums"),
            cache: dir.join("player-cache"),
            arrivals: Arrivals::Folder("Uploads".into()),
            copies: Some("Libraries".into()),
            db: Arc::new(Db::open(&dir.join("player.db"), &steps).unwrap()),
            events: tokio::sync::broadcast::channel(16).0,
        })
        .unwrap(),
    );
    let who = middleware::from_fn(|mut r: Request, next: Next| async {
        let device = match r.headers()["authorization"].to_str().unwrap() {
            "Bearer old" => "Old laptop",
            _ => "Laptop",
        };
        r.extensions_mut().insert(Who(device.into()));
        next.run(r).await
    });
    let api = prmp_serve::photos::api::routes().with_state(photos.clone()).layer(who);
    let app = axum::Router::new().nest("/api/v2", api);
    let cert = rcgen::generate_simple_self_signed(["prmp".to_string()]).unwrap();
    let der = cert.cert.der().clone();
    let fingerprint = system::sha256_hex(&der);
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(cert.signing_key.serialize_der()));
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![der], key)
        .unwrap();
    let tcp = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = tcp.local_addr().unwrap().port();
    let tls = Tls(tcp, tokio_rustls::TlsAcceptor::from(Arc::new(config)));
    tokio::spawn(async move { axum::serve(tls, app).await });
    let pairing = Pairing { host: "127.0.0.1".into(), port, fingerprint, token: "new".into() };
    Player { dir: library, photos, pairing }
}

/// The service of a computer with a library.
fn computer(dir: &Path, p: &Pairing) -> (Arc<Service>, PathBuf) {
    let home = home(dir);
    std::fs::create_dir_all(&home.user).unwrap();
    let library = home.user.join("Pictures");
    let first = Service::open(home.clone(), "anna").unwrap();
    first.set_library(&library, |_| ()).unwrap();
    first.change(|s| s.player = Some(p.clone())).unwrap();
    (Service::open(home, "anna").unwrap(), library)
}

fn put(root: &Path, file: &str, text: &str, modified: u64) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    let time = std::time::UNIX_EPOCH + Duration::from_secs(modified);
    std::fs::File::options().write(true).open(path).unwrap().set_modified(time).unwrap();
}

fn jpeg(width: u32, height: u32) -> Vec<u8> {
    let data = vec![90; (width * height * 3) as usize];
    prmp_photos::picture::Rgb { width, height, data }.jpeg(90).unwrap()
}

fn files(root: &Path) -> Vec<String> {
    let mut v: Vec<_> = library::files(root, &|_| true).unwrap().into_iter().map(|f| f.file).collect();
    v.sort();
    v
}

async fn settle(s: &Service) -> Status {
    for _ in 0..10 {
        match s.round().await.unwrap() {
            End::Done | End::Off => return s.copier.status(),
            End::Asks(q) => return Status { question: Some(q), ..s.copier.status() },
            End::Again => {}
        }
    }
    panic!("it does not come to an end");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_library_and_its_copy() {
    let d = tempfile::tempdir().unwrap();
    let p = player(d.path()).await;
    let (s, lib) = computer(&d.path().join("laptop"), &p.pairing);
    let copy = p.dir.join("Libraries/anna");
    put(&lib, "2026/2026-07/a & b.jpg", "photo a", 1000);
    put(&lib, "2026/2026-07/c.jpg", "photo c", 2000);
    put(&lib, "2026/2026-07/c.mp4", "film c", 2000);
    put(&lib, "Screenshots/x.png", "secret", 2000);
    put(&lib, "notes.txt", "no photo", 2000);
    put(&lib, "Albums/Summer.toml", "format = 1\ntitle = \"Summer\"\n", 3000);
    let t = settle(&s).await;
    assert!(t.last > 0 && t.problems.is_empty() && t.question.is_none() && t.files == 0, "{t:?}");
    let all = ["2026/2026-07/a & b.jpg", "2026/2026-07/c.jpg", "2026/2026-07/c.mp4", "Albums/Summer.toml"];
    assert_eq!(files(&copy), all);
    assert_eq!(p.photos.copies().unwrap().list()[0].device.as_deref(), Some("Laptop"));
    let same = library::files(&copy, &|f| f.ends_with("c.jpg")).unwrap();
    assert_eq!((same[0].bytes, same[0].modified), (7, 2000));

    // Moved, changed, gone, and one kept here from now on.
    std::fs::rename(lib.join("2026/2026-07"), lib.join("2026/Sea")).unwrap();
    put(&lib, "2026/Sea/c.jpg", "photo c, better", 4000);
    std::fs::remove_file(lib.join("Albums/Summer.toml")).unwrap();
    put(&lib, "Private/d.jpg", "photo d", 5000);
    settle(&s).await;
    assert_eq!(files(&copy), ["2026/Sea/a & b.jpg", "2026/Sea/c.jpg", "2026/Sea/c.mp4", "Private/d.jpg"]);
    s.change(|s| s.here_only.push("Private".into())).unwrap();
    settle(&s).await;
    assert_eq!(files(&copy), ["2026/Sea/a & b.jpg", "2026/Sea/c.jpg", "2026/Sea/c.mp4"]);
    assert!(lib.join("Private/d.jpg").exists());

    // The library seems to be empty: nothing goes without a question.
    for f in ["2026", "Private", "Screenshots"] {
        std::fs::rename(lib.join(f), d.path().join(f)).unwrap();
    }
    let t = settle(&s).await;
    assert_eq!(t.question, Some(Question::Gone { files: 3, of: 3 }));
    assert_eq!(files(&copy).len(), 3);
    // They come back, with their times.
    s.order(Order::Restore).unwrap();
    let t = settle(&s).await;
    assert!(t.question.is_none() && !s.settings().restore, "{t:?}");
    assert_eq!(files(&lib), ["2026/Sea/a & b.jpg", "2026/Sea/c.jpg", "2026/Sea/c.mp4", "notes.txt"]);
    assert_eq!(library::files(&lib, &|f| f.ends_with("c.jpg")).unwrap()[0].modified, 4000);
    // Or they are to go.
    std::fs::rename(lib.join("2026"), d.path().join("2026 again")).unwrap();
    assert!(settle(&s).await.question.is_some());
    s.order(Order::Remove).unwrap();
    assert!(settle(&s).await.question.is_none());
    assert_eq!(files(&copy), [""; 0]);

    // A folder that is not there is no empty one.
    std::fs::rename(&lib, d.path().join("away")).unwrap();
    assert!(matches!(s.round().await, Err(Trouble::Library(_))));
    std::fs::rename(d.path().join("away"), &lib).unwrap();
    // No copy any more.
    s.change(|s| s.copying = false).unwrap();
    assert_eq!(settle(&s).await, Status::default());
    assert!(p.photos.copies().unwrap().list().is_empty());
}

/// What a phone left on the player comes into the library, and becomes part of
/// its copy without being sent back.
#[tokio::test(flavor = "multi_thread")]
async fn photos_from_a_phone() {
    let d = tempfile::tempdir().unwrap();
    let p = player(d.path()).await;
    let (s, lib) = computer(&d.path().join("laptop"), &p.pairing);
    let (copy, inbox) = (p.dir.join("Libraries/anna"), p.dir.join("Uploads"));
    let left = |name: &str, data: &[u8]| {
        std::fs::create_dir_all(inbox.join("Phone/2026-07")).unwrap();
        let path = inbox.join("Phone/2026-07").join(name);
        std::fs::write(&path, data).unwrap();
        let time = system::unix("2026-07-12T12:39:10").unwrap() as u64;
        let time = std::time::UNIX_EPOCH + Duration::from_secs(time);
        std::fs::File::options().write(true).open(path).unwrap().set_modified(time).unwrap();
    };
    std::fs::create_dir_all(lib.join("Sea")).unwrap();
    std::fs::write(lib.join("Sea/known.jpg"), jpeg(10, 10)).unwrap();
    left("a.jpg", &jpeg(20, 10));
    left("b.jpg", &jpeg(30, 10));
    left("known too.jpg", &jpeg(10, 10));
    left("no photo.jpg", b"text");
    s.photos.as_ref().unwrap().scan();
    // It is nobody's phone yet.
    settle(&s).await;
    assert!(!s.has_mail().await);
    assert_eq!((files(&copy), files(&inbox).len()), (vec!["Sea/known.jpg".to_string()], 4));
    p.photos.copies().unwrap().give("Phone", Some("anna")).unwrap();
    assert!(s.has_mail().await);
    let t = settle(&s).await;
    let all = ["2026/2026-07/a.jpg", "2026/2026-07/b.jpg", "Sea/known.jpg"];
    assert_eq!((files(&lib), files(&copy)), (all.map(str::to_string).to_vec(), files(&lib)));
    let same = |f: &str| {
        let of = |root: &Path| std::fs::metadata(root.join(f)).unwrap().modified().unwrap();
        of(&lib) == of(&copy) && std::fs::read(lib.join(f)).unwrap() == std::fs::read(copy.join(f)).unwrap()
    };
    assert!(same(all[0]) && same(all[1]));
    // What it could not take stays there, and is said.
    assert_eq!(files(&inbox), ["Phone/2026-07/no photo.jpg"]);
    assert_eq!(t.problems.iter().map(|p| p.file.as_str()).collect::<Vec<_>>(), ["Phone/2026-07/no photo.jpg"]);
    assert!(!s.has_mail().await, "no reason to try again at once");
    let new: Vec<_> = s.photos.as_ref().unwrap().new_ones().unwrap().into_iter().map(|(p, _)| p.file).collect();
    assert_eq!(new, ["2026/2026-07/a.jpg", "2026/2026-07/b.jpg"]);

    // Deleted in the library: it does not come again. In a folder that is
    // not copied: it is not to be on the player.
    std::fs::remove_file(inbox.join("Phone/2026-07/no photo.jpg")).unwrap();
    std::fs::remove_file(lib.join(all[0])).unwrap();
    std::fs::create_dir_all(lib.join("Private")).unwrap();
    std::fs::rename(lib.join(all[1]), lib.join("Private/b.jpg")).unwrap();
    s.change(|s| s.here_only.push("Private".into())).unwrap();
    left("a.jpg", &jpeg(20, 10));
    left("b.jpg", &jpeg(30, 10));
    settle(&s).await;
    assert_eq!(files(&copy), ["Sea/known.jpg"]);
    assert_eq!(files(&lib), ["Private/b.jpg", "Sea/known.jpg"]);
    assert_eq!(files(&inbox), [""; 0]);
    let trash = p.dir.join("Libraries/.trash/anna").join(system::local_date(system::now()));
    assert!(trash.join("Phone/2026-07/a.jpg").exists() && !trash.join("Phone/2026-07/b.jpg").exists());

    // The library seems to be empty: what is in the inbox stays there.
    for f in ["Private", "Sea"] {
        std::fs::rename(lib.join(f), d.path().join(f)).unwrap();
    }
    left("a.jpg", &jpeg(20, 10));
    assert!(settle(&s).await.question.is_some());
    assert_eq!(files(&inbox), ["Phone/2026-07/a.jpg"]);
}

/// Albums of the library are changed on the player (in the app), here, or on
/// both sides.
#[tokio::test(flavor = "multi_thread")]
async fn albums_changed_on_both_sides() {
    let d = tempfile::tempdir().unwrap();
    let p = player(d.path()).await;
    let (s, lib) = computer(&d.path().join("laptop"), &p.pairing);
    let copy = p.dir.join("Libraries/anna");
    for (i, f) in ["a", "b", "c"].into_iter().enumerate() {
        std::fs::create_dir_all(lib.join("Sea")).unwrap();
        std::fs::write(lib.join(format!("Sea/{f}.jpg")), jpeg(20 + i as u32, 10)).unwrap();
    }
    let album = "format = 1\n\n[[photos]]\nfile = \"Sea/a.jpg\"\n\n[[photos]]\nfile = \"Sea/b.jpg\"\n";
    for name in ["One", "Two", "Three", "Four"] {
        put(&lib, &format!("Albums/{name}.toml"), album, 1000);
    }
    settle(&s).await;
    let ph = s.photos.clone().unwrap();
    let same = |f: &str| {
        let of = |root: &Path| std::fs::read(root.join(f)).ok();
        of(&lib) == of(&copy)
    };
    assert!(!s.has_mail().await && same("Albums/One.toml"));

    // In the app: one changed, one deleted, one new; and one here.
    p.photos.edit_album("anna:One", "Phone", None, |a| a.arrange(&[1, 0])).unwrap();
    p.photos.delete_album("anna:Two", "Phone", None).unwrap();
    let file = "Libraries/anna/Sea/c.jpg".to_string();
    let entry = prmp_photos::album::Entry { file, ..Default::default() };
    p.photos.scan();
    let c = p.photos.copies().unwrap();
    ph.edit_album("Three", "", None, |a| a.rename("Third")).unwrap();
    assert!(s.has_mail().await);
    let t = settle(&s).await;
    assert!(t.problems.is_empty() && t.both.is_empty() && t.files == 0, "{t:?}");
    assert_eq!(c.changed("anna").unwrap(), []);
    let here = |id: &str| ph.album(id).map(|a| a.album.photos.iter().map(|e| e.file.clone()).collect::<Vec<_>>());
    assert_eq!(here("One").unwrap(), ["Sea/b.jpg", "Sea/a.jpg"]);
    assert!(here("Two").is_err() && !copy.join("Albums/Two.toml").exists());
    assert_eq!(p.photos.album("anna:Three").unwrap().title(), "Third");
    assert!(["One", "Three", "Four"].iter().all(|n| same(&format!("Albums/{n}.toml"))));

    // On both sides: here it stays, and the other version is there, too.
    p.photos.edit_album("anna:One", "Phone", None, |a| a.add(None, vec![entry.clone()])).unwrap();
    ph.edit_album("One", "", None, |a| a.arrange(&[0])).unwrap();
    // Deleted on one side, changed on the other: the change counts.
    p.photos.delete_album("anna:Three", "Phone", None).unwrap();
    ph.edit_album("Three", "", None, |a| a.rename("The third")).unwrap();
    p.photos.edit_album("anna:Four", "Phone", None, |a| a.rename("The fourth")).unwrap();
    ph.delete_album("Four", "", None).unwrap();
    let t = settle(&s).await;
    assert_eq!(t.both, [Both { title: "One".into(), other: "One (Phone)".into() }]);
    let mut all: Vec<_> = ph.all_albums().0.iter().map(|a| a.title().to_string()).collect();
    all.sort();
    assert_eq!(all, ["One", "One (Phone)", "The fourth", "The third"]);
    assert_eq!((here("One").unwrap().len(), here("One (Phone)").unwrap().len()), (1, 3));
    assert_eq!(here("One (Phone)").unwrap()[2], "Sea/c.jpg");
    assert_eq!(files(&lib), files(&copy));
    assert!(files(&lib).iter().all(|f| same(f)));
    assert_eq!(c.changed("anna").unwrap(), []);

    // While the library seems to be empty, nothing is taken over.
    for f in ["Albums", "Sea"] {
        std::fs::rename(lib.join(f), d.path().join(f)).unwrap();
    }
    p.photos.edit_album("anna:One", "Phone", None, |a| a.rename("Again")).unwrap();
    assert!(settle(&s).await.question.is_some());
    assert!(!lib.join("Albums").exists() && c.changed("anna").unwrap().len() == 1);
    for f in ["Albums", "Sea"] {
        std::fs::rename(d.path().join(f), lib.join(f)).unwrap();
    }
    assert!(settle(&s).await.question.is_none());
    assert_eq!(ph.album("One").unwrap().title(), "Again");
    // The copy ends: what was changed there comes first.
    p.photos.edit_album("anna:One", "Phone", None, |a| a.rename("At last")).unwrap();
    s.change(|s| s.copying = false).unwrap();
    settle(&s).await;
    assert_eq!(ph.album("One").unwrap().title(), "At last");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_computer_and_another_player() {
    let d = tempfile::tempdir().unwrap();
    let p = player(d.path()).await;
    let (old, lib) = computer(&d.path().join("old"), &Pairing { token: "old".into(), ..p.pairing.clone() });
    put(&lib, "2025/a.jpg", "photo a", 1000);
    settle(&old).await;
    // Someone else is called the same, or it is the same person.
    let (new, lib) = computer(&d.path().join("new"), &p.pairing);
    put(&lib, "2026/b.jpg", "photo b", 2000);
    assert_eq!(settle(&new).await.question, Some(Question::Taken { name: "anna".into() }));
    new.order(Order::TakeOver).unwrap();
    assert_eq!(settle(&new).await.question, None);
    assert_eq!(files(&lib), ["2025/a.jpg", "2026/b.jpg"]);
    assert_eq!(files(&p.dir.join("Libraries/anna")), ["2025/a.jpg", "2026/b.jpg"]);
    // The old one does not write into it any more, but may have its own.
    assert!(matches!(old.round().await, Ok(End::Asks(Question::Taken { .. }))));
    old.change(|s| s.name = "anna 2".into()).unwrap();
    assert_eq!(settle(&old).await.question, None);
    assert_eq!(files(&p.dir.join("Libraries")), ["anna 2/2025/a.jpg", "anna/2025/a.jpg", "anna/2026/b.jpg"]);

    // What is shown on the TV: a photo that is not there yet goes first.
    let ph = new.photos.clone().unwrap();
    for i in 0..8 {
        let photo = jpeg(16 + i, 16);
        std::fs::write(lib.join(format!("2026/{i}.jpg")), photo).unwrap();
    }
    ph.scan();
    while ph.all().all().len() < 8 {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let part = Part { folder: Some("2026".into()), album: None };
    let s1 = new.show(&part).unwrap();
    assert_eq!(s1.source, Some(json!({"folder": "Libraries/anna/2026"})));
    assert_eq!((s1.photos, s1.there, s1.ready), (8, 0, false));
    settle(&new).await;
    let s2 = new.show(&part).unwrap();
    assert_eq!((s2.there, s2.ready), (8, true));

    // Another player at this address, and none at all.
    new.change(|s| s.player.as_mut().unwrap().fingerprint = "ab".repeat(32)).unwrap();
    assert!(matches!(new.round().await, Err(Trouble::Stranger)));
    new.change(|s| s.player.as_mut().unwrap().port = 1).unwrap();
    assert!(matches!(new.round().await, Err(Trouble::Away(_))));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_photo_changed_for_good() {
    use prmp_photos::album::{Album, Entry};
    use prmp_photos::picture::View;
    use prmp_serve::photos::About;

    let d = tempfile::tempdir().unwrap();
    let p = player(d.path()).await;
    let (s, lib) = computer(&d.path().join("laptop"), &p.pairing);
    let ph = s.photos.clone().unwrap();
    std::fs::write(lib.join("own.jpg"), jpeg(300, 200)).unwrap();
    // From a phone, which the player knows, and a photo that was here before.
    let sent = |ph: &Photos, data: &[u8]| {
        let mut u = ph.upload(None).unwrap();
        u.write(data).unwrap();
        let sha256 = u.sha256();
        let about = About { name: "a.jpg".into(), taken: Some("2026-07-12T12:39:10".into()), ..About::default() };
        ph.place(u, &sha256, "Phone", &about).unwrap()
    };
    settle(&s).await;
    assert!(sent(&p.photos, &jpeg(200, 100)).stored);
    p.photos.copies().unwrap().give("Phone", Some("anna")).unwrap();
    settle(&s).await;
    let a = "2026/2026-07/a.jpg";
    let there = |f: &str| p.dir.join("Libraries/anna").join(f);
    let size = |ph: &Photos, f: &str| ph.all().get(f).map(|p| (p.width, p.height));
    let new = |ph: &Photos| ph.new_ones().unwrap().into_iter().map(|(p, _)| p.file).collect::<Vec<_>>();
    assert_eq!((new(&ph), new(&p.photos)), (vec![a.to_string()], vec![format!("Libraries/anna/{a}")]));
    let entry = |f: &str, rotate| Entry { rotate, ..Entry::of(ph.all().get(f).unwrap()) };
    let album = Album::new("Sea", None, vec![entry(a, 90), entry("own.jpg", 0)]);
    std::fs::create_dir_all(lib.join("Albums")).unwrap();
    std::fs::write(lib.join("Albums/Sea.toml"), album.text()).unwrap();
    let views = || {
        let a = ph.album("Sea").unwrap().album;
        a.photos.iter().map(|e| (e.rotate, e.crop)).collect::<Vec<_>>()
    };

    // Turned: here, there, and in the album.
    let both = [a.to_string(), "own.jpg".into(), "none.jpg".into()];
    let turn = |rotate| View { rotate, crop: None };
    let first = s.change_photos(&both, turn(90)).unwrap();
    assert_eq!((first.changed, first.kept, first.failed.len()), (2, false, 1));
    assert_eq!((size(&ph, a), size(&ph, "own.jpg"), views()), (Some((100, 200)), Some((200, 300)), vec![(0, None); 2]));
    assert_eq!(settle(&s).await.problems, []);
    assert_eq!(std::fs::read(there(a)).unwrap(), std::fs::read(lib.join(a)).unwrap());
    assert_eq!(size(&p.photos, &format!("Libraries/anna/{a}")), Some((100, 200)));
    // It is the same new photo, and none that could come again.
    assert_eq!((new(&ph), new(&p.photos)), (vec![a.to_string()], vec![format!("Libraries/anna/{a}")]));
    assert!(!sent(&p.photos, &jpeg(200, 100)).stored);
    assert!(!sent(&ph, &jpeg(300, 200)).stored);

    // A part of it: the file as it was is in the trash.
    let crop = View { rotate: 0, crop: Some([0.0, 0.5, 1.0, 1.0]) };
    let cut = s.change_photos(&both[..1], crop).unwrap();
    assert_eq!((cut.changed, cut.kept, size(&ph, a)), (1, true, Some((100, 100))));
    let trash = |n| std::fs::read_dir(s.home.trash.join(n)).unwrap().count();
    assert_eq!((trash("files"), trash("info")), (1, 1));
    settle(&s).await;
    assert_eq!((new(&ph), new(&p.photos)), (vec![a.to_string()], vec![format!("Libraries/anna/{a}")]));

    // Back, step by step.
    let back = s.undo_change(cut.undo.unwrap()).unwrap();
    assert_eq!((back.changed, size(&ph, a), trash("files"), trash("info")), (1, Some((100, 200)), 0, 0));
    let back = s.undo_change(first.undo.unwrap()).unwrap();
    assert_eq!((back.changed, back.failed.len(), size(&ph, a)), (2, 0, Some((200, 100))));
    assert_eq!(views(), [(90, None), (0, None)]);
    assert!(s.undo_change(first.undo.unwrap()).is_err());
    settle(&s).await;
    assert_eq!(std::fs::read(there("own.jpg")).unwrap(), std::fs::read(lib.join("own.jpg")).unwrap());
    assert_eq!((new(&ph), new(&p.photos)), (vec![a.to_string()], vec![format!("Libraries/anna/{a}")]));

    // Changed by another program since: that stays.
    let again = s.change_photos(&both[1..2], turn(180)).unwrap();
    std::fs::write(lib.join("own.jpg"), jpeg(40, 30)).unwrap();
    let back = s.undo_change(again.undo.unwrap()).unwrap();
    assert_eq!((back.changed, back.failed.len()), (0, 1));
    assert_eq!(std::fs::read(lib.join("own.jpg")).unwrap(), jpeg(40, 30));
    for (files, view) in [(&both[..1], View::default()), (&both[..1], turn(45)), (&[][..], turn(90))] {
        assert!(s.change_photos(files, view).is_err());
    }
}
