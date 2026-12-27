//! Small pictures for the TV guide (0.8.52), once an admin device switches
//! them on ([`crate::tv_guide_update::Source::small_images`]): most of the
//! guide's pictures are full HD, far larger than a column of the
//! illustrated guide. The player then fetches those of the coming two days
//! ahead of time, soonest first, makes them small and keeps them in the
//! cache folder; the others follow when an app asks for them. So do those
//! of the channels further down the list than
//! [`crate::tv_guide_update::Source::small_images_channels`] (0.8.53). A
//! picture goes by an id made from its address, so an app can only ask for
//! pictures that are in the guide.

use crate::net::{Net, NetError};
use crate::tv::Channels;
use crate::tv_guide::{Guide, now};
use crate::tv_guide_update::Emit;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, Instant, SystemTime};

/// The longer edge of a small picture: a column on a phone or tablet is
/// about 500 to 600 pixels wide.
const SIZE: u32 = 640;
/// Largest picture fetched.
const MAX_SOURCE: u64 = 16 << 20;
/// Longest wait for one.
const TIMEOUT: Duration = Duration::from_secs(30);
/// Pictures are made ready for the programmes from now to here...
const AHEAD_S: i64 = 48 * 3600;
/// ...at most so many (a list of thousands of channels).
const MAX_AHEAD: usize = 3000;
/// How often to look whether the guide or the setting changed; and at the
/// latest when to look for pictures again: time goes on.
const LOOK: Duration = Duration::from_secs(60);
const ROUND: Duration = Duration::from_secs(1800);
/// After each picture wait for this many times as long as it took, so that
/// about a third of the internet connection is used at most.
const REST: u32 = 2;
const MIN_REST: Duration = Duration::from_millis(100);
/// Give up a round after so many failures in a row (no connection).
const MAX_FAILURES: u32 = 5;
/// A picture that is not there or cannot be read is tried again after this.
const FORGET: Duration = Duration::from_secs(6 * 3600);
/// Pictures no longer in the guide are kept this long.
const KEEP: Duration = Duration::from_secs(48 * 3600);
/// How often the apps hear how far it is.
const TELL_EVERY: usize = 25;

/// The id of the picture at `url`; none for addresses the player does not
/// fetch pictures from.
pub fn id(url: &str) -> Option<String> {
    url.starts_with("https://").then(|| crate::auth::sha256_hex(url.as_bytes())[..32].to_string())
}

/// A small picture (JPEG).
pub struct Image {
    pub data: Vec<u8>,
    pub modified: SystemTime,
}

#[derive(Debug, thiserror::Error)]
pub enum ImageError {
    /// Not in the guide, not at its address, or not a picture.
    #[error("no such picture")]
    NotFound,
    #[error("{0}")]
    Failed(String),
}

type Addresses = Arc<HashMap<String, String>>;

pub struct GuideImages {
    dir: PathBuf,
    net: Net,
    /// The addresses by id, of the guide they were taken from.
    index: Mutex<(Weak<Guide>, Addresses)>,
    failed: Mutex<HashMap<String, Instant>>,
    /// Pictures being fetched, so that none is fetched twice.
    busy: Mutex<HashSet<String>>,
    done: Condvar,
    /// So many are still to be made ready.
    left: AtomicUsize,
    /// The setting changed.
    pub wake: tokio::sync::Notify,
}

/// Takes the picture off [`GuideImages::busy`], whatever happens.
struct Busy<'a>(&'a GuideImages, &'a str);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.busy.lock().unwrap_or_else(|e| e.into_inner()).remove(self.1);
        self.0.done.notify_all();
    }
}

impl GuideImages {
    /// Pictures kept in `cache_dir/guide-images`.
    pub fn new(cache_dir: &Path, net: Net) -> GuideImages {
        GuideImages {
            dir: cache_dir.join("guide-images"),
            net,
            index: Mutex::default(),
            failed: Mutex::default(),
            busy: Mutex::default(),
            done: Condvar::new(),
            left: AtomicUsize::new(0),
            wake: Default::default(),
        }
    }

