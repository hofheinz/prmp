//! Engine tests with real Opus files (requires `opusenc`) and a memory sink.

use prmp_audio::{Engine, Event, MemoryFactory, Provider, TrackSpec};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn have_opusenc() -> bool {
    Command::new("opusenc").arg("--version").output().is_ok()
}

/// Encode `frames` stereo frames of a constant value (left = `v`, right = -`v`).
fn encode(dir: &Path, name: &str, frames: u32, v: i16) -> PathBuf {
    let mut d = Vec::new();
    d.extend(b"RIFF");
    d.extend((36 + frames * 4).to_le_bytes());
    d.extend(b"WAVEfmt ");
    d.extend(16u32.to_le_bytes());
    d.extend(1u16.to_le_bytes());
    d.extend(2u16.to_le_bytes());
    d.extend(48000u32.to_le_bytes());
    d.extend((48000u32 * 4).to_le_bytes());
    d.extend(4u16.to_le_bytes());
    d.extend(16u16.to_le_bytes());
    d.extend(b"data");
    d.extend((frames * 4).to_le_bytes());
    for i in 0..frames {
        // Low-frequency sine so the codec reproduces it well.
        let s = ((i as f32 * 220.0 * std::f32::consts::TAU / 48000.0).sin() * v as f32) as i16;
        d.extend(s.to_le_bytes());
        d.extend((-s).to_le_bytes());
    }
    let wav = dir.join(format!("{name}.wav"));
    std::fs::write(&wav, d).unwrap();
    let out = dir.join(format!("{name}.opus"));
    assert!(Command::new("opusenc").arg("--quiet").arg(&wav).arg(&out).status().unwrap().success());
    out
}

struct Queue(Mutex<Vec<TrackSpec>>);

impl Provider for Queue {
    fn next_after(&self, item: u64) -> Option<TrackSpec> {
        let q = self.0.lock().unwrap();
        let i = q.iter().position(|t| t.item == item)?;
        q.get(i + 1).cloned()
    }
}

fn spec(item: u64, path: &Path) -> TrackSpec {
    TrackSpec::file(item, path, 0.0)
}

fn wait_finished(rx: &mpsc::Receiver<Event>) -> Vec<Event> {
    let mut evs = Vec::new();
    loop {
        let e = rx.recv_timeout(Duration::from_secs(20)).expect("engine timed out");
        let done = e == Event::Finished;
        evs.push(e);
        if done {
            return evs;
        }
    }
}

#[test]
fn decoder_is_sample_exact() {
    if !have_opusenc() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let f = encode(tmp.path(), "a", 48_000 + 123, 8000);
    let mut d = prmp_media::open(&f, &Default::default(), 0, None, 0).unwrap();
    assert_eq!(d.duration_ms(), Some(1002));
    let mut buf = Vec::new();
    while d.next_chunk(&mut buf).unwrap() {}
    assert_eq!(buf.len(), (48_000 + 123) * 2);
    // Seek to 250 ms: exactly the remaining samples come out.
    let mut d = prmp_media::open(&f, &Default::default(), 0, None, 250).unwrap();
    let mut rest = Vec::new();
    while d.next_chunk(&mut rest).unwrap() {}
    assert_eq!(rest.len(), (48_000 + 123 - 12_000) * 2);
    // The seeked output matches the continuous decode (after pre-roll).
    let off = 12_000 * 2;
    let max_err = rest.iter().zip(&buf[off..]).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max);
    assert!(max_err < 0.02, "seek output differs by {max_err}");
}

#[test]
fn gapless_queue_and_events() {
    if !have_opusenc() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let a = encode(tmp.path(), "a", 30_000, 8000);
    let b = encode(tmp.path(), "b", 20_017, 8000);
    let queue = Arc::new(Queue(Mutex::new(vec![spec(1, &a), spec(2, &tmp.path().join("missing.opus")), spec(3, &b)])));
    let factory = MemoryFactory::default();
    let data = factory.sink.data.clone();
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let engine = Engine::new(
        Arc::new(factory),
        queue.clone(),
        Arc::new(move |e| {
            let _ = tx.lock().unwrap().send(e);
        }),
    );
    engine.play(spec(1, &a), 0);
    let evs = wait_finished(&rx);
    assert_eq!(data.lock().unwrap().len(), (30_000 + 20_017) * 2, "gapless: exact total length");
    let started: Vec<u64> =
        evs.iter().filter_map(|e| if let Event::TrackStarted { item, .. } = e { Some(*item) } else { None }).collect();
    assert_eq!(started, vec![1, 3]);
    assert!(evs.iter().any(|e| matches!(e, Event::TrackError { item: 2, .. })));
    assert!(!engine.is_active());
}

