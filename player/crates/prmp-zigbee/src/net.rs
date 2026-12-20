//! The Zigbee network as prmp needs it: formed by the stick on first use
//! (its key and parameters kept in a store file), devices that join and
//! are interviewed (endpoints, clusters, maker and model), lights switched,
//! dimmed and coloured one by one or as Zigbee groups, remotes bound to
//! groups, and remote buttons reported as actions.

use crate::diag::{Diag, Problem};
use crate::link::{Link, LinkError};
use crate::proto::{self, Addr, ApsRequest, Indication, param, state};
use crate::zcl::{self, BindDst, Endpoint, attr, cluster, zdo};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, mpsc, oneshot};

/// Waiting for a device's answer (a sleepy one may take a while).
const ANSWER_TIMEOUT: Duration = Duration::from_secs(10);
/// Waiting for the stick's confirm of a sent frame.
const DELIVERY_TIMEOUT: Duration = Duration::from_secs(12);
/// The stick resets its network if not told it is watched within this.
const WATCHDOG_TTL: u32 = 600;
const WATCHDOG_EVERY: Duration = Duration::from_secs(240);
/// Endpoint of the coordinator for HA frames.
const OUR_EP: u8 = 1;

/// The store's version. 1 (or none): networks formed by prmp 0.6.2 and
/// earlier, which on a ConBee III may run with settings that keep devices
/// from joining; they are formed afresh, with the same parameters, once.
const STORE_VERSION: u32 = 2;

/// The current stable ConBee III firmware (dresden elektronik, 2025).
const CONBEE_III_CURRENT: u32 = 0x2655_0900;

/// The platform byte of a ConBee III's firmware version.
const PLATFORM_CONBEE_III: u8 = 0x09;

/// The default trust centre link key of Zigbee 3.0 / HA ("ZigBeeAlliance09").
const TC_LINK_KEY: &[u8; 16] = b"ZigBeeAlliance09";

/// Simple descriptor of our endpoint: home automation, configuration tool;
/// the clusters lights and remotes talk to.
fn endpoint_descriptor() -> Vec<u8> {
    let inputs: [u16; 3] = [cluster::BASIC, 0x0003, cluster::ON_OFF];
    let outputs: [u16; 7] = [cluster::BASIC, 0x0003, 0x0004, 0x0005, cluster::ON_OFF, cluster::LEVEL, cluster::COLOR];
    let mut d = vec![OUR_EP];
    d.extend_from_slice(&zcl::PROFILE_HA.to_le_bytes());
    d.extend_from_slice(&0x0005u16.to_le_bytes());
    d.push(0);
    d.push(inputs.len() as u8);
    inputs.iter().for_each(|c| d.extend_from_slice(&c.to_le_bytes()));
    d.push(outputs.len() as u8);
    outputs.iter().for_each(|c| d.extend_from_slice(&c.to_le_bytes()));
    d
}

/// Settings for [`Network::start`] and [`Network::new`].
#[derive(Debug, Clone)]
pub struct Config {
    /// The serial device (resolved, e.g. /dev/ttyUSB0).
    pub device: PathBuf,
    /// Channel for a new network (11–26).
    pub channel: u8,
    /// Where the network and its devices are kept.
    pub store: PathBuf,
    /// Log every frame (debug level).
    pub log_frames: bool,
}

/// The parameters prmp formed its network with, kept in the store file.
/// The key is secret: whoever has it can read and send the network's
/// frames.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NetParams {
    /// PAN ID (random, 0x0001–0xFFEF).
    pub pan_id: u16,
    /// Extended PAN ID (random, non-zero).
    pub ext_pan_id: u64,
    /// Radio channel (11–26).
    pub channel: u8,
    /// Network key, hex.
    pub key: String,
}

impl NetParams {
    fn generate(channel: u8) -> NetParams {
        use rand::Rng;
        let mut r = rand::rng();
        let key: [u8; 16] = r.random();
        NetParams {
            pan_id: r.random_range(0x0001..0xFFF0),
            ext_pan_id: r.random_range(1..u64::MAX),
            channel: channel.clamp(11, 26),
            key: key.iter().map(|b| format!("{b:02x}")).collect(),
        }
    }

    fn key_bytes(&self) -> [u8; 16] {
        let mut k = [0u8; 16];
        for (i, b) in k.iter_mut().enumerate() {
            *b = u8::from_str_radix(self.key.get(2 * i..2 * i + 2).unwrap_or("00"), 16).unwrap_or(0);
        }
        k
    }
}

/// What a device is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    /// Takes on/off and brightness or colour commands.
    Light,
    /// Takes on/off only (a plug or relay).
    Switch,
    /// Sends on/off, brightness or scene commands.
    Remote,
    /// Reports temperature, humidity, occupancy, illuminance or an alarm zone.
    Sensor,
    /// None of these; also a device whose interview has not finished.
    Other,
}

/// A paired device, as kept in the store file.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Node {
    /// IEEE (MAC) address; identifies the device for good.
    pub ieee: u64,
    /// Short network address; may change when the device rejoins.
    pub nwk: u16,
    /// Unique among devices and groups; at first [`ieee_str`] of the address.
    pub name: String,
    /// Endpoints and clusters, from the interview.
    #[serde(default)]
    pub endpoints: Vec<Endpoint>,
    /// From the Basic cluster, if the device answered.
    #[serde(default)]
    pub manufacturer: Option<String>,
    /// From the Basic cluster, if the device answered.
    #[serde(default)]
    pub model: Option<String>,
    /// Mains-powered, as its announcement says (such devices stay awake).
    #[serde(default)]
    pub mains: bool,
    /// The interview finished. Unfinished ones are tried again on each
    /// connection and when the device announces itself.
    #[serde(default)]
    pub interviewed: bool,
    /// Colour capabilities (bits of [`zcl::caps`]), if the light reported them.
    #[serde(default)]
    pub color_caps: Option<u16>,
    /// Colour temperature range in mireds (lowest, highest), if the light
    /// reported a valid one.
    #[serde(default)]
    pub ct_range: Option<(u16, u16)>,
}

/// An IEEE address as `0x` and 16 lower-case hex digits.
pub fn ieee_str(ieee: u64) -> String {
    format!("0x{ieee:016x}")
}

/// The reverse of [`ieee_str`]; the `0x` is required. `None` if not hex or
/// longer than 64 bits.
pub fn parse_ieee(s: &str) -> Option<u64> {
    u64::from_str_radix(s.strip_prefix("0x")?, 16).ok()
}

impl Node {
    fn new(ieee: u64, nwk: u16) -> Node {
        Node {
            ieee,
            nwk,
            name: ieee_str(ieee),
            endpoints: vec![],
            manufacturer: None,
            model: None,
            mains: false,
            interviewed: false,
            color_caps: None,
            ct_range: None,
        }
    }

    fn ha(&self) -> impl Iterator<Item = &Endpoint> {
        // Green Power (0xA1E0) and other profiles are not for us.
        self.endpoints.iter().filter(|e| e.profile == zcl::PROFILE_HA || e.profile == 0xC05E)
    }

    /// A home-automation endpoint takes cluster `c` (server side).
    pub fn has_input(&self, c: u16) -> bool {
        self.ha().any(|e| e.inputs.contains(&c))
    }

    /// A home-automation endpoint sends cluster `c` (client side, as remotes
    /// do).
    pub fn has_output(&self, c: u16) -> bool {
        self.ha().any(|e| e.outputs.contains(&c))
    }

    /// The endpoint that takes light commands.
    pub fn light_ep(&self) -> Option<u8> {
        let wanted = [cluster::COLOR, cluster::LEVEL, cluster::ON_OFF];
        wanted.iter().find_map(|c| self.ha().find(|e| e.inputs.contains(c)).map(|e| e.id))
    }

    /// What the device is, from its clusters (see [`NodeKind`]).
    pub fn kind(&self) -> NodeKind {
        if self.has_input(cluster::ON_OFF) && (self.has_input(cluster::LEVEL) || self.has_input(cluster::COLOR)) {
            NodeKind::Light
        } else if self.has_input(cluster::ON_OFF) {
            NodeKind::Switch
        } else if self.has_output(cluster::ON_OFF)
            || self.has_output(cluster::LEVEL)
            || self.has_output(cluster::SCENES)
        {
            NodeKind::Remote
        } else if [cluster::TEMPERATURE, cluster::HUMIDITY, cluster::OCCUPANCY, cluster::ILLUMINANCE, cluster::IAS_ZONE]
            .iter()
            .any(|&c| self.has_input(c))
        {
            NodeKind::Sensor
        } else {
            NodeKind::Other
        }
    }

    /// Takes colours (xy or hue and saturation). True while the capabilities
    /// are not known.
    pub fn color(&self) -> bool {
        self.has_input(cluster::COLOR) && self.color_caps.is_none_or(|c| c & (zcl::caps::XY | zcl::caps::HUE_SAT) != 0)
    }

    /// Takes brightness (the level cluster).
    pub fn brightness(&self) -> bool {
        self.has_input(cluster::LEVEL)
    }

