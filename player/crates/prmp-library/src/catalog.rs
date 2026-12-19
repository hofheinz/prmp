//! A compact listing of the whole library, for clients that rank tracks
//! themselves (the app's smart shuffle). Strings are interned into tables,
//! so 15 000 tracks come to well under a megabyte of JSON.

use crate::{Library, Result};
use serde::Serialize;
use std::collections::HashMap;

/// One album in a [`Catalog`].
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CatalogAlbum {
    /// The album's [`Album::id`](crate::Album::id).
    pub id: String,
    /// Album title (empty if untagged).
    pub title: String,
    /// Index into [`Catalog::artists`] (the album artist).
    pub artist: u32,
}

/// `[id, key, title, artist, album, genre, year, duration_s]`: `key` is the stable
/// track key (recording MBID or `path:…`, as for favourites); `artist`,
/// `album` and `genre` index the tables (`genre` −1 if none); `year` is 0
/// if unknown.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CatalogTrack(pub i64, pub String, pub String, pub u32, pub u32, pub i32, pub i32, pub i32);

/// Every track of the library in one compact structure; see [`Library::catalog`].
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Catalog {
    /// Changes whenever the library does; clients cache by it.
    pub version: String,
    /// Artist names (album artists and track artists), indexed by position.
    pub artists: Vec<String>,
    /// Genre names, indexed by position.
    pub genres: Vec<String>,
    /// Albums, by album artist and title, indexed by position.
    pub albums: Vec<CatalogAlbum>,
    /// Every track that belongs to an album, by ID.
    pub tracks: Vec<CatalogTrack>,
}

#[derive(Default)]
struct Interner {
    list: Vec<String>,
    index: HashMap<String, u32>,
}

impl Interner {
    fn get(&mut self, s: &str) -> u32 {
        if let Some(&i) = self.index.get(s) {
            return i;
        }
        let i = self.list.len() as u32;
        self.list.push(s.to_owned());
        self.index.insert(s.to_owned(), i);
        i
    }
}

/// The year from a date tag such as `1999`, `1999-04` or `1999-04-01`.
fn year(date: Option<&str>) -> i32 {
    date.and_then(|d| d.get(..4)).and_then(|y| y.parse().ok()).filter(|y| (1000..3000).contains(y)).unwrap_or(0)
}

impl Library {
    /// A version string that changes when tracks are added, removed or retagged.
    pub fn catalog_version(&self) -> Result<String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let (n, max, mtime, size): (i64, i64, i64, i64) = conn.query_row(
            "SELECT count(*), coalesce(max(id), 0), coalesce(sum(mtime), 0), coalesce(sum(size), 0) FROM tracks",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        Ok(format!("{n}-{max}-{mtime:x}-{size:x}"))
    }

    /// Every track of the library as a [`Catalog`]. Reads the whole index (and
    /// holds the connection meanwhile), so callers should cache it by
    /// [`Catalog::version`] (see [`catalog_version`](Self::catalog_version)).
    pub fn catalog(&self) -> Result<Catalog> {
        let version = self.catalog_version()?;
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut artists = Interner::default();
        let mut genres = Interner::default();
        let mut albums = Vec::new();
        let mut album_index: HashMap<String, u32> = HashMap::new();
        let mut st = conn.prepare("SELECT id, title, albumartist FROM albums ORDER BY albumartist, title")?;
        let rows =
            st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
        for row in rows {
            let (id, title, artist) = row?;
            album_index.insert(id.clone(), albums.len() as u32);
            albums.push(CatalogAlbum { id, title, artist: artists.get(&artist) });
        }
        let mut st = conn.prepare(
            "SELECT id, coalesce(recording_mbid, 'path:' || path), coalesce(title, ''), coalesce(artist, albumartist, ''), album_key, \
             genre, coalesce(original_date, date), coalesce(duration_ms, 0) FROM tracks ORDER BY id",
        )?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, Option<String>>(6)?,
                r.get::<_, i64>(7)?,
            ))
        })?;
        let mut tracks = Vec::new();
        for row in rows {
            let (id, key, title, artist, album, genre, date, dur) = row?;
            let Some(&album) = album_index.get(&album) else { continue };
            let genre = genre.filter(|g| !g.trim().is_empty()).map(|g| genres.get(g.trim()) as i32).unwrap_or(-1);
            tracks.push(CatalogTrack(
                id,
                key,
                title,
                artists.get(&artist),
                album,
                genre,
                year(date.as_deref()),
                (dur / 1000) as i32,
            ));
        }
        Ok(Catalog { version, artists: artists.list, genres: genres.list, albums, tracks })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn years() {
        assert_eq!(super::year(Some("1999-04-01")), 1999);
        assert_eq!(super::year(Some("2001")), 2001);
        assert_eq!(super::year(Some("abc")), 0);
        assert_eq!(super::year(Some("19")), 0);
        assert_eq!(super::year(None), 0);
    }
}
