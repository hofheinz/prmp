//! A simulated deCONZ stick with simulated devices, for tests: it speaks
//! the serial protocol over a socket pair and answers ZDO and ZCL requests
//! as a light or a remote would.

use crate::proto::{self, Addr, ApsRequest, Confirm, Indication, Rx, cmd, param};
use crate::zcl::{self, BindDst, Endpoint, cluster, zdo};
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};

/// A simulated device and what it has been told.
#[derive(Debug, Clone, PartialEq)]
pub struct SimDevice {
    /// IEEE address.
    pub ieee: u64,
    /// Short network address.
    pub nwk: u16,
    /// What it reports in its simple descriptors.
    pub endpoints: Vec<Endpoint>,
    /// Basic cluster manufacturer name.
    pub manufacturer: String,
    /// Basic cluster model identifier.
    pub model: String,
    /// Announces itself as mains-powered.
    pub mains: bool,
    /// On/off state.
    pub on: bool,
    /// Current level (brightness, 0–254).
    pub level: u8,
    /// Current colour as ZCL CIE x and y (value / 65536).
    pub xy: (u16, u16),
    /// Colour temperature in mireds.
    pub ct: u16,
    /// ZCL colour mode: 0 hue and saturation, 1 xy, 2 colour temperature.
    pub color_mode: u8,
    /// Groups it has been added to.
    pub groups: Vec<u16>,
    /// Bindings made: (cluster, destination).
    pub binds: Vec<(u16, BindDst)>,
    /// It was asked to leave; it then answers nothing.
    pub left: bool,
    /// ZCL commands received: (cluster, command).
    pub commands: Vec<(u16, u8)>,
}

impl SimDevice {
    /// A colour bulb (IKEA TRÅDFRI) with endpoint 1, switched off.
    pub fn light(ieee: u64, nwk: u16) -> SimDevice {
        SimDevice {
            ieee,
            nwk,
            endpoints: vec![Endpoint {
                id: 1,
                profile: zcl::PROFILE_HA,
                device_id: 0x010d,
                inputs: vec![0x0000, 0x0003, 0x0004, 0x0005, 0x0006, 0x0008, 0x0300],
                outputs: vec![0x0019],
            }],
            manufacturer: "IKEA of Sweden".into(),
            model: "TRADFRI bulb E27 CWS 806lm".into(),
            mains: true,
            on: false,
            level: 100,
            xy: (20000, 20000),
            ct: 300,
            color_mode: 1,
            groups: vec![],
            binds: vec![],
            left: false,
            commands: vec![],
        }
    }

    /// A battery remote (IKEA TRÅDFRI) with endpoint 1.
    pub fn remote(ieee: u64, nwk: u16) -> SimDevice {
        SimDevice {
            endpoints: vec![Endpoint {
                id: 1,
                profile: zcl::PROFILE_HA,
                device_id: 0x0820,
                inputs: vec![0x0000, 0x0001, 0x0003, 0x0009, 0x0B05, 0x1000],
                outputs: vec![0x0003, 0x0004, 0x0005, 0x0006, 0x0008, 0x0019, 0x1000],
            }],
            manufacturer: "IKEA of Sweden".into(),
            model: "TRADFRI remote control".into(),
            mains: false,
            ..SimDevice::light(ieee, nwk)
        }
    }
}

#[derive(Default)]
struct State {
    nv: HashMap<u8, Vec<u8>>,
    network: u8,
    confirms: VecDeque<(Confirm, Addr, u8)>,
    indications: VecDeque<Indication>,
    devices: Vec<SimDevice>,
    requests: Vec<ApsRequest>,
    /// Do not deliver to these short addresses (a sleeping device).
    unreachable: Vec<u16>,
    /// Seconds of the last Mgmt_Permit_Joining_req sent to the stick itself.
    permit: Option<u8>,
}

impl State {
    fn device_state(&self) -> u8 {
        self.network
            | if self.confirms.is_empty() { 0 } else { proto::state::APS_CONFIRM }
            | if self.indications.is_empty() { 0 } else { proto::state::APS_INDICATION }
            | proto::state::APS_REQUEST_FREE
    }
}

