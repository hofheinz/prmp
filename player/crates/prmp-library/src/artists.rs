//! Pictures of artists from the library's own folders (Kodi/Jellyfin
//! conventions), worked out from where the albums are:
//!
//! - `artist.jpg|jpeg|png` or `folder.jpg|jpeg|png` in the artist's folder:
//!   the folder above an artist's album folders (above `CD1`, `Disc 2`, …
//!   of a multi-disc album), if most albums under it are the artist's (so
//!   never the library root, a genre folder or "Compilations");
//! - else `artist.jpg|jpeg|png` in one of the artist's album folders
//!   (`folder.jpg` there is the album cover);
//! - `fanart.jpg|jpeg|png` in the artist's folder: a wide backdrop.
//!
//! Without a picture, the covers of the artist's newest albums stand in.
//! The scan records which folders hold such files (`dir_images`); the rest
//! is worked out once after each scan and kept in memory.

use crate::{Artist, Library, Result};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::UNIX_EPOCH;

/// File names (lower case) in order of preference.
pub(crate) const ARTIST_NAMES: &[&str] = &["artist.jpg", "artist.jpeg", "artist.png"];
pub(crate) const FOLDER_NAMES: &[&str] = &["folder.jpg", "folder.jpeg", "folder.png"];
pub(crate) const FANART_NAMES: &[&str] = &["fanart.jpg", "fanart.jpeg", "fanart.png"];
/// Covers shown in place of a picture.
const MAX_COVERS: usize = 4;

/// Pictures in one folder (file names as they are on disk).
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct DirImages {
    pub artist: Option<String>,
    /// Only recorded for folders without audio files.
    pub folder: Option<String>,
    pub fanart: Option<String>,
}

impl DirImages {
    pub fn is_empty(&self) -> bool {
        self.artist.is_none() && self.folder.is_none() && self.fanart.is_none()
    }
}

/// What the library has for one artist.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct ArtistArt {
    /// The picture, relative to the library root.
    pub image: Option<String>,
    /// The backdrop, relative to the library root.
    pub fanart: Option<String>,
    /// Modification time of the picture (seconds), for caches.
    pub version: i64,
    /// Albums with a cover, newest first.
    pub covers: Vec<String>,
}

/// Pictures by album artist name.
#[derive(Debug, Default)]
pub struct ArtMap(HashMap<String, ArtistArt>);

impl ArtMap {
    /// Pictures of one album artist, by exact name.
    pub fn get(&self, artist: &str) -> Option<&ArtistArt> {
        self.0.get(artist)
    }

    pub(crate) fn fill(&self, a: &mut Artist) {
        if let Some(art) = self.0.get(&a.name) {
            a.has_image = art.image.is_some();
            a.has_fanart = art.fanart.is_some();
            a.image_version = if art.image.is_some() { art.version } else { 0 };
            a.covers = art.covers.clone();
        }
    }
}

/// An album as needed here.
pub(crate) struct AlbumRow {
    pub id: String,
    pub artist: String,
    pub dir: String,
    pub has_cover: bool,
}

/// "CD1", "cd 2", "Disc 3", "disk_1", "Disc 2 - Live": one disc of an album.
pub(crate) fn is_disc_folder(name: &str) -> bool {
    let lower = name.to_lowercase();
    ["cd", "disc", "disk"].iter().any(|p| {
        lower
            .strip_prefix(p)
            .map(|rest| rest.trim_start_matches([' ', '_', '-', '.']))
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
    })
}

/// The folder a relative folder is in ("" for the root).
fn parent(dir: &str) -> &str {
    dir.rsplit_once('/').map(|(p, _)| p).unwrap_or("")
}

fn base(dir: &str) -> &str {
    dir.rsplit_once('/').map(|(_, b)| b).unwrap_or(dir)
}

/// The album's own folder: above a disc folder.
fn album_root(dir: &str) -> &str {
    if is_disc_folder(base(dir)) && !parent(dir).is_empty() { parent(dir) } else { dir }
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") }
}

