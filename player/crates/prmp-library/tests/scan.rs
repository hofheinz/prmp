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
                ("ORIGINALDATE", "1978-05"),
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

    assert_eq!(lib.search("premiere", 10).unwrap().tracks.len(), 1, "diacritics-insensitive search");
    let found = lib.search("some sec", 10).unwrap();
    assert_eq!((found.tracks[0].title.as_str(), found.albums.len()), ("Second Song", 1));
    assert_eq!(found.artists, vec![], "no artist has both words");
    let found = lib.search("some", 10).unwrap();
    assert_eq!(
        found.artists.iter().map(|a| (a.name.as_str(), a.album_count)).collect::<Vec<_>>(),
        vec![("Some Artist", 1)]
    );

    assert_eq!(lib.resolve(Some("reltrack-2"), None, None, None).unwrap(), Some(tr[1].id));
    assert_eq!(lib.resolve(Some("gone"), Some("rec-1"), None, None).unwrap(), Some(tr[0].id));
    assert!(lib.track_tags(tr[0].id).unwrap().iter().any(|(k, v)| k == "DATE" && v == "2001-02-03"));
    // A reissue: when it was made, and when it first came out.
    assert_eq!((tr[0].date.as_deref(), tr[0].original_date.as_deref()), (Some("2001-02-03"), Some("1978-05")));

    // Lyrics: an .lrc next to the file, a tag, or nothing.
    std::fs::write(a1.join("02.lrc"), "\u{feff}[ar:Some Artist]\n[00:00.50]Second\n[00:01.00]Song\n").unwrap();
    let l = lib.lyrics(tr[1].id).unwrap().unwrap();
    assert_eq!((l.source, l.synced), ("file", true));
    assert!(l.text.starts_with("[ar:"));
    assert_eq!(lib.lyrics(tr[0].id).unwrap(), None);
    let lonely = lib.search("lonely", 5).unwrap().tracks;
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
    assert_eq!((first.5, first.6, first.7), (-1, 1978, 1));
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

fn have_ffmpeg() -> bool {
    Command::new("ffmpeg").arg("-version").output().is_ok_and(|o| o.status.success())
}

fn ffmpeg(args: &[&str]) {
    let o = Command::new("ffmpeg").args(["-hide_banner", "-loglevel", "error", "-y"]).args(args).output().unwrap();
    assert!(o.status.success(), "ffmpeg {args:?}: {}", String::from_utf8_lossy(&o.stderr));
}

/// `secs` of a tone at 44.1 kHz into `out` with extra arguments.
fn tone(out: &Path, secs: u32, extra: &[&str]) {
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    let src = format!("sine=frequency=440:sample_rate=44100:duration={secs}");
    let mut args = vec!["-f", "lavfi", "-i", &src, "-ac", "2"];
    args.extend_from_slice(extra);
    let o = out.to_str().unwrap();
    args.push(o);
    ffmpeg(&args);
}