/// The simulated stick. Clones share the same state. A thread reads the
/// host's frames and answers them; tests inspect and change the state
/// through the methods.
#[derive(Clone)]
pub struct Sim {
    state: Arc<Mutex<State>>,
    out: Arc<Mutex<UnixStream>>,
}

/// The simulated stick's IEEE address.
pub const STICK_IEEE: u64 = 0x00212effff0a0b0c;

impl Sim {
    /// The simulator and the host's end of the line.
    pub fn start() -> (Sim, UnixStream) {
        let (host, mut ours) = UnixStream::pair().expect("socket pair");
        let mut st = State::default();
        st.nv.insert(param::MAC_ADDRESS, STICK_IEEE.to_le_bytes().to_vec());
        st.nv.insert(param::PROTOCOL_VERSION, 0x010Bu16.to_le_bytes().to_vec());
        let sim = Sim { state: Arc::new(Mutex::new(st)), out: Arc::new(Mutex::new(ours.try_clone().unwrap())) };
        let s = sim.clone();
        std::thread::spawn(move || {
            let mut dec = proto::Decoder::default();
            let mut buf = [0u8; 512];
            while let Ok(n) = ours.read(&mut buf) {
                if n == 0 {
                    break;
                }
                for &b in &buf[..n] {
                    if let Some(f) = dec.push(b)
                        && let Some(rx) = Rx::parse(&f)
                    {
                        s.handle(rx);
                    }
                }
            }
        });
        (sim, host)
    }

    fn send(&self, command: u8, seq: u8, payload: &[u8]) {
        let _ = self.out.lock().unwrap().write_all(&proto::encode(&proto::frame(command, seq, payload)));
    }

    fn notify(&self) {
        let s = self.state.lock().unwrap().device_state();
        self.send(cmd::DEVICE_STATE_CHANGED, 0, &[s, 0]);
    }