    /// The colour temperature range in mireds, if the light takes colour
    /// temperature; (153, 500) when it did not report one.
    pub fn color_temp(&self) -> Option<(u16, u16)> {
        if !self.has_input(cluster::COLOR) || self.color_caps.is_some_and(|c| c & zcl::caps::COLOR_TEMP == 0) {
            return None;
        }
        Some(self.ct_range.unwrap_or((153, 500)))
    }

    /// The actions a remote can send, as Zigbee2MQTT names them; empty for
    /// other devices.
    pub fn actions(&self) -> Vec<String> {
        if self.kind() != NodeKind::Remote {
            return vec![];
        }
        let outs: Vec<u16> = self.ha().flat_map(|e| e.outputs.iter().copied()).collect();
        zcl::actions_of(&outs)
    }
}

/// A Zigbee group, as kept in the store file.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GroupRec {
    /// Group ID (1–0xFFEF).
    pub id: u16,
    /// Unique among devices and groups.
    pub name: String,
    /// IEEE addresses of the devices added with [`Network::group_member`].
    #[serde(default)]
    pub members: Vec<u64>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Store {
    /// Format and history of the store; see `STORE_VERSION`.
    #[serde(default)]
    version: u32,
    #[serde(default)]
    network: Option<NetParams>,
    #[serde(default)]
    nodes: Vec<Node>,
    #[serde(default)]
    groups: Vec<GroupRec>,
}

/// Something that happened on the network.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Devices or groups changed.
    Changed,
    /// A device not seen before announced itself.
    Joined {
        /// IEEE address.
        ieee: u64,
        /// Its name (at first [`ieee_str`] of the address).
        name: String,
    },
    /// `status`: started, successful or failed.
    Interview {
        /// IEEE address.
        ieee: u64,
        /// Device name.
        name: String,
        /// `"started"`, `"successful"` or `"failed"`.
        status: &'static str,
    },
    /// A device was removed with [`Network::remove`].
    Left {
        /// IEEE address.
        ieee: u64,
        /// The name it had.
        name: String,
    },
    /// A remote's button was pressed, held or released.
    Action {
        /// IEEE address; 0 if the sender is not a known device.
        ieee: u64,
        /// Device name; for an unknown sender its short address as `0x….`
        name: String,
        /// As Zigbee2MQTT names it (for example `toggle`,
        /// `brightness_up_click`; see [`zcl::actions_of`]).
        action: String,
        /// Sent to a group (the remote is bound to one), not to us: the
        /// group's lights have acted on it already.
        group: bool,
    },
    /// Joining was opened or closed.
    PermitJoin {
        /// How long devices may join (0: closed; at most 254).
        seconds: u32,
    },
    /// The stick's network came up (true) or the stick went (false).
    Connected(bool),
    /// A frame was not delivered, or only slowly; the stick disconnected.
    Problem {
        /// A device or group name, or `stick`.
        target: String,
        /// What happened, in words for the user.
        what: String,
    },
}

/// Errors from [`Network`] operations.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum NetError {
    /// No stick, or its network is not up yet.
    #[error("the Zigbee stick is not connected")]
    NotConnected,
    /// No such device, group or light; says which.
    #[error("no such {0}")]
    NotFound(&'static str),
    /// The stick failed a command or a frame.
    #[error("{0}")]
    Link(#[from] LinkError),
    /// Anything else: the device refused or did not answer properly, a name is
    /// taken. The text is for the user.
    #[error("{0}")]
    Failed(String),
}

impl NetError {
    /// A stable key for statistics (see [`crate::diag::kind`]).
    pub fn kind(&self) -> &'static str {
        match self {
            NetError::NotConnected => "disconnected",
            NetError::NotFound(_) => "unknown_target",
            NetError::Link(e) => crate::diag::kind(e).0,
            NetError::Failed(_) => "failed",
        }
    }
}

type Key = (u16, u16, u8);

/// The Zigbee network on one deCONZ stick, shared as `Arc<Network>`.
///
/// Every method may be called from any thread. Async methods, and those
/// that send in the background ([`Network::set`],
/// [`Network::request_state`]), need a Tokio runtime. Methods that change
/// devices or groups write the store file at once (blocking; atomically,
/// mode 0600, as it holds the network key) and send [`Event::Changed`].
/// Events go to every [`Network::subscribe`]r; one that falls more than 64
/// events behind loses the oldest.
pub struct Network {
    cfg: Config,
    store: Mutex<Store>,
    states: Mutex<HashMap<u64, Value>>,
    link: Mutex<Option<Arc<Link>>>,
    events: broadcast::Sender<Event>,
    waiting: Mutex<HashMap<Key, oneshot::Sender<Vec<u8>>>>,
    tsn: AtomicU8,
    permit_until: Mutex<Option<Instant>>,
    coordinator: Mutex<u64>,
    interviewing: Mutex<HashSet<u64>>,
    diag: Arc<Diag>,
    /// Per light or group: changes waiting for the one being sent.
    lanes: Lanes,
    /// The store exists but could not be read: Zigbee stays off and the
    /// file is not written, so that neither it nor the stick's network
    /// (with every paired device) is replaced by a new one.
    frozen: bool,
}

/// How a change is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// The device acknowledges each frame (APS); the stick repeats it if
    /// need be, which can take a second or more. For changes that must
    /// arrive.
    Acknowledged,
    /// Sent once with the radio's own acknowledgement and repeats (MAC),
    /// confirmed within milliseconds; a frame that does not arrive is not
    /// sent again later. For music, where a late change is worse than a
    /// missed one.
    Prompt,
}

type Lanes = Arc<Mutex<HashMap<String, Lane>>>;

#[derive(Default)]
struct Lane {
    /// Changes still to send after the current one: the payload (merged
    /// with later changes while waiting), how, and its frames.
    queue: std::collections::VecDeque<(Value, Delivery, SetJob)>,
}

/// A change merged into one still waiting: later values win; brightness
/// or colour after "off" switch on again.
fn merge_set(old: &Value, new: &Value) -> Option<Value> {
    let (Some(o), Some(n)) = (old.as_object(), new.as_object()) else { return None };
    // Toggles and relative changes do not add up into one change.
    let toggles = |m: &serde_json::Map<String, Value>| {
        m.get("state").and_then(Value::as_str) == Some("TOGGLE")
            || m.contains_key("brightness_step")
            || m.contains_key("brightness_move")
    };
    // A colour set while off stays a change of its own.
    if toggles(o) || toggles(n) || o.contains_key("while_off") || n.contains_key("while_off") {
        return None;
    }
    let mut m = o.clone();
    let lights = ["brightness", "color", "color_temp"].iter().any(|k| n.contains_key(*k));
    if lights && !n.contains_key("state") && m.get("state").and_then(Value::as_str) == Some("OFF") {
        m.remove("state");
    }
    if n.get("state").and_then(Value::as_str) == Some("OFF") {
        m.clear();
    }
    if n.contains_key("color") {
        m.remove("color_temp");
    } else if n.contains_key("color_temp") {
        m.remove("color");
    }
    for (k, v) in n {
        m.insert(k.clone(), v.clone());
    }
    Some(Value::Object(m))
}

impl Network {
    /// Load the store and keep (re)connecting to the stick.
    pub fn start(cfg: Config) -> Arc<Network> {
        let net = Network::new(cfg);
        if net.frozen {
            return net;
        }
        let n = net.clone();
        tokio::spawn(async move {
            let mut warned = false;
            loop {
                match crate::serial::open_port(&n.cfg.device) {
                    Ok((r, w)) => {
                        warned = false;
                        if let Err(e) = n.clone().session(r, w).await {
                            tracing::warn!("zigbee: {e}");
                        }
                    }
                    Err(e) if !warned => {
                        tracing::warn!("zigbee: cannot open {}: {e}; retrying", n.cfg.device.display());
                        warned = true;
                    }
                    Err(_) => {}
                }
                tokio::time::sleep(Duration::from_secs(10)).await;
            }
        });
        net
    }

    /// Without a connection (tests start sessions themselves).
    pub fn new(cfg: Config) -> Arc<Network> {
        let read = std::fs::read(&cfg.store)
            .map_err(|e| e.to_string())
            .and_then(|b| serde_json::from_slice::<Store>(&b).map_err(|e| e.to_string()));
        let (store, frozen) = match read {
            Ok(s) => (s, false),
            Err(_) if !cfg.store.exists() => (Store::default(), false),
            Err(e) => {
                tracing::error!(
                    "zigbee: {} is unreadable ({e}); Zigbee stays off so that the stick's network and its \
                     devices are kept. Repair the file, or delete it to start a new network (every device \
                     must then be paired again), and restart prmpd",
                    cfg.store.display()
                );
                (Store::default(), true)
            }
        };
        let (events, _) = broadcast::channel(64);
        Arc::new(Network {
            cfg,
            store: Mutex::new(store),
            states: Mutex::default(),
            link: Mutex::new(None),
            events,
            waiting: Mutex::default(),
            tsn: AtomicU8::new(1),
            permit_until: Mutex::new(None),
            coordinator: Mutex::new(0),
            interviewing: Mutex::default(),
            diag: Arc::default(),
            lanes: Arc::default(),
            frozen,
        })
    }