    /// Whether the apps get small pictures: switched on, and downloads are.
    pub fn on(&self, ch: &Channels) -> bool {
        self.net.enabled() && ch.source.get().0.small_images
    }

    /// Of so many channels they are made ready ahead of time; none: small
    /// pictures are off.
    fn channels(&self, ch: &Channels) -> Option<usize> {
        let n = ch.source.get().0.small_images_channels;
        self.on(ch).then_some(if n == 0 { usize::MAX } else { n as usize })
    }

    /// So many pictures are still to be made ready.
    pub fn left(&self) -> usize {
        self.left.load(Ordering::Relaxed)
    }

    fn path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.jpg"))
    }

    fn read(&self, id: &str) -> Option<Image> {
        let path = self.path(id);
        let modified = fs::metadata(&path).and_then(|m| m.modified()).ok()?;
        Some(Image { data: fs::read(&path).ok()?, modified })
    }

    fn addresses(&self, guide: &Arc<Guide>) -> Addresses {
        let mut index = self.index.lock().unwrap();
        if !std::ptr::eq(index.0.as_ptr(), Arc::as_ptr(guide)) {
            let urls = guide.channels.values().flatten().filter_map(|p| p.image.as_deref());
            let map = urls.filter_map(|u| Some((id(u)?, u.to_string()))).collect();
            *index = (Arc::downgrade(guide), Arc::new(map));
        }
        index.1.clone()
    }

    /// The small picture `id`, fetched now if it is not there yet.
    /// Blocking.
    pub fn get(&self, guide: &Arc<Guide>, id: &str) -> Result<Image, ImageError> {
        // An id is a file name here.
        if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(ImageError::NotFound);
        }
        if let Some(i) = self.read(id) {
            return Ok(i);
        }
        let url = self.addresses(guide).get(id).cloned().ok_or(ImageError::NotFound)?;
        self.make(id, &url)?;
        self.read(id).ok_or_else(|| ImageError::Failed("the cache folder cannot be read".into()))
    }

    /// Whether pictures may be fetched at all.
    pub fn fetches(&self) -> bool {
        self.net.enabled()
    }

    /// The picture at `url` for the guide on the TV: the small one if those
    /// are switched on (`small`), else as it is, kept nowhere. Blocking.
    pub fn data(&self, guide: &Arc<Guide>, url: &str, small: bool) -> Result<Vec<u8>, ImageError> {
        let id = id(url).ok_or(ImageError::NotFound)?;
        if small {
            return self.get(guide, &id).map(|i| i.data);
        }
        if self.failed_lately(&id) {
            return Err(ImageError::NotFound);
        }
        self.net.get_within(url, MAX_SOURCE, TIMEOUT).map_err(|e| match e {
            NetError::NotFound => {
                self.failed.lock().unwrap().insert(id, Instant::now());
                ImageError::NotFound
            }
            e => ImageError::Failed(e.to_string()),
        })
    }

    /// Fetch and shrink the picture, unless it is there by now.
    fn make(&self, id: &str, url: &str) -> Result<(), ImageError> {
        let _busy = {
            let mut busy = self.busy.lock().unwrap();
            while busy.contains(id) {
                busy = self.done.wait(busy).unwrap();
            }
            busy.insert(id.to_string());
            Busy(self, id)
        };
        if self.path(id).exists() {
            return Ok(());
        }
        if self.failed_lately(id) {
            return Err(ImageError::NotFound);
        }
        let gone = || {
            self.failed.lock().unwrap().insert(id.to_string(), Instant::now());
            ImageError::NotFound
        };
        let data = match self.net.get_within(url, MAX_SOURCE, TIMEOUT) {
            Ok(d) => d,
            Err(NetError::NotFound) => return Err(gone()),
            Err(e) => return Err(ImageError::Failed(e.to_string())),
        };
        let small = prmp_library::thumbnail(&data, SIZE).map_err(|e| {
            tracing::debug!("tv guide: the picture {url}: {e}");
            gone()
        })?;
        let write = || {
            fs::create_dir_all(&self.dir)?;
            let tmp = self.dir.join(format!("{id}.tmp"));
            fs::write(&tmp, &small)?;
            fs::rename(&tmp, self.path(id))
        };
        write().map_err(|e: std::io::Error| ImageError::Failed(format!("{}: {e}", self.dir.display())))
    }

    fn failed_lately(&self, id: &str) -> bool {
        self.failed.lock().unwrap().get(id).is_some_and(|t| t.elapsed() < FORGET)
    }

    /// The pictures to make ready, soonest first: those of the first
    /// `channels` visible channels' programmes on now or in the next two
    /// days that are not there yet. Pictures long out of the guide go.
    /// Blocking.
    fn missing(
        &self,
        ch: &Channels,
        guide: &Arc<Guide>,
        channels: usize,
        at: i64,
    ) -> anyhow::Result<Vec<(String, String)>> {
        self.failed.lock().unwrap().retain(|_, t| t.elapsed() < FORGET);
        let mut there = HashSet::new();
        let known = self.addresses(guide);
        for e in fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let id = name.strip_suffix(".jpg").unwrap_or("");
            let old = || e.metadata().and_then(|m| m.modified()).is_ok_and(|m| m.elapsed().is_ok_and(|d| d > KEEP));
            if !known.contains_key(id) && old() {
                let _ = fs::remove_file(e.path());
            } else if !id.is_empty() {
                there.insert(id.to_string());
            }
        }
        let mut list: Vec<(i64, usize, &str)> = Vec::new();
        for (place, c) in ch.list()?.into_iter().filter(|c| !c.hidden).take(channels).enumerate() {
            let l = guide.channels.get(&c.id).into_iter().flatten();
            let l = l.filter(|p| p.stop > at && p.start < at + AHEAD_S);
            list.extend(l.filter_map(|p| Some((p.start, place, p.image.as_deref()?))));
        }
        list.sort_unstable();
        let mut seen = HashSet::new();
        let all =
            list.into_iter().filter_map(|(.., url)| Some((id(url)?, url))).filter(|(id, _)| seen.insert(id.clone()));
        let missing = all.take(MAX_AHEAD).filter(|(id, _)| !there.contains(id) && !self.failed_lately(id));
        Ok(missing.map(|(id, url)| (id, url.to_string())).collect())
    }

    /// Switched off: the kept pictures go. Blocking.
    fn clear(&self) {
        for e in fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let _ = fs::remove_file(e.path());
        }
        let _ = fs::remove_dir(&self.dir);
    }

    /// Make the pictures `list` ready, until done, or the guide or the
    /// setting changes, or there is no connection: how many were made, and
    /// what stopped it.
    async fn prepare(
        self: &Arc<Self>,
        ch: &Channels,
        guide: &Weak<Guide>,
        list: Vec<(String, String)>,
        emit: &Emit,
    ) -> (usize, Option<String>) {
        let tell = |n: usize| {
            self.left.store(n, Ordering::Relaxed);
            emit(json!({"type": "tv_guide", "running": ch.source.running()}));
        };
        let (total, mut made, mut failures, mut why) = (list.len(), 0, 0, None);
        let channels = self.channels(ch);
        tell(total);
        for (i, (id, url)) in list.into_iter().enumerate() {
            if channels.is_none() || self.channels(ch) != channels || !same(guide, &ch.guide.get()) {
                break;
            }
            let begun = Instant::now();
            let s = self.clone();
            match tokio::task::spawn_blocking(move || s.make(&id, &url)).await {
                Ok(Ok(())) => (made, failures) = (made + 1, 0),
                Ok(Err(ImageError::NotFound)) => failures = 0,
                Ok(Err(ImageError::Failed(e))) => {
                    failures += 1;
                    if failures >= MAX_FAILURES {
                        why = Some(e);
                        break;
                    }
                }
                Err(e) => tracing::warn!("tv guide: a picture: {e}"),
            }
            match total - i - 1 {
                n if n % TELL_EVERY == 0 && n > 0 => tell(n),
                n => self.left.store(n, Ordering::Relaxed),
            }
            tokio::time::sleep((begun.elapsed() * REST).max(MIN_REST)).await;
        }
        tell(0);
        (made, why)
    }

    /// Keep the pictures of the coming days ready, as long as that is
    /// switched on.
    pub async fn run(self: Arc<Self>, ch: Arc<Channels>, emit: Emit) {
        if !self.net.enabled() {
            return;
        }
        // Not in the middle of starting up.
        tokio::time::sleep(LOOK).await;
        let mut looked: Option<(Weak<Guide>, usize, Instant)> = None;
        loop {
            if let Some(n) = self.channels(&ch) {
                let guide = ch.guide.get();
                let fresh = looked.as_ref().is_some_and(|(g, c, t)| same(g, &guide) && *c == n && t.elapsed() < ROUND);
                if !fresh && guide.fetched > 0 {
                    looked = Some((Arc::downgrade(&guide), n, Instant::now()));
                    self.round(&ch, guide, n, &emit).await;
                }
            } else {
                looked = None;
                let s = self.clone();
                let _ = tokio::task::spawn_blocking(move || s.clear()).await;
            }
            tokio::select! {
                _ = tokio::time::sleep(LOOK) => {}
                _ = self.wake.notified() => {}
            }
        }
    }

    async fn round(self: &Arc<Self>, ch: &Arc<Channels>, guide: Arc<Guide>, channels: usize, emit: &Emit) {
        let of = Arc::downgrade(&guide);
        let (s, c) = (self.clone(), ch.clone());
        let list = match tokio::task::spawn_blocking(move || s.missing(&c, &guide, channels, now())).await {
            Ok(Ok(l)) if !l.is_empty() => l,
            Ok(Err(e)) => return tracing::warn!("tv guide: pictures: {e:#}"),
            _ => return,
        };
        let begun = Instant::now();
        let (made, why) = self.prepare(ch, &of, list, emit).await;
        if made > 0 {
            tracing::info!("tv guide: {made} small pictures made ready in {} s", begun.elapsed().as_secs());
        }
        if let Some(e) = why {
            tracing::warn!("tv guide: pictures: {e}; again later");
        }
    }
}

