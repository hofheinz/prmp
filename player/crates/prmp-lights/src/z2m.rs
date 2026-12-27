//! The Zigbee network as the lights see it: devices and groups, their last
//! reported state (to restore it), `set` commands, and the bridge requests
//! that manage the network (joining, renaming, groups, binding), in
//! Zigbee2MQTT's terms. [`Z2m`] reaches the network either through
//! Zigbee2MQTT over a local MQTT broker ([`Mqtt`]) or through prmp's own
//! coordinator ([`prmp_zigbee::Network`], see `native`).
//!
//! Zigbee2MQTT publishes `<base>/bridge/devices` and `<base>/bridge/groups`
//! (retained), events on `<base>/bridge/event` and each device's state on
//! `<base>/<name>`; it takes commands on `<base>/<name>/set` and requests
//! on `<base>/bridge/request/<what>`, answered on `bridge/response/<what>`
//! with the request's `transaction`.

use rumqttc::{AsyncClient, Event, MqttOptions, Packet, QoS};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, oneshot};

/// How to reach Zigbee2MQTT's MQTT broker.
#[derive(Debug, Clone)]
pub struct MqttConfig {
    /// Broker host name or address (default `127.0.0.1`).
    pub host: String,
    /// Broker port (default 1883). Plain MQTT, without TLS: keep the broker
    /// local.
    pub port: u16,
    /// Zigbee2MQTT's base topic (default `zigbee2mqtt`).
    pub base_topic: String,
    /// User name; used only together with a password.
    pub username: Option<String>,
    /// Password; used only together with a user name.
    pub password: Option<String>,
    /// MQTT client ID (default `prmpd`).
    pub client_id: String,
}

impl Default for MqttConfig {
    fn default() -> Self {
        MqttConfig {
            host: "127.0.0.1".into(),
            port: 1883,
            base_topic: "zigbee2mqtt".into(),
            username: None,
            password: None,
            client_id: "prmpd".into(),
        }
    }
}

/// What a device is, for the app.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Takes brightness, colour or both.
    Light,
    /// Sends `action`s (buttons, dimmers).
    Remote,
    /// Switchable without brightness (plugs, relays).
    Switch,
    /// Only reports (motion, temperature, contacts, …).
    Sensor,
    /// Anything else.
    Other,
}

/// A device on the Zigbee network, for the app and the lights.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Device {
    /// Friendly name: unique, and how commands address it.
    pub name: String,
    /// IEEE address, `0x` and 16 hex digits.
    pub ieee: String,
    /// What it is.
    pub kind: Kind,
    /// Manufacturer, if known.
    pub vendor: Option<String>,
    /// Model ID, if known.
    pub model: Option<String>,
    /// Zigbee2MQTT's description of the model (none with prmp's own
    /// coordinator).
    pub description: Option<String>,
    /// It takes colours (xy or hue/saturation).
    pub color: bool,
    /// It can be dimmed.
    pub brightness: bool,
    /// Colour temperature range in mired, if adjustable.
    pub color_temp: Option<(u32, u32)>,
    /// Battery powered (sleeps: commands such as binding need a button press).
    pub battery: bool,
    /// The actions a remote sends.
    pub actions: Vec<String>,
    /// Zigbee2MQTT knows the model.
    pub supported: bool,
    /// The interview after joining is complete.
    pub interviewed: bool,
}

impl Device {
    /// Whether it is a light.
    pub fn is_light(&self) -> bool {
        self.kind == Kind::Light
    }
}

/// A Zigbee group.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Group {
    /// Zigbee group ID.
    pub id: u32,
    /// Friendly name.
    pub name: String,
    /// Member device names.
    pub members: Vec<String>,
}

#[derive(Default)]
struct Shared {
    connected: bool,
    devices: Vec<Device>,
    groups: Vec<Group>,
    groups_raw: Value,
    states: HashMap<String, Value>,
    pending: HashMap<String, oneshot::Sender<Value>>,
    permit_until: Option<Instant>,
}

/// The coordinator's name in bind requests (as Zigbee2MQTT names it).
pub const COORDINATOR: &str = "Coordinator";

