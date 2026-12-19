//! The coordinator against the simulated stick: forming the network,
//! joining and interviewing devices, lights, groups, remotes, removal.

use prmp_zigbee::proto::param;
use prmp_zigbee::sim::{STICK_IEEE, Sim, SimDevice};
use prmp_zigbee::zcl::BindDst;
use prmp_zigbee::{Config, Delivery, Event, Network, NodeKind};
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast;

const LIGHT: u64 = 0x000b57fffe0a0001;
const REMOTE: u64 = 0x000b57fffe0b0002;

async fn until(what: &str, f: impl Fn() -> bool) {
    for _ in 0..250 {
        if f() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("timed out waiting for {what}");
}

async fn event(rx: &mut broadcast::Receiver<Event>, what: &str, f: impl Fn(&Event) -> bool) -> Event {
    let r = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match rx.recv().await {
                Ok(e) if f(&e) => return e,
                Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(e) => panic!("{e}"),
            }
        }
    })
    .await;
    r.unwrap_or_else(|_| panic!("timed out waiting for {what}"))
}

fn connect(net: &Arc<Network>) -> (Sim, tokio::task::JoinHandle<Result<(), prmp_zigbee::NetError>>) {
    let (sim, host) = Sim::start();
    let r = host.try_clone().unwrap();
    let n = net.clone();
    (sim, tokio::spawn(async move { n.session(r, host).await }))
}