    /// Run one connection to the stick until it ends.
    pub async fn session<R, W>(self: Arc<Self>, r: R, w: W) -> Result<(), NetError>
    where
        R: std::io::Read + Send + 'static,
        W: std::io::Write + Send + 'static,
    {
        let (ind_tx, mut ind_rx) = mpsc::unbounded_channel();
        let link = Link::start(r, w, self.cfg.log_frames, ind_tx);
        {
            let n = self.clone();
            tokio::spawn(async move {
                while let Some(i) = ind_rx.recv().await {
                    n.on_indication(i);
                }
            });
        }
        let r = self.clone().bring_up(&link).await;
        if let Err(e) = r {
            link.close();
            return Err(e);
        }
        *self.link.lock().unwrap() = Some(link.clone());
        self.diag.connection(true);
        let _ = self.events.send(Event::Connected(true));
        // Devices that did not finish their interview: try again.
        let pending: Vec<u64> =
            self.store.lock().unwrap().nodes.iter().filter(|n| !n.interviewed).map(|n| n.ieee).collect();
        for ieee in pending {
            self.clone().interview(ieee);
        }
        loop {
            tokio::select! {
                _ = link.closed() => break,
                _ = tokio::time::sleep(WATCHDOG_EVERY) => {
                    let _ = link.write_param(param::WATCHDOG_TTL, &WATCHDOG_TTL.to_le_bytes()).await;
                }
            }
        }
        *self.link.lock().unwrap() = None;
        if let Some(p) = self.diag.connection(false) {
            self.problem(p);
        }
        let _ = self.events.send(Event::Connected(false));
        tracing::warn!("zigbee: the stick is gone");
        Ok(())
    }

    /// Start the stick's network: ours if it already runs, else formed
    /// from the stored (or new) parameters.
    async fn bring_up(self: Arc<Self>, link: &Arc<Link>) -> Result<(), NetError> {
        if self.frozen {
            return Err(NetError::Failed("the Zigbee store is unreadable; the network is left alone".into()));
        }
        let version = link.version().await?;
        let mac = link.read_param(param::MAC_ADDRESS, &[]).await?;
        let mac = u64::from_le_bytes(mac.get(..8).and_then(|b| b.try_into().ok()).ok_or(LinkError::Malformed)?);
        *self.coordinator.lock().unwrap() = mac;
        let protocol = link.read_param(param::PROTOCOL_VERSION, &[]).await.ok();
        tracing::info!(
            "zigbee: stick {} firmware 0x{version:08x}{}",
            ieee_str(mac),
            protocol
                .and_then(|p| p.get(..2).map(|b| format!(", protocol 0x{:04x}", u16::from_le_bytes([b[0], b[1]]))))
                .unwrap_or_default()
        );
        let _ = link.write_param(param::WATCHDOG_TTL, &WATCHDOG_TTL.to_le_bytes()).await;
        // The second byte of the version names the stick (0x09: ConBee III).
        let conbee3 = (version >> 8) as u8 == PLATFORM_CONBEE_III;
        if conbee3 && version >> 16 < CONBEE_III_CURRENT >> 16 {
            tracing::warn!(
                "zigbee: ConBee III firmware 0x{version:08x} is older than 0x{CONBEE_III_CURRENT:08x}, \
                 whose changes include fixes for failed joins; if devices do not join, update the \
                 stick's firmware (GCFFlasher, see INSTALL.md)"
            );
        }
        self.configure_endpoint(link).await;
        // The well-known trust centre link key: joining devices get the
        // network key encrypted with it. Without it in the stick's key
        // table, bulbs associate but never receive the key and keep
        // searching. Written on every start (it can change while running).
        let mut lk = mac.to_le_bytes().to_vec();
        lk.extend_from_slice(TC_LINK_KEY);
        if let Err(e) = link.write_param(param::LINK_KEY, &lk).await {
            tracing::warn!("zigbee: cannot set the trust centre link key: {e}");
        }
        let (params, migrate) = {
            let mut s = self.store.lock().unwrap();
            let migrate = s.version < STORE_VERSION && s.network.is_some();
            if s.network.is_none() {
                s.network = Some(NetParams::generate(self.cfg.channel));
                tracing::info!("zigbee: new network parameters");
            }
            // Another channel in the configuration: move there while no
            // device is paired (paired ones would have to join again).
            let want = self.cfg.channel.clamp(11, 26);
            let paired = !s.nodes.is_empty();
            if let Some(n) = s.network.as_mut().filter(|n| n.channel != want) {
                if paired {
                    tracing::warn!(
                        "zigbee: the network stays on channel {} (configured: {want}) while devices are paired; \
                         remove them to move it",
                        n.channel
                    );
                } else {
                    tracing::info!("zigbee: moving the network from channel {} to {want}", n.channel);
                    n.channel = want;
                }
            }
            (s.network.clone().unwrap(), migrate)
        };
        self.save();
        let running = link.device_state().await? & state::NETWORK_MASK == state::CONNECTED;
        if running {
            let pan = link.read_param(param::NWK_PANID, &[]).await.ok();
            let ext = link.read_param(param::APS_EXTENDED_PANID, &[]).await.ok();
            let ch = link.read_param(param::CURRENT_CHANNEL, &[]).await.ok();
            let same = pan.as_deref().and_then(|b| b.get(..2)) == Some(&params.pan_id.to_le_bytes()[..])
                && ext.as_deref().and_then(|b| b.get(..8)) == Some(&params.ext_pan_id.to_le_bytes()[..])
                && ch.as_deref().and_then(|b| b.first()) == Some(&params.channel);
            // Our network, but is the stick its coordinator with our key?
            let nwk = link.read_param(param::NWK_ADDRESS, &[]).await.ok();
            let coord = link.read_param(param::APS_DESIGNED_COORDINATOR, &[]).await.ok();
            let key = link.read_param(param::NETWORK_KEY, &[0]).await.ok();
            let sec = link.read_param(param::SECURITY_MODE, &[]).await.ok();
            tracing::info!(
                "zigbee: stick address {}, coordinator {}, security mode {}, network key {}",
                nwk.as_deref()
                    .and_then(|b| b.get(..2))
                    .map_or("?".into(), |b| format!("0x{:04x}", u16::from_le_bytes([b[0], b[1]]))),
                coord.as_deref().and_then(|b| b.first()).map_or("?".into(), |b| b.to_string()),
                sec.as_deref().and_then(|b| b.first()).map_or("?".into(), |b| b.to_string()),
                match &key {
                    None => "unreadable",
                    Some(k) if k.windows(16).any(|w| w == params.key_bytes()) => "ours",
                    Some(_) => "different",
                }
            );
            let sound = nwk.as_deref().and_then(|b| b.get(..2)).is_none_or(|b| b == [0, 0])
                && coord.as_deref().and_then(|b| b.first()).is_none_or(|&b| b == 1)
                && key.as_deref().is_none_or(|k| k.windows(16).any(|w| w == params.key_bytes()));
            if same && sound && !migrate {
                tracing::info!("zigbee: network up (channel {}, PAN 0x{:04x})", params.channel, params.pan_id);
                self.mark_current();
                return Ok(());
            }
            if !same {
                tracing::info!("zigbee: the stick runs another network; switching to ours");
            } else if !sound {
                tracing::info!("zigbee: the stick's network settings are off; forming it afresh");
            } else {
                tracing::info!("zigbee: forming the network afresh once (settings of an earlier prmp)");
            }
        }
        tracing::info!("zigbee: starting the network (channel {}, PAN 0x{:04x})", params.channel, params.pan_id);
        link.change_network_state(state::OFFLINE).await?;
        wait_state(link, state::OFFLINE, Duration::from_secs(10)).await?;
        link.write_param(param::APS_DESIGNED_COORDINATOR, &[1]).await?;
        link.write_param(param::NWK_PANID, &params.pan_id.to_le_bytes()).await?;
        link.write_param(param::APS_EXTENDED_PANID, &params.ext_pan_id.to_le_bytes()).await?;
        let optional: [(u8, Vec<u8>); 4] = [
            (param::NWK_ADDRESS, vec![0, 0]),
            (param::USE_PREDEFINED_NWK_PANID, vec![1]),
            (param::NWK_UPDATE_ID, vec![0]),
            (param::TRUST_CENTER_ADDRESS, mac.to_le_bytes().to_vec()),
        ];
        for (id, v) in optional {
            if let Err(e) = link.write_param(id, &v).await {
                tracing::debug!("zigbee: parameter 0x{id:02x}: {e}");
            }
        }
        let mut key = vec![0u8];
        key.extend_from_slice(&params.key_bytes());
        link.write_param(param::NETWORK_KEY, &key).await?;
        // Trust centre link key only (no preconfigured keys); the ConBee III
        // firmware sets this itself (zigpy-deconz does not write it there).
        if !conbee3 {
            link.write_param(param::SECURITY_MODE, &[3]).await?;
        }
        if let Err(e) = link.write_param(param::LINK_KEY, &lk).await {
            tracing::warn!("zigbee: cannot set the trust centre link key: {e}");
        }
        link.write_param(param::CHANNEL_MASK, &(1u32 << params.channel).to_le_bytes()).await?;
        // As zigpy-deconz: written settings apply after leave and start;
        // the ConBee III needs a moment between the two.
        link.change_network_state(state::OFFLINE).await?;
        tokio::time::sleep(Duration::from_secs(2)).await;
        link.change_network_state(state::CONNECTED).await?;
        wait_state(link, state::CONNECTED, Duration::from_secs(30)).await?;
        tracing::info!("zigbee: network up (channel {}, PAN 0x{:04x})", params.channel, params.pan_id);
        self.mark_current();
        Ok(())
    }