#[test]
fn other_formats_cue_sheets_and_chapters() {
    if !have_ffmpeg() {
        eprintln!("ffmpeg not installed; skipping");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("music");
    // A disc image with a CUE sheet that still names the .wav it was made from.
    let disc = root.join("Band - Live");
    tone(&disc.join("Band - Live.flac"), 6, &["-c:a", "flac", "-metadata", "REPLAYGAIN_ALBUM_GAIN=-3.00 dB"]);
    let cue = "REM DATE 1977\nREM GENRE Rock\nREM MUSICBRAINZ_ALBUMID 0a1b2c3d-0000-4000-8000-000000000001\n\
               PERFORMER \"Band\"\nTITLE \"Live\"\nFILE \"Band - Live.wav\" WAVE\n\
               \x20 TRACK 01 AUDIO\n    TITLE \"Intro\"\n    INDEX 01 00:00:00\n\
               \x20 TRACK 02 AUDIO\n    TITLE \"Song\"\n    PERFORMER \"Band feat. Guest\"\n    INDEX 01 00:02:37\n\
               \x20 TRACK 03 AUDIO\n    TITLE \"Encore\"\n    INDEX 01 00:04:00\n";
    std::fs::write(disc.join("Band - Live.cue"), cue).unwrap();
    // MP3 with Picard-style ID3 tags (TXXX).
    let mp3dir = root.join("Mp3");
    tone(
        &mp3dir.join("01.mp3"),
        2,
        &[
            "-c:a",
            "libmp3lame",
            "-id3v2_version",
            "4",
            "-metadata",
            "title=Mp3 Song",
            "-metadata",
            "artist=Someone",
            "-metadata",
            "album=Mp3 Album",
            "-metadata",
            "track=1/1",
            "-metadata",
            "MusicBrainz Album Id=0a1b2c3d-0000-4000-8000-000000000002",
        ],
    );
    // An audiobook with chapters (FFmpeg writes them as a chapter track).
    let book = root.join("Books");
    std::fs::create_dir_all(&book).unwrap();
    let meta = book.join("meta.txt");
    std::fs::write(
        &meta,
        ";FFMETADATA1\ntitle=The Book\nartist=The Author\n\
         [CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=2000\ntitle=Prologue\n\
         [CHAPTER]\nTIMEBASE=1/1000\nSTART=2000\nEND=5000\ntitle=Chapter One\n",
    )
    .unwrap();
    let src = "sine=frequency=440:sample_rate=44100:duration=5";
    let m4b = book.join("The Book.m4b");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        src,
        "-i",
        meta.to_str().unwrap(),
        "-map_metadata",
        "1",
        "-map_chapters",
        "1",
        "-ac",
        "2",
        "-c:a",
        "aac",
        m4b.to_str().unwrap(),
    ]);
    std::fs::remove_file(&meta).unwrap();

    let lib = Library::open(&root, tmp.path().join("lib.db")).unwrap();
    let st = lib.scan(&|_| {}).unwrap();
    assert_eq!(st.errors, 0, "{st:?}");
    assert_eq!(st.added, 3 + 1 + 2, "{st:?}");

    let live = lib
        .albums(None, None, AlbumSort::Title, 0, 100)
        .unwrap()
        .items
        .into_iter()
        .find(|a| a.title == "Live")
        .unwrap();
    assert_eq!(live.id, "0a1b2c3d-0000-4000-8000-000000000001");
    assert_eq!((live.albumartist.as_str(), live.track_count, live.date.as_deref()), ("Band", 3, Some("1977")));
    let tracks = lib.album_tracks(&live.id).unwrap();
    let titles: Vec<_> = tracks.iter().map(|t| (t.title.as_str(), t.artist.as_str(), t.track_no)).collect();
    assert_eq!(
        titles,
        [("Intro", "Band", Some(1)), ("Song", "Band feat. Guest", Some(2)), ("Encore", "Band", Some(3))]
    );
    assert_eq!(tracks[0].format.as_deref(), Some("flac"));
    assert_eq!(tracks[1].duration_ms, Some(1506), "from 2 s + 37/75 to 4 s");
    let src = lib.track_source(tracks[1].id).unwrap();
    assert_eq!((src.seg_start, src.seg_end), (2 * 44_100 + 37 * 588, Some(4 * 44_100)));
    assert!(src.file.ends_with("Band - Live.flac"));
    assert_eq!(lib.track_source(tracks[2].id).unwrap().seg_end, None);
    assert!(lib.gains(tracks[0].id).unwrap().album_gain_db.is_some(), "album gain from the image's tags");

    let mp3 = lib.search("Mp3 Song", 10).unwrap().tracks;
    assert_eq!(mp3.len(), 1);
    assert_eq!(mp3[0].format.as_deref(), Some("mp3"));
    assert_eq!(mp3[0].release_mbid.as_deref(), Some("0a1b2c3d-0000-4000-8000-000000000002"));

    let book = lib
        .albums(None, None, AlbumSort::Title, 0, 100)
        .unwrap()
        .items
        .into_iter()
        .find(|a| a.title == "The Book")
        .unwrap();
    assert_eq!((book.albumartist.as_str(), book.genre.as_deref()), ("The Author", Some("Audiobook")));
    let chapters = lib.album_tracks(&book.id).unwrap();
    assert_eq!(chapters.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["Prologue", "Chapter One"]);
    assert_eq!(chapters[0].duration_ms, Some(2000));

    // Unchanged: nothing is read again. A changed sheet re-indexes the disc.
    let st = lib.scan(&|_| {}).unwrap();
    assert_eq!((st.added, st.updated, st.removed), (0, 0, 0));
    std::fs::write(
        disc.join("Band - Live.cue"),
        cue.replace("    TITLE \"Encore\"\n    INDEX 01 00:04:00\n", "").replace("  TRACK 03 AUDIO\n", ""),
    )
    .unwrap();
    let mtime = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    std::fs::File::options().write(true).open(disc.join("Band - Live.cue")).unwrap().set_modified(mtime).unwrap();
    let st = lib.scan(&|_| {}).unwrap();
    assert_eq!((st.updated, st.removed), (2, 1), "{st:?}");
    // Without the sheet the image is one track.
    std::fs::remove_file(disc.join("Band - Live.cue")).unwrap();
    let st = lib.scan(&|_| {}).unwrap();
    assert_eq!((st.added, st.removed), (1, 2), "{st:?}");
}