    fn handle(&self, rx: Rx) {
        let mut st = self.state.lock().unwrap();
        let p = &rx.payload;
        match rx.command {
            cmd::VERSION => {
                drop(st);
                self.send(rx.command, rx.seq, &0x2678_0700u32.to_le_bytes());
            }
            cmd::DEVICE_STATE => {
                let s = st.device_state();
                drop(st);
                self.send(rx.command, rx.seq, &[s, 0, 0]);
            }
            cmd::READ_PARAMETER => {
                let id = p[2];
                let mut v = vec![id];
                v.extend(st.nv.get(&id).cloned().unwrap_or_else(|| vec![0; 8]));
                drop(st);
                self.send(rx.command, rx.seq, &proto::with_length(v));
            }
            cmd::WRITE_PARAMETER => {
                st.nv.insert(p[2], p[3..].to_vec());
                // The stick reports the PAN and channel of the network it runs.
                if p[2] == param::CHANNEL_MASK {
                    let mask = u32::from_le_bytes(p[3..7].try_into().unwrap());
                    st.nv.insert(param::CURRENT_CHANNEL, vec![mask.trailing_zeros() as u8]);
                }
                drop(st);
                self.send(rx.command, rx.seq, &proto::with_length(vec![p[2]]));
            }
            cmd::CHANGE_NETWORK_STATE => {
                st.network = p[0];
                drop(st);
                self.send(rx.command, rx.seq, &[p[0]]);
                self.notify();
            }
            cmd::APS_DATA_REQUEST => {
                let Some(req) = ApsRequest::parse(p) else { return };
                st.requests.push(req.clone());
                // Like a ConBee III: frames without network security are dropped.
                let secured = req.tx_options & proto::tx::NWK_SECURITY != 0;
                // Like ConBee III firmware 0x2655…: the permit-join
                // broadcast fails; the request to the stick itself works.
                let permit_broadcast = req.cluster == zdo::MGMT_PERMIT_JOIN_REQ
                    && req.profile == zcl::PROFILE_ZDO
                    && matches!(req.dst, Addr::Nwk(n) if n >= 0xFFF8);
                let reachable =
                    secured && !permit_broadcast && !matches!(req.dst, Addr::Nwk(n) if st.unreachable.contains(&n));
                // Out of reach: no acknowledgement from the device (APS),
                // or, if none was asked for, from the radio (MAC).
                // (The ConBee III answers unsecured frames with 0xA7 too.)
                let status = match (reachable, req.tx_options & proto::tx::APS_ACK != 0 || !secured) {
                    (true, _) => 0,
                    (false, true) => 0xA7,
                    (false, false) => 0xE9,
                };
                if reachable
                    && req.profile == zcl::PROFILE_ZDO
                    && req.cluster == zdo::MGMT_PERMIT_JOIN_REQ
                    && req.dst == Addr::Nwk(0)
                    && req.asdu.len() >= 2
                {
                    // EmberZNet: trust-centre significance 0 is refused.
                    let ok = req.asdu.get(2) == Some(&1);
                    if ok {
                        st.permit = Some(req.asdu[1]);
                    }
                    st.indications.push_back(Indication {
                        dst: Addr::Nwk(0),
                        dst_ep: 0,
                        src: Addr::NwkIeee(0, STICK_IEEE),
                        src_ep: 0,
                        profile: zcl::PROFILE_ZDO,
                        cluster: zdo::MGMT_PERMIT_JOIN_REQ | zdo::RESPONSE,
                        asdu: vec![req.asdu[0], if ok { 0 } else { 0x80 }],
                        lqi: 255,
                        rssi: 0,
                    });
                }
                st.confirms.push_back((Confirm { request_id: req.request_id, status }, req.dst, req.dst_ep));
                if reachable {
                    deliver(&mut st, &req);
                }
                let s = st.device_state();
                drop(st);
                self.send(rx.command, rx.seq, &proto::with_length(vec![s, req.request_id]));
                self.notify();
            }
            cmd::APS_DATA_CONFIRM => {
                let Some((c, dst, ep)) = st.confirms.pop_front() else {
                    drop(st);
                    return self.send(rx.command, rx.seq, &proto::with_length(vec![0]));
                };
                let s = st.device_state();
                drop(st);
                self.send(rx.command, rx.seq, &c.payload(s, dst, ep));
            }
            cmd::APS_DATA_INDICATION => {
                let Some(i) = st.indications.pop_front() else { return };
                let s = st.device_state();
                drop(st);
                self.send(rx.command, rx.seq, &i.payload(s));
            }
            _ => {}
        }
    }

    // ---- for tests ----

    /// A device joins and announces itself.
    pub fn join(&self, d: SimDevice) {
        let mut st = self.state.lock().unwrap();
        let mut asdu = vec![0x80];
        asdu.extend_from_slice(&d.nwk.to_le_bytes());
        asdu.extend_from_slice(&d.ieee.to_le_bytes());
        asdu.push(if d.mains { 0x8e } else { 0x80 });
        st.indications.push_back(from(&d, 0, 0, zcl::PROFILE_ZDO, zdo::DEVICE_ANNCE, asdu));
        st.devices.retain(|x| x.ieee != d.ieee);
        st.devices.push(d);
        drop(st);
        self.notify();
    }

    /// A device sends a ZCL frame to the coordinator.
    pub fn send_zcl(&self, ieee: u64, cl: u16, asdu: Vec<u8>) {
        let mut st = self.state.lock().unwrap();
        let Some(d) = st.devices.iter().find(|d| d.ieee == ieee).cloned() else { return };
        st.indications.push_back(from(&d, 1, 1, zcl::PROFILE_HA, cl, asdu));
        drop(st);
        self.notify();
    }

    /// A device sends a ZCL frame to a group (as a remote bound to one).
    pub fn send_zcl_to_group(&self, ieee: u64, group: u16, cl: u16, asdu: Vec<u8>) {
        let mut st = self.state.lock().unwrap();
        let Some(d) = st.devices.iter().find(|d| d.ieee == ieee).cloned() else { return };
        let mut i = from(&d, 1, 0xff, zcl::PROFILE_HA, cl, asdu);
        i.dst = Addr::Group(group);
        st.indications.push_back(i);
        drop(st);
        self.notify();
    }