/// Something that happened on the Zigbee network.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum ZEvent {
    /// The device list or the groups changed.
    Changed,
    /// A device joined the network.
    Joined {
        /// Its friendly name.
        name: String,
        /// Its IEEE address.
        ieee: String,
    },
    /// `status`: started, successful or failed.
    Interview {
        /// Its friendly name.
        name: String,
        /// Its IEEE address.
        ieee: String,
        /// `started`, `successful` or `failed`.
        status: String,
        /// Whether the model is supported, if known.
        supported: Option<bool>,
    },
    /// A device left the network.
    Left {
        /// Its friendly name.
        name: String,
        /// Its IEEE address.
        ieee: String,
    },
    /// A button on a remote.
    Action {
        /// The remote's friendly name.
        name: String,
        /// The remote's IEEE address.
        ieee: String,
        /// The action, as Zigbee2MQTT names it (`on`, `brightness_move_up`, …).
        action: String,
        /// Sent to a group the remote is bound to (its lights acted on it
        /// already). Zigbee2MQTT does not say: always false there.
        group: bool,
    },
    /// Joining was opened for `seconds`, or closed (0).
    PermitJoin {
        /// How long new devices may join.
        seconds: u32,
    },
    /// A frame was not delivered (or only slowly), or the stick went away.
    Problem {
        /// The device or group concerned.
        target: String,
        /// What happened, for the log.
        what: String,
    },
}

/// Why a bridge request failed.
#[derive(Debug, Clone, thiserror::Error, PartialEq)]
pub enum RequestError {
    /// No connection to the broker, or the stick is not connected.
    #[error("the Zigbee network is not reachable")]
    NotConnected,
    /// No answer in time.
    #[error("Zigbee2MQTT did not answer")]
    Timeout,
    /// Refused or failed; the text says why.
    #[error("{0}")]
    Failed(String),
}

/// Zigbee2MQTT over MQTT.
pub struct Mqtt {
    client: AsyncClient,
    base: String,
    shared: Arc<Mutex<Shared>>,
    events: broadcast::Sender<ZEvent>,
    next_tx: AtomicU64,
}

fn s_of(v: &Value, k: &str) -> Option<String> {
    v[k].as_str().map(str::to_string)
}