#[test]
fn stop_reports_position() {
    if !have_opusenc() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let a = encode(tmp.path(), "a", 48_000 * 3, 8000);
    let queue = Arc::new(Queue(Mutex::new(vec![spec(7, &a)])));
    // Real-time pacing: 1000 frames take ~20.8 ms.
    let factory = MemoryFactory { pace: Some(Duration::from_micros(20_833)), ..Default::default() };
    let engine = Engine::new(Arc::new(factory), queue, Arc::new(|_| {}));
    engine.play(spec(7, &a), 1000);
    std::thread::sleep(Duration::from_millis(600));
    assert!(engine.is_active());
    let (item, ms) = engine.stop().unwrap();
    assert_eq!(item, 7);
    assert!((1300..=2000).contains(&ms), "position {ms}");
    assert!(engine.position().is_none());
}

#[test]
fn speaker_test_bursts_one_channel_at_a_time() {
    let factory = MemoryFactory::default();
    let data = factory.sink.data.clone();
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let engine = Engine::new(
        Arc::new(factory),
        Arc::new(Queue(Mutex::new(Vec::new()))),
        Arc::new(move |e| {
            let _ = tx.lock().unwrap().send(e);
        }),
    );
    engine.set_layout(prmp_audio::Layout::Surround51);
    // Centre, then LFE; channel 9 does not exist and is skipped.
    engine.speaker_test(vec![3, 9, 2]);
    let t0 = std::time::Instant::now();
    while engine.is_active() {
        assert!(t0.elapsed() < Duration::from_secs(20), "test did not end");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(rx.try_recv().is_err(), "no queue events from a speaker test");
    let d = data.lock().unwrap();
    let per = prmp_audio::engine::TEST_BURST + prmp_audio::engine::TEST_GAP;
    assert_eq!(d.len(), 2 * per * 6);
    let rms = |from: usize, to: usize, ch: usize| -> f32 {
        ((from..to).map(|f| d[f * 6 + ch].powi(2)).sum::<f32>() / (to - from) as f32).sqrt()
    };
    let burst = prmp_audio::engine::TEST_BURST;
    for ch in [0, 1, 2, 4, 5] {
        assert_eq!(rms(0, burst, ch), 0.0, "only the centre in the first burst (channel {ch})");
    }
    let c = rms(0, burst, 3);
    assert!((0.05..0.2).contains(&c), "about −20 dBFS: {c}");
    assert_eq!(rms(burst, per, 3), 0.0, "then a gap");
    assert!(rms(per, per + burst, 2) > 0.01, "LFE burst");
    assert_eq!(rms(per, per + burst, 3), 0.0);
}

#[test]
fn stereo_when_the_device_takes_two_channels() {
    // 5.1 chosen, a TV without a 5.1 soundbar on the output (its ELD: 2).
    let factory = MemoryFactory { max_channels: Some(2), ..Default::default() };
    let data = factory.sink.data.clone();
    let engine = Engine::new(Arc::new(factory), Arc::new(Queue(Mutex::new(Vec::new()))), Arc::new(|_| {}));
    engine.set_layout(prmp_audio::Layout::Surround51);
    assert_eq!(engine.layout_in_use(), prmp_audio::Layout::Stereo);
    engine.speaker_test(vec![0, 3]);
    let t0 = std::time::Instant::now();
    while engine.is_active() {
        assert!(t0.elapsed() < Duration::from_secs(20), "test did not end");
        std::thread::sleep(Duration::from_millis(20));
    }
    let per = prmp_audio::engine::TEST_BURST + prmp_audio::engine::TEST_GAP;
    assert_eq!(data.lock().unwrap().len(), per * 2, "front left only, in stereo frames (no centre)");
    // A device that takes 6 (or says nothing) gets 5.1.
    let engine = Engine::new(
        Arc::new(MemoryFactory { max_channels: Some(6), ..Default::default() }),
        Arc::new(Queue(Mutex::new(Vec::new()))),
        Arc::new(|_| {}),
    );
    engine.set_layout(prmp_audio::Layout::Surround51);
    assert_eq!(engine.layout_in_use(), prmp_audio::Layout::Surround51);
}

#[test]
fn generated_signal_on_the_front_pair_with_tap() {
    let factory = MemoryFactory::default();
    let data = factory.sink.data.clone();
    let engine = Engine::new(Arc::new(factory), Arc::new(Queue(Mutex::new(Vec::new()))), Arc::new(|_| {}));
    engine.set_layout(prmp_audio::Layout::Surround51);
    let tapped = Arc::new(Mutex::new(0usize));
    let t = tapped.clone();
    let tap: prmp_audio::TapFn = Arc::new(move |buf, ch, _| *t.lock().unwrap() += buf.len() / ch);
    // A ramp: frame i is i / total.
    let total = 10_000u64;
    engine.signal(
        total,
        Box::new(move |first, out| {
            for (k, x) in out.iter_mut().enumerate() {
                *x = (first + k as u64) as f32 / total as f32;
            }
        }),
        Some(tap),
    );
    let t0 = std::time::Instant::now();
    while engine.is_active() {
        assert!(t0.elapsed() < Duration::from_secs(10), "signal did not end");
        std::thread::sleep(Duration::from_millis(20));
    }
    let d = data.lock().unwrap();
    assert_eq!(d.len(), total as usize * 6);
    assert_eq!(*tapped.lock().unwrap(), total as usize);
    for f in [0usize, 4095, 4096, 9999] {
        let want = f as f32 / total as f32;
        assert_eq!((d[f * 6], d[f * 6 + 1]), (want, want), "frame {f}");
        assert_eq!(d[f * 6 + 2], 0.0, "only the front pair");
    }
}

fn run_queue(specs: Vec<TrackSpec>) -> (Vec<f32>, Vec<Event>) {
    let first = specs[0].clone();
    let queue = Arc::new(Queue(Mutex::new(specs)));
    let factory = MemoryFactory::default();
    let data = factory.sink.data.clone();
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let engine = Engine::new(
        Arc::new(factory),
        queue,
        Arc::new(move |e| {
            let _ = tx.lock().unwrap().send(e);
        }),
    );
    engine.play(first, 0);
    let evs = wait_finished(&rx);
    let d = data.lock().unwrap().clone();
    (d, evs)
}

/// A CUE-style disc: one 44.1 kHz FLAC file in three tracks plays exactly
/// like the whole file (same decoder and resampler throughout), resampled
/// to 48 kHz.
#[test]
fn segments_of_one_file_join_seamlessly() {
    let ok = Command::new("ffmpeg").arg("-version").output().is_ok_and(|o| o.status.success());
    if !ok {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("disc.flac");
    let st = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=44100:duration=3",
        ])
        .args(["-ac", "2", "-c:a", "flac"])
        .arg(&f)
        .status()
        .unwrap();
    assert!(st.success());
    let seg = |item, a: u64, b: Option<u64>| TrackSpec { seg_start: a, seg_end: b, ..TrackSpec::file(item, &f, 0.0) };
    let (whole, _) = run_queue(vec![TrackSpec::file(1, &f, 0.0)]);
    assert_eq!(whole.len(), 3 * 48_000 * 2, "3 s at 44.1 kHz become 3 s at 48 kHz");
    let (parts, evs) = run_queue(vec![seg(1, 0, Some(44_100)), seg(2, 44_100, Some(100_000)), seg(3, 100_000, None)]);
    let started: Vec<(u64, Option<u64>)> = evs
        .iter()
        .filter_map(|e| {
            if let Event::TrackStarted { item, duration_ms, .. } = e { Some((*item, *duration_ms)) } else { None }
        })
        .collect();
    assert_eq!(started, vec![(1, Some(1000)), (2, Some(1267)), (3, Some(732))]);
    assert_eq!(parts, whole, "identical to playing the file in one go");
}