fn same(of: &Weak<Guide>, guide: &Arc<Guide>) -> bool {
    std::ptr::eq(of.as_ptr(), Arc::as_ptr(guide))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::DownloadsConfig;
    use crate::tv_guide::Programme;
    use std::io::{Read, Write};

    fn images(dir: &Path) -> GuideImages {
        GuideImages::new(dir, Net::new(&DownloadsConfig::default()))
    }

    fn programme(start: i64, image: &str) -> Programme {
        Programme {
            start,
            stop: start + 3600,
            title: "Beispiel".into(),
            image: Some(image.into()),
            ..Default::default()
        }
    }

    /// A list of `n` channels and their ids.
    fn channels(dir: &Path, n: usize) -> (Channels, Vec<i64>) {
        let ch = Channels::open(dir, dir).unwrap();
        let list: String = (0..n).map(|i| format!("#EXTINF:-1,Sender {i}\nhttp://example.org/{i}\n")).collect();
        let (entries, _) = crate::tv::parse_m3u(&format!("#EXTM3U\n{list}"));
        ch.import(&entries, 0, crate::tv::ImportMode::Replace).unwrap();
        let ids = ch.list().unwrap().iter().map(|c| c.id).collect();
        (ch, ids)
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(w, h, image::Rgb([20, 90, 200]))
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    /// A server that answers with `body` (none: 404) after a moment, and
    /// counts how often it is asked.
    fn serve(body: Option<Vec<u8>>) -> (String, Arc<AtomicUsize>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/x.png", l.local_addr().unwrap());
        let asked = Arc::new(AtomicUsize::new(0));
        let n = asked.clone();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let mut s = s.unwrap();
                n.fetch_add(1, Ordering::SeqCst);
                let _ = s.read(&mut [0u8; 2048]);
                std::thread::sleep(Duration::from_millis(100));
                let (status, body) = match &body {
                    Some(b) => ("200 OK", b.as_slice()),
                    None => ("404 Not Found", &[][..]),
                };
                let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(head.as_bytes()).and_then(|()| s.write_all(body));
            }
        });
        (url, asked)
    }

    #[test]
    fn made_small_once() {
        let dir = tempfile::tempdir().unwrap();
        let im = images(dir.path());
        let (url, asked) = serve(Some(png(1920, 1080)));
        let id = "0".repeat(32);
        // Several devices ask at the same time.
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| im.make(&id, &url).unwrap());
            }
        });
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        assert!(im.busy.lock().unwrap().is_empty());
        let data = im.get(&Arc::default(), &id).unwrap().data;
        assert!(data.starts_with(b"\xff\xd8"), "a JPEG");
        let again = prmp_library::thumbnail(&data, 1024).unwrap();
        assert_eq!(size(&again), (640, 360));
    }

    /// Width and height of a JPEG, from its frame header.
    fn size(jpeg: &[u8]) -> (u16, u16) {
        let mut i = 2;
        while jpeg[i + 1] & 0xf0 != 0xc0 || jpeg[i + 1] == 0xc4 {
            i += 2 + u16::from_be_bytes([jpeg[i + 2], jpeg[i + 3]]) as usize;
        }
        let at = |o: usize| u16::from_be_bytes([jpeg[i + o], jpeg[i + o + 1]]);
        (at(7), at(5))
    }

    #[test]
    fn what_is_no_picture_is_not_asked_for_again() {
        let dir = tempfile::tempdir().unwrap();
        let im = images(dir.path());
        for (body, id) in [(None, "1"), (Some(b"<html>".to_vec()), "2")] {
            let (url, asked) = serve(body);
            let id = id.repeat(32);
            for _ in 0..2 {
                assert!(matches!(im.make(&id, &url), Err(ImageError::NotFound)));
            }
            assert_eq!(asked.load(Ordering::SeqCst), 1);
        }
        // Without a connection it is tried again.
        let id = "3".repeat(32);
        assert!(matches!(im.make(&id, "http://127.0.0.1:1/x.jpg"), Err(ImageError::Failed(_))));
        assert!(!im.failed_lately(&id));
    }

    #[test]
    fn only_pictures_of_the_guide() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("secret.jpg"), "x").unwrap();
        let im = images(dir.path());
        let guide = Arc::new(Guide {
            channels: [(1, vec![programme(0, "https://img.example/a.jpg"), programme(1, "http://img.example/b.jpg")])]
                .into(),
            ..Default::default()
        });
        assert_eq!(id("http://img.example/b.jpg"), None, "https only, as in the app");
        assert_eq!(im.addresses(&guide).len(), 1);
        let a = id("https://img.example/a.jpg").unwrap();
        assert_eq!(im.addresses(&guide)[&a], "https://img.example/a.jpg");
        let other = id("https://img.example/c.jpg").unwrap();
        for bad in [other.as_str(), "../secret", "", &"ä".repeat(16)] {
            assert!(matches!(im.get(&guide, bad), Err(ImageError::NotFound)), "{bad}");
        }
        // Another guide: other pictures.
        assert!(im.addresses(&Arc::default()).is_empty());
    }

    #[test]
    fn soonest_first() {
        let dir = tempfile::tempdir().unwrap();
        let (ch, ids) = channels(dir.path(), 3);
        ch.set_hidden(ids[2], true).unwrap();
        let im = images(dir.path());
        let at = 1_000_000;
        let url = |n: &str| format!("https://img.example/{n}.jpg");
        let guide = Arc::new(Guide {
            fetched: 1,
            channels: [
                (
                    ids[0],
                    vec![
                        programme(at - 7200, &url("over")),
                        programme(at - 600, &url("on")),
                        programme(at + 9000, &url("later")),
                        programme(at + AHEAD_S, &url("far")),
                    ],
                ),
                (ids[1], vec![programme(at + 3000, &url("next")), programme(at + 9000, &url("on"))]),
                (ids[2], vec![programme(at, &url("hidden"))]),
            ]
            .into(),
            ..Default::default()
        });
        let of = |n| im.missing(&ch, &guide, n, at).unwrap().into_iter().map(|(_, u)| u).collect::<Vec<_>>();
        let missing = || of(usize::MAX);
        assert_eq!(missing(), [url("on"), url("next"), url("later")]);
        // Only for the first channel of the list.
        assert_eq!(of(1), [url("on"), url("later")]);
        // What is there, and what could not be read, is left out.
        fs::create_dir_all(&im.dir).unwrap();
        fs::write(im.path(&id(&url("next")).unwrap()), "x").unwrap();
        im.failed.lock().unwrap().insert(id(&url("on")).unwrap(), Instant::now());
        assert_eq!(missing(), [url("later")]);
        // Pictures no longer in the guide go, but not at once.
        let (new, old) = (im.path(&"a".repeat(32)), im.path(&"b".repeat(32)));
        fs::write(&new, "x").unwrap();
        fs::write(&old, "x").unwrap();
        let long_ago = SystemTime::now() - KEEP - Duration::from_secs(60);
        for p in [old.clone(), im.path(&id(&url("next")).unwrap())] {
            fs::File::options().write(true).open(p).unwrap().set_modified(long_ago).unwrap();
        }
        missing();
        assert!(new.exists() && !old.exists() && im.path(&id(&url("next")).unwrap()).exists());
        im.clear();
        assert!(!im.dir.exists());
    }

    #[tokio::test]
    async fn prepares_until_the_guide_changes() {
        let dir = tempfile::tempdir().unwrap();
        let (ch, _) = channels(dir.path(), 1);
        let im = Arc::new(images(dir.path()));
        ch.source.set(crate::tv_guide_update::Source { small_images: true, ..Default::default() }).unwrap();
        assert!(im.on(&ch));
        let guide = Arc::downgrade(&ch.guide.get());
        let told = Arc::new(AtomicUsize::new(0));
        let t = told.clone();
        let emit: Emit = Arc::new(move |v| {
            assert_eq!(v["type"], "tv_guide");
            t.fetch_add(1, Ordering::SeqCst);
        });
        let (url, _) = serve(Some(png(64, 36)));
        let list = |n: u8| (0..n).map(|i| (format!("{i:032x}"), url.clone())).collect::<Vec<_>>();
        let (made, why) = im.prepare(&ch, &guide, list(2), &emit).await;
        assert_eq!((made, why, im.left(), told.load(Ordering::SeqCst)), (2, None, 0, 2));
        // No connection: not all of them are tried.
        let dead: Vec<_> = (10..30).map(|i| (format!("{i:032x}"), "http://127.0.0.1:1/x.jpg".to_string())).collect();
        let (made, why) = im.prepare(&ch, &guide, dead, &emit).await;
        assert!(made == 0 && why.is_some());
        // A new guide: nothing more from the old one.
        ch.guide.put(Guide { fetched: 5, ..Default::default() }).unwrap();
        assert_eq!(im.prepare(&ch, &guide, list(9), &emit).await.0, 0);
        // For all channels, for the first ones, switched off.
        let guide = Arc::downgrade(&ch.guide.get());
        let set = |small_images, small_images_channels| {
            ch.source
                .set(crate::tv_guide_update::Source { small_images, small_images_channels, ..Default::default() })
                .unwrap();
            im.channels(&ch)
        };
        assert_eq!([set(true, 0), set(true, 7), set(false, 7)], [Some(usize::MAX), Some(7), None]);
        ch.source.set(Default::default()).unwrap();
        assert_eq!(im.prepare(&ch, &guide, list(9), &emit).await.0, 0);
    }
}