/// Work out each artist's pictures. `albums` newest first.
pub(crate) fn work_out(albums: &[AlbumRow], images: &HashMap<String, DirImages>) -> HashMap<String, ArtistArt> {
    // Whose albums are under each folder (not counting the root).
    let mut owners: HashMap<&str, HashMap<&str, usize>> = HashMap::new();
    for a in albums {
        let mut d = parent(album_root(&a.dir));
        while !d.is_empty() {
            *owners.entry(d).or_default().entry(a.artist.as_str()).or_default() += 1;
            d = parent(d);
        }
    }
    let owned_by = |dir: &str, artist: &str| {
        owners.get(dir).is_some_and(|m| {
            let total: usize = m.values().sum();
            m.get(artist).is_some_and(|n| n * 2 > total)
        })
    };
    let mut out: HashMap<String, ArtistArt> = HashMap::new();
    let mut by_artist: HashMap<&str, Vec<&AlbumRow>> = HashMap::new();
    for a in albums {
        by_artist.entry(a.artist.as_str()).or_default().push(a);
    }
    for (artist, list) in by_artist {
        let mut art = ArtistArt {
            covers: list.iter().filter(|a| a.has_cover).take(MAX_COVERS).map(|a| a.id.clone()).collect(),
            ..Default::default()
        };
        // The artist's folder first, then the album folders.
        for a in &list {
            let artist_dir = parent(album_root(&a.dir));
            if artist_dir.is_empty() || !owned_by(artist_dir, artist) {
                continue;
            }
            if let Some(i) = images.get(artist_dir) {
                if art.image.is_none() {
                    art.image = i.artist.as_ref().or(i.folder.as_ref()).map(|n| join(artist_dir, n));
                }
                if art.fanart.is_none() {
                    art.fanart = i.fanart.as_ref().map(|n| join(artist_dir, n));
                }
            }
        }
        if art.image.is_none() {
            art.image = list.iter().find_map(|a| {
                [a.dir.as_str(), album_root(&a.dir)]
                    .into_iter()
                    .find_map(|d| images.get(d).and_then(|i| i.artist.as_ref()).map(|n| join(d, n)))
            });
        }
        out.insert(artist.to_string(), art);
    }
    out
}