    /// Seconds of the last permit-join request the stick itself received.
    pub fn permit(&self) -> Option<u8> {
        self.state.lock().unwrap().permit
    }

    /// A device's current state.
    pub fn device(&self, ieee: u64) -> Option<SimDevice> {
        self.state.lock().unwrap().devices.iter().find(|d| d.ieee == ieee).cloned()
    }

    /// A parameter's value as last written (or preset by the simulator).
    pub fn param(&self, id: u8) -> Option<Vec<u8>> {
        self.state.lock().unwrap().nv.get(&id).cloned()
    }

    /// Every APS data request received, in order.
    pub fn requests(&self) -> Vec<ApsRequest> {
        self.state.lock().unwrap().requests.clone()
    }

    /// The network state the host last asked for.
    pub fn network_state(&self) -> u8 {
        self.state.lock().unwrap().network
    }

    /// Makes frames to short address `nwk` go undelivered (as a sleeping or
    /// distant device), or delivered again.
    pub fn set_unreachable(&self, nwk: u16, unreachable: bool) {
        let mut st = self.state.lock().unwrap();
        st.unreachable.retain(|&n| n != nwk);
        if unreachable {
            st.unreachable.push(nwk);
        }
    }

    /// Drop the line (as if unplugged).
    pub fn unplug(&self) {
        let _ = self.out.lock().unwrap().shutdown(std::net::Shutdown::Both);
    }
}

fn from(d: &SimDevice, src_ep: u8, dst_ep: u8, profile: u16, cl: u16, asdu: Vec<u8>) -> Indication {
    Indication {
        dst: Addr::Nwk(0),
        dst_ep,
        src: Addr::NwkIeee(d.nwk, d.ieee),
        src_ep,
        profile,
        cluster: cl,
        asdu,
        lqi: 255,
        rssi: -40,
    }
}

/// What the device(s) addressed do with a frame, and their answers.
fn deliver(st: &mut State, req: &ApsRequest) {
    let targets: Vec<usize> = st
        .devices
        .iter()
        .enumerate()
        .filter(|(_, d)| {
            !d.left
                && match req.dst {
                    Addr::Nwk(n) => n == d.nwk,
                    Addr::Group(g) => d.groups.contains(&g),
                    Addr::Ieee(i) | Addr::NwkIeee(_, i) => i == d.ieee,
                }
        })
        .map(|(i, _)| i)
        .collect();
    for i in targets {
        let d = &mut st.devices[i];
        let answer = if req.profile == zcl::PROFILE_ZDO { zdo_answer(d, req) } else { zcl_answer(d, req) };
        if let Some((cl, asdu)) = answer {
            let ind = from(d, req.dst_ep, req.src_ep, req.profile, cl, asdu);
            st.indications.push_back(ind);
        }
    }
}

fn zdo_answer(d: &mut SimDevice, req: &ApsRequest) -> Option<(u16, Vec<u8>)> {
    let a = &req.asdu;
    let tsn = *a.first()?;
    let rsp = req.cluster | zdo::RESPONSE;
    let mut ok = vec![tsn, 0];
    match req.cluster {
        zdo::ACTIVE_EP_REQ => {
            ok.extend_from_slice(&d.nwk.to_le_bytes());
            ok.push(d.endpoints.len() as u8);
            ok.extend(d.endpoints.iter().map(|e| e.id));
            Some((rsp, ok))
        }
        zdo::SIMPLE_DESC_REQ => {
            let ep = d.endpoints.iter().find(|e| e.id == a[3])?;
            Some((rsp, zcl::simple_desc_rsp(tsn, d.nwk, ep)))
        }
        zdo::BIND_REQ | zdo::UNBIND_REQ => {
            let cl = u16::from_le_bytes([a[10], a[11]]);
            let dst = match a[12] {
                0x01 => BindDst::Group(u16::from_le_bytes([a[13], a[14]])),
                _ => BindDst::Device(u64::from_le_bytes(a[13..21].try_into().ok()?), a[21]),
            };
            if req.cluster == zdo::BIND_REQ {
                d.binds.push((cl, dst));
            } else {
                let before = d.binds.len();
                d.binds.retain(|b| *b != (cl, dst));
                if before == d.binds.len() {
                    ok[1] = 0x88;
                }
            }
            Some((rsp, ok))
        }
        zdo::MGMT_LEAVE_REQ => {
            d.left = true;
            Some((rsp, ok))
        }
        _ => None,
    }
}

