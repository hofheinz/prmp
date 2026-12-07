//! End to end with a real broker (mosquitto) and a fake Zigbee2MQTT.
//! Skipped when mosquitto is not installed.

use prmp_lights::{Effect, Lights, MqttConfig, Settings};
use rumqttc::{AsyncClient, Event, MqttOptions, Packet, QoS};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

fn mosquitto() -> Option<String> {
    ["/usr/sbin/mosquitto", "/usr/bin/mosquitto"]
        .iter()
        .find(|p| std::path::Path::new(p).exists())
        .map(|p| p.to_string())
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// A client that publishes retained bridge state and reports every `set`.
async fn fake_z2m(port: u16) -> (AsyncClient, mpsc::UnboundedReceiver<(String, Value)>) {
    let (client, mut ev) = AsyncClient::new(MqttOptions::new("fake-z2m", "127.0.0.1", port), 64);
    let (tx, rx) = mpsc::unbounded_channel();
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
    let c = client.clone();
    tokio::spawn(async move {
        let mut ready = Some(ready_tx);
        loop {
            match ev.poll().await {
                Ok(Event::Incoming(Packet::ConnAck(_))) => {
                    c.subscribe("zigbee2mqtt/+/set", QoS::AtMostOnce).await.unwrap();
                    let devices = json!([
                        {"friendly_name": "Coordinator", "type": "Coordinator", "ieee_address": "0x00"},
                        {"friendly_name": "left", "type": "Router", "ieee_address": "0x01",
                         "definition": {"vendor": "IKEA", "model": "LED2109G6", "description": "bulb",
                           "exposes": [{"type": "light", "features": [{"name": "state"}, {"name": "brightness"}, {"name": "color_xy"}]}]}}
                    ]);
                    c.publish("zigbee2mqtt/bridge/devices", QoS::AtLeastOnce, true, devices.to_string()).await.unwrap();
                    c.publish(
                        "zigbee2mqtt/left",
                        QoS::AtLeastOnce,
                        true,
                        json!({"state": "OFF", "brightness": 80}).to_string(),
                    )
                    .await
                    .unwrap();
                }
                Ok(Event::Incoming(Packet::SubAck(_))) => {
                    if let Some(r) = ready.take() {
                        let _ = r.send(());
                    }
                }
                Ok(Event::Incoming(Packet::Publish(p))) => {
                    let name = p.topic.trim_start_matches("zigbee2mqtt/").trim_end_matches("/set").to_string();
                    let _ = tx.send((name, serde_json::from_slice(&p.payload).unwrap_or_default()));
                }
                Ok(_) => {}
                Err(e) => panic!("fake z2m: {e}"),
            }
        }
    });
    ready_rx.await.unwrap();
    (client, rx)
}

/// Clicks at 120 BPM with a bit of noise, 48 kHz stereo.
fn clicks(start: usize, frames: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(frames * 2);
    let mut seed = start as u32 | 1;
    for i in start..start + frames {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let noise = (seed as f32 / u32::MAX as f32 - 0.5) * 0.02;
        let t = i % 24_000;
        let v = if t < 480 { (t as f32 * 0.3).sin() * 0.8 * (1.0 - t as f32 / 480.0) } else { 0.0 } + noise;
        out.extend([v, v]);
    }
    out
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn drives_and_restores_lights() {
    let Some(bin) = mosquitto() else {
        eprintln!("mosquitto not installed: skipped");
        return;
    };
    let port = free_port();
    // No configuration file (AppArmor may keep mosquitto from reading one
    // outside /etc/mosquitto): -p alone means loopback only, anonymous.
    let mut broker = tokio::process::Command::new(bin)
        .arg("-p")
        .arg(port.to_string())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut up = false;
    for _ in 0..100 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            up = true;
            break;
        }
        if broker.try_wait().unwrap().is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    if !up {
        broker.start_kill().ok();
        let out = broker.wait_with_output().await.unwrap();
        panic!(
            "mosquitto did not start: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let (_z2m, mut sets) = fake_z2m(port).await;

    let cfg = MqttConfig { host: "127.0.0.1".into(), port, client_id: "prmp-test".into(), ..MqttConfig::default() };
    let settings = Settings {
        effect: Effect::Pulse,
        intensity: 0.8,
        lights: vec!["left".into()],
        lead_ms: 100,
        ..Settings::default()
    };
    let lights = Lights::start(prmp_lights::Z2m::start(&cfg), settings, true);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !(lights.status()["connected"] == true
        && lights.z2m().state("left").is_some()
        && !lights.z2m().devices().is_empty())
    {
        assert!(Instant::now() < deadline, "no connection or no state: {}", lights.status());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(lights.z2m().devices()[0].name, "left");

    // Identify while idle: a blink, then back to off.
    lights.identify(vec!["left".into()]);
    let mut got = Vec::new();
    while let Ok(Some((n, v))) = tokio::time::timeout(Duration::from_secs(3), sets.recv()).await {
        assert_eq!(n, "left");
        got.push(v);
        if got.len() == 4 {
            break;
        }
    }
    assert_eq!(got.len(), 4, "{got:?}");
    assert_eq!(got[0]["state"], "ON");
    assert_eq!(got[3]["state"], "OFF", "restored after the blink: {got:?}");

    // Six seconds of music, in real time.
    lights.track(vec![prmp_lights::Rgb(255, 0, 0), prmp_lights::Rgb(0, 0, 255)], Instant::now());
    let started = Instant::now();
    let block = 2400; // 50 ms
    for b in 0..120 {
        let heard = started + Duration::from_millis(50 * b as u64 + 170);
        lights.audio(&clicks(b * block, block), 2, heard);
        tokio::time::sleep_until(tokio::time::Instant::from_std(started + Duration::from_millis(50 * (b as u64 + 1))))
            .await;
    }
    let mut during = Vec::new();
    while let Ok((n, v)) = sets.try_recv() {
        assert_eq!(n, "left");
        during.push(v);
    }
    let on = during.iter().filter(|v| v["state"] == "ON").count();
    let colours = during.iter().filter(|v| v["color"]["hex"].is_string()).count();
    assert!(on >= 1 && colours >= 1, "light taken over with colours: {during:?}");
    // Each pulse is a peak (no transition), then a decay.
    let peaks = during.iter().filter(|v| v["transition"] == 0.0 && v["brightness"].is_u64()).count();
    assert!((6..=15).contains(&peaks), "pulses on beats (~2/s, ≤2.5/s): {peaks}: {during:?}");
    let status = lights.status();
    assert_eq!(status["active"], true, "{status}");
    let bpm = status["bpm"].as_f64().unwrap_or(0.0);
    assert!((bpm - 120.0).abs() < 3.0, "tempo: {status}");

    // Silence: after the idle time the light goes back to off.
    let restored = tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            let (_, v) = sets.recv().await.unwrap();
            if v["state"] == "OFF" {
                return v;
            }
        }
    })
    .await
    .expect("restored");
    assert_eq!(restored["transition"], 1.5);
    assert_eq!(lights.status()["active"], false);
    broker.kill().await.ok();
}