/// Any group a remote may send to.
const REMOTE_GROUP: u16 = 0x0042;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn whole_network() {
    let dir = tempfile::tempdir().unwrap();
    let cfg =
        Config { device: "/dev/null".into(), channel: 20, store: dir.path().join("zigbee.json"), log_frames: false };
    let net = Network::new(cfg.clone());
    let mut ev = net.subscribe();
    let (sim, session) = connect(&net);
    until("the network", || net.connected()).await;
    // Formed with new parameters, kept in the store (not readable by others).
    assert_eq!(sim.network_state(), 2);
    assert_eq!(sim.param(param::CHANNEL_MASK), Some((1u32 << 20).to_le_bytes().to_vec()));
    let stored: serde_json::Value = serde_json::from_slice(&std::fs::read(&cfg.store).unwrap()).unwrap();
    let pan = stored["network"]["pan_id"].as_u64().unwrap() as u16;
    assert_eq!(stored["version"], 2);
    assert_eq!(sim.param(param::NWK_PANID), Some(pan.to_le_bytes().to_vec()));
    // The trust centre link key joining devices expect, with our address;
    // we are the coordinator (0x0000) with our endpoint in the first slot.
    let mut lk = prmp_zigbee::sim::STICK_IEEE.to_le_bytes().to_vec();
    lk.extend_from_slice(b"ZigBeeAlliance09");
    assert_eq!(sim.param(param::LINK_KEY), Some(lk));
    assert_eq!(sim.param(param::SECURITY_MODE), Some(vec![3]));
    assert_eq!(sim.param(param::NWK_ADDRESS), Some(vec![0, 0]));
    assert_eq!(sim.param(param::CONFIGURE_ENDPOINT).map(|v| v[..6].to_vec()), Some(vec![0, 1, 0x04, 0x01, 0x05, 0x00]));
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(&cfg.store).unwrap().permissions().mode() & 0o777, 0o600);

    // A light joins and is interviewed; its state is read.
    sim.join(SimDevice::light(LIGHT, 0x1111));
    event(&mut ev, "join", |e| matches!(e, Event::Joined { ieee, .. } if *ieee == LIGHT)).await;
    event(&mut ev, "interview", |e| matches!(e, Event::Interview { ieee, status: "successful", .. } if *ieee == LIGHT))
        .await;
    let n = net.node(LIGHT).unwrap();
    assert_eq!(
        (n.kind(), n.manufacturer.as_deref(), n.ct_range),
        (NodeKind::Light, Some("IKEA of Sweden"), Some((250, 454)))
    );
    assert!(n.color() && n.brightness() && n.mains && n.name == "0x000b57fffe0a0001");
    until("the light's state", || net.state(LIGHT).is_some_and(|s| s["brightness"] == 100 && s["state"] == "OFF"))
        .await;

    // Switched, dimmed and coloured by name.
    net.rename(LIGHT, "Lamp").unwrap();
    assert!(
        net.set("Lamp", &json!({"state": "ON", "brightness": 200, "color": {"hex": "#ff0000"}, "transition": 0.5}))
    );
    until("the light on, red", || sim.device(LIGHT).is_some_and(|d| d.on && d.level == 200 && d.xy.0 > 40000)).await;
    assert_eq!(net.state(LIGHT).unwrap()["color_mode"], "xy");
    assert!(!net.set("nothing", &json!({"state": "ON"})));

    // Groups.
    let g = net.add_group("Living").unwrap();
    assert!(net.add_group("Lamp").is_err(), "names are unique");
    net.group_member(g, LIGHT, true).await.unwrap();
    net.group_member(g, LIGHT, true).await.unwrap(); // already a member: fine
    assert_eq!(sim.device(LIGHT).unwrap().groups, [g]);
    assert_eq!(net.groups()[0].members, [LIGHT]);
    assert!(net.set("Living", &json!({"state": "OFF"})));
    until("the group off", || sim.device(LIGHT).is_some_and(|d| !d.on)).await;
    assert!(net.set("Living", &json!({"color_temp": 370})));
    until("warm white", || sim.device(LIGHT).is_some_and(|d| d.ct == 370 && d.color_mode == 2)).await;

    // A remote joins; its buttons reach us, and it is bound to the group.
    sim.join(SimDevice::remote(REMOTE, 0x2222));
    event(
        &mut ev,
        "remote interview",
        |e| matches!(e, Event::Interview { ieee, status: "successful", .. } if *ieee == REMOTE),
    )
    .await;
    let r = net.node(REMOTE).unwrap();
    assert_eq!(r.kind(), NodeKind::Remote);
    assert!(!r.mains && r.actions().contains(&"arrow_left_click".to_string()));
    until("binding to us", || {
        sim.device(REMOTE).is_some_and(|d| d.binds.contains(&(6, BindDst::Device(STICK_IEEE, 1))))
    })
    .await;
    net.bind(REMOTE, g, true).await.unwrap();
    let binds = sim.device(REMOTE).unwrap().binds;
    for cl in [6, 8, 5] {
        assert!(binds.contains(&(cl, BindDst::Group(g))), "{binds:?}");
    }
    sim.send_zcl(REMOTE, 0x0005, vec![0x05, 0x7c, 0x11, 9, 0x07, 1, 1, 13, 0]);
    let a = event(&mut ev, "an action", |e| matches!(e, Event::Action { .. })).await;
    let name = "0x000b57fffe0b0002".to_string();
    assert_eq!(a, Event::Action { ieee: REMOTE, name: name.clone(), action: "arrow_left_click".into(), group: false });
    // Sent to the group it is bound to: said so (its lights acted already).
    sim.send_zcl_to_group(REMOTE, REMOTE_GROUP, 0x0006, vec![0x01, 0x12, 0x02]);
    let a = event(&mut ev, "a groupcast action", |e| matches!(e, Event::Action { .. })).await;
    assert_eq!(a, Event::Action { ieee: REMOTE, name, action: "toggle".into(), group: true });
    net.bind(REMOTE, g, false).await.unwrap();
    net.bind(REMOTE, g, false).await.unwrap(); // no such binding any more: fine
    assert!(!sim.device(REMOTE).unwrap().binds.contains(&(6, BindDst::Group(g))));
    // Bound to us again (as prmp does when a remote is put in a room).
    net.bind_to_us(REMOTE, false).await.unwrap();
    assert!(!sim.device(REMOTE).unwrap().binds.contains(&(6, BindDst::Device(STICK_IEEE, 1))));
    net.bind_to_us(REMOTE, true).await.unwrap();
    for cl in [6, 8, 5] {
        assert!(sim.device(REMOTE).unwrap().binds.contains(&(cl, BindDst::Device(STICK_IEEE, 1))));
    }

    // Joining is permitted for a while.
    net.permit_join(60).await.unwrap();
    assert_eq!(sim.param(param::PERMIT_JOIN), Some(vec![60]));
    // The stick itself was asked (the broadcast fails on a ConBee III).
    assert_eq!(sim.permit(), Some(60));
    assert!(net.permit_join_left() > 50);

    // A device that does not answer is removed only by force.
    sim.set_unreachable(0x2222, true);
    assert!(net.remove(REMOTE, false).await.is_err());
    net.remove(REMOTE, true).await.unwrap();
    assert!(net.node(REMOTE).is_none());
    net.remove(LIGHT, false).await.unwrap();
    assert!(sim.device(LIGHT).unwrap().left);
    assert!(net.groups()[0].members.is_empty());
    event(&mut ev, "left", |e| matches!(e, Event::Left { ieee, .. } if *ieee == LIGHT)).await;

    // Unplugged: the session ends.
    sim.unplug();
    tokio::time::timeout(Duration::from_secs(5), session).await.unwrap().unwrap().unwrap();
    assert!(!net.connected());

    // Started again: the same network, groups kept.
    let net2 = Network::new(cfg.clone());
    assert_eq!(net2.groups()[0].name, "Living");
    let (sim2, _s) = connect(&net2);
    until("the network again", || net2.connected()).await;
    assert_eq!(sim2.param(param::NWK_PANID), Some(pan.to_le_bytes().to_vec()));
    net2.remove_group(g).await.unwrap();
    assert!(net2.groups().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn channel_follows_the_configuration_while_nothing_is_paired() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("zigbee.json");
    std::fs::write(
        &store,
        json!({"version": 2, "network": {"pan_id": 0x1234, "ext_pan_id": 77, "channel": 15, "key": "00112233445566778899aabbccddeeff"}})
            .to_string(),
    )
    .unwrap();
    let cfg = Config { device: "/dev/null".into(), channel: 25, store: store.clone(), log_frames: false };
    let net = Network::new(cfg);
    let (sim, _s) = connect(&net);
    until("the network", || net.connected()).await;
    assert_eq!(sim.param(param::CHANNEL_MASK), Some((1u32 << 25).to_le_bytes().to_vec()));
    assert_eq!(sim.param(param::NWK_PANID), Some(0x1234u16.to_le_bytes().to_vec()));
    let stored: serde_json::Value = serde_json::from_slice(&std::fs::read(&store).unwrap()).unwrap();
    assert_eq!(stored["network"]["channel"], 25);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unreadable_store_leaves_the_stick_and_the_file_alone() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("zigbee.json");
    std::fs::write(&store, b"{\"version\": 2, \"network\": {\"pan_id\"").unwrap();
    let cfg = Config { device: "/dev/null".into(), channel: 20, store: store.clone(), log_frames: false };
    let net = Network::new(cfg);
    let (sim, session) = connect(&net);
    let r = tokio::time::timeout(Duration::from_secs(5), session).await.unwrap().unwrap();
    assert!(r.is_err(), "no network is formed");
    assert!(!net.connected());
    assert_eq!(sim.network_state(), 0, "the stick is not touched");
    assert_eq!(std::fs::read(&store).unwrap(), b"{\"version\": 2, \"network\": {\"pan_id\"");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deliveries_are_counted_and_problems_reported() {
    let dir = tempfile::tempdir().unwrap();
    let cfg =
        Config { device: "/dev/null".into(), channel: 20, store: dir.path().join("zigbee.json"), log_frames: false };
    let net = Network::new(cfg);
    let mut ev = net.subscribe();
    let (sim, _s) = connect(&net);
    until("the network", || net.connected()).await;
    sim.join(SimDevice::light(LIGHT, 0x1111));
    event(&mut ev, "interview", |e| matches!(e, Event::Interview { ieee, status: "successful", .. } if *ieee == LIGHT))
        .await;
    net.rename(LIGHT, "Lamp").unwrap();
    net.reset_diagnostics();

    // Confirmed: the light acknowledged it, and reports the new level.
    let took = net
        .set_checked("Lamp", &json!({"state": "ON", "brightness": 77, "transition": 0}), Delivery::Acknowledged)
        .await
        .unwrap();
    assert!(took < Duration::from_secs(1));
    assert_eq!(net.read_level("Lamp").await.unwrap(), 77);
    assert!(net.set_checked("nothing", &json!({"brightness": 1}), Delivery::Acknowledged).await.is_err());

    // Out of reach: not acknowledged, counted, reported.
    sim.set_unreachable(0x1111, true);
    let e = net.set_checked("Lamp", &json!({"brightness": 200}), Delivery::Acknowledged).await.unwrap_err();
    assert_eq!(e.kind(), "no_aps_ack");
    let p = event(&mut ev, "a problem", |e| matches!(e, Event::Problem { .. })).await;
    assert!(matches!(&p, Event::Problem { target, what } if target == "Lamp" && what.contains("acknowledge")), "{p:?}");
    assert!(net.read_level("Lamp").await.is_err());
    let d = net.diagnostics();
    assert!(d["failed"]["no_aps_ack"].as_u64().unwrap() >= 1, "{d}");
    assert!(d["delivered"].as_u64().unwrap() >= 2, "the set and the read: {d}");
    let lamp = &d["devices"][0];
    assert_eq!(lamp["name"], "Lamp");
    assert!(lamp["failed"].as_u64().unwrap() >= 1);
    assert!(lamp["lqi"].is_u64(), "heard with its link quality: {lamp}");
    assert_eq!(d["problems"][0]["target"], "Lamp");
    assert_eq!(d["connected"], true);
    net.reset_diagnostics();
    assert_eq!(net.diagnostics()["sent"], 0);

    // Music: without APS acknowledgement; a burst of changes for one light
    // goes out in order, merged while the light is busy, ending as the
    // last change says.
    sim.set_unreachable(0x1111, false);
    let before = sim.requests().len();
    for b in 1..=30u64 {
        assert!(net.set_with("Lamp", &json!({"brightness": b, "transition": 0}), Delivery::Prompt));
    }
    until("the last change", || net.diagnostics()["sent"].as_u64() > Some(0) && !net.busy("Lamp")).await;
    assert_eq!(net.read_level("Lamp").await.unwrap(), 30);
    let sent: Vec<_> =
        sim.requests()[before..].iter().filter(|r| r.cluster == 0x0008 && r.asdu[0] & 1 == 1).cloned().collect();
    assert!(sent.iter().all(|r| r.tx_options & prmp_zigbee::proto::tx::APS_ACK == 0), "{sent:?}");
    assert!(sent.len() < 30, "merged while waiting: {} frames", sent.len());
    let d = net.diagnostics();
    assert!(d["merged"].as_u64().unwrap() >= 1, "{d}");
    // Out of reach without APS acknowledgement: the radio says so.
    sim.set_unreachable(0x1111, true);
    let e = net.set_checked("Lamp", &json!({"brightness": 9}), Delivery::Prompt).await.unwrap_err();
    assert_eq!(e.kind(), "no_mac_ack");
}