impl Library {
    /// Pictures of all artists (worked out once after each scan).
    pub fn artist_art(&self) -> Result<Arc<ArtMap>> {
        if let Some(m) = self.art.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            return Ok(m);
        }
        let (albums, images) = {
            let conn = self.conn();
            let mut q = conn.prepare(
                "SELECT a.id, a.albumartist, a.dir, (d.cover IS NOT NULL OR t.has_picture) FROM albums a
                 JOIN tracks t ON t.id = a.first_track LEFT JOIN dirs d ON d.dir = a.dir
                 ORDER BY coalesce(a.original_date, a.date) DESC, a.title COLLATE NOCASE",
            )?;
            let albums = q
                .query_map([], |r| {
                    Ok(AlbumRow {
                        id: r.get(0)?,
                        artist: r.get(1)?,
                        dir: r.get(2)?,
                        has_cover: r.get::<_, i64>(3)? != 0,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let mut q = conn.prepare("SELECT dir, artist, folder, fanart FROM dir_images")?;
            let images = q
                .query_map([], |r| {
                    Ok((r.get::<_, String>(0)?, DirImages { artist: r.get(1)?, folder: r.get(2)?, fanart: r.get(3)? }))
                })?
                .collect::<rusqlite::Result<HashMap<_, _>>>()?;
            (albums, images)
        };
        let mut map = work_out(&albums, &images);
        for art in map.values_mut() {
            if let Some(p) = &art.image {
                art.version = std::fs::metadata(self.root().join(p))
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(1);
            }
        }
        let m = Arc::new(ArtMap(map));
        *self.art.lock().unwrap_or_else(|e| e.into_inner()) = Some(m.clone());
        Ok(m)
    }

    /// The artist's picture (or backdrop) in the library, if there is one.
    pub fn artist_image(&self, artist: &str, fanart: bool) -> Result<Option<PathBuf>> {
        let m = self.artist_art()?;
        let rel = m.get(artist).and_then(|a| if fanart { a.fanart.as_ref() } else { a.image.as_ref() });
        Ok(rel.map(|r| self.root().join(r)))
    }

    /// Forget the worked-out pictures (after a scan).
    pub(crate) fn forget_art(&self) {
        *self.art.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn album(id: &str, artist: &str, dir: &str, has_cover: bool) -> AlbumRow {
        AlbumRow { id: id.into(), artist: artist.into(), dir: dir.into(), has_cover }
    }

    fn img(artist: Option<&str>, folder: Option<&str>, fanart: Option<&str>) -> DirImages {
        DirImages { artist: artist.map(Into::into), folder: folder.map(Into::into), fanart: fanart.map(Into::into) }
    }

    #[test]
    fn disc_folders() {
        for d in ["CD1", "cd 2", "Disc 3", "disk_1", "Disc 2 - Live", "DISC.4"] {
            assert!(is_disc_folder(d), "{d}");
        }
        for d in ["CDs", "Discovery", "Disco Hits 1980", "Album", "1999"] {
            assert!(!is_disc_folder(d), "{d}");
        }
        assert_eq!(album_root("A/Album/CD1"), "A/Album");
        assert_eq!(album_root("CD1"), "CD1");
        assert_eq!(album_root("A/Album"), "A/Album");
    }

    #[test]
    fn pictures_from_folders() {
        let albums = vec![
            // Artist/Album, with a multi-disc album.
            album("a1", "Alpha", "Rock/Alpha/Newest", true),
            album("a2", "Alpha", "Rock/Alpha/Double/CD1", false),
            album("a3", "Alpha", "Rock/Alpha/Oldest", true),
            // Albums directly in the root: only artist.jpg in the album folder counts.
            album("b1", "Beta", "Beta - First", true),
            // A shared folder: compilations of several artists.
            album("c1", "Gamma", "Compilations/Hits 1", false),
            album("c2", "Delta", "Compilations/Hits 2", false),
            album("c3", "Epsilon", "Compilations/Hits 3", false),
            // An artist without pictures or covers.
            album("z1", "Zeta", "Zeta/Album", false),
        ];
        let images = HashMap::from([
            ("Rock/Alpha".to_string(), img(None, Some("Folder.JPG"), Some("fanart.jpg"))),
            // The double album's own folder.jpg is its cover, not Alpha's picture.
            ("Rock/Alpha/Double".to_string(), img(None, Some("folder.jpg"), None)),
            ("Rock".to_string(), img(Some("artist.jpg"), None, None)),
            ("Beta - First".to_string(), img(Some("artist.png"), None, None)),
            ("Compilations".to_string(), img(None, Some("folder.jpg"), None)),
        ]);
        let m = work_out(&albums, &images);
        let alpha = &m["Alpha"];
        assert_eq!(alpha.image.as_deref(), Some("Rock/Alpha/Folder.JPG"));
        assert_eq!(alpha.fanart.as_deref(), Some("Rock/Alpha/fanart.jpg"));
        assert_eq!(alpha.covers, ["a1", "a3"]);
        assert_eq!(m["Beta"].image.as_deref(), Some("Beta - First/artist.png"));
        assert_eq!(m["Gamma"].image, None, "a folder of several artists is nobody's");
        assert_eq!(m["Zeta"], ArtistArt::default());

        // artist.jpg is preferred to folder.jpg; it also counts in a disc's folder.
        let images = HashMap::from([
            ("Rock/Alpha".to_string(), img(Some("artist.jpg"), Some("folder.jpg"), None)),
            ("Zeta/Album".to_string(), img(Some("artist.jpg"), None, None)),
        ]);
        let m = work_out(&albums, &images);
        assert_eq!(m["Alpha"].image.as_deref(), Some("Rock/Alpha/artist.jpg"));
        assert_eq!(m["Zeta"].image.as_deref(), Some("Zeta/Album/artist.jpg"));
    }
}