#[test]
fn tap_sees_the_output_before_the_volume() {
    if !have_opusenc() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let a = encode(tmp.path(), "a", 24_000, 8000);
    let queue = Arc::new(Queue(Mutex::new(vec![spec(1, &a)])));
    let factory = MemoryFactory::default();
    let data = factory.sink.data.clone();
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let engine = Engine::new(
        Arc::new(factory),
        queue,
        Arc::new(move |e| {
            let _ = tx.lock().unwrap().send(e);
        }),
    );
    let seen = Arc::new(Mutex::new((0usize, 0f32)));
    let s = seen.clone();
    let start = std::time::Instant::now();
    engine.set_tap(Some(Arc::new(move |buf: &[f32], ch: usize, at: std::time::Instant| {
        assert_eq!(ch, 2);
        assert!(at >= start);
        let mut s = s.lock().unwrap();
        s.0 += buf.len();
        s.1 = buf.iter().fold(s.1, |m, v| m.max(v.abs()));
    })));
    engine.set_volume(0.0);
    engine.play(spec(1, &a), 0);
    while !matches!(rx.recv_timeout(Duration::from_secs(10)).unwrap(), Event::Finished) {}
    let (n, peak) = *seen.lock().unwrap();
    assert_eq!(n, data.lock().unwrap().len(), "every sample passes the tap");
    assert!(peak > 0.1, "before the volume (muted output): peak {peak}");
}