/// Pictures of artists: artist.jpg / folder.jpg in the artist's folder,
/// artist.png in an album folder, covers standing in; found by the scan.
#[test]
fn artist_pictures() {
    if !have_opusenc() {
        eprintln!("opusenc not installed; skipping");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("music");
    let tags = |artist: &'static str, album: &'static str, date: &'static str| {
        [("TITLE", "t"), ("ARTIST", artist), ("ALBUMARTIST", artist), ("ALBUM", album), ("DATE", date)]
    };
    let pic = |p: &Path| image::RgbImage::from_pixel(32, 32, image::Rgb([9, 9, 9])).save(p).unwrap();
    // Alpha/Old, Alpha/New (with a cover), Alpha/Double/CD1 (folder.jpg = its cover).
    opus(&root.join("Alpha/Old"), "01.opus", 0.3, &tags("Alpha", "Old", "1990"));
    opus(&root.join("Alpha/New"), "01.opus", 0.3, &tags("Alpha", "New", "2020"));
    pic(&root.join("Alpha/New/cover.jpg"));
    opus(&root.join("Alpha/Double/CD1"), "01.opus", 0.3, &tags("Alpha", "Double", "2000"));
    pic(&root.join("Alpha/Double/folder.jpg"));
    // Beta - Album in the root, with artist.png next to the tracks.
    opus(&root.join("Beta - Album"), "01.opus", 0.3, &tags("Beta", "Album", "2001"));
    // Gamma and Delta share a folder of compilations, which has a folder.jpg.
    opus(&root.join("Compilations/One"), "01.opus", 0.3, &tags("Gamma", "One", "2001"));
    opus(&root.join("Compilations/Two"), "01.opus", 0.3, &tags("Delta", "Two", "2001"));
    pic(&root.join("Compilations/folder.jpg"));

    let lib = Library::open(&root, tmp.path().join("lib.db")).unwrap();
    lib.scan(&|_| {}).unwrap();
    let by_name = |lib: &Library| -> std::collections::HashMap<String, prmp_library::Artist> {
        lib.artists(0, 100).unwrap().items.into_iter().map(|a| (a.name.clone(), a)).collect()
    };
    let a = by_name(&lib);
    assert!(a.values().all(|a| !a.has_image && !a.has_fanart), "none yet");
    assert_eq!(a["Alpha"].covers.len(), 1, "New has a cover (album covers are looked for next to the tracks)");
    assert_eq!(a["Gamma"].covers.len(), 0);

    // Pictures appear with the next scan.
    pic(&root.join("Alpha/folder.jpg"));
    pic(&root.join("Alpha/fanart.jpg"));
    std::fs::copy(root.join("Alpha/folder.jpg"), root.join("Beta - Album/artist.png")).unwrap();
    lib.scan(&|_| {}).unwrap();
    let a = by_name(&lib);
    assert!(a["Alpha"].has_image && a["Alpha"].has_fanart && a["Alpha"].image_version > 0);
    assert!(a["Beta"].has_image && !a["Beta"].has_fanart);
    assert!(!a["Gamma"].has_image && !a["Delta"].has_image, "a shared folder is nobody's");
    assert_eq!(lib.artist_image("Alpha", false).unwrap(), Some(root.join("Alpha/folder.jpg")));
    assert_eq!(lib.artist_image("Alpha", true).unwrap(), Some(root.join("Alpha/fanart.jpg")));
    assert_eq!(lib.artist_image("Beta", false).unwrap(), Some(root.join("Beta - Album/artist.png")));
    assert_eq!(lib.artist_image("Gamma", false).unwrap(), None);
    let one = lib.artist("Alpha").unwrap();
    assert_eq!((one.album_count, one.has_image, one.covers.len()), (3, true, 1));
    assert!(lib.artist("Nobody").is_err());
    // artist.jpg wins over folder.jpg.
    pic(&root.join("Alpha/artist.jpg"));
    lib.scan(&|_| {}).unwrap();
    assert_eq!(lib.artist_image("Alpha", false).unwrap(), Some(root.join("Alpha/artist.jpg")));
    let covers = Covers::new(tmp.path().join("covers")).unwrap();
    let path = lib.artist_image("Alpha", false).unwrap().unwrap();
    assert_eq!(covers.file(&path, Some(128)).unwrap().mime, "image/jpeg");

    // An index of format 2 keeps its tracks and gets the new table.
    drop(lib);
    let db = tmp.path().join("lib.db");
    {
        let c = rusqlite::Connection::open(&db).unwrap();
        c.execute_batch("DROP TABLE dir_images; PRAGMA user_version = 2;").unwrap();
    }
    let lib = Library::open(&root, &db).unwrap();
    assert_eq!(lib.counts().unwrap().0, 6, "tracks kept");
    assert!(!by_name(&lib)["Alpha"].has_image, "until the next scan");
    let st = lib.scan(&|_| {}).unwrap();
    assert_eq!((st.added, st.updated), (0, 0));
    assert!(by_name(&lib)["Alpha"].has_image);
}