fn zcl_answer(d: &mut SimDevice, req: &ApsRequest) -> Option<(u16, Vec<u8>)> {
    let (h, p) = zcl::parse(&req.asdu)?;
    let cl = req.cluster;
    if !h.cluster_specific() {
        if h.command != zcl::global::READ_ATTRIBUTES {
            return None;
        }
        let ids: Vec<u16> = p.chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let str_val = |s: &str| {
            let mut v = vec![s.len() as u8];
            v.extend_from_slice(s.as_bytes());
            v
        };
        let mut out = Vec::new();
        for id in ids {
            let v: Option<(u8, Vec<u8>)> = match (cl, id) {
                (cluster::BASIC, 0x0004) => Some((0x42, str_val(&d.manufacturer))),
                (cluster::BASIC, 0x0005) => Some((0x42, str_val(&d.model))),
                (cluster::ON_OFF, 0x0000) => Some((0x10, vec![d.on as u8])),
                (cluster::LEVEL, 0x0000) => Some((0x20, vec![d.level])),
                (cluster::COLOR, 0x0003) => Some((0x21, d.xy.0.to_le_bytes().to_vec())),
                (cluster::COLOR, 0x0004) => Some((0x21, d.xy.1.to_le_bytes().to_vec())),
                (cluster::COLOR, 0x0007) => Some((0x21, d.ct.to_le_bytes().to_vec())),
                (cluster::COLOR, 0x0008) => Some((0x30, vec![d.color_mode])),
                (cluster::COLOR, 0x400A) => Some((0x19, 0x0019u16.to_le_bytes().to_vec())),
                (cluster::COLOR, 0x400B) => Some((0x21, 250u16.to_le_bytes().to_vec())),
                (cluster::COLOR, 0x400C) => Some((0x21, 454u16.to_le_bytes().to_vec())),
                _ => None,
            };
            if let Some(v) = v {
                out.push((id, v.0, v.1));
            }
        }
        return Some((cl, zcl::read_attributes_rsp(h.tsn, &out)));
    }
    d.commands.push((cl, h.command));
    let u16_at = |i: usize| p.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    match (cl, h.command) {
        (cluster::ON_OFF, 0x00) => d.on = false,
        (cluster::ON_OFF, 0x01) => d.on = true,
        (cluster::ON_OFF, 0x02) => d.on = !d.on,
        (cluster::LEVEL, 0x04) => {
            d.level = p[0];
            d.on = p[0] > 0;
        }
        (cluster::COLOR, 0x07) => {
            d.xy = (u16_at(0)?, u16_at(2)?);
            d.color_mode = 1;
        }
        (cluster::COLOR, 0x0A) => {
            d.ct = u16_at(0)?;
            d.color_mode = 2;
        }
        (cluster::GROUPS, 0x00 | 0x03) => {
            let g = u16_at(0)?;
            let add = h.command == 0x00;
            let status = match (add, d.groups.contains(&g)) {
                (true, true) => 0x8A,
                (false, false) => 0x8B,
                _ => 0,
            };
            d.groups.retain(|&x| x != g);
            if add {
                d.groups.push(g);
            }
            if matches!(req.dst, Addr::Group(_)) {
                return None;
            }
            let mut pl = vec![status];
            pl.extend_from_slice(&g.to_le_bytes());
            let f = zcl::frame(
                zcl::fc::CLUSTER_SPECIFIC | zcl::fc::TO_CLIENT | zcl::fc::NO_DEFAULT_RESPONSE,
                h.tsn,
                h.command,
                &pl,
            );
            return Some((cl, f));
        }
        _ => {}
    }
    None
}
