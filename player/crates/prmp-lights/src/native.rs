//! prmp's own Zigbee coordinator ([`prmp_zigbee`]) behind the same
//! interface as Zigbee2MQTT: its devices, groups and events in
//! Zigbee2MQTT's terms, and the bridge requests the lights code makes.

use crate::z2m::{COORDINATOR, Device, Group, Kind, RequestError, ZEvent};
use prmp_zigbee::net::{ieee_str, parse_ieee};
use prmp_zigbee::{Event, NetError, Network, Node, NodeKind};
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::sync::broadcast;

/// prmp's own coordinator, seen as Zigbee2MQTT (see [`Z2m::native`](crate::Z2m::native)).
pub struct Native {
    /// The network.
    pub net: Arc<Network>,
    /// Its events in Zigbee2MQTT's terms.
    pub events: broadcast::Sender<ZEvent>,
}

/// A network error as a request error.
pub fn error(e: NetError) -> RequestError {
    match e {
        NetError::NotConnected => RequestError::NotConnected,
        e => RequestError::Failed(e.to_string()),
    }
}

/// A node as a Zigbee2MQTT device.
pub fn device(n: &Node) -> Device {
    let kind = match n.kind() {
        NodeKind::Light => Kind::Light,
        NodeKind::Switch => Kind::Switch,
        NodeKind::Remote => Kind::Remote,
        NodeKind::Sensor => Kind::Sensor,
        NodeKind::Other => Kind::Other,
    };
    let light = kind == Kind::Light;
    Device {
        name: n.name.clone(),
        ieee: ieee_str(n.ieee),
        kind,
        vendor: n.manufacturer.clone(),
        model: n.model.clone(),
        description: None,
        color: light && n.color(),
        brightness: light && n.brightness(),
        color_temp: n.color_temp().filter(|_| light).map(|(a, b)| (a as u32, b as u32)),
        battery: !n.mains,
        actions: n.actions(),
        supported: true,
        interviewed: n.interviewed,
    }
}

fn convert(e: Event) -> Option<ZEvent> {
    Some(match e {
        Event::Changed | Event::Connected(_) => ZEvent::Changed,
        Event::Joined { ieee, name } => ZEvent::Joined { name, ieee: ieee_str(ieee) },
        Event::Interview { ieee, name, status } => ZEvent::Interview {
            name,
            ieee: ieee_str(ieee),
            status: status.to_string(),
            supported: (status == "successful").then_some(true),
        },
        Event::Left { ieee, name } => ZEvent::Left { name, ieee: ieee_str(ieee) },
        Event::Action { ieee, name, action, group } => ZEvent::Action { name, ieee: ieee_str(ieee), action, group },
        Event::PermitJoin { seconds } => ZEvent::PermitJoin { seconds },
        Event::Problem { target, what } => ZEvent::Problem { target, what },
    })
}

impl Native {
    /// Wraps `net` and spawns a task (on the current Tokio runtime) that turns
    /// its events into [`ZEvent`]s; events lost to a lagging receiver become one
    /// [`ZEvent::Changed`].
    pub fn new(net: Arc<Network>) -> Native {
        let (events, _) = broadcast::channel(64);
        let mut rx = net.subscribe();
        let tx = events.clone();
        tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(e) => {
                        if let Some(z) = convert(e) {
                            let _ = tx.send(z);
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        let _ = tx.send(ZEvent::Changed);
                    }
                    Err(_) => break,
                }
            }
        });
        Native { net, events }
    }

    /// All devices except the coordinator.
    pub fn devices(&self) -> Vec<Device> {
        self.net.nodes().iter().map(device).collect()
    }

    /// The groups, with members by device name.
    pub fn groups(&self) -> Vec<Group> {
        let nodes = self.net.nodes();
        self.net
            .groups()
            .into_iter()
            .map(|g| Group {
                id: g.id as u32,
                name: g.name,
                members: g
                    .members
                    .iter()
                    .filter_map(|m| nodes.iter().find(|n| n.ieee == *m).map(|n| n.name.clone()))
                    .collect(),
            })
            .collect()
    }

    /// The last known state of a device, by name, as Zigbee2MQTT reports it.
    pub fn state(&self, name: &str) -> Option<Value> {
        self.net.state(self.net.node_by_name(name)?.ieee)
    }

    /// Ask the devices `names` to report their state (in the background).
    pub fn request_state(&self, names: &[String]) {
        let ieees: Vec<u64> = names.iter().filter_map(|n| self.net.node_by_name(n)).map(|n| n.ieee).collect();
        self.net.request_state(&ieees);
    }

    fn node(&self, name_or_ieee: &str) -> Result<Node, RequestError> {
        parse_ieee(name_or_ieee)
            .and_then(|i| self.net.node(i))
            .or_else(|| self.net.node_by_name(name_or_ieee))
            .ok_or_else(|| RequestError::Failed(format!("no device {name_or_ieee}")))
    }

    fn group_id(&self, name: &str) -> Result<u16, RequestError> {
        self.net
            .groups()
            .iter()
            .find(|g| g.name == name || g.id.to_string() == name)
            .map(|g| g.id)
            .ok_or_else(|| RequestError::Failed(format!("no group {name}")))
    }

    /// The Zigbee2MQTT bridge requests that prmp makes.
    pub async fn request(&self, what: &str, p: &Value) -> Result<Value, RequestError> {
        let s = |k: &str| {
            p[k].as_str().map(str::to_string).ok_or_else(|| RequestError::Failed(format!("{what}: {k} missing")))
        };
        let e = error;
        match what {
            "device/rename" => {
                let n = self.node(&s("from")?)?;
                self.net.rename(n.ieee, &s("to")?).map_err(e)?;
            }
            "device/remove" => {
                let n = self.node(&s("id")?)?;
                self.net.remove(n.ieee, p["force"].as_bool().unwrap_or(false)).await.map_err(e)?;
            }
            "device/bind" | "device/unbind" => {
                let n = self.node(&s("from")?)?;
                let to = s("to")?;
                // As in Zigbee2MQTT: "Coordinator" is the stick, else a group.
                if to == COORDINATOR {
                    self.net.bind_to_us(n.ieee, what == "device/bind").await.map_err(e)?;
                } else {
                    let g = self.group_id(&to)?;
                    self.net.bind(n.ieee, g, what == "device/bind").await.map_err(e)?;
                }
            }
            "group/add" => {
                let name = s("friendly_name")?;
                let id = self.net.add_group(&name).map_err(e)?;
                return Ok(json!({"id": id, "friendly_name": name}));
            }
            "group/rename" => {
                let g = self.group_id(&s("from")?)?;
                self.net.rename_group(g, &s("to")?).map_err(e)?;
            }
            "group/remove" => {
                let g = self.group_id(&s("id")?)?;
                self.net.remove_group(g).await.map_err(e)?;
            }
            "group/members/add" | "group/members/remove" => {
                let g = self.group_id(&s("group")?)?;
                let n = self.node(&s("device")?)?;
                self.net.group_member(g, n.ieee, what == "group/members/add").await.map_err(e)?;
            }
            _ => return Err(RequestError::Failed(format!("{what} is not supported"))),
        }
        Ok(json!({}))
    }
}
