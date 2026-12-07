//! Zigbee2MQTT over a local MQTT broker: the list of lights and groups,
//! their last reported state (to restore it), and `set` commands.
//!
//! Zigbee2MQTT publishes `<base>/bridge/devices` and `<base>/bridge/groups`
//! (retained) and each device's state on `<base>/<name>`; it takes commands
//! on `<base>/<name>/set`.

use rumqttc::{AsyncClient, Event, MqttOptions, Packet, QoS};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct MqttConfig {
    pub host: String,
    pub port: u16,
    pub base_topic: String,
    pub username: Option<String>,
    pub password: Option<String>,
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

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Device {
    pub name: String,
    pub ieee: String,
    pub vendor: Option<String>,
    pub model: Option<String>,
    pub description: Option<String>,
    /// It takes colours (xy or hue/saturation).
    pub color: bool,
    pub brightness: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Group {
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
}

pub struct Z2m {
    client: AsyncClient,
    base: String,
    shared: Arc<Mutex<Shared>>,
}

/// Lights among the devices of `bridge/devices`.
pub fn parse_devices(v: &Value) -> Vec<Device> {
    let Some(list) = v.as_array() else { return vec![] };
    let mut out = Vec::new();
    for d in list {
        let Some(def) = d.get("definition").filter(|x| x.is_object()) else { continue };
        let exposes = def["exposes"].as_array().cloned().unwrap_or_default();
        let Some(light) = exposes.iter().find(|e| e["type"] == "light") else { continue };
        let features: Vec<&str> = light["features"]
            .as_array()
            .map(|f| f.iter().filter_map(|x| x["name"].as_str().or(x["property"].as_str())).collect())
            .unwrap_or_default();
        let s = |k: &str| d[k].as_str().or(def[k].as_str()).map(str::to_string);
        out.push(Device {
            name: s("friendly_name").unwrap_or_default(),
            ieee: s("ieee_address").unwrap_or_default(),
            vendor: def["vendor"].as_str().map(str::to_string),
            model: def["model"].as_str().map(str::to_string),
            description: def["description"].as_str().map(str::to_string),
            color: features.iter().any(|f| *f == "color_xy" || *f == "color_hs" || *f == "color"),
            brightness: features.contains(&"brightness"),
        });
    }
    out
}

pub fn parse_groups(v: &Value, devices: &[Device]) -> Vec<Group> {
    let by_ieee: HashMap<&str, &str> = devices.iter().map(|d| (d.ieee.as_str(), d.name.as_str())).collect();
    v.as_array()
        .map(|l| {
            l.iter()
                .filter_map(|g| {
                    Some(Group {
                        name: g["friendly_name"].as_str()?.to_string(),
                        members: g["members"]
                            .as_array()
                            .map(|m| {
                                m.iter()
                                    .filter_map(|x| by_ieee.get(x["ieee_address"].as_str()?).map(|n| n.to_string()))
                                    .collect()
                            })
                            .unwrap_or_default(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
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

impl Z2m {
    /// Connect (and keep reconnecting) to the broker.
    pub fn start(cfg: &MqttConfig) -> Arc<Z2m> {
        let mut o = MqttOptions::new(&cfg.client_id, &cfg.host, cfg.port);
        o.set_keep_alive(Duration::from_secs(20));
        o.set_max_packet_size(4 << 20, 64 << 10);
        if let (Some(u), Some(p)) = (&cfg.username, &cfg.password) {
            o.set_credentials(u, p);
        }
        let (client, mut events) = AsyncClient::new(o, 256);
        let shared = Arc::new(Mutex::new(Shared::default()));
        let z = Arc::new(Z2m {
            client: client.clone(),
            base: cfg.base_topic.trim_end_matches('/').to_string(),
            shared: shared.clone(),
        });
        let base = z.base.clone();
        tokio::spawn(async move {
            let mut warned = false;
            loop {
                match events.poll().await {
                    Ok(Event::Incoming(Packet::ConnAck(_))) => {
                        tracing::info!("lights: connected to the MQTT broker");
                        warned = false;
                        shared.lock().unwrap().connected = true;
                        for t in ["bridge/devices", "bridge/groups", "+"] {
                            let _ = client.subscribe(format!("{base}/{t}"), QoS::AtMostOnce).await;
                        }
                    }
                    Ok(Event::Incoming(Packet::Publish(p))) => {
                        let Ok(v) = serde_json::from_slice::<Value>(&p.payload) else { continue };
                        let Some(rest) = p.topic.strip_prefix(&base).and_then(|r| r.strip_prefix('/')) else {
                            continue;
                        };
                        let mut s = shared.lock().unwrap();
                        match rest {
                            "bridge/devices" => {
                                s.devices = parse_devices(&v);
                                // Groups name members by address: parse them again.
                                s.groups = parse_groups(&s.groups_raw, &s.devices);
                            }
                            "bridge/groups" => {
                                s.groups = parse_groups(&v, &s.devices);
                                s.groups_raw = v;
                            }
                            name if !name.starts_with("bridge") && v.is_object() => {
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

    pub fn connected(&self) -> bool {
        self.shared.lock().unwrap().connected
    }

    pub fn devices(&self) -> Vec<Device> {
        self.shared.lock().unwrap().devices.clone()
    }

    pub fn groups(&self) -> Vec<Group> {
        self.shared.lock().unwrap().groups.clone()
    }

    pub fn state(&self, name: &str) -> Option<Value> {
        self.shared.lock().unwrap().states.get(name).cloned()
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

    pub fn set(&self, target: &str, payload: &impl Serialize) -> bool {
        let Ok(body) = serde_json::to_vec(payload) else { return false };
        self.client.try_publish(format!("{}/{target}/set", self.base), QoS::AtMostOnce, false, body).is_ok()
    }

    /// Let new devices join the Zigbee network for `seconds` (0 stops).
    pub fn permit_join(&self, seconds: u32) -> bool {
        let p = json!({"value": seconds > 0, "time": seconds});
        self.client
            .try_publish(format!("{}/bridge/request/permit_join", self.base), QoS::AtLeastOnce, false, p.to_string())
            .is_ok()
    }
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
             "definition": {"vendor": "IKEA", "model": "LED1836G9", "exposes": [{"type": "light", "features": [{"name": "state"}, {"name": "brightness"}, {"name": "color_temp"}]}]}},
            {"friendly_name": "plug", "ieee_address": "0x03", "type": "Router",
             "definition": {"vendor": "IKEA", "model": "E1603", "exposes": [{"type": "switch", "features": [{"name": "state"}]}]}}
        ])
    }

    #[test]
    fn devices_groups_restore() {
        let d = parse_devices(&devices_json());
        assert_eq!(d.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["left", "desk"]);
        assert!(d[0].color && d[0].brightness && !d[1].color);
        assert_eq!(d[0].vendor.as_deref(), Some("IKEA"));
        let g = parse_groups(
            &json!([{"friendly_name": "living", "members": [{"ieee_address": "0x01", "endpoint": 1}, {"ieee_address": "0x09"}]}]),
            &d,
        );
        assert_eq!(g, [Group { name: "living".into(), members: vec!["left".into()] }]);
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
}
