//! A lights test against prmp's own coordinator (simulated stick):
//! changes are confirmed by the light, its level is read back, failures
//! are counted, and the light is restored afterwards.

use prmp_lights::testrun::{Change, Step};
use prmp_lights::{Lights, Plan, Settings, TestKind, Z2m};
use prmp_zigbee::sim::{Sim, SimDevice};
use prmp_zigbee::{Config, Event, Network};
use serde_json::Value;
use std::time::{Duration, Instant};

const LIGHT: u64 = 0x000b57fffe0a0001;

async fn until(what: &str, f: impl Fn() -> bool) {
    for _ in 0..300 {
        if f() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("timed out waiting for {what}");
}

fn plan() -> Plan {
    let change = |t, brightness| Change { t, brightness, click: Some(1000.0), step: 0 };
    Plan {
        kind: TestKind::Rate,
        changes: vec![change(0.2, 200), change(0.4, 40)],
        steps: vec![Step { rate: 5.0, check_at: Some(0.9) }],
        seconds: 1.0,
    }
}

async fn run(lights: &Lights) -> Value {
    lights.test_plan(plan());
    lights.test_signal(0, Instant::now() + Duration::from_millis(100));
    for _ in 0..250 {
        tokio::time::sleep(Duration::from_millis(20)).await;
        if lights.status()["test"]["state"].as_str().is_some_and(|s| s != "running") {
            break;
        }
    }
    // Read-backs may still be on their way.
    tokio::time::sleep(Duration::from_millis(300)).await;
    lights.status()["test"].clone()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rate_test_on_a_simulated_light() {
    let dir = tempfile::tempdir().unwrap();
    let net = Network::new(Config {
        device: "/dev/null".into(),
        channel: 20,
        store: dir.path().join("zigbee.json"),
        log_frames: false,
    });
    let mut ev = net.subscribe();
    let (sim, host) = Sim::start();
    let r = host.try_clone().unwrap();
    let n = net.clone();
    tokio::spawn(async move { n.session(r, host).await });
    until("the network", || net.connected()).await;
    sim.join(SimDevice::light(LIGHT, 0x1111));
    tokio::time::timeout(Duration::from_secs(5), async {
        while !matches!(ev.recv().await, Ok(Event::Interview { status: "successful", .. })) {}
    })
    .await
    .unwrap();
    net.rename(LIGHT, "Lamp").unwrap();
    until("the light's state", || net.state(LIGHT).is_some_and(|s| s["state"] == "OFF")).await;
    let z2m = Z2m::native(net.clone());
    let settings = Settings { lights: vec!["Lamp".into()], lead_ms: 50, ..Default::default() };
    let lights = Lights::start(z2m, settings, false);

    let t = run(&lights).await;
    assert_eq!(t["state"], "done", "{t}");
    let s = &t["steps"][0];
    assert_eq!((s["due"].as_u64(), s["delivered"].as_u64(), s["failed"].as_u64()), (Some(2), Some(2), Some(0)), "{t}");
    assert_eq!(s["readback"][0]["level"], 40, "{t}");
    assert_eq!(s["readback"][0]["ok"], true);
    // Given back as it was: off.
    until("the light restored", || sim.device(LIGHT).is_some_and(|d| !d.on)).await;

    // Out of reach: every change fails, and the read-back too.
    sim.set_unreachable(0x1111, true);
    let t = run(&lights).await;
    let s = &t["steps"][0];
    assert_eq!((s["delivered"].as_u64(), s["failed"].as_u64()), (Some(0), Some(2)), "{t}");
    // Sent as music is: without APS acknowledgement.
    assert_eq!(s["errors"]["no_mac_ack"], 2);
    assert!(s["readback"][0]["error"].is_string(), "{t}");
    assert!(net.diagnostics()["problems"].as_array().is_some_and(|p| !p.is_empty()));

    // Stopped on request.
    sim.set_unreachable(0x1111, false);
    lights.test_plan(plan());
    tokio::time::sleep(Duration::from_millis(100)).await;
    lights.stop_test();
    until("stopped", || lights.status()["test"]["state"] == "stopped").await;
}

/// An atmosphere on a simulated light: unicast, acknowledged, switched on
/// with the first change, coloured from the palette; nothing more once it
/// is stopped.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn atmosphere_on_a_simulated_light() {
    use prmp_lights::atmosphere::{Run, Speed, builtin};
    use prmp_zigbee::proto::{Addr, tx};
    let dir = tempfile::tempdir().unwrap();
    let net = Network::new(Config {
        device: "/dev/null".into(),
        channel: 20,
        store: dir.path().join("zigbee.json"),
        log_frames: false,
    });
    let mut ev = net.subscribe();
    let (sim, host) = Sim::start();
    let r = host.try_clone().unwrap();
    let n = net.clone();
    tokio::spawn(async move { n.session(r, host).await });
    until("the network", || net.connected()).await;
    sim.join(SimDevice::light(LIGHT, 0x1111));
    tokio::time::timeout(Duration::from_secs(5), async {
        while !matches!(ev.recv().await, Ok(Event::Interview { status: "successful", .. })) {}
    })
    .await
    .unwrap();
    net.rename(LIGHT, "Lamp").unwrap();
    until("the light's state", || net.state(LIGHT).is_some_and(|s| s["state"] == "OFF")).await;
    let lights = Lights::start(Z2m::native(net.clone()), Settings::default(), false);
    let before = sim.requests().len();
    let palette = builtin().into_iter().find(|p| p.id == "ocean").unwrap();
    let run = Run {
        lights: vec!["Lamp".into()],
        colors: palette.rgb(),
        period: Speed::fast().period(),
        brightness: 120,
        depth: 0.5,
    };
    lights.atmospheres(std::collections::BTreeMap::from([(7, run)]));
    until("the light on", || sim.device(LIGHT).is_some_and(|d| d.on && d.level > 1)).await;
    until("reported", || lights.status()["atmospheres"]["7"]["sent"] == 1).await;
    let sent: Vec<_> = sim.requests()[before..].to_vec();
    assert!(!sent.is_empty());
    for r in &sent {
        assert!(matches!(r.dst, Addr::Nwk(0x1111)), "unicast: {:?}", r.dst);
        assert_ne!(r.tx_options & tx::APS_ACK, 0, "acknowledged");
    }
    // Stopped: nothing more, the light stays as it is.
    lights.atmospheres(Default::default());
    tokio::time::sleep(Duration::from_millis(300)).await;
    let count = sim.requests().len();
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(sim.requests().len(), count);
    assert!(sim.device(LIGHT).unwrap().on);
    assert!(lights.status()["atmospheres"].as_object().is_some_and(|o| o.is_empty()));
}