/// A live source (internet radio): what is pushed plays in order, a gap is
/// filled with silence, the end of the source ends the session. The feeder
/// is paced by the (simulated real-time) output: the buffer between them
/// stays small.
#[test]
fn live_source_plays_fills_gaps_and_paces_the_feeder() {
    let factory = MemoryFactory { pace: Some(Duration::from_micros(20_833)), ..Default::default() };
    let data = factory.sink.data.clone();
    let (etx, erx) = mpsc::channel();
    let etx = Mutex::new(etx);
    let engine = Engine::new(
        Arc::new(factory),
        Arc::new(Queue(Mutex::new(Vec::new()))),
        Arc::new(move |e| {
            let _ = etx.lock().unwrap().send(e);
        }),
    );
    // When the marker block is heard.
    let heard = Arc::new(Mutex::new(None::<std::time::Instant>));
    let h = heard.clone();
    engine.set_tap(Some(Arc::new(move |buf: &[f32], _ch, at| {
        if buf.contains(&0.75) {
            h.lock().unwrap().get_or_insert(at);
        }
    })));
    let (tx, source) = prmp_audio::live_channel(48_000);
    engine.play_live(7, source, 0.0);
    let block = |v: f32| vec![v; 1024 * 2];
    let feeder = std::thread::spawn(move || {
        let t0 = std::time::Instant::now();
        // 1.5 s of sound, as fast as the engine takes it.
        for _ in 0..70 {
            assert!(tx.send(block(0.5)));
        }
        let fed = t0.elapsed();
        // The marker, once the buffers are full.
        let sent = std::time::Instant::now();
        assert!(tx.send(block(0.75)));
        // A stall of 1 s, then 0.5 s more, then the end.
        std::thread::sleep(Duration::from_secs(1));
        for _ in 0..23 {
            assert!(tx.send(block(-0.5)));
        }
        (fed, sent)
    });
    let (fed, sent) = feeder.join().unwrap();
    let evs = wait_finished(&erx);
    assert_eq!(evs[0], Event::TrackStarted { item: 7, start_ms: 0, duration_ms: None });
    // 70 blocks of 1024 frames is 1.49 s: the feeder had to wait for the output.
    assert!(fed > Duration::from_millis(700), "the output paces the feeder: {fed:?}");
    let latency = heard.lock().unwrap().unwrap() - sent;
    eprintln!("live: 1.5 s fed in {fed:?}; buffered between feeder and output: {latency:?}");
    assert!(latency < Duration::from_millis(1200), "{latency:?}");
    let d = data.lock().unwrap();
    let left: Vec<f32> = d.chunks(2).map(|f| f[0]).collect();
    let count = |v: f32| left.iter().filter(|&&x| (x - v).abs() < 1e-3).count();
    assert_eq!(count(0.5), 70 * 1024);
    assert_eq!(count(0.75), 1024);
    assert_eq!(count(-0.5), 23 * 1024);
    // In order, with silence (the stall) between the marker and the rest.
    let last_marker = left.iter().rposition(|&x| (x - 0.75).abs() < 1e-3).unwrap();
    let first_after = left.iter().position(|&x| (x + 0.5).abs() < 1e-3).unwrap();
    let first_marker = left.iter().position(|&x| (x - 0.75).abs() < 1e-3).unwrap();
    assert!(left[..first_marker].iter().all(|&x| (x - 0.5).abs() < 1e-3 || x == 0.0));
    let gap = first_after - last_marker - 1;
    assert!(gap > 48_000 / 4, "silence filled the stall: {gap} frames");
    assert!(left[last_marker + 1..first_after].iter().all(|&x| x == 0.0));
}
