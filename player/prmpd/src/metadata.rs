//! The metadata folder: everything fetched online for the player: film
//! and series details and posters (downloaded by the player when an app
//! asks, since 0.6.14), lyrics, MusicBrainz pages and the TV guide. It lives apart from the libraries
//! (which prmp never writes to) and from prmpd's internal state, in plain
//! files, so it can be backed up and survives a reinstall:
//!
//! ```text
//! video/imdb/<IMDb ID>/details.json, poster.jpg|png
//! video/files/<video path>/details.json, poster.jpg|png   (no IMDb ID)
//! music/<track path without extension>.lrc | .txt | .none
//! musicbrainz/<kind>/<MBID>.json
//! artists/<MBID or name>/info.json, image.jpg|png   (see artist_images.rs)
//! tv/guide.json
//! export/<video path without extension>.prmp.toml   (written on request)
//! ```

use serde_json::Value;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

pub const MAX_DETAILS: usize = 768 << 10;
pub const MAX_POSTER: usize = 8 << 20;
pub const MAX_MB_PAGE: usize = 4 << 20;
pub const MB_KINDS: &[&str] = &["artist", "release-group", "release", "recording", "work"];

const README: &str = "prmp metadata folder

Details, posters, lyrics, MusicBrainz pages, pictures of artists and the TV
guide that the prmp apps fetched online for this player (or that it
downloaded when asked). Plain files, safe to back up and to
restore; prmp never writes to the music or video library itself.

  video/imdb/<IMDb ID>/        details.json, poster.jpg or poster.png
  video/files/<video path>/    the same, for videos without an IMDb ID
  music/<track path>.lrc       synced lyrics (.txt: plain; .none: none found
                               or instrumental)
  musicbrainz/<kind>/<id>.json pages shown in the app
  artists/<MBID or name>/      pictures of artists (image.jpg or image.png,
                               downloaded when asked) and where they are
                               from (info.json: author, licence)
  tv/guide.json                the TV programme guide
  export/<video path>.prmp.toml  metadata files of the videos (written on
                               request); copy them next to the videos, where
                               they replace .nfo files
";

pub struct MetaStore {
    root: PathBuf,
}

/// A relative path from the libraries, checked: no `..`, no root.
fn relative(rel: &str) -> Option<PathBuf> {
    let p = Path::new(rel);
    let ok = !rel.is_empty() && p.components().all(|c| matches!(c, Component::Normal(_)));
    ok.then(|| p.to_path_buf())
}

fn mtime(p: &Path) -> i64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Write atomically (temporary file, then rename), creating folders.
pub fn write(path: &Path, data: &[u8]) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Remove a file and the folders it leaves empty (up to `stop`).
fn remove(path: &Path, stop: &Path) -> bool {
    let removed = std::fs::remove_file(path).is_ok();
    let mut dir = path.parent();
    while let Some(d) = dir {
        if d == stop || !d.starts_with(stop) || std::fs::remove_dir(d).is_err() {
            break;
        }
        dir = d.parent();
    }
    removed
}

/// Lyrics as stored (and as the API sends them).
pub use crate::lyrics::Cached as Lyrics;

