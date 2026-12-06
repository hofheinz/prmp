//! Engine tests with real Opus files (requires `opusenc`) and a memory sink.

use prmp_audio::{Engine, Event, MemoryFactory, Provider, TrackSpec, decode::TrackDecoder};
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
    TrackSpec { item, path: path.to_path_buf(), gain_db: 0.0 }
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
    let mut d = TrackDecoder::open(&f, 0).unwrap();
    assert_eq!(d.duration_ms(), Some(1002));
    let mut buf = Vec::new();
    while d.next_chunk(&mut buf).unwrap() {}
    assert_eq!(buf.len(), (48_000 + 123) * 2);
    // Seek to 250 ms: exactly the remaining samples come out.
    let mut d = TrackDecoder::open(&f, 250).unwrap();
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
    let queue = Arc::new(Queue(Mutex::new(vec![
        spec(1, &a),
        spec(2, &tmp.path().join("missing.opus")),
        spec(3, &b),
    ])));
    let factory = MemoryFactory::default();
    let data = factory.sink.data.clone();
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let engine = Engine::new(Arc::new(factory), queue.clone(), Arc::new(move |e| {
        let _ = tx.lock().unwrap().send(e);
    }));
    engine.play(spec(1, &a), 0);
    let evs = wait_finished(&rx);
    assert_eq!(data.lock().unwrap().len(), (30_000 + 20_017) * 2, "gapless: exact total length");
    let started: Vec<u64> = evs
        .iter()
        .filter_map(|e| if let Event::TrackStarted { item, .. } = e { Some(*item) } else { None })
        .collect();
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
