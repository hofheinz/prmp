//! Tests against files made by FFmpeg (skipped when it is not installed),
//! including an AAX file built here and decrypted by FFmpeg for comparison.

use crate::mp4::writer;
use crate::{Decoder, Format, OpenOptions, open, probe};
use std::path::{Path, PathBuf};
use std::process::Command;

fn have_ffmpeg() -> bool {
    Command::new("ffmpeg").arg("-version").output().is_ok_and(|o| o.status.success())
}

fn ffmpeg(args: &[&str]) {
    let out = Command::new("ffmpeg").args(["-hide_banner", "-loglevel", "error", "-y"]).args(args).output().unwrap();
    assert!(out.status.success(), "ffmpeg {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

/// A 3 s stereo test tone at `rate`, encoded with `codec_args` to `name`.
fn make(dir: &Path, name: &str, rate: u32, codec_args: &[&str]) -> PathBuf {
    let out = dir.join(name);
    let src = format!("sine=frequency=440:sample_rate={rate}:duration=3");
    let mut args = vec!["-f", "lavfi", "-i", &src, "-ac", "2"];
    args.extend_from_slice(codec_args);
    let o = out.to_str().unwrap().to_string();
    args.push(&o);
    ffmpeg(&args);
    out
}

fn drain(d: &mut dyn Decoder) -> Vec<f32> {
    let mut out = Vec::new();
    while d.next_chunk(&mut out).unwrap() {}
    out
}

fn rms(s: &[f32]) -> f32 {
    (s.iter().map(|x| x * x).sum::<f32>() / s.len().max(1) as f32).sqrt()
}

const TAGS: &[&str] = &[
    "-metadata",
    "title=Tone",
    "-metadata",
    "artist=Tester",
    "-metadata",
    "album=Formats",
    "-metadata",
    "track=2/9",
    "-metadata",
    "date=2001",
];

#[test]
fn lossless_and_lossy_files() {
    if !have_ffmpeg() {
        eprintln!("ffmpeg not installed; skipped");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut flac_args = vec!["-c:a", "flac"];
    flac_args.extend_from_slice(TAGS);
    flac_args.extend_from_slice(&["-metadata", "MUSICBRAINZ_TRACKID=11111111-2222-4333-8444-555555555555"]);
    let cases: Vec<(PathBuf, Format, u32, bool)> = vec![
        (make(dir.path(), "a.flac", 44_100, &flac_args), Format::Flac, 44_100, true),
        (
            make(dir.path(), "b.ogg", 48_000, &[&["-c:a", "libvorbis"][..], TAGS].concat()),
            Format::Vorbis,
            48_000,
            false,
        ),
        (
            make(
                dir.path(),
                "c.mp3",
                44_100,
                &[&["-c:a", "libmp3lame", "-b:a", "192k", "-id3v2_version", "4"][..], TAGS].concat(),
            ),
            Format::Mp3,
            44_100,
            false,
        ),
        (
            make(dir.path(), "d.m4a", 44_100, &[&["-c:a", "aac", "-b:a", "128k"][..], TAGS].concat()),
            Format::Aac,
            44_100,
            false,
        ),
        (make(dir.path(), "e.opus", 48_000, &[&["-c:a", "libopus"][..], TAGS].concat()), Format::Opus, 48_000, false),
    ];
    for (path, format, rate, exact) in cases {
        let what = path.display().to_string();
        let info = probe(&path).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert_eq!((info.format, info.sample_rate, info.channels), (format, rate, 2), "{what}");
        let frames = info.frames.unwrap_or_else(|| panic!("{what}: no length"));
        let want = 3 * rate as u64;
        if exact {
            assert_eq!(frames, want, "{what}");
        } else {
            assert!(frames.abs_diff(want) < rate as u64 / 20, "{what}: {frames} frames");
        }
        assert_eq!(info.tags.get("TITLE"), Some("Tone"), "{what}");
        assert_eq!(info.tags.get("ARTIST"), Some("Tester"), "{what}");
        assert_eq!(info.tags.get("ALBUM"), Some("Formats"), "{what}");
        assert!(info.tags.get("TRACKNUMBER").is_some_and(|t| t.starts_with('2')), "{what}: {:?}", info.tags);
        if format == Format::Flac {
            assert_eq!(info.tags.get("MUSICBRAINZ_TRACKID"), Some("11111111-2222-4333-8444-555555555555"));
        }

        // The whole file decodes to its stated length, at a sensible level
        // (a 440 Hz sine at −20 dB … −3 dB, as FFmpeg's sine source is 1/8).
        let mut d = open(&path, &OpenOptions::default(), 0, None, 0).unwrap();
        assert_eq!(d.sample_rate(), rate);
        let pcm = drain(d.as_mut());
        let n = pcm.len() as u64 / 2;
        assert!(n.abs_diff(frames) <= 2048, "{what}: decoded {n} of {frames}");
        let level = rms(&pcm[pcm.len() / 4..pcm.len() * 3 / 4]);
        assert!((0.05..0.5).contains(&level), "{what}: rms {level}");

        // A segment [1 s, 2 s) started 250 ms in: exactly 0.75 s.
        let mut d = open(&path, &OpenOptions::default(), rate as u64, Some(2 * rate as u64), 250).unwrap();
        assert_eq!(d.frames(), Some(rate as u64));
        let seg = drain(d.as_mut());
        assert_eq!(seg.len() as u64 / 2, rate as u64 * 3 / 4, "{what}");
        if exact {
            // Sample-exact: the same samples as in the whole decode.
            let at = (rate as usize + rate as usize / 4) * 2;
            assert_eq!(&seg[..64], &pcm[at..at + 64], "{what}");
        }
    }
}

/// Encode a tone to raw AAC frames with FFmpeg.
fn aac_frames(dir: &Path, rate: u32) -> (Vec<Vec<u8>>, Vec<u8>, u32) {
    let adts = dir.join("tone.aac");
    let src = format!("sine=frequency=330:sample_rate={rate}:duration=4");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        &src,
        "-ac",
        "2",
        "-c:a",
        "aac",
        "-b:a",
        "64k",
        "-f",
        "adts",
        adts.to_str().unwrap(),
    ]);
    writer::from_adts(&std::fs::read(adts).unwrap())
}

/// Decode with FFmpeg to interleaved stereo f32.
fn ffmpeg_decode(path: &Path, extra: &[&str]) -> Vec<f32> {
    let out = path.with_extension("raw");
    let mut args: Vec<&str> = extra.to_vec();
    let p = path.to_str().unwrap();
    let o = out.to_str().unwrap();
    args.extend_from_slice(&["-i", p, "-f", "f32le", "-ac", "2", o]);
    ffmpeg(&args);
    std::fs::read(out).unwrap().chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect()
}

#[test]
fn aax_matches_ffmpeg() {
    if !have_ffmpeg() {
        eprintln!("ffmpeg not installed; skipped");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let (frames, asc, rate) = aac_frames(dir.path(), 22_050);
    let activation = [0x1c, 0xeb, 0x00, 0xda];
    let (adrm, key) = crate::aax::testing::adrm(activation, [0x42; 16], [0x17; 16]);
    let n = frames.len() as u64 * 1024;
    let chapters = [(0u64, "Opening Credits"), (n / 3, "Chapter 1"), (2 * n / 3, "Chapter 2")];
    let tags: &[(&[u8; 4], &str)] = &[(b"\xa9nam", "A Book"), (b"\xa9ART", "An Author"), (b"\xa9nrt", "A Narrator")];
    let spec = writer::Spec {
        frames: &frames,
        asc: &asc,
        rate,
        channels: 2,
        adrm: Some(&adrm),
        chapters: &chapters,
        tags,
        priming: 0,
    };
    let path = dir.path().join("book.aax");
    std::fs::write(&path, writer::write(&spec, Some(&key))).unwrap();

    let info = probe(&path).unwrap();
    assert_eq!((info.format, info.sample_rate), (Format::Aax, 22_050));
    assert_eq!(info.tags.get("TITLE"), Some("A Book"));
    assert_eq!(info.tags.get("NARRATOR"), Some("A Narrator"));
    assert_eq!(
        info.chapters.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(),
        ["Opening Credits", "Chapter 1", "Chapter 2"]
    );
    assert_eq!(info.chapters[1].start, n / 3);
    assert_eq!(info.chapters[2].end, n);

    // Without (or with wrong) activation bytes it does not open.
    assert!(matches!(open(&path, &OpenOptions::default(), 0, None, 0), Err(crate::Error::Key(_))));
    let wrong = OpenOptions { activation_bytes: Some([1, 2, 3, 4]) };
    assert!(matches!(open(&path, &wrong, 0, None, 0), Err(crate::Error::Key(_))));

    let opts = OpenOptions { activation_bytes: Some(activation) };
    let ours = drain(open(&path, &opts, 0, None, 0).unwrap().as_mut());
    // FFmpeg reads the same file with the same activation bytes.
    let theirs = ffmpeg_decode(&path, &["-activation_bytes", "1CEB00DA"]);
    let len = ours.len().min(theirs.len());
    assert!(len as u64 >= (n - 2048) * 2, "decoded {} of {}", len / 2, n);
    let diff: Vec<f32> = ours[..len].iter().zip(&theirs[..len]).map(|(a, b)| a - b).collect();
    let (level, err) = (rms(&theirs[..len]), rms(&diff));
    assert!(level > 0.05, "FFmpeg decoded silence: {level}");
    assert!(err < level / 100.0, "differs from FFmpeg: error {err} vs level {level}");

    // A chapter on its own, and continuing into the next.
    let c = &info.chapters[1];
    let mut d = open(&path, &opts, c.start, Some(c.end), 0).unwrap();
    let first = drain(d.as_mut());
    assert_eq!(first.len() as u64 / 2, c.end - c.start);
    let at = c.start as usize * 2;
    let e = rms(&first[..4096].iter().zip(&ours[at..at + 4096]).map(|(a, b)| a - b).collect::<Vec<_>>());
    assert!(e < 1e-3, "chapter start differs from the continuous decode: {e}");
    assert!(d.continue_to(Some(info.chapters[2].end)));
    assert_eq!(drain(d.as_mut()).len() as u64 / 2, info.chapters[2].end - info.chapters[2].start);
}

#[test]
fn m4a_with_edit_list() {
    if !have_ffmpeg() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let (frames, asc, rate) = aac_frames(dir.path(), 44_100);
    let spec = writer::Spec {
        frames: &frames,
        asc: &asc,
        rate,
        channels: 2,
        adrm: None,
        chapters: &[],
        tags: &[(b"\xa9nam", "Plain")],
        priming: 2048,
    };
    let path = dir.path().join("plain.m4a");
    std::fs::write(&path, writer::write(&spec, None)).unwrap();
    let info = probe(&path).unwrap();
    assert_eq!(info.format, Format::Aac);
    assert_eq!(info.frames, Some(frames.len() as u64 * 1024 - 2048));
    let ours = drain(open(&path, &OpenOptions::default(), 0, None, 0).unwrap().as_mut());
    let theirs = ffmpeg_decode(&path, &[]);
    assert_eq!(ours.len() as u64 / 2, info.frames.unwrap());
    let len = ours.len().min(theirs.len());
    let diff: Vec<f32> = ours[..len].iter().zip(&theirs[..len]).map(|(a, b)| a - b).collect();
    assert!(rms(&diff) < rms(&theirs[..len]) / 100.0, "priming handled like FFmpeg");
}