    /// The network runs as this version of prmp forms it.
    fn mark_current(&self) {
        let changed = {
            let mut s = self.store.lock().unwrap();
            std::mem::replace(&mut s.version, STORE_VERSION) != STORE_VERSION
        };
        if changed {
            self.save();
        }
    }

    /// Our endpoint in the stick's first slot, so that devices find a
    /// home-automation controller there (and remotes' commands to it arrive).
    async fn configure_endpoint(&self, link: &Arc<Link>) {
        let want = endpoint_descriptor();
        match link.read_param(param::CONFIGURE_ENDPOINT, &[0]).await {
            Ok(v) if v.get(1..) == Some(&want[..]) => return,
            Ok(_) => {}
            Err(e) => {
                tracing::debug!("zigbee: endpoint slots: {e}");
                return;
            }
        }
        let mut v = vec![0u8];
        v.extend_from_slice(&want);
        match link.write_param(param::CONFIGURE_ENDPOINT, &v).await {
            Ok(()) => tracing::info!("zigbee: endpoint {OUR_EP} configured"),
            Err(e) => tracing::warn!("zigbee: cannot configure endpoint {OUR_EP}: {e}"),
        }
    }

    fn save(&self) {
        if self.frozen {
            return;
        }
        let text = {
            let s = self.store.lock().unwrap();
            match serde_json::to_vec_pretty(&*s) {
                Ok(t) => t,
                Err(_) => return,
            }
        };
        let tmp = self.cfg.store.with_extension("tmp");
        let r = (|| {
            use std::io::Write;
            use std::os::unix::fs::OpenOptionsExt;
            let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
            f.write_all(&text)?;
            f.sync_all()?;
            std::fs::rename(&tmp, &self.cfg.store)
        })();
        if let Err(e) = r {
            tracing::warn!("zigbee: cannot save {}: {e}", self.cfg.store.display());
        }
    }

    fn link(&self) -> Result<Arc<Link>, NetError> {
        self.link.lock().unwrap().clone().filter(|l| !l.is_closed()).ok_or(NetError::NotConnected)
    }

    fn next_tsn(&self) -> u8 {
        self.tsn.fetch_add(1, Ordering::Relaxed)
    }

    // ---- what the rest of prmp reads ----

    /// The stick is connected and its network is up.
    pub fn connected(&self) -> bool {
        self.link().is_ok()
    }

    /// Receives every [`Event`] from now on.
    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    /// All paired devices.
    pub fn nodes(&self) -> Vec<Node> {
        self.store.lock().unwrap().nodes.clone()
    }

    /// The device with this IEEE address.
    pub fn node(&self, ieee: u64) -> Option<Node> {
        self.store.lock().unwrap().nodes.iter().find(|n| n.ieee == ieee).cloned()
    }

    /// The device with this exact name.
    pub fn node_by_name(&self, name: &str) -> Option<Node> {
        self.store.lock().unwrap().nodes.iter().find(|n| n.name == name).cloned()
    }

    /// All groups.
    pub fn groups(&self) -> Vec<GroupRec> {
        self.store.lock().unwrap().groups.clone()
    }

    fn group_by_name(&self, name: &str) -> Option<GroupRec> {
        self.store.lock().unwrap().groups.iter().find(|g| g.name == name).cloned()
    }

    /// The last known state of a light (as Zigbee2MQTT reports it).
    pub fn state(&self, ieee: u64) -> Option<Value> {
        self.states.lock().unwrap().get(&ieee).cloned()
    }

    /// Seconds devices may still join (0: closed). Counted by prmp, not asked
    /// of the stick.
    pub fn permit_join_left(&self) -> u32 {
        self.permit_until
            .lock()
            .unwrap()
            .map(|u| u.saturating_duration_since(Instant::now()).as_secs() as u32)
            .unwrap_or(0)
    }

    // ---- incoming ----

    fn on_indication(self: &Arc<Self>, i: Indication) {
        let nwk = i.src.nwk();
        let node = {
            let mut s = self.store.lock().unwrap();
            let found = s
                .nodes
                .iter_mut()
                .find(|n| i.src.ieee() == Some(n.ieee) || (i.src.ieee().is_none() && nwk == Some(n.nwk)));
            found.map(|n| {
                if let Some(a) = nwk {
                    n.nwk = a;
                }
                (n.ieee, n.nwk, n.name.clone())
            })
        };
        if let Some((ieee, _, _)) = &node {
            self.diag.heard(*ieee, i.lqi, i.rssi);
        }
        if i.profile == zcl::PROFILE_ZDO {
            if i.cluster == zdo::DEVICE_ANNCE {
                if let Some(a) = zcl::parse_annce(&i.asdu) {
                    self.on_annce(a);
                }
            } else if i.cluster & zdo::RESPONSE != 0
                && let (Some(n), Some(&tsn)) = (nwk.or(node.as_ref().map(|x| x.1)), i.asdu.first())
            {
                self.deliver((n, i.cluster, tsn), i.asdu.clone());
            }
            return;
        }
        let Some((h, payload)) = zcl::parse(&i.asdu) else { return };
        let Some(src) = nwk.or(node.as_ref().map(|x| x.1)) else { return };
        if !h.cluster_specific()
            && matches!(h.command, zcl::global::READ_ATTRIBUTES_RSP | zcl::global::REPORT_ATTRIBUTES)
            && let Some((ieee, _, _)) = &node
        {
            self.apply_attributes(*ieee, i.cluster, &zcl::parse_attributes(h.command, payload));
        }
        if h.to_client() || h.command == zcl::global::DEFAULT_RSP && !h.cluster_specific() {
            self.deliver((src, i.cluster, h.tsn), i.asdu.clone());
            return;
        }
        if let Some(action) = zcl::action(i.cluster, &h, payload) {
            let (ieee, name) = node.map(|n| (n.0, n.2)).unwrap_or((0, format!("0x{src:04x}")));
            tracing::debug!("zigbee: {name}: {action}");
            let group = matches!(i.dst, Addr::Group(_));
            let _ = self.events.send(Event::Action { ieee, name, action, group });
        }
    }

    fn deliver(&self, key: Key, asdu: Vec<u8>) {
        if let Some(w) = self.waiting.lock().unwrap().remove(&key) {
            let _ = w.send(asdu);
        }
    }

    fn on_annce(self: &Arc<Self>, a: zcl::Annce) {
        let (new, name, interviewed) = {
            let mut s = self.store.lock().unwrap();
            // Another device that had this short address has left.
            match s.nodes.iter_mut().find(|n| n.ieee == a.ieee) {
                Some(n) => {
                    n.nwk = a.nwk;
                    n.mains = a.mains();
                    (false, n.name.clone(), n.interviewed)
                }
                None => {
                    let mut n = Node::new(a.ieee, a.nwk);
                    n.mains = a.mains();
                    let name = n.name.clone();
                    s.nodes.push(n);
                    (true, name, false)
                }
            }
        };
        self.save();
        if new {
            tracing::info!("zigbee: {name} joined");
            let _ = self.events.send(Event::Joined { ieee: a.ieee, name });
        }
        let _ = self.events.send(Event::Changed);
        if !interviewed {
            self.clone().interview(a.ieee);
        }
    }

    /// Light state from attribute values, as Zigbee2MQTT reports it.
    fn apply_attributes(&self, ieee: u64, cl: u16, attrs: &[(u16, zcl::Value)]) {
        let mut states = self.states.lock().unwrap();
        let st = states.entry(ieee).or_insert_with(|| json!({}));
        for (id, v) in attrs {
            let Some(n) = v.as_u64() else { continue };
            match (cl, *id) {
                (cluster::ON_OFF, attr::ON_OFF) => st["state"] = (if n != 0 { "ON" } else { "OFF" }).into(),
                (cluster::LEVEL, attr::CURRENT_LEVEL) => st["brightness"] = n.min(254).into(),
                (cluster::COLOR, attr::CURRENT_X) => st["color"]["x"] = round4(n as f64 / 65535.0).into(),
                (cluster::COLOR, attr::CURRENT_Y) => st["color"]["y"] = round4(n as f64 / 65535.0).into(),
                (cluster::COLOR, attr::COLOR_TEMP) => st["color_temp"] = n.into(),
                (cluster::COLOR, attr::COLOR_MODE) => {
                    st["color_mode"] = match n {
                        0 => "hs",
                        2 => "color_temp",
                        _ => "xy",
                    }
                    .into()
                }
                _ => {}
            }
        }
    }

