//! End-to-end: encode real Opus files with `opusenc`, scan, query.
//! Skipped (with a message) when opusenc is not installed.

use prmp_library::{AlbumSort, Covers, Library};
use std::path::Path;
use std::process::Command;

fn have_opusenc() -> bool {
    Command::new("opusenc").arg("--version").output().is_ok()
}

/// Write `secs` seconds of a 440 Hz stereo sine as WAV.
fn wav(path: &Path, secs: f32) {
    let rate = 48_000u32;
    let n = (secs * rate as f32) as u32;
    let mut d = Vec::new();
    d.extend(b"RIFF");
    d.extend((36 + n * 4).to_le_bytes());
    d.extend(b"WAVEfmt ");
    d.extend(16u32.to_le_bytes());
    d.extend(1u16.to_le_bytes());
    d.extend(2u16.to_le_bytes());
    d.extend(rate.to_le_bytes());
    d.extend((rate * 4).to_le_bytes());
    d.extend(4u16.to_le_bytes());
    d.extend(16u16.to_le_bytes());
    d.extend(b"data");
    d.extend((n * 4).to_le_bytes());
    for i in 0..n {
        let s = ((i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 8000.0) as i16;
        d.extend(s.to_le_bytes());
        d.extend(s.to_le_bytes());
    }
    std::fs::write(path, d).unwrap();
}

fn opus(dir: &Path, name: &str, secs: f32, tags: &[(&str, &str)]) {
    std::fs::create_dir_all(dir).unwrap();
    let w = dir.join("tmp.wav");
    wav(&w, secs);
    let mut cmd = Command::new("opusenc");
    cmd.arg("--quiet");
    for (k, v) in tags {
        cmd.arg("--comment").arg(format!("{k}={v}"));
    }
    let st = cmd.arg(&w).arg(dir.join(name)).status().unwrap();
    assert!(st.success());
    std::fs::remove_file(w).unwrap();
}

#[test]
fn scan_and_query() {
    if !have_opusenc() {
        eprintln!("opusenc not installed; skipping");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("music");
    let rel = "11111111-2222-3333-4444-555555555555";
    let a1 = root.join("Some_Artist-Some_Album");
    for (i, title) in ["Première", "Second Song"].iter().enumerate() {
        let n = (i + 1).to_string();
        opus(
            &a1,
            &format!("{:02}.opus", i + 1),
            1.5,
            &[
                ("TITLE", title),
                ("ARTIST", "Some Artist"),
                ("ALBUMARTIST", "Some Artist"),
                ("ALBUMARTISTSORT", "Artist, Some"),
                ("ALBUM", "Some Album"),
                ("TRACKNUMBER", &n),
                ("TRACKTOTAL", "2"),
                ("DATE", "2001-02-03"),
                ("MUSICBRAINZ_ALBUMID", rel),
                ("MUSICBRAINZ_RELEASEGROUPID", "AAAAAAAA-0000-0000-0000-000000000000"),
                ("MUSICBRAINZ_TRACKID", &format!("rec-{n}")),
                ("MUSICBRAINZ_RELEASETRACKID", &format!("reltrack-{n}")),
                ("R128_TRACK_GAIN", "-1280"),
                ("R128_ALBUM_GAIN", "-1024"),
            ],
        );
    }
    let img = image::RgbImage::from_pixel(64, 64, image::Rgb([1, 2, 3]));
    img.save(a1.join("cover.jpg")).unwrap();
    let a2 = root.join("untagged_dir");
    opus(&a2, "x.opus", 0.5, &[("TITLE", "Lonely"), ("ARTIST", "Zed"), ("LYRICS", "La la\r\nlo")]);
    std::fs::write(a2.join("broken.opus"), b"not ogg").unwrap();

    let lib = Library::open(&root, tmp.path().join("lib.db")).unwrap();
    let st = lib.scan(&|_| {}).unwrap();
    assert_eq!((st.added, st.updated, st.removed, st.errors), (3, 0, 0, 1));

    let (tracks, albums, artists) = lib.counts().unwrap();
    assert_eq!((tracks, albums, artists), (3, 2, 2));

    let page = lib.albums(None, None, AlbumSort::Artist, 0, 10).unwrap();
    assert_eq!(page.total, 2);
    assert_eq!(page.items[0].id, rel, "sorted by ALBUMARTISTSORT ('Artist, Some' < 'Zed')");
    let al = &page.items[0];
    assert_eq!(al.track_count, 2);
    assert_eq!(al.release_group_mbid.as_deref(), Some("aaaaaaaa-0000-0000-0000-000000000000"));
    assert!((2900..=3100).contains(&al.duration_ms), "duration {}", al.duration_ms);
    assert!(page.items[1].id.starts_with('h'));

    let tr = lib.album_tracks(rel).unwrap();
    assert_eq!(tr.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), vec!["Première", "Second Song"]);
    assert_eq!(tr[0].recording_mbid.as_deref(), Some("rec-1"));
    let g = lib.gains(tr[1].id).unwrap();
    assert_eq!((g.track_gain_db, g.album_gain_db), (Some(-5.0), Some(-4.0)));

    let (_, found) = lib.search("premiere", 10).unwrap();
    assert_eq!(found.len(), 1, "diacritics-insensitive search");
    let (albums_found, found) = lib.search("some sec", 10).unwrap();
    assert_eq!(found[0].title, "Second Song");
    assert_eq!(albums_found.len(), 1);

    assert_eq!(lib.resolve(Some("reltrack-2"), None, None, None).unwrap(), Some(tr[1].id));
    assert_eq!(lib.resolve(Some("gone"), Some("rec-1"), None, None).unwrap(), Some(tr[0].id));
    assert!(lib.track_tags(tr[0].id).unwrap().iter().any(|(k, v)| k == "DATE" && v == "2001-02-03"));

    // Lyrics: an .lrc next to the file, a tag, or nothing.
    std::fs::write(a1.join("02.lrc"), "\u{feff}[ar:Some Artist]\n[00:00.50]Second\n[00:01.00]Song\n").unwrap();
    let l = lib.lyrics(tr[1].id).unwrap().unwrap();
    assert_eq!((l.source, l.synced), ("file", true));
    assert!(l.text.starts_with("[ar:"));
    assert_eq!(lib.lyrics(tr[0].id).unwrap(), None);
    let (_, lonely) = lib.search("lonely", 5).unwrap();
    let l = lib.lyrics(lonely[0].id).unwrap().unwrap();
    assert_eq!((l.source, l.synced, l.text.as_str()), ("tag", false, "La la\nlo"));

    let m = lib.by_mbid("aaaaaaaa-0000-0000-0000-000000000000").unwrap();
    assert_eq!(m.albums.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), vec![rel], "by release group");
    assert_eq!(lib.by_mbid(rel).unwrap().albums.len(), 1, "by release");
    assert_eq!(lib.by_mbid("rec-2").unwrap().tracks.iter().map(|t| t.id).collect::<Vec<_>>(), vec![tr[1].id]);
    assert_eq!(lib.by_mbid("nothing").unwrap(), prmp_library::MbidMatches::default());

    // Catalogue: interned strings, stable keys, years.
    let cat = lib.catalog().unwrap();
    assert_eq!(cat.tracks.len(), 3);
    assert_eq!(cat.version, lib.catalog_version().unwrap());
    let first = cat.tracks.iter().find(|t| t.0 == tr[0].id).unwrap();
    assert_eq!(first.1, "rec-1");
    assert_eq!(first.2, "Première");
    assert_eq!(cat.artists[first.3 as usize], "Some Artist");
    assert_eq!(cat.albums[first.4 as usize].id, rel);
    assert_eq!((first.5, first.6, first.7), (-1, 2001, 1));
    let lonely = cat.tracks.iter().find(|t| t.1 == "path:untagged_dir/x.opus").unwrap();
    assert_eq!((cat.artists[lonely.3 as usize].as_str(), lonely.6), ("Zed", 0));

    let covers = Covers::new(tmp.path().join("covers")).unwrap();
    let c = covers.get(&lib, rel, Some(128)).unwrap();
    assert_eq!(c.mime, "image/jpeg");
    assert!(covers.get(&lib, rel, Some(100)).is_err());
    assert!(covers.get(&lib, &page.items[1].id, Some(128)).is_err());

    // Rescan: nothing changes; then remove a file.
    let st = lib.scan(&|_| {}).unwrap();
    assert_eq!((st.added, st.updated, st.removed), (0, 0, 0));
    std::fs::remove_file(a2.join("x.opus")).unwrap();
    let st = lib.scan(&|_| {}).unwrap();
    assert_eq!(st.removed, 1);
    assert_eq!(lib.counts().unwrap(), (2, 1, 1));
    assert_ne!(lib.catalog_version().unwrap(), cat.version);
}