impl MetaStore {
    pub fn open(root: &Path) -> anyhow::Result<Self> {
        std::fs::create_dir_all(root).map_err(|e| anyhow::anyhow!("metadata folder {}: {e}", root.display()))?;
        let readme = root.join("README.txt");
        if !readme.exists() {
            let _ = std::fs::write(&readme, README);
        }
        Ok(MetaStore { root: root.to_path_buf() })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    // ---- videos ----

    /// Metadata files of the videos (`.prmp.toml`), as the library holds
    /// the videos; to be copied next to them.
    pub fn export_dir(&self) -> PathBuf {
        self.root.join("export")
    }

    /// Folder for a details key: an IMDb ID, or `path:<video path>`.
    fn video_dir(&self, key: &str) -> Option<PathBuf> {
        match key.strip_prefix("path:") {
            Some(rel) => Some(self.root.join("video/files").join(relative(rel)?)),
            None if crate::video::library::is_imdb(key) => Some(self.root.join("video/imdb").join(key)),
            None => None,
        }
    }

    pub fn has_video_details(&self, key: &str) -> bool {
        self.video_dir(key).is_some_and(|d| d.join("details.json").exists())
    }

    /// Stored details, with `fetched` (when they were stored).
    pub fn video_details(&self, key: &str) -> anyhow::Result<Option<Value>> {
        let Some(f) = self.video_dir(key).map(|d| d.join("details.json")) else { return Ok(None) };
        let text = match std::fs::read(&f) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let mut v: Value = serde_json::from_slice(&text)?;
        if let Some(o) = v.as_object_mut() {
            o.entry("fetched").or_insert_with(|| mtime(&f).into());
        }
        Ok(Some(v))
    }

    pub fn set_video_details(&self, key: &str, details: &Value) -> anyhow::Result<()> {
        anyhow::ensure!(details.is_object(), "details must be a JSON object");
        let mut d = details.clone();
        if let Some(o) = d.as_object_mut() {
            o.insert("fetched".into(), crate::tv_guide::now().into());
        }
        let text = serde_json::to_vec_pretty(&d)?;
        anyhow::ensure!(text.len() <= MAX_DETAILS, "details too large");
        let dir = self.video_dir(key).ok_or_else(|| anyhow::anyhow!("bad video key"))?;
        write(&dir.join("details.json"), &text)
    }

    pub fn video_poster(&self, key: &str) -> Option<PathBuf> {
        let dir = self.video_dir(key)?;
        ["poster.jpg", "poster.png"].iter().map(|n| dir.join(n)).find(|p| p.exists())
    }

    pub fn set_video_poster(&self, key: &str, data: &[u8]) -> anyhow::Result<()> {
        anyhow::ensure!(data.len() <= MAX_POSTER, "poster too large");
        let name = if data.starts_with(&[0xff, 0xd8]) {
            "poster.jpg"
        } else if data.starts_with(b"\x89PNG") {
            "poster.png"
        } else {
            anyhow::bail!("poster must be JPEG or PNG")
        };
        let dir = self.video_dir(key).ok_or_else(|| anyhow::anyhow!("bad video key"))?;
        for other in ["poster.jpg", "poster.png"] {
            if other != name {
                let _ = std::fs::remove_file(dir.join(other));
            }
        }
        write(&dir.join(name), data)
    }

    pub fn clear_video(&self, key: &str) {
        let Some(dir) = self.video_dir(key) else { return };
        for f in ["details.json", "poster.jpg", "poster.png"] {
            remove(&dir.join(f), &self.root.join("video"));
        }
    }

    /// A video's key changed (its `.nfo` now gives an IMDb ID): its details
    /// and poster follow, unless the new key has its own.
    pub fn move_video(&self, old: &str, new: &str) {
        let (Some(from), Some(to)) = (self.video_dir(old), self.video_dir(new)) else { return };
        if from == to || !from.exists() || to.join("details.json").exists() {
            return;
        }
        for f in ["details.json", "poster.jpg", "poster.png"] {
            let src = from.join(f);
            if src.exists() && std::fs::create_dir_all(&to).is_ok() && std::fs::rename(&src, to.join(f)).is_ok() {
                remove(&src, &self.root.join("video"));
            }
        }
    }

    // ---- lyrics ----

    fn lyrics_base(&self, track_path: &str) -> Option<PathBuf> {
        // A track of a disc image or CUE sheet: "album.flac#3" keeps its number.
        let rel = match track_path.split_once('#') {
            Some((file, n)) => relative(&format!("{file} #{n}"))?,
            None => relative(track_path)?.with_extension(""),
        };
        Some(self.root.join("music").join(rel))
    }

    fn lyrics_files(base: &Path) -> [PathBuf; 3] {
        let with = |ext: &str| {
            let mut s = base.as_os_str().to_owned();
            s.push(ext);
            PathBuf::from(s)
        };
        [with(".lrc"), with(".txt"), with(".none")]
    }

    pub fn lyrics(&self, track_path: &str) -> Option<Lyrics> {
        let [lrc, txt, none] = Self::lyrics_files(&self.lyrics_base(track_path)?);
        if let Ok(text) = std::fs::read_to_string(&lrc) {
            // The first line names where they came from: "[re:lrclib]".
            let (source, body) = match text.strip_prefix("[re:").and_then(|t| t.split_once("]\n")) {
                Some((s, rest)) => (s.to_string(), rest.to_string()),
                None => ("online".to_string(), text),
            };
            return Some(Lyrics { text: Some(body), synced: true, instrumental: false, source, fetched: mtime(&lrc) });
        }
        if let Ok(text) = std::fs::read_to_string(&txt) {
            let (source, body) = match text.strip_prefix("# source: ").and_then(|t| t.split_once('\n')) {
                Some((s, rest)) => (s.to_string(), rest.to_string()),
                None => ("online".to_string(), text),
            };
            return Some(Lyrics { text: Some(body), synced: false, instrumental: false, source, fetched: mtime(&txt) });
        }
        let text = std::fs::read_to_string(&none).ok()?;
        let mut words = text.split_whitespace();
        let instrumental = words.next() == Some("instrumental");
        let source = words.next().unwrap_or("online").to_string();
        Some(Lyrics { text: None, synced: false, instrumental, source, fetched: mtime(&none) })
    }

    pub fn set_lyrics(&self, track_path: &str, l: &Lyrics) -> anyhow::Result<()> {
        let base = self.lyrics_base(track_path).ok_or_else(|| anyhow::anyhow!("bad track path"))?;
        let files = Self::lyrics_files(&base);
        let (keep, data) = match &l.text {
            Some(t) if l.synced => (0, format!("[re:{}]\n{t}", l.source)),
            Some(t) => (1, format!("# source: {}\n{t}", l.source)),
            None => (2, format!("{} {}\n", if l.instrumental { "instrumental" } else { "none" }, l.source)),
        };
        write(&files[keep], data.as_bytes())?;
        for (i, f) in files.iter().enumerate() {
            if i != keep {
                let _ = std::fs::remove_file(f);
            }
        }
        Ok(())
    }

    pub fn delete_lyrics(&self, track_path: &str) -> bool {
        let Some(base) = self.lyrics_base(track_path) else { return false };
        let stop = self.root.join("music");
        Self::lyrics_files(&base).iter().fold(false, |any, f| remove(f, &stop) | any)
    }

    /// Forget all lyrics; returns how many.
    pub fn clear_lyrics(&self) -> usize {
        fn walk(d: &Path, n: &mut usize) {
            let Ok(rd) = std::fs::read_dir(d) else { return };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, n);
                    let _ = std::fs::remove_dir(&p);
                } else if std::fs::remove_file(&p).is_ok() {
                    *n += 1;
                }
            }
        }
        let mut n = 0;
        walk(&self.root.join("music"), &mut n);
        n
    }

    // ---- MusicBrainz ----

    fn mb_file(&self, kind: &str, id: &str) -> Option<PathBuf> {
        let uuid = id.len() == 36 && id.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-');
        (MB_KINDS.contains(&kind) && uuid).then(|| self.root.join("musicbrainz").join(kind).join(format!("{id}.json")))
    }

    pub fn musicbrainz(&self, kind: &str, id: &str) -> Option<Vec<u8>> {
        std::fs::read(self.mb_file(kind, id)?).ok()
    }

    pub fn set_musicbrainz(&self, kind: &str, id: &str, json: &[u8]) -> anyhow::Result<()> {
        let f = self.mb_file(kind, id).ok_or_else(|| anyhow::anyhow!("unknown kind or not an MBID"))?;
        anyhow::ensure!(json.len() <= MAX_MB_PAGE, "page too large");
        let v: Value = serde_json::from_slice(json)?;
        anyhow::ensure!(v.is_object(), "a page must be a JSON object");
        write(&f, json)
    }

    // ---- TV ----

    pub fn tv_dir(&self) -> PathBuf {
        self.root.join("tv")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files() {
        let d = tempfile::tempdir().unwrap();
        let m = MetaStore::open(d.path()).unwrap();
        assert!(d.path().join("README.txt").exists());

        // Videos by IMDb ID and by path; bad keys refused.
        m.set_video_details("tt0112178", &serde_json::json!({"label": "Voyager"})).unwrap();
        assert!(d.path().join("video/imdb/tt0112178/details.json").exists());
        assert_eq!(m.video_details("tt0112178").unwrap().unwrap()["label"], "Voyager");
        assert!(m.set_video_details("path:../x", &serde_json::json!({})).is_err());
        assert!(m.set_video_details("nonsense", &serde_json::json!({})).is_err());
        m.set_video_details("path:Films/A.iso", &serde_json::json!({"label": "A"})).unwrap();
        m.set_video_poster("path:Films/A.iso", b"\x89PNG....").unwrap();
        assert!(d.path().join("video/files/Films/A.iso/poster.png").exists());
        m.move_video("path:Films/A.iso", "tt0078748");
        assert!(m.video_poster("tt0078748").is_some() && m.has_video_details("tt0078748"));
        assert!(!d.path().join("video/files").exists(), "empty folders go");
        m.clear_video("tt0078748");
        assert!(!m.has_video_details("tt0078748"));

        // Lyrics next to a mirrored track path.
        let l = |text: Option<&str>, synced, instrumental| Lyrics {
            text: text.map(str::to_string),
            synced,
            instrumental,
            source: "lrclib".into(),
            fetched: 0,
        };
        m.set_lyrics("A/B/01 Song.flac", &l(Some("[00:01.00]Hi"), true, false)).unwrap();
        assert!(d.path().join("music/A/B/01 Song.lrc").exists());
        let got = m.lyrics("A/B/01 Song.flac").unwrap();
        assert_eq!((got.text.as_deref(), got.synced, got.source.as_str()), (Some("[00:01.00]Hi"), true, "lrclib"));
        m.set_lyrics("A/B/01 Song.flac", &l(Some("Hi"), false, false)).unwrap();
        assert!(!d.path().join("music/A/B/01 Song.lrc").exists());
        assert_eq!(m.lyrics("A/B/01 Song.flac").unwrap().text.as_deref(), Some("Hi"));
        m.set_lyrics("A/B/02.flac", &l(None, false, true)).unwrap();
        let none = m.lyrics("A/B/02.flac").unwrap();
        assert!(none.text.is_none() && none.instrumental);
        assert!(m.delete_lyrics("A/B/02.flac"));
        assert_eq!(m.clear_lyrics(), 1);
        assert!(m.lyrics("A/B/01 Song.flac").is_none());

        // MusicBrainz pages by kind and MBID.
        let id = "5b11f4ce-a62d-471e-81fc-a69a8278c7da";
        m.set_musicbrainz("artist", id, br#"{"name":"Nirvana"}"#).unwrap();
        assert!(m.musicbrainz("artist", id).is_some());
        assert!(m.set_musicbrainz("artist", "../../etc", b"{}").is_err());
        assert!(m.set_musicbrainz("label", id, b"{}").is_err());
    }
}