    // ---- requests to devices ----

    /// Register for an answer, send, wait.
    #[allow(clippy::too_many_arguments)]
    async fn ask(
        &self,
        dst: u16,
        ep: u8,
        profile: u16,
        cl: u16,
        answer: u16,
        asdu: Vec<u8>,
        tsn: u8,
    ) -> Result<Vec<u8>, NetError> {
        let link = self.link()?;
        let (tx, rx) = oneshot::channel();
        let key = (dst, answer, tsn);
        self.waiting.lock().unwrap().insert(key, tx);
        let src_ep = if profile == zcl::PROFILE_ZDO { 0 } else { OUR_EP };
        let req = ApsRequest {
            request_id: 0,
            dst: Addr::Nwk(dst),
            dst_ep: ep,
            profile,
            cluster: cl,
            src_ep,
            asdu,
            tx_options: proto::tx::APS_ACK,
            radius: 0,
        };
        let t0 = Instant::now();
        let sent = link.send(req, DELIVERY_TIMEOUT).await;
        let ieee = self.store.lock().unwrap().nodes.iter().find(|n| n.nwk == dst).map(|n| (n.ieee, n.name.clone()));
        let target = ieee.as_ref().map_or_else(|| format!("0x{dst:04x}"), |x| x.1.clone());
        if let Some(p) = self.diag.record(ieee.map(|x| x.0), &target, &sent, t0.elapsed()) {
            self.problem(p);
        }
        if let Err(e) = sent {
            self.waiting.lock().unwrap().remove(&key);
            return Err(e.into());
        }
        let r = tokio::time::timeout(ANSWER_TIMEOUT, rx).await;
        self.waiting.lock().unwrap().remove(&key);
        match r {
            Ok(Ok(a)) => Ok(a),
            _ => Err(NetError::Failed("the device did not answer".into())),
        }
    }

    async fn zdo(&self, nwk: u16, cl: u16, build: impl FnOnce(u8) -> Vec<u8>) -> Result<Vec<u8>, NetError> {
        let tsn = self.next_tsn();
        self.ask(nwk, 0, zcl::PROFILE_ZDO, cl, cl | zdo::RESPONSE, build(tsn), tsn).await
    }

    async fn zcl_ask(&self, nwk: u16, ep: u8, cl: u16, build: impl FnOnce(u8) -> Vec<u8>) -> Result<Vec<u8>, NetError> {
        let tsn = self.next_tsn();
        self.ask(nwk, ep, zcl::PROFILE_HA, cl, cl, build(tsn), tsn).await
    }

    async fn read_attrs(&self, nwk: u16, ep: u8, cl: u16, ids: &[u16]) -> Result<Vec<(u16, zcl::Value)>, NetError> {
        let a = self.zcl_ask(nwk, ep, cl, |t| zcl::read_attributes(t, ids)).await?;
        let (h, p) = zcl::parse(&a).ok_or_else(|| NetError::Failed("bad answer".into()))?;
        Ok(zcl::parse_attributes(h.command, p))
    }