/// All devices of `bridge/devices` except the coordinator.
pub fn parse_devices(v: &Value) -> Vec<Device> {
    let Some(list) = v.as_array() else { return vec![] };
    let mut out = Vec::new();
    for d in list {
        if d["type"] == "Coordinator" {
            continue;
        }
        let def = d.get("definition").filter(|x| x.is_object()).cloned().unwrap_or(Value::Null);
        let exposes = def["exposes"].as_array().cloned().unwrap_or_default();
        // Exposed features, including those inside composites ("light", "switch").
        let mut flat: Vec<&Value> = Vec::new();
        for e in &exposes {
            flat.push(e);
            if let Some(f) = e["features"].as_array() {
                flat.extend(f.iter());
            }
        }
        let has = |n: &str| flat.iter().any(|x| x["name"] == n || x["property"] == n);
        let light = exposes.iter().any(|e| e["type"] == "light");
        let switch = exposes.iter().any(|e| e["type"] == "switch");
        let action = flat.iter().find(|x| x["name"] == "action" || x["property"] == "action");
        let kind = if light {
            Kind::Light
        } else if action.is_some() {
            Kind::Remote
        } else if switch {
            Kind::Switch
        } else if !exposes.is_empty() {
            Kind::Sensor
        } else {
            Kind::Other
        };
        let color_temp = flat
            .iter()
            .find(|x| x["name"] == "color_temp")
            .map(|x| (x["value_min"].as_u64().unwrap_or(153) as u32, x["value_max"].as_u64().unwrap_or(500) as u32));
        out.push(Device {
            name: s_of(d, "friendly_name").unwrap_or_default(),
            ieee: s_of(d, "ieee_address").unwrap_or_default(),
            kind,
            vendor: s_of(&def, "vendor"),
            model: s_of(&def, "model").or_else(|| s_of(d, "model_id")),
            description: s_of(&def, "description"),
            color: light && (has("color_xy") || has("color_hs") || has("color")),
            brightness: light && has("brightness"),
            color_temp: color_temp.filter(|_| light),
            battery: d["power_source"].as_str().is_some_and(|p| p.to_ascii_lowercase().contains("battery")),
            actions: action
                .and_then(|a| a["values"].as_array())
                .map(|v| v.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                .unwrap_or_default(),
            supported: d["supported"].as_bool().unwrap_or(!def.is_null()),
            interviewed: d["interview_completed"].as_bool().unwrap_or(true),
        });
    }
    out
}

/// The groups of a `bridge/groups` message, members by device name
/// (members not in `devices` are left out).
pub fn parse_groups(v: &Value, devices: &[Device]) -> Vec<Group> {
    let by_ieee: HashMap<&str, &str> = devices.iter().map(|d| (d.ieee.as_str(), d.name.as_str())).collect();
    v.as_array()
        .map(|l| {
            l.iter()
                .filter_map(|g| {
                    let mut members: Vec<String> = g["members"]
                        .as_array()
                        .map(|m| {
                            m.iter()
                                .filter_map(|x| by_ieee.get(x["ieee_address"].as_str()?).map(|n| n.to_string()))
                                .collect()
                        })
                        .unwrap_or_default();
                    // A device with several endpoints is listed once per endpoint.
                    members.dedup();
                    Some(Group {
                        id: g["id"].as_u64()? as u32,
                        name: g["friendly_name"].as_str()?.to_string(),
                        members,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A `bridge/event` message as a [`ZEvent`].
pub fn parse_event(v: &Value) -> Option<ZEvent> {
    let d = &v["data"];
    let name = s_of(d, "friendly_name").unwrap_or_default();
    let ieee = s_of(d, "ieee_address").unwrap_or_default();
    match v["type"].as_str()? {
        "device_joined" => Some(ZEvent::Joined { name, ieee }),
        "device_interview" => Some(ZEvent::Interview {
            name,
            ieee,
            status: s_of(d, "status").unwrap_or_default(),
            supported: d["supported"].as_bool(),
        }),
        "device_leave" => Some(ZEvent::Left { name, ieee }),
        _ => None,
    }
}

/// Names Zigbee2MQTT and MQTT accept and prmp can address.
pub fn valid_name(n: &str) -> bool {
    !n.trim().is_empty()
        && n.len() <= 64
        && n == n.trim()
        && !n.contains(['/', '+', '#'])
        && !n.chars().any(char::is_control)
        && !n.starts_with("0x")
        && n != "bridge"
}

/// A `set` payload that brings a light back to a reported state.
pub fn restore_payload(state: &Value) -> Option<Value> {
    let on = state["state"].as_str()?;
    let mut p = json!({"state": on, "transition": 1.5});
    if on == "ON" {
        if let Some(b) = state["brightness"].as_u64() {
            p["brightness"] = b.into();
        }
        match state["color_mode"].as_str() {
            Some("color_temp") => {
                if let Some(t) = state["color_temp"].as_u64() {
                    p["color_temp"] = t.into();
                }
            }
            _ => {
                let c = &state["color"];
                if let (Some(x), Some(y)) = (c["x"].as_f64(), c["y"].as_f64()) {
                    p["color"] = json!({"x": x, "y": y});
                } else if let Some(t) = state["color_temp"].as_u64() {
                    p["color_temp"] = t.into();
                }
            }
        }
    }
    Some(p)
}

impl Mqtt {
    /// Connect (and keep reconnecting) to the broker.
    pub fn start(cfg: &MqttConfig) -> Arc<Mqtt> {
        let mut o = MqttOptions::new(&cfg.client_id, &cfg.host, cfg.port);
        o.set_keep_alive(Duration::from_secs(20));
        o.set_max_packet_size(4 << 20, 64 << 10);
        if let (Some(u), Some(p)) = (&cfg.username, &cfg.password) {
            o.set_credentials(u, p);
        }
        let (client, mut eventloop) = AsyncClient::new(o, 256);
        let shared = Arc::new(Mutex::new(Shared::default()));
        let (events, _) = broadcast::channel(64);
        let z = Arc::new(Mqtt {
            client: client.clone(),
            base: cfg.base_topic.trim_end_matches('/').to_string(),
            shared: shared.clone(),
            events: events.clone(),
            next_tx: AtomicU64::new(1),
        });
        let base = z.base.clone();
        tokio::spawn(async move {
            let mut warned = false;
            loop {
                match eventloop.poll().await {
                    Ok(Event::Incoming(Packet::ConnAck(_))) => {
                        tracing::info!("lights: connected to the MQTT broker");
                        warned = false;
                        shared.lock().unwrap().connected = true;
                        for t in
                            ["bridge/devices", "bridge/groups", "bridge/event", "bridge/info", "bridge/response/#", "+"]
                        {
                            let _ = client.subscribe(format!("{base}/{t}"), QoS::AtMostOnce).await;
                        }
                    }
                    Ok(Event::Incoming(Packet::Publish(p))) => {
                        let Ok(v) = serde_json::from_slice::<Value>(&p.payload) else { continue };
                        let Some(rest) = p.topic.strip_prefix(&base).and_then(|r| r.strip_prefix('/')) else {
                            continue;
                        };
                        for ev in handle(&shared, rest, v) {
                            let _ = events.send(ev);
                        }
                    }
                    Ok(_) => {}
                    Err(e) => {
                        shared.lock().unwrap().connected = false;
                        if !warned {
                            tracing::warn!("lights: MQTT broker: {e}; retrying");
                            warned = true;
                        }
                        tokio::time::sleep(Duration::from_secs(5)).await;
                    }
                }
            }
        });
        z
    }

    /// Whether the broker connection is up.
    pub fn connected(&self) -> bool {
        self.shared.lock().unwrap().connected
    }

    /// Network events (joins, remote buttons, changes).
    pub fn subscribe(&self) -> broadcast::Receiver<ZEvent> {
        self.events.subscribe()
    }

    /// Devices as Zigbee2MQTT last published them (without the coordinator).
    pub fn devices(&self) -> Vec<Device> {
        self.shared.lock().unwrap().devices.clone()
    }

    /// A device by IEEE address or friendly name.
    pub fn device(&self, ieee_or_name: &str) -> Option<Device> {
        self.shared.lock().unwrap().devices.iter().find(|d| d.ieee == ieee_or_name || d.name == ieee_or_name).cloned()
    }

    /// Groups as Zigbee2MQTT last published them.
    pub fn groups(&self) -> Vec<Group> {
        self.shared.lock().unwrap().groups.clone()
    }

    /// A group by ID.
    pub fn group(&self, id: u32) -> Option<Group> {
        self.shared.lock().unwrap().groups.iter().find(|g| g.id == id).cloned()
    }

    /// The state a device last reported, by friendly name.
    pub fn state(&self, name: &str) -> Option<Value> {
        self.shared.lock().unwrap().states.get(name).cloned()
    }

    /// Seconds left in which new devices may join.
    pub fn permit_join_left(&self) -> u32 {
        let s = self.shared.lock().unwrap();
        s.permit_until.map(|u| u.saturating_duration_since(Instant::now()).as_secs() as u32).unwrap_or(0)
    }

    /// Ask lights to report their state (for restoring it later).
    pub fn request_state(&self, names: &[String]) {
        for n in names {
            let _ = self.client.try_publish(
                format!("{}/{n}/get", self.base),
                QoS::AtMostOnce,
                false,
                json!({"state": "", "brightness": "", "color": "", "color_temp": ""}).to_string(),
            );
        }
    }

    /// Publishes a `set` command (QoS 0) for a device or group; `false` if it
    /// could not be queued.
    pub fn set(&self, target: &str, payload: &impl Serialize) -> bool {
        let Ok(mut v) = serde_json::to_value(payload) else { return false };
        // prmp's own key (a colour set while off): Zigbee2MQTT sets that
        // per device (`color_options`), not per message.
        if let Some(o) = v.as_object_mut()
            && o.remove("while_off").is_some()
            && !o.contains_key("state")
            && !o.contains_key("brightness")
        {
            return true;
        }
        let Ok(body) = serde_json::to_vec(&v) else { return false };
        self.client.try_publish(format!("{}/{target}/set", self.base), QoS::AtMostOnce, false, body).is_ok()
    }

    /// A bridge request (`device/rename`, `group/add`, …); its answer's `data`.
    pub async fn request(&self, what: &str, mut payload: Value, timeout: Duration) -> Result<Value, RequestError> {
        if !self.connected() {
            return Err(RequestError::NotConnected);
        }
        let tx = format!("prmp-{}", self.next_tx.fetch_add(1, Ordering::Relaxed));
        payload["transaction"] = tx.clone().into();
        let (send, recv) = oneshot::channel();
        self.shared.lock().unwrap().pending.insert(tx.clone(), send);
        let published = self
            .client
            .publish(format!("{}/bridge/request/{what}", self.base), QoS::AtLeastOnce, false, payload.to_string())
            .await;
        let answer = match published {
            Ok(()) => tokio::time::timeout(timeout, recv).await,
            Err(_) => {
                self.shared.lock().unwrap().pending.remove(&tx);
                return Err(RequestError::NotConnected);
            }
        };
        self.shared.lock().unwrap().pending.remove(&tx);
        let Ok(Ok(v)) = answer else { return Err(RequestError::Timeout) };
        if v["status"] == "ok" {
            Ok(v["data"].clone())
        } else {
            Err(RequestError::Failed(format!("Zigbee2MQTT: {}", v["error"].as_str().unwrap_or("request failed"))))
        }
    }

    /// Let new devices join the Zigbee network for `seconds` (0 stops).
    pub async fn permit_join(&self, seconds: u32) -> Result<(), RequestError> {
        // Zigbee2MQTT 1.x reads `value`, 2.x only `time`.
        let seconds = seconds.min(254);
        self.request("permit_join", json!({"value": seconds > 0, "time": seconds}), REQUEST_TIMEOUT).await?;
        self.shared.lock().unwrap().permit_until =
            (seconds > 0).then(|| Instant::now() + Duration::from_secs(seconds as u64));
        let _ = self.events.send(ZEvent::PermitJoin { seconds });
        Ok(())
    }
}

/// The network, through Zigbee2MQTT or prmp's own coordinator.
pub struct Z2m {
    inner: Inner,
}

enum Inner {
    Mqtt(Arc<Mqtt>),
    Native(crate::native::Native),
}

impl Z2m {
    /// Through Zigbee2MQTT: connect (and keep reconnecting) to the broker.
    pub fn start(cfg: &MqttConfig) -> Arc<Z2m> {
        Arc::new(Z2m { inner: Inner::Mqtt(Mqtt::start(cfg)) })
    }

    /// Through prmp's own coordinator.
    pub fn native(net: Arc<prmp_zigbee::Network>) -> Arc<Z2m> {
        Arc::new(Z2m { inner: Inner::Native(crate::native::Native::new(net)) })
    }

    /// The built-in coordinator, if that is the way.
    pub fn network(&self) -> Option<&Arc<prmp_zigbee::Network>> {
        match &self.inner {
            Inner::Native(n) => Some(&n.net),
            Inner::Mqtt(_) => None,
        }
    }

    /// Whether the network can be reached (broker connected, or stick up).
    pub fn connected(&self) -> bool {
        match &self.inner {
            Inner::Mqtt(m) => m.connected(),
            Inner::Native(n) => n.net.connected(),
        }
    }

    /// Network events (joins, remote buttons, changes).
    pub fn subscribe(&self) -> broadcast::Receiver<ZEvent> {
        match &self.inner {
            Inner::Mqtt(m) => m.subscribe(),
            Inner::Native(n) => n.events.subscribe(),
        }
    }

    /// All devices except the coordinator.
    pub fn devices(&self) -> Vec<Device> {
        match &self.inner {
            Inner::Mqtt(m) => m.devices(),
            Inner::Native(n) => n.devices(),
        }
    }

    /// A device by IEEE address or friendly name.
    pub fn device(&self, ieee_or_name: &str) -> Option<Device> {
        self.devices().into_iter().find(|d| d.ieee == ieee_or_name || d.name == ieee_or_name)
    }

    /// All groups, with members by device name.
    pub fn groups(&self) -> Vec<Group> {
        match &self.inner {
            Inner::Mqtt(m) => m.groups(),
            Inner::Native(n) => n.groups(),
        }
    }

    /// A group by ID.
    pub fn group(&self, id: u32) -> Option<Group> {
        self.groups().into_iter().find(|g| g.id == id)
    }

    /// The state a device last reported, by friendly name, in Zigbee2MQTT's
    /// terms (`state`, `brightness`, `color`, …).
    pub fn state(&self, name: &str) -> Option<Value> {
        match &self.inner {
            Inner::Mqtt(m) => m.state(name),
            Inner::Native(n) => n.state(name),
        }
    }

    /// Whether one of the lights `names` is on, as last reported.
    pub fn any_on(&self, names: &[String]) -> bool {
        names.iter().any(|n| self.state(n).is_some_and(|s| s["state"] == "ON"))
    }

    /// Seconds left in which new devices may join.
    pub fn permit_join_left(&self) -> u32 {
        match &self.inner {
            Inner::Mqtt(m) => m.permit_join_left(),
            Inner::Native(n) => n.net.permit_join_left(),
        }
    }

    /// Ask lights to report their state (for restoring it later).
    pub fn request_state(&self, names: &[String]) {
        match &self.inner {
            Inner::Mqtt(m) => m.request_state(names),
            Inner::Native(n) => n.request_state(names),
        }
    }

    /// Switch, dim or colour a device or group by name with a Zigbee2MQTT `set`
    /// payload. Sent in the background; `false` if it cannot be sent.
    pub fn set(&self, target: &str, payload: &impl Serialize) -> bool {
        match &self.inner {
            Inner::Mqtt(m) => m.set(target, payload),
            Inner::Native(n) => serde_json::to_value(payload).is_ok_and(|p| n.net.set(target, &p)),
        }
    }

    /// Whether changes for `target` are still being sent (prmp's own
    /// coordinator only; Zigbee2MQTT does not say).
    pub fn busy(&self, target: &str) -> bool {
        match &self.inner {
            Inner::Mqtt(_) => false,
            Inner::Native(n) => n.net.busy(target),
        }
    }

    /// As [`Z2m::set`], for a change following the music: sent at once and
    /// once (a late change is worse than a missed one); merged with the
    /// next one if the light is still busy.
    pub fn set_music(&self, target: &str, payload: &impl Serialize) -> bool {
        match &self.inner {
            Inner::Mqtt(m) => m.set(target, payload),
            Inner::Native(n) => {
                serde_json::to_value(payload).is_ok_and(|p| n.net.set_with(target, &p, prmp_zigbee::Delivery::Prompt))
            }
        }
    }

    /// A bridge request (`device/rename`, `group/add`, …); its answer's `data`.
    /// `timeout` applies to Zigbee2MQTT; prmp's own coordinator has its own.
    pub async fn request(&self, what: &str, payload: Value, timeout: Duration) -> Result<Value, RequestError> {
        match &self.inner {
            Inner::Mqtt(m) => m.request(what, payload, timeout).await,
            Inner::Native(n) => n.request(what, &payload).await,
        }
    }

    /// Let new devices join for `seconds` (0 stops).
    pub async fn permit_join(&self, seconds: u32) -> Result<(), RequestError> {
        match &self.inner {
            Inner::Mqtt(m) => m.permit_join(seconds).await,
            Inner::Native(n) => n.net.permit_join(seconds).await.map_err(crate::native::error),
        }
    }
}

/// How long to wait for Zigbee2MQTT's answer (binding a sleepy remote takes a while).
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

/// Apply one message to the shared state; the events it gives.
fn handle(shared: &Mutex<Shared>, rest: &str, v: Value) -> Vec<ZEvent> {
    let mut s = shared.lock().unwrap();
    let mut out = Vec::new();
    match rest {
        "bridge/devices" => {
            let devices = parse_devices(&v);
            // A renamed device keeps its state under the new name.
            for d in &devices {
                let old = s.devices.iter().find(|o| o.ieee == d.ieee && o.name != d.name).map(|o| o.name.clone());
                if let Some(st) = old.and_then(|o| s.states.remove(&o)) {
                    s.states.entry(d.name.clone()).or_insert(st);
                }
            }
            s.devices = devices;
            // Groups name members by address: parse them again.
            s.groups = parse_groups(&s.groups_raw, &s.devices);
            out.push(ZEvent::Changed);
        }
        "bridge/groups" => {
            s.groups = parse_groups(&v, &s.devices);
            s.groups_raw = v;
            out.push(ZEvent::Changed);
        }
        "bridge/event" => out.extend(parse_event(&v)),
        "bridge/info" => {
            // 1.x: permit_join + permit_join_timeout (s); 2.x: permit_join + permit_join_end (ms since the epoch).
            if v["permit_join"] == false {
                s.permit_until = None;
            } else if let Some(t) = v["permit_join_timeout"].as_u64() {
                s.permit_until = Some(Instant::now() + Duration::from_secs(t));
            } else if let Some(end) = v["permit_join_end"].as_u64() {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
                let left = Duration::from_millis(end).saturating_sub(now);
                s.permit_until = Some(Instant::now() + left);
            }
        }
        r if r.starts_with("bridge/response/") => {
            if let Some(tx) = v["transaction"].as_str()
                && let Some(p) = s.pending.remove(tx)
            {
                let _ = p.send(v);
            }
        }
        name if !name.starts_with("bridge") && !name.contains('/') && v.is_object() => {
            let mut v = v;
            if let Some(a) = v.as_object_mut().and_then(|o| o.remove("action"))
                && let Some(a) = a.as_str().filter(|a| !a.is_empty())
            {
                let ieee = s.devices.iter().find(|d| d.name == name).map(|d| d.ieee.clone()).unwrap_or_default();
                out.push(ZEvent::Action { name: name.to_string(), ieee, action: a.to_string(), group: false });
            }
            let entry = s.states.entry(name.to_string()).or_insert_with(|| json!({}));
            // Reports can be partial: merge.
            if let (Some(e), Some(n)) = (entry.as_object_mut(), v.as_object()) {
                for (k, val) in n {
                    e.insert(k.clone(), val.clone());
                }
            }
        }
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn devices_json() -> Value {
        json!([
            {"friendly_name": "Coordinator", "ieee_address": "0x00", "type": "Coordinator", "definition": null},
            {"friendly_name": "left", "ieee_address": "0x01", "type": "Router",
             "definition": {"vendor": "IKEA", "model": "LED1924G9", "description": "TRADFRI bulb E27 CWS",
               "exposes": [{"type": "light", "features": [{"name": "state"}, {"name": "brightness"},
                 {"type": "composite", "name": "color_xy", "property": "color"}]}, {"type": "numeric", "name": "linkquality"}]}},
            {"friendly_name": "desk", "ieee_address": "0x02", "type": "Router",
             "definition": {"vendor": "IKEA", "model": "LED1836G9", "exposes": [{"type": "light", "features": [{"name": "state"}, {"name": "brightness"}, {"name": "color_temp", "value_min": 250, "value_max": 454}]}]}},
            {"friendly_name": "plug", "ieee_address": "0x03", "type": "Router",
             "definition": {"vendor": "IKEA", "model": "E1603", "exposes": [{"type": "switch", "features": [{"name": "state"}]}]}},
            {"friendly_name": "remote", "ieee_address": "0x04", "type": "EndDevice", "power_source": "Battery",
             "definition": {"vendor": "IKEA", "model": "E1524/E1810", "exposes": [
               {"type": "numeric", "name": "battery"},
               {"type": "enum", "name": "action", "property": "action", "values": ["toggle", "arrow_left_click", "arrow_right_click"]}]}}
        ])
    }

    #[test]
    fn devices_groups_restore() {
        let d = parse_devices(&devices_json());
        assert_eq!(d.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["left", "desk", "plug", "remote"]);
        assert!(d[0].color && d[0].brightness && !d[1].color);
        assert_eq!(
            d.iter().map(|x| x.kind).collect::<Vec<_>>(),
            [Kind::Light, Kind::Light, Kind::Switch, Kind::Remote]
        );
        assert_eq!(d[1].color_temp, Some((250, 454)));
        assert!(d[3].battery && d[3].actions.contains(&"arrow_left_click".to_string()));
        assert!(!d[2].brightness && d[2].color_temp.is_none());
        assert_eq!(d[0].vendor.as_deref(), Some("IKEA"));
        let g = parse_groups(
            &json!([{"id": 3, "friendly_name": "living", "members": [{"ieee_address": "0x01", "endpoint": 1}, {"ieee_address": "0x01", "endpoint": 2}, {"ieee_address": "0x09"}]}]),
            &d,
        );
        assert_eq!(g, [Group { id: 3, name: "living".into(), members: vec!["left".into()] }]);
        let r = restore_payload(
            &json!({"state": "ON", "brightness": 120, "color_mode": "xy", "color": {"x": 0.3, "y": 0.4}}),
        )
        .unwrap();
        assert_eq!(r, json!({"state": "ON", "brightness": 120, "color": {"x": 0.3, "y": 0.4}, "transition": 1.5}));
        let r =
            restore_payload(&json!({"state": "ON", "brightness": 80, "color_mode": "color_temp", "color_temp": 370}))
                .unwrap();
        assert_eq!(r["color_temp"], 370);
        assert_eq!(
            restore_payload(&json!({"state": "OFF", "brightness": 80})).unwrap(),
            json!({"state": "OFF", "transition": 1.5})
        );
        assert!(restore_payload(&json!({"linkquality": 3})).is_none());
    }

    #[test]
    fn messages_and_events() {
        let sh = Mutex::new(Shared::default());
        assert_eq!(handle(&sh, "bridge/devices", devices_json()), [ZEvent::Changed]);
        let ev = handle(&sh, "remote", json!({"action": "arrow_left_click", "battery": 80}));
        assert_eq!(
            ev,
            [ZEvent::Action {
                name: "remote".into(),
                ieee: "0x04".into(),
                action: "arrow_left_click".into(),
                group: false
            }]
        );
        assert_eq!(sh.lock().unwrap().states["remote"], json!({"battery": 80}), "actions are not state");
        assert!(handle(&sh, "remote", json!({"action": ""})).is_empty());
        handle(&sh, "left", json!({"state": "ON", "brightness": 3}));
        handle(&sh, "left", json!({"brightness": 9}));
        assert_eq!(sh.lock().unwrap().states["left"], json!({"state": "ON", "brightness": 9}));
        let mut renamed = devices_json();
        renamed[1]["friendly_name"] = "Sofa".into();
        handle(&sh, "bridge/devices", renamed);
        assert_eq!(sh.lock().unwrap().states["Sofa"]["brightness"], 9, "state follows a rename");
        let joined = json!({"type": "device_interview", "data": {"friendly_name": "0x0a", "ieee_address": "0x0a", "status": "successful", "supported": true}});
        assert_eq!(
            handle(&sh, "bridge/event", joined),
            [ZEvent::Interview {
                name: "0x0a".into(),
                ieee: "0x0a".into(),
                status: "successful".into(),
                supported: Some(true)
            }]
        );
        // Answers go to the waiting request.
        let (tx, mut rx) = oneshot::channel();
        sh.lock().unwrap().pending.insert("prmp-1".into(), tx);
        handle(&sh, "bridge/response/device/rename", json!({"status": "ok", "data": {}, "transaction": "prmp-1"}));
        assert_eq!(rx.try_recv().unwrap()["status"], "ok");
        handle(&sh, "bridge/info", json!({"permit_join": true, "permit_join_timeout": 100}));
        assert!(sh.lock().unwrap().permit_until.is_some());
        handle(&sh, "bridge/info", json!({"permit_join": false}));
        assert!(sh.lock().unwrap().permit_until.is_none());
        assert!(valid_name("Living room lamp") && !valid_name("a/b") && !valid_name(" x") && !valid_name("0x1234"));
    }
}