    /// Find out what a device is (in the background).
    fn interview(self: Arc<Self>, ieee: u64) {
        if !self.interviewing.lock().unwrap().insert(ieee) {
            return;
        }
        tokio::spawn(async move {
            let name = self.node(ieee).map(|n| n.name).unwrap_or_default();
            let _ = self.events.send(Event::Interview { ieee, name: name.clone(), status: "started" });
            let mut result = Err(NetError::NotFound("device"));
            for attempt in 0..3 {
                result = self.interview_once(ieee).await;
                if result.is_ok() || matches!(result, Err(NetError::NotConnected)) {
                    break;
                }
                tracing::debug!("zigbee: interview of {name}, attempt {}: {:?}", attempt + 1, result);
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            self.interviewing.lock().unwrap().remove(&ieee);
            let name = self.node(ieee).map(|n| n.name).unwrap_or(name);
            let status = match &result {
                Ok(()) => "successful",
                Err(e) => {
                    tracing::warn!("zigbee: interview of {name} failed: {e}");
                    "failed"
                }
            };
            let _ = self.events.send(Event::Interview { ieee, name, status });
            let _ = self.events.send(Event::Changed);
        });
    }

    async fn interview_once(self: &Arc<Self>, ieee: u64) -> Result<(), NetError> {
        let nwk = self.node(ieee).ok_or(NetError::NotFound("device"))?.nwk;
        let a = self.zdo(nwk, zdo::ACTIVE_EP_REQ, |t| zcl::zdo_nwk(t, nwk)).await?;
        let eps = zcl::parse_active_ep(&a).ok_or_else(|| NetError::Failed("no endpoints".into()))?;
        let mut endpoints = Vec::new();
        for ep in eps {
            let d = self.zdo(nwk, zdo::SIMPLE_DESC_REQ, |t| zcl::zdo_simple_desc(t, nwk, ep)).await?;
            if let Some(e) = zcl::parse_simple_desc(&d) {
                endpoints.push(e);
            }
        }
        let mut probe = Node { endpoints: endpoints.clone(), ..Node::new(ieee, nwk) };
        let basic_ep = probe.ha().find(|e| e.inputs.contains(&cluster::BASIC)).or(probe.ha().next()).map(|e| e.id);
        if let Some(ep) = basic_ep
            && let Ok(attrs) = self.read_attrs(nwk, ep, cluster::BASIC, &[attr::MANUFACTURER, attr::MODEL]).await
        {
            for (id, v) in attrs {
                if let zcl::Value::Str(s) = v {
                    let s = (!s.is_empty()).then_some(s);
                    if id == attr::MANUFACTURER {
                        probe.manufacturer = s;
                    } else if id == attr::MODEL {
                        probe.model = s;
                    }
                }
            }
        }
        if probe.has_input(cluster::COLOR)
            && let Some(ep) = probe.light_ep()
            && let Ok(attrs) =
                self.read_attrs(nwk, ep, cluster::COLOR, &[attr::COLOR_CAPABILITIES, attr::CT_MIN, attr::CT_MAX]).await
        {
            let get = |id| attrs.iter().find(|a| a.0 == id).and_then(|a| a.1.as_u64()).map(|v| v as u16);
            probe.color_caps = get(attr::COLOR_CAPABILITIES);
            if let (Some(lo), Some(hi)) = (get(attr::CT_MIN), get(attr::CT_MAX))
                && lo > 0
                && hi > lo
            {
                probe.ct_range = Some((lo, hi));
            }
        }
        {
            let mut s = self.store.lock().unwrap();
            let n = s.nodes.iter_mut().find(|n| n.ieee == ieee).ok_or(NetError::NotFound("device"))?;
            n.endpoints = probe.endpoints.clone();
            n.manufacturer = probe.manufacturer.clone();
            n.model = probe.model.clone();
            n.color_caps = probe.color_caps;
            n.ct_range = probe.ct_range;
            n.interviewed = true;
        }
        self.save();
        tracing::info!(
            "zigbee: {} is {} {} ({:?})",
            ieee_str(ieee),
            probe.manufacturer.as_deref().unwrap_or("?"),
            probe.model.as_deref().unwrap_or("?"),
            probe.kind()
        );
        // A remote's buttons should reach us too (best effort: it may sleep).
        if probe.kind() == NodeKind::Remote {
            let me = *self.coordinator.lock().unwrap();
            if me != 0 {
                for (ep, cl) in bindable(&probe) {
                    let r = self
                        .zdo(nwk, zdo::BIND_REQ, |t| zcl::zdo_bind(t, ieee, ep, cl, BindDst::Device(me, OUR_EP)))
                        .await;
                    tracing::debug!(
                        "zigbee: bind 0x{cl:04x} of {} to us: {:?}",
                        ieee_str(ieee),
                        r.map(|a| zcl::zdo_status(&a))
                    );
                }
            }
        }
        if probe.kind() == NodeKind::Light || probe.kind() == NodeKind::Switch {
            self.request_state(&[ieee]);
        }
        Ok(())
    }

    /// Ask lights for their state (answers update [`Network::state`]).
    pub fn request_state(&self, ieees: &[u64]) {
        let Ok(link) = self.link() else { return };
        for &ieee in ieees {
            let Some(n) = self.node(ieee) else { continue };
            let Some(ep) = n.light_ep() else { continue };
            let mut reads = vec![(cluster::ON_OFF, vec![attr::ON_OFF])];
            if n.brightness() {
                reads.push((cluster::LEVEL, vec![attr::CURRENT_LEVEL]));
            }
            if n.has_input(cluster::COLOR) {
                reads
                    .push((cluster::COLOR, vec![attr::COLOR_MODE, attr::CURRENT_X, attr::CURRENT_Y, attr::COLOR_TEMP]));
            }
            for (cl, ids) in reads {
                let req = ApsRequest {
                    request_id: 0,
                    dst: Addr::Nwk(n.nwk),
                    dst_ep: ep,
                    profile: zcl::PROFILE_HA,
                    cluster: cl,
                    src_ep: OUR_EP,
                    asdu: zcl::read_attributes(self.next_tsn(), &ids),
                    tx_options: proto::tx::APS_ACK,
                    radius: 0,
                };
                let link = link.clone();
                tokio::spawn(async move {
                    let _ = link.send(req, DELIVERY_TIMEOUT).await;
                });
            }
        }
    }

    /// Switch, dim or colour a light or a group by name, with a Zigbee2MQTT
    /// `set` payload. Sent in the background; false if it cannot be sent.
    pub fn set(&self, target: &str, p: &Value) -> bool {
        self.set_with(target, p, Delivery::Acknowledged)
    }

    /// As [`Network::set`], sent as `how` says. The changes for one light
    /// or group go out in order, one after the other; changes that come
    /// while one is being sent wait, merged into one.
    pub fn set_with(&self, target: &str, p: &Value, how: Delivery) -> bool {
        let mut lanes = self.lanes.lock().unwrap();
        if let Some(lane) = lanes.get_mut(target) {
            if let Some((old, old_how, _)) = lane.queue.back()
                && let Some(m) = merge_set(old, p)
            {
                let how = if *old_how == Delivery::Prompt { how } else { Delivery::Acknowledged };
                let Some(job) = self.set_job(target, &m, how) else { return false };
                self.diag.merged();
                *lane.queue.back_mut().unwrap() = (m, how, job);
                return true;
            }
            let Some(job) = self.set_job(target, p, how) else { return false };
            lane.queue.push_back((p.clone(), how, job));
            return true;
        }
        let Some(job) = self.set_job(target, p, how) else { return false };
        lanes.insert(target.to_string(), Lane::default());
        let (lanes, target) = (self.lanes.clone(), target.to_string());
        tokio::spawn(async move {
            let mut job = job;
            loop {
                let _ = job.run().await;
                let mut l = lanes.lock().unwrap();
                match l.get_mut(&target).and_then(|lane| lane.queue.pop_front()) {
                    Some((_, _, next)) => job = next,
                    None => {
                        l.remove(&target);
                        return;
                    }
                }
            }
        });
        true
    }

    /// Changes for `target` are being sent.
    pub fn busy(&self, target: &str) -> bool {
        self.lanes.lock().unwrap().contains_key(target)
    }

    /// Like [`Network::set`], but waits until the stick confirmed every
    /// frame (for unicasts sent [`Delivery::Acknowledged`]: the device
    /// acknowledged it); how long it took.
    pub async fn set_checked(&self, target: &str, p: &Value, how: Delivery) -> Result<Duration, NetError> {
        self.link()?;
        let job = self.set_job(target, p, how).ok_or(NetError::NotFound("light or group"))?;
        let t0 = Instant::now();
        job.run().await?;
        Ok(t0.elapsed())
    }

    fn set_job(&self, target: &str, p: &Value, how: Delivery) -> Option<SetJob> {
        let link = self.link().ok()?;
        let (dst, ep, group, members, ieee) = if let Some(n) = self.node_by_name(target) {
            let ep = n.light_ep()?;
            (Addr::Nwk(n.nwk), ep, false, vec![n.ieee], Some(n.ieee))
        } else {
            let g = self.group_by_name(target)?;
            (Addr::Group(g.id), 0, true, g.members.clone(), None)
        };
        let cmds = set_commands(p);
        if !cmds.is_empty() {
            self.assume(&members, p);
        }
        let frames: Vec<ApsRequest> = cmds
            .into_iter()
            .map(|(cl, c, payload)| ApsRequest {
                request_id: 0,
                dst,
                dst_ep: ep,
                profile: zcl::PROFILE_HA,
                cluster: cl,
                src_ep: OUR_EP,
                asdu: zcl::command(self.next_tsn(), c, &payload, group),
                tx_options: if group || how == Delivery::Prompt { 0 } else { proto::tx::APS_ACK },
                radius: 0,
            })
            .collect();
        Some(SetJob {
            link,
            how,
            frames,
            target: target.to_string(),
            ieee,
            diag: self.diag.clone(),
            events: self.events.clone(),
        })
    }

    /// A light's brightness as it reports it now (0–254).
    pub async fn read_level(&self, name: &str) -> Result<u8, NetError> {
        let n = self.node_by_name(name).ok_or(NetError::NotFound("light"))?;
        let ep = n.light_ep().ok_or(NetError::NotFound("light"))?;
        let a = self.read_attrs(n.nwk, ep, cluster::LEVEL, &[attr::CURRENT_LEVEL]).await?;
        a.iter()
            .find(|(id, _)| *id == attr::CURRENT_LEVEL)
            .and_then(|(_, v)| v.as_u64())
            .map(|v| v.min(254) as u8)
            .ok_or_else(|| NetError::Failed("no level in the answer".into()))
    }

    /// What happened to the frames sent (see [`crate::diag`]).
    pub fn diagnostics(&self) -> Value {
        let names: HashMap<u64, String> =
            self.store.lock().unwrap().nodes.iter().map(|n| (n.ieee, n.name.clone())).collect();
        let waits = self.link().map(|l| l.slot_waits()).unwrap_or(0);
        let mut v = self.diag.json(|i| names.get(&i).cloned(), waits);
        v["connected"] = self.connected().into();
        v
    }

    /// Count afresh.
    pub fn reset_diagnostics(&self) {
        self.diag.reset();
    }

    fn problem(&self, p: Problem) {
        tracing::debug!("zigbee: {}: {}", p.target, p.what);
        let _ = self.events.send(Event::Problem { target: p.target, what: p.what });
    }

    /// Take a command as done (the device will report otherwise).
    fn assume(&self, members: &[u64], p: &Value) {
        let mut states = self.states.lock().unwrap();
        for m in members {
            let st = states.entry(*m).or_insert_with(|| json!({}));
            match p["state"].as_str() {
                Some("ON") => st["state"] = "ON".into(),
                Some("OFF") => st["state"] = "OFF".into(),
                Some("TOGGLE") => {
                    let on = st["state"] == "ON";
                    st["state"] = (if on { "OFF" } else { "ON" }).into();
                }
                _ => {}
            }
            if let Some(d) = p["brightness_step"].as_i64() {
                let b = st["brightness"].as_i64().unwrap_or(127);
                st["brightness"] = (b + d).clamp(1, 254).into();
                st["state"] = "ON".into();
            }
            if p["brightness_move"].as_i64().is_some_and(|r| r > 0) {
                st["state"] = "ON".into();
            }
            if let Some(b) = p["brightness"].as_u64() {
                st["brightness"] = b.min(254).into();
                if b > 0 && p["state"] != "OFF" {
                    st["state"] = "ON".into();
                }
            }
            if let Some((x, y)) = xy_of(&p["color"]) {
                st["color"] = json!({"x": round4(x), "y": round4(y)});
                st["color_mode"] = "xy".into();
            }
            if let Some(t) = p["color_temp"].as_u64() {
                st["color_temp"] = t.into();
                st["color_mode"] = "color_temp".into();
            }
        }
    }

    // ---- managing the network ----

    /// Let devices join for `seconds` (0 stops).
    pub async fn permit_join(&self, seconds: u32) -> Result<(), NetError> {
        let link = self.link()?;
        let s = seconds.min(254) as u8;
        link.write_param(param::PERMIT_JOIN, &[s]).await?;
        match link.read_param(param::PERMIT_JOIN, &[]).await {
            Ok(v) => tracing::info!("zigbee: the stick reports permit join {:?}", v.first()),
            Err(e) => tracing::debug!("zigbee: reading permit join: {e}"),
        }
        // The stick's own Zigbee stack opens on a Mgmt_Permit_Joining_req
        // addressed to it: ConBee III firmware ignores parameter 0x21 for
        // that and fails the broadcast below with 0xA7, so nothing could
        // join (as in Zigbee2MQTT, where only "coordinator" works there).
        let opened = self.permit_coordinator(&link, s).await;
        // Routers (mains-powered lights) by broadcast.
        let req = ApsRequest {
            request_id: 0,
            dst: Addr::Nwk(zcl::BROADCAST_ROUTERS),
            dst_ep: 0,
            profile: zcl::PROFILE_ZDO,
            cluster: zdo::MGMT_PERMIT_JOIN_REQ,
            src_ep: 0,
            asdu: zcl::zdo_permit_join(self.next_tsn(), s),
            tx_options: 0,
            radius: 0,
        };
        if let Err(e) = link.send(req, Duration::from_secs(5)).await {
            if opened {
                tracing::debug!("zigbee: permit join broadcast: {e}");
            } else {
                tracing::warn!("zigbee: permit join broadcast: {e}");
            }
        }
        if s > 0 {
            tracing::info!("zigbee: devices may join for {s} s");
        } else {
            tracing::info!("zigbee: joining closed");
        }
        *self.permit_until.lock().unwrap() = (s > 0).then(|| Instant::now() + Duration::from_secs(s as u64));
        let _ = self.events.send(Event::PermitJoin { seconds: s as u32 });
        Ok(())
    }

    /// Mgmt_Permit_Joining_req to the stick itself (0x0000); true when
    /// it answered with success.
    async fn permit_coordinator(&self, link: &Arc<Link>, s: u8) -> bool {
        let tsn = self.next_tsn();
        let key = (0x0000, zdo::MGMT_PERMIT_JOIN_REQ | zdo::RESPONSE, tsn);
        let (tx, rx) = oneshot::channel();
        self.waiting.lock().unwrap().insert(key, tx);
        let req = ApsRequest {
            request_id: 0,
            dst: Addr::Nwk(0x0000),
            dst_ep: 0,
            profile: zcl::PROFILE_ZDO,
            cluster: zdo::MGMT_PERMIT_JOIN_REQ,
            src_ep: 0,
            asdu: zcl::zdo_permit_join(tsn, s),
            tx_options: 0,
            radius: 0,
        };
        let sent = link.send(req, Duration::from_secs(5)).await;
        let answer = match sent {
            Ok(()) => tokio::time::timeout(Duration::from_secs(3), rx).await.ok().and_then(Result::ok),
            Err(ref e) => {
                tracing::warn!("zigbee: permit join on the stick: {e}");
                None
            }
        };
        self.waiting.lock().unwrap().remove(&key);
        match answer.as_deref().and_then(|a| a.get(1)) {
            Some(0) => {
                tracing::info!("zigbee: the stick accepted the permit join request");
                true
            }
            Some(st) => {
                tracing::warn!("zigbee: the stick refused the permit join request (status 0x{st:02x})");
                false
            }
            None => {
                if sent.is_ok() {
                    tracing::info!("zigbee: the stick did not answer the permit join request");
                }
                false
            }
        }
    }

    /// Renames a device. Fails if another device or a group has the name.
    /// Changes only the store; nothing is sent.
    pub fn rename(&self, ieee: u64, to: &str) -> Result<(), NetError> {
        {
            let mut s = self.store.lock().unwrap();
            if s.nodes.iter().any(|n| n.name == to && n.ieee != ieee) || s.groups.iter().any(|g| g.name == to) {
                return Err(NetError::Failed("the name is taken".into()));
            }
            let n = s.nodes.iter_mut().find(|n| n.ieee == ieee).ok_or(NetError::NotFound("device"))?;
            n.name = to.to_string();
        }
        self.save();
        let _ = self.events.send(Event::Changed);
        Ok(())
    }

    /// Make a device leave and forget it (`force`: forget it even if it
    /// does not answer).
    pub async fn remove(&self, ieee: u64, force: bool) -> Result<(), NetError> {
        let n = self.node(ieee).ok_or(NetError::NotFound("device"))?;
        let r = self.zdo(n.nwk, zdo::MGMT_LEAVE_REQ, |t| zcl::zdo_leave(t, ieee)).await;
        if let Err(e) = r
            && !force
        {
            return Err(e);
        }
        {
            let mut s = self.store.lock().unwrap();
            s.nodes.retain(|x| x.ieee != ieee);
            for g in &mut s.groups {
                g.members.retain(|&m| m != ieee);
            }
        }
        self.states.lock().unwrap().remove(&ieee);
        self.save();
        let _ = self.events.send(Event::Left { ieee, name: n.name });
        let _ = self.events.send(Event::Changed);
        Ok(())
    }

    /// Creates a group with the lowest free ID and returns it. Fails if a
    /// device or group has the name. Changes only the store; members are added
    /// with [`Network::group_member`].
    pub fn add_group(&self, name: &str) -> Result<u16, NetError> {
        let id = {
            let mut s = self.store.lock().unwrap();
            if s.groups.iter().any(|g| g.name == name) || s.nodes.iter().any(|n| n.name == name) {
                return Err(NetError::Failed("the name is taken".into()));
            }
            let id = (1..0xFFF0u16)
                .find(|i| !s.groups.iter().any(|g| g.id == *i))
                .ok_or(NetError::Failed("too many groups".into()))?;
            s.groups.push(GroupRec { id, name: name.to_string(), members: vec![] });
            id
        };
        self.save();
        let _ = self.events.send(Event::Changed);
        Ok(id)
    }

    /// Renames a group. Fails if a device or another group has the name.
    pub fn rename_group(&self, id: u16, to: &str) -> Result<(), NetError> {
        {
            let mut s = self.store.lock().unwrap();
            if s.groups.iter().any(|g| g.name == to && g.id != id) || s.nodes.iter().any(|n| n.name == to) {
                return Err(NetError::Failed("the name is taken".into()));
            }
            s.groups.iter_mut().find(|g| g.id == id).ok_or(NetError::NotFound("group"))?.name = to.to_string();
        }
        self.save();
        let _ = self.events.send(Event::Changed);
        Ok(())
    }

    /// Asks each member to leave the group (failures are only logged), then
    /// forgets the group. Bindings of remotes to it are not undone.
    pub async fn remove_group(&self, id: u16) -> Result<(), NetError> {
        let g = self.groups().into_iter().find(|g| g.id == id).ok_or(NetError::NotFound("group"))?;
        for m in &g.members {
            if let Err(e) = self.group_member(id, *m, false).await {
                tracing::debug!("zigbee: removing {} from group {id}: {e}", ieee_str(*m));
            }
        }
        self.store.lock().unwrap().groups.retain(|x| x.id != id);
        self.save();
        let _ = self.events.send(Event::Changed);
        Ok(())
    }

    /// Add a light to a group or remove it (the light keeps its groups).
    pub async fn group_member(&self, id: u16, ieee: u64, add: bool) -> Result<(), NetError> {
        if !self.groups().iter().any(|g| g.id == id) {
            return Err(NetError::NotFound("group"));
        }
        let n = self.node(ieee).ok_or(NetError::NotFound("device"))?;
        let ep = n
            .ha()
            .find(|e| e.inputs.contains(&cluster::GROUPS))
            .map(|e| e.id)
            .ok_or_else(|| NetError::Failed("this device cannot be in a group".into()))?;
        let (c, p) = if add { zcl::group_add(id) } else { zcl::group_remove(id) };
        let a = self.zcl_ask(n.nwk, ep, cluster::GROUPS, |t| zcl::command(t, c, &p, false)).await?;
        let (h, rest) = zcl::parse(&a).ok_or_else(|| NetError::Failed("bad answer".into()))?;
        let status = if h.cluster_specific() { rest.first() } else { rest.get(1) }.copied().unwrap_or(0xff);
        // 0x8A: already a member; 0x8B: was not one.
        if !(status == 0 || (add && status == 0x8A) || (!add && status == 0x8B)) {
            return Err(NetError::Failed(format!("the device refused (status 0x{status:02x})")));
        }
        {
            let mut s = self.store.lock().unwrap();
            if let Some(g) = s.groups.iter_mut().find(|g| g.id == id) {
                g.members.retain(|&m| m != ieee);
                if add {
                    g.members.push(ieee);
                }
            }
        }
        self.save();
        let _ = self.events.send(Event::Changed);
        Ok(())
    }

    /// Bind a remote's buttons to a group (or undo it).
    pub async fn bind(&self, ieee: u64, group: u16, bind: bool) -> Result<(), NetError> {
        self.bind_dst(ieee, BindDst::Group(group), bind).await
    }

    /// Bind (or unbind) a remote's buttons to the coordinator: prmp then
    /// hears them and acts for the remote's room.
    pub async fn bind_to_us(&self, ieee: u64, bind: bool) -> Result<(), NetError> {
        let me = *self.coordinator.lock().unwrap();
        if me == 0 {
            return Err(NetError::Failed("the coordinator's address is not known yet".into()));
        }
        self.bind_dst(ieee, BindDst::Device(me, OUR_EP), bind).await
    }

    async fn bind_dst(&self, ieee: u64, dst: BindDst, bind: bool) -> Result<(), NetError> {
        let n = self.node(ieee).ok_or(NetError::NotFound("device"))?;
        let what = bindable(&n);
        if what.is_empty() {
            return Err(NetError::Failed("this device has nothing to bind".into()));
        }
        let cl = if bind { zdo::BIND_REQ } else { zdo::UNBIND_REQ };
        for (ep, c) in what {
            let a = self.zdo(n.nwk, cl, |t| zcl::zdo_bind(t, ieee, ep, c, dst)).await?;
            let status = zcl::zdo_status(&a).unwrap_or(0xff);
            // 0x88: no such binding (unbind).
            if status != 0 && !(status == 0x88 && !bind) {
                return Err(NetError::Failed(format!("the device refused (status 0x{status:02x})")));
            }
        }
        Ok(())
    }
}

fn round4(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

/// A remote's clusters worth binding: (endpoint, cluster).
fn bindable(n: &Node) -> Vec<(u8, u16)> {
    n.ha()
        .flat_map(|e| {
            e.outputs
                .iter()
                .filter(|c| [cluster::ON_OFF, cluster::LEVEL, cluster::SCENES, cluster::COLOR].contains(c))
                .map(move |c| (e.id, *c))
        })
        .collect()
}

async fn wait_state(link: &Link, want: u8, within: Duration) -> Result<(), NetError> {
    let end = Instant::now() + within;
    loop {
        if link.device_state().await? & state::NETWORK_MASK == want {
            return Ok(());
        }
        if Instant::now() >= end {
            return Err(NetError::Failed(format!("the stick did not reach network state {want}")));
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// CIE xy of a `color` value ({"hex": "#rrggbb"} or {"x", "y"}).
fn xy_of(c: &Value) -> Option<(f64, f64)> {
    if let (Some(x), Some(y)) = (c["x"].as_f64(), c["y"].as_f64()) {
        return Some((x, y));
    }
    let h = c["hex"].as_str()?.trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let v = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some(zcl::rgb_to_xy(v(0)?, v(2)?, v(4)?))
}

/// The frames of one `set`, sent in order.
struct SetJob {
    link: Arc<Link>,
    how: Delivery,
    frames: Vec<ApsRequest>,
    target: String,
    ieee: Option<u64>,
    diag: Arc<Diag>,
    events: broadcast::Sender<Event>,
}

impl SetJob {
    async fn run(self) -> Result<(), NetError> {
        let mut result = Ok(());
        for f in self.frames {
            let t0 = Instant::now();
            // A prompt frame that cannot go out within a fraction of a
            // second is stale: the next change will do.
            let r = match self.how {
                Delivery::Acknowledged => self.link.send(f, Duration::from_secs(5)).await,
                Delivery::Prompt => self.link.send_with(f, Duration::from_secs(1), 4).await,
            };
            if let Some(p) = self.diag.record(self.ieee, &self.target, &r, t0.elapsed()) {
                tracing::debug!("zigbee: {}: {}", p.target, p.what);
                let _ = self.events.send(Event::Problem { target: p.target, what: p.what });
            }
            if let Err(e) = r {
                result = Err(e.into());
            }
        }
        result
    }
}

/// ZCL commands for a Zigbee2MQTT `set` payload: (cluster, command,
/// payload), in sending order. Keys: `state` (`ON`, `OFF`, `TOGGLE`),
/// `brightness` (0–254), `brightness_step` (negative for down),
/// `brightness_move` (steps per second, negative for down; 0 or `"stop"`
/// stops), `color`
/// (`{"x", "y"}` or `{"hex": "#rrggbb"}`), `color_temp` (mireds) and
/// `transition` (seconds, 0–600). `OFF` wins over everything else; a step
/// or move is sent alone. `while_off` (true) with a colour and neither
/// state nor brightness: the colour is set while the light is off (ZCL's
/// ExecuteIfOff option; a light without it ignores the command while off,
/// as it would anyway). Other keys are ignored; empty if nothing applies.
pub fn set_commands(p: &Value) -> Vec<(u16, u8, Vec<u8>)> {
    let tenths = p["transition"].as_f64().map(|t| (t.clamp(0.0, 600.0) * 10.0).round() as u16).unwrap_or(0);
    let state = p["state"].as_str();
    let mut out = Vec::new();
    if p["while_off"] == true && state.is_none() && p["brightness"].is_null() {
        let colour = if let Some((x, y)) = xy_of(&p["color"]) {
            Some(zcl::move_to_xy(x, y, 0))
        } else {
            p["color_temp"].as_u64().map(|t| zcl::move_to_color_temp(t.clamp(1, 0xFEFF) as u16, 0))
        };
        if let Some((c, mut pl)) = colour {
            // Options mask and override: ExecuteIfOff.
            pl.extend_from_slice(&[0x01, 0x01]);
            out.push((cluster::COLOR, c, pl));
        }
        return out;
    }
    if state == Some("OFF") {
        out.push((cluster::ON_OFF, zcl::on_off::OFF, vec![]));
        return out;
    }
    // Relative changes (as Zigbee2MQTT names them): a step, or a move
    // until stopped (`brightness_move` 0 or "stop").
    if let Some(d) = p["brightness_step"].as_i64().filter(|d| *d != 0) {
        let (c, pl) = zcl::step_level(d > 0, d.unsigned_abs().min(254) as u8, tenths);
        out.push((cluster::LEVEL, c, pl));
        return out;
    }
    match &p["brightness_move"] {
        Value::Null => {}
        v => {
            match v.as_i64().filter(|r| *r != 0) {
                Some(r) => {
                    let (c, pl) = zcl::move_level(r > 0, r.unsigned_abs().min(255) as u8);
                    out.push((cluster::LEVEL, c, pl));
                }
                None => out.push((cluster::LEVEL, zcl::STOP_LEVEL, vec![])),
            }
            return out;
        }
    }
    match (p["brightness"].as_u64(), state) {
        (Some(b), _) => {
            let (c, pl) = zcl::move_to_level(b.min(254) as u8, tenths);
            out.push((cluster::LEVEL, c, pl));
        }
        (None, Some("ON")) => out.push((cluster::ON_OFF, zcl::on_off::ON, vec![])),
        (None, Some("TOGGLE")) => out.push((cluster::ON_OFF, zcl::on_off::TOGGLE, vec![])),
        _ => {}
    }
    if let Some((x, y)) = xy_of(&p["color"]) {
        let (c, pl) = zcl::move_to_xy(x, y, tenths);
        out.push((cluster::COLOR, c, pl));
    } else if let Some(t) = p["color_temp"].as_u64() {
        let (c, pl) = zcl::move_to_color_temp(t.clamp(1, 0xFEFF) as u16, tenths);
        out.push((cluster::COLOR, c, pl));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_payloads() {
        let c =
            set_commands(&json!({"state": "ON", "brightness": 300, "color": {"hex": "#ff0000"}, "transition": 1.5}));
        assert_eq!(c[0], (cluster::LEVEL, 0x04, vec![254, 15, 0]));
        assert_eq!(c[1].0, cluster::COLOR);
        assert_eq!(set_commands(&json!({"state": "OFF", "brightness": 5})), [(cluster::ON_OFF, 0, vec![])]);
        assert_eq!(set_commands(&json!({"state": "TOGGLE"})), [(cluster::ON_OFF, 2, vec![])]);
        // A colour set while off: with ExecuteIfOff, no transition, nothing else.
        assert_eq!(
            set_commands(&json!({"color_temp": 370, "while_off": true})),
            [(cluster::COLOR, 0x0A, vec![0x72, 0x01, 0, 0, 1, 1])]
        );
        // With a brightness it is an ordinary change.
        let c = set_commands(&json!({"color_temp": 370, "brightness": 5, "while_off": true}));
        assert_eq!((c.len(), c[1].2.len()), (2, 4));
        assert_eq!(
            set_commands(&json!({"brightness_step": -40, "transition": 0.3})),
            [(cluster::LEVEL, 0x06, vec![1, 40, 3, 0])]
        );
        assert_eq!(set_commands(&json!({"brightness_move": 60})), [(cluster::LEVEL, 0x05, vec![0, 60])]);
        assert_eq!(set_commands(&json!({"brightness_move": "stop"})), [(cluster::LEVEL, 0x07, vec![])]);
        assert_eq!(set_commands(&json!({"brightness_move": 0})), [(cluster::LEVEL, 0x07, vec![])]);
        assert!(merge_set(&json!({"brightness_step": 40}), &json!({"brightness_step": 40})).is_none());
        assert_eq!(set_commands(&json!({"color_temp": 370})), [(cluster::COLOR, 0x0A, vec![0x72, 0x01, 0, 0])]);
        assert!(set_commands(&json!({"linkquality": 3})).is_empty());
        let k = NetParams::generate(15);
        assert_eq!(k.key.len(), 32);
        assert_eq!(parse_ieee(&ieee_str(0x00124b0001020304)), Some(0x00124b0001020304));
    }

    #[test]
    fn kinds() {
        let ep = |inputs: Vec<u16>, outputs: Vec<u16>| Endpoint {
            id: 1,
            profile: zcl::PROFILE_HA,
            device_id: 0,
            inputs,
            outputs,
        };
        let mut n = Node::new(1, 2);
        n.endpoints = vec![ep(vec![0, 3, 4, 5, 6, 8, 0x300], vec![])];
        assert_eq!(
            (n.kind(), n.light_ep(), n.color(), n.color_temp()),
            (NodeKind::Light, Some(1), true, Some((153, 500)))
        );
        n.color_caps = Some(zcl::caps::COLOR_TEMP);
        assert!(!n.color() && n.color_temp().is_some());
        n.endpoints = vec![ep(vec![0, 6], vec![])];
        assert_eq!(n.kind(), NodeKind::Switch);
        n.endpoints = vec![ep(vec![0, 1], vec![6, 8, 5])];
        assert_eq!(n.kind(), NodeKind::Remote);
        assert_eq!(bindable(&n), [(1, 6), (1, 8), (1, 5)]);
        n.endpoints = vec![ep(vec![0, 0x402], vec![])];
        assert_eq!(n.kind(), NodeKind::Sensor);
        n.endpoints = vec![Endpoint { profile: 0xA1E0, ..ep(vec![0x21], vec![0x21]) }];
        assert_eq!(n.kind(), NodeKind::Other);
    }
}
