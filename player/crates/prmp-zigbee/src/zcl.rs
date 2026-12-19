//! Zigbee messages above the stick: ZDO (device management on endpoint 0)
//! and ZCL (the clusters lights and remotes speak). Builders and parsers
//! only; no I/O.

use crate::proto::Reader;

/// Home Automation profile (also used by ZLL devices for most commands).
pub const PROFILE_HA: u16 = 0x0104;
/// ZDO profile (device management, endpoint 0).
pub const PROFILE_ZDO: u16 = 0x0000;

/// Cluster IDs.
pub mod cluster {
    /// Basic: manufacturer, model.
    pub const BASIC: u16 = 0x0000;
    /// Power configuration: battery.
    pub const POWER: u16 = 0x0001;
    /// Identify: blink.
    pub const IDENTIFY: u16 = 0x0003;
    /// Groups: group membership.
    pub const GROUPS: u16 = 0x0004;
    /// Scenes (IKEA remotes also send their arrow buttons on it).
    pub const SCENES: u16 = 0x0005;
    /// On/off.
    pub const ON_OFF: u16 = 0x0006;
    /// Level control: brightness.
    pub const LEVEL: u16 = 0x0008;
    /// Colour control.
    pub const COLOR: u16 = 0x0300;
    /// Illuminance measurement.
    pub const ILLUMINANCE: u16 = 0x0400;
    /// Temperature measurement.
    pub const TEMPERATURE: u16 = 0x0402;
    /// Relative humidity measurement.
    pub const HUMIDITY: u16 = 0x0405;
    /// Occupancy sensing.
    pub const OCCUPANCY: u16 = 0x0406;
    /// IAS zone (contact and motion sensors, alarms).
    pub const IAS_ZONE: u16 = 0x0500;
}

/// ZDO cluster IDs (requests; see [`RESPONSE`](zdo::RESPONSE)).
pub mod zdo {
    /// Node_Desc_req.
    pub const NODE_DESC_REQ: u16 = 0x0002;
    /// Simple_Desc_req: an endpoint's profile, device ID and clusters.
    pub const SIMPLE_DESC_REQ: u16 = 0x0004;
    /// Active_EP_req: a device's endpoints.
    pub const ACTIVE_EP_REQ: u16 = 0x0005;
    /// Device_annce: a device announces itself (after joining or rejoining).
    pub const DEVICE_ANNCE: u16 = 0x0013;
    /// Bind_req.
    pub const BIND_REQ: u16 = 0x0021;
    /// Unbind_req.
    pub const UNBIND_REQ: u16 = 0x0022;
    /// Mgmt_Leave_req.
    pub const MGMT_LEAVE_REQ: u16 = 0x0034;
    /// Mgmt_Permit_Joining_req.
    pub const MGMT_PERMIT_JOIN_REQ: u16 = 0x0036;
    /// A response's cluster is the request's with this bit.
    pub const RESPONSE: u16 = 0x8000;
}

/// Broadcast to all routers and the coordinator.
pub const BROADCAST_ROUTERS: u16 = 0xFFFC;

// ---- ZDO ----

/// A ZDO request whose only argument is a network address (Node_Desc_req,
/// Active_EP_req): transaction number, address.
pub fn zdo_nwk(tsn: u8, nwk: u16) -> Vec<u8> {
    let mut b = vec![tsn];
    b.extend_from_slice(&nwk.to_le_bytes());
    b
}

/// Simple_Desc_req for endpoint `ep` of the device at `nwk`.
pub fn zdo_simple_desc(tsn: u8, nwk: u16, ep: u8) -> Vec<u8> {
    let mut b = zdo_nwk(tsn, nwk);
    b.push(ep);
    b
}

/// Where a binding points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindDst {
    /// A group.
    Group(u16),
    /// A device's endpoint: IEEE address and endpoint.
    Device(u64, u8),
}

/// Bind_req / Unbind_req.
pub fn zdo_bind(tsn: u8, src_ieee: u64, src_ep: u8, cluster: u16, dst: BindDst) -> Vec<u8> {
    let mut b = vec![tsn];
    b.extend_from_slice(&src_ieee.to_le_bytes());
    b.push(src_ep);
    b.extend_from_slice(&cluster.to_le_bytes());
    match dst {
        BindDst::Group(g) => {
            b.push(0x01);
            b.extend_from_slice(&g.to_le_bytes());
        }
        BindDst::Device(ieee, ep) => {
            b.push(0x03);
            b.extend_from_slice(&ieee.to_le_bytes());
            b.push(ep);
        }
    }
    b
}

/// Mgmt_Leave_req: the device leaves (without rejoining).
pub fn zdo_leave(tsn: u8, ieee: u64) -> Vec<u8> {
    let mut b = vec![tsn];
    b.extend_from_slice(&ieee.to_le_bytes());
    b.push(0);
    b
}

/// Mgmt_Permit_Joining_req. The specification wants trust-centre
/// significance always 1; EmberZNet-based sticks (ConBee III) answer a 0
/// with INV_REQUESTTYPE (0x80).
pub fn zdo_permit_join(tsn: u8, seconds: u8) -> Vec<u8> {
    vec![tsn, seconds, 1]
}

/// A device announcing itself (after joining or rejoining).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Annce {
    /// Its network address (new after rejoining).
    pub nwk: u16,
    /// Its IEEE address.
    pub ieee: u64,
    /// MAC capability bits.
    pub capability: u8,
}

impl Annce {
    /// Mains powered (not a sleepy battery device).
    pub fn mains(&self) -> bool {
        self.capability & 0x04 != 0
    }
    /// Whether it routes for others (mains-powered lights and plugs do).
    pub fn router(&self) -> bool {
        self.capability & 0x02 != 0
    }
}

/// Parses a Device_annce; `None` if it is too short.
pub fn parse_annce(asdu: &[u8]) -> Option<Annce> {
    let mut r = Reader::new(asdu);
    r.u8()?;
    Some(Annce { nwk: r.u16()?, ieee: r.u64()?, capability: r.u8()? })
}

/// Status of a ZDO response (after the transaction number).
pub fn zdo_status(asdu: &[u8]) -> Option<u8> {
    asdu.get(1).copied()
}

/// Active_EP_rsp: the endpoints.
pub fn parse_active_ep(asdu: &[u8]) -> Option<Vec<u8>> {
    let mut r = Reader::new(asdu);
    r.u8()?;
    if r.u8()? != 0 {
        return None;
    }
    r.u16()?;
    let n = r.u8()? as usize;
    Some(r.bytes(n)?.to_vec())
}

/// An endpoint of a device, from its simple descriptor.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Endpoint {
    /// Endpoint number (1–240).
    pub id: u8,
    /// Profile ID.
    pub profile: u16,
    /// Device type within the profile.
    pub device_id: u16,
    /// Server clusters: what it does (a light's on/off, level, colour).
    pub inputs: Vec<u16>,
    /// Client clusters: what it sends (a remote's on/off, level, scenes).
    pub outputs: Vec<u16>,
}

/// Simple_Desc_rsp.
pub fn parse_simple_desc(asdu: &[u8]) -> Option<Endpoint> {
    let mut r = Reader::new(asdu);
    r.u8()?;
    if r.u8()? != 0 {
        return None;
    }
    r.u16()?;
    let _len = r.u8()?;
    let id = r.u8()?;
    let profile = r.u16()?;
    let device_id = r.u16()?;
    r.u8()?;
    let n = r.u8()? as usize;
    let inputs = (0..n).map(|_| r.u16()).collect::<Option<Vec<_>>>()?;
    let n = r.u8()? as usize;
    let outputs = (0..n).map(|_| r.u16()).collect::<Option<Vec<_>>>()?;
    Some(Endpoint { id, profile, device_id, inputs, outputs })
}

/// Build a Simple_Desc_rsp (for the simulator).
pub fn simple_desc_rsp(tsn: u8, nwk: u16, ep: &Endpoint) -> Vec<u8> {
    let mut d = vec![ep.id];
    d.extend_from_slice(&ep.profile.to_le_bytes());
    d.extend_from_slice(&ep.device_id.to_le_bytes());
    d.push(1);
    d.push(ep.inputs.len() as u8);
    ep.inputs.iter().for_each(|c| d.extend_from_slice(&c.to_le_bytes()));
    d.push(ep.outputs.len() as u8);
    ep.outputs.iter().for_each(|c| d.extend_from_slice(&c.to_le_bytes()));
    let mut b = vec![tsn, 0];
    b.extend_from_slice(&nwk.to_le_bytes());
    b.push(d.len() as u8);
    b.extend(d);
    b
}

// ---- ZCL ----

/// ZCL frame control bits.
pub mod fc {
    /// A cluster's own command (not a global one).
    pub const CLUSTER_SPECIFIC: u8 = 0x01;
    /// A manufacturer code follows.
    pub const MANUFACTURER: u8 = 0x04;
    /// Server to client (answers and reports).
    pub const TO_CLIENT: u8 = 0x08;
    /// Do not send a default response.
    pub const NO_DEFAULT_RESPONSE: u8 = 0x10;
}

/// Global ZCL commands (the same in every cluster).
pub mod global {
    /// Read attributes.
    pub const READ_ATTRIBUTES: u8 = 0x00;
    /// The answer to a read.
    pub const READ_ATTRIBUTES_RSP: u8 = 0x01;
    /// Attributes reported unasked.
    pub const REPORT_ATTRIBUTES: u8 = 0x0A;
    /// Default response: status of a command.
    pub const DEFAULT_RSP: u8 = 0x0B;
}

/// A ZCL frame's header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    /// Frame control ([`fc`] bits).
    pub control: u8,
    /// Manufacturer code, for manufacturer-specific frames.
    pub manufacturer: Option<u16>,
    /// Transaction sequence number.
    pub tsn: u8,
    /// Command ID ([`global`] or the cluster's own).
    pub command: u8,
}

impl Header {
    /// Whether it is a cluster's own command.
    pub fn cluster_specific(&self) -> bool {
        self.control & fc::CLUSTER_SPECIFIC != 0
    }
    /// Whether it goes from server to client (an answer or report).
    pub fn to_client(&self) -> bool {
        self.control & fc::TO_CLIENT != 0
    }
}

/// Splits a ZCL frame into header and payload; `None` if the header is
/// incomplete.
pub fn parse(asdu: &[u8]) -> Option<(Header, &[u8])> {
    let mut r = Reader::new(asdu);
    let control = r.u8()?;
    let manufacturer = if control & fc::MANUFACTURER != 0 { Some(r.u16()?) } else { None };
    let tsn = r.u8()?;
    let command = r.u8()?;
    Some((Header { control, manufacturer, tsn, command }, r.rest()))
}

/// A ZCL frame from the coordinator (client) to a device (server).
pub fn frame(control: u8, tsn: u8, command: u8, payload: &[u8]) -> Vec<u8> {
    let mut b = vec![control, tsn, command];
    b.extend_from_slice(payload);
    b
}

/// A cluster command; groups get no default response.
pub fn command(tsn: u8, command: u8, payload: &[u8], group: bool) -> Vec<u8> {
    let c = fc::CLUSTER_SPECIFIC | if group { fc::NO_DEFAULT_RESPONSE } else { 0 };
    frame(c, tsn, command, payload)
}

/// Read attributes `attrs` (global command, client to server).
pub fn read_attributes(tsn: u8, attrs: &[u16]) -> Vec<u8> {
    let p: Vec<u8> = attrs.iter().flat_map(|a| a.to_le_bytes()).collect();
    frame(0, tsn, global::READ_ATTRIBUTES, &p)
}

/// An attribute value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// Boolean.
    Bool(bool),
    /// Unsigned integer, bitmap or enumeration; floats and times as their raw
    /// bits.
    Uint(u64),
    /// Signed integer.
    Int(i64),
    /// Character string (lossy UTF-8, trailing NULs and spaces removed).
    Str(String),
    /// A type that is not read.
    Other,
}

impl Value {
    /// As an unsigned number (booleans as 0 or 1), if it is one.
    pub fn as_u64(&self) -> Option<u64> {
        match *self {
            Value::Uint(u) => Some(u),
            Value::Bool(b) => Some(b as u64),
            Value::Int(i) if i >= 0 => Some(i as u64),
            _ => None,
        }
    }
}

fn read_value(r: &mut Reader, ty: u8) -> Option<Value> {
    let uint = |r: &mut Reader, n: usize| -> Option<u64> {
        let b = r.bytes(n)?;
        Some(b.iter().rev().fold(0u64, |a, &x| (a << 8) | x as u64))
    };
    Some(match ty {
        0x10 => Value::Bool(r.u8()? != 0),
        0x08 | 0x18 | 0x20 | 0x30 => Value::Uint(r.u8()? as u64),
        0x09 | 0x19 | 0x21 | 0x31 | 0x38 => Value::Uint(r.u16()? as u64),
        0x0a | 0x1a | 0x22 => Value::Uint(uint(r, 3)?),
        0x0b | 0x1b | 0x23 | 0x39 | 0xe2 => Value::Uint(r.u32()? as u64),
        0x24..=0x27 => Value::Uint(uint(r, (ty - 0x1f) as usize)?),
        0xf0 => Value::Uint(r.u64()?),
        0x28 => Value::Int(r.u8()? as i8 as i64),
        0x29 => Value::Int(r.u16()? as i16 as i64),
        0x2b => Value::Int(r.u32()? as i32 as i64),
        0x41 | 0x42 => {
            let n = r.u8()?;
            if n == 0xff {
                return Some(Value::Str(String::new()));
            }
            let b = r.bytes(n as usize)?;
            Value::Str(String::from_utf8_lossy(b).trim_end_matches('\0').trim().to_string())
        }
        _ => return None,
    })
}

/// Attributes in a read-attributes answer or a report.
pub fn parse_attributes(command: u8, payload: &[u8]) -> Vec<(u16, Value)> {
    let mut r = Reader::new(payload);
    let mut out = Vec::new();
    while r.left() >= 3 {
        let Some(id) = r.u16() else { break };
        if command == global::READ_ATTRIBUTES_RSP {
            match r.u8() {
                Some(0) => {}
                Some(_) => continue, // unsupported attribute: no value follows
                None => break,
            }
        }
        let Some(ty) = r.u8() else { break };
        match read_value(&mut r, ty) {
            Some(v) => out.push((id, v)),
            None => break, // unknown type: the rest cannot be read
        }
    }
    out
}

/// Build a read-attributes answer (for the simulator): (id, type, bytes).
pub fn read_attributes_rsp(tsn: u8, attrs: &[(u16, u8, Vec<u8>)]) -> Vec<u8> {
    let mut p = Vec::new();
    for (id, ty, v) in attrs {
        p.extend_from_slice(&id.to_le_bytes());
        p.push(0);
        p.push(*ty);
        p.extend_from_slice(v);
    }
    frame(fc::TO_CLIENT | fc::NO_DEFAULT_RESPONSE, tsn, global::READ_ATTRIBUTES_RSP, &p)
}

/// Attribute IDs (the cluster is given with each).
pub mod attr {
    /// Basic: manufacturer name.
    pub const MANUFACTURER: u16 = 0x0004;
    /// Basic: model identifier.
    pub const MODEL: u16 = 0x0005;
    /// On/off: whether on.
    pub const ON_OFF: u16 = 0x0000;
    /// Level control: current level (0–254).
    pub const CURRENT_LEVEL: u16 = 0x0000;
    /// Colour control: CIE x (0–65279, for 0–1).
    pub const CURRENT_X: u16 = 0x0003;
    /// Colour control: CIE y (0–65279, for 0–1).
    pub const CURRENT_Y: u16 = 0x0004;
    /// Colour control: colour temperature in mired.
    pub const COLOR_TEMP: u16 = 0x0007;
    /// Colour control: the mode in use (0 hue/saturation, 1 xy, 2 temperature).
    pub const COLOR_MODE: u16 = 0x0008;
    /// Colour control: what the light can do ([`caps`](super::caps)).
    pub const COLOR_CAPABILITIES: u16 = 0x400A;
    /// Colour control: lowest colour temperature in mired (coolest).
    pub const CT_MIN: u16 = 0x400B;
    /// Colour control: highest colour temperature in mired (warmest).
    pub const CT_MAX: u16 = 0x400C;
}

/// Colour capability bits.
pub mod caps {
    /// Hue and saturation.
    pub const HUE_SAT: u16 = 0x01;
    /// CIE xy.
    pub const XY: u16 = 0x08;
    /// Colour temperature.
    pub const COLOR_TEMP: u16 = 0x10;
}

/// On/off cluster commands.
pub mod on_off {
    /// Off.
    pub const OFF: u8 = 0x00;
    /// On.
    pub const ON: u8 = 0x01;
    /// Toggle.
    pub const TOGGLE: u8 = 0x02;
}

/// Level: move to level with on/off (level 0–254, transition in 1/10 s).
pub fn move_to_level(level: u8, tenths: u16) -> (u8, Vec<u8>) {
    let mut p = vec![level];
    p.extend_from_slice(&tenths.to_le_bytes());
    (0x04, p)
}

/// Level: step up or down by `step` with on/off (in 1/10 s).
pub fn step_level(up: bool, step: u8, tenths: u16) -> (u8, Vec<u8>) {
    let mut p = vec![if up { 0 } else { 1 }, step];
    p.extend_from_slice(&tenths.to_le_bytes());
    (0x06, p)
}

/// Level: move up or down at `rate` steps per second with on/off, until
/// stopped ([`STOP_LEVEL`]).
pub fn move_level(up: bool, rate: u8) -> (u8, Vec<u8>) {
    (0x05, vec![if up { 0 } else { 1 }, rate.max(1)])
}

/// Level: stop moving (with on/off).
pub const STOP_LEVEL: u8 = 0x07;

/// Colour: move to colour (CIE xy).
pub fn move_to_xy(x: f64, y: f64, tenths: u16) -> (u8, Vec<u8>) {
    let q = |v: f64| ((v.clamp(0.0, 1.0) * 65535.0).round() as u16).min(0xFEFF);
    let mut p = q(x).to_le_bytes().to_vec();
    p.extend_from_slice(&q(y).to_le_bytes());
    p.extend_from_slice(&tenths.to_le_bytes());
    (0x07, p)
}

/// Colour: move to colour temperature (mired).
pub fn move_to_color_temp(mired: u16, tenths: u16) -> (u8, Vec<u8>) {
    let mut p = mired.to_le_bytes().to_vec();
    p.extend_from_slice(&tenths.to_le_bytes());
    (0x0A, p)
}

/// Groups: add (with an empty name) and remove.
pub fn group_add(group: u16) -> (u8, Vec<u8>) {
    let mut p = group.to_le_bytes().to_vec();
    p.push(0);
    (0x00, p)
}
/// Groups: remove from `group`.
pub fn group_remove(group: u16) -> (u8, Vec<u8>) {
    (0x03, group.to_le_bytes().to_vec())
}

/// Identify for some seconds.
pub fn identify(seconds: u16) -> (u8, Vec<u8>) {
    (0x00, seconds.to_le_bytes().to_vec())
}

/// sRGB (0–255) to CIE xy (gamma-corrected, D65).
pub fn rgb_to_xy(r: u8, g: u8, b: u8) -> (f64, f64) {
    let lin = |c: u8| {
        let c = c as f64 / 255.0;
        if c > 0.04045 { ((c + 0.055) / 1.055).powf(2.4) } else { c / 12.92 }
    };
    let (r, g, b) = (lin(r), lin(g), lin(b));
    let x = r * 0.4124 + g * 0.3576 + b * 0.1805;
    let y = r * 0.2126 + g * 0.7152 + b * 0.0722;
    let z = r * 0.0193 + g * 0.1192 + b * 0.9505;
    let sum = x + y + z;
    if sum <= 0.0 { (0.3127, 0.3290) } else { (x / sum, y / sum) }
}

/// What a remote's command means, named as Zigbee2MQTT names the actions
/// of the common remotes (IKEA's in particular).
pub fn action(cluster: u16, h: &Header, payload: &[u8]) -> Option<String> {
    if !h.cluster_specific() || h.to_client() {
        return None;
    }
    let up = || payload.first().is_some_and(|&m| m == 0);
    let s = match (cluster, h.command) {
        (cluster::ON_OFF, 0x00 | 0x40) => "off".to_string(),
        (cluster::ON_OFF, 0x01 | 0x41 | 0x42) => "on".to_string(),
        (cluster::ON_OFF, 0x02) => "toggle".to_string(),
        (cluster::LEVEL, 0x02 | 0x06) => format!("brightness_{}_click", if up() { "up" } else { "down" }),
        (cluster::LEVEL, 0x01 | 0x05) => format!("brightness_{}_hold", if up() { "up" } else { "down" }),
        (cluster::LEVEL, 0x07) => "brightness_up_release".to_string(),
        (cluster::LEVEL, 0x03) => "brightness_down_release".to_string(),
        (cluster::LEVEL, 0x00 | 0x04) => "brightness_move_to_level".to_string(),
        (cluster::SCENES, 0x05) => format!("recall_{}", payload.get(2).copied().unwrap_or(0)),
        // IKEA's arrow buttons (manufacturer-specific scene commands).
        (cluster::SCENES, 0x07) => {
            let v = u16::from_le_bytes([*payload.first()?, *payload.get(1)?]);
            if v == 2 {
                return None; // sent with a long press of the toggle button
            }
            format!("arrow_{}_click", if v == 257 { "left" } else { "right" })
        }
        (cluster::SCENES, 0x08) => {
            let v = u16::from_le_bytes([*payload.first()?, *payload.get(1)?]);
            format!("arrow_{}_hold", if v == 3329 { "left" } else { "right" })
        }
        (cluster::SCENES, 0x09) => "arrow_release".to_string(),
        _ => return None,
    };
    Some(s)
}

/// The actions a remote with these output clusters can send.
pub fn actions_of(outputs: &[u16]) -> Vec<String> {
    let mut a = Vec::new();
    if outputs.contains(&cluster::ON_OFF) {
        a.extend(["on", "off", "toggle"]);
    }
    if outputs.contains(&cluster::LEVEL) {
        a.extend([
            "brightness_up_click",
            "brightness_down_click",
            "brightness_up_hold",
            "brightness_down_hold",
            "brightness_up_release",
            "brightness_down_release",
        ]);
    }
    if outputs.contains(&cluster::SCENES) {
        a.extend(["arrow_left_click", "arrow_right_click", "arrow_left_hold", "arrow_right_hold", "arrow_release"]);
    }
    a.into_iter().map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zdo() {
        let annce = [0x81, 0x34, 0x12, 4, 3, 2, 1, 0x0b, 0x4b, 0x12, 0x00, 0x8e];
        let a = parse_annce(&annce).unwrap();
        assert_eq!((a.nwk, a.ieee), (0x1234, 0x00124b0b01020304));
        assert!(a.mains() && a.router());
        assert_eq!(parse_active_ep(&[5, 0, 0x34, 0x12, 2, 1, 242]), Some(vec![1, 242]));
        assert_eq!(parse_active_ep(&[5, 0x81, 0x34, 0x12, 0]), None);
        let ep = Endpoint {
            id: 1,
            profile: 0x0104,
            device_id: 0x010d,
            inputs: vec![0, 3, 6, 8, 0x300],
            outputs: vec![0x19],
        };
        assert_eq!(parse_simple_desc(&simple_desc_rsp(9, 0x1234, &ep)), Some(ep));
        let b = zdo_bind(1, 0x0102030405060708, 1, 6, BindDst::Group(0x0010));
        assert_eq!(b, [1, 8, 7, 6, 5, 4, 3, 2, 1, 1, 6, 0, 1, 0x10, 0]);
    }

    #[test]
    fn zcl_frames_and_attributes() {
        assert_eq!(command(7, on_off::ON, &[], false), [0x01, 7, 0x01]);
        assert_eq!(command(7, on_off::OFF, &[], true), [0x11, 7, 0x00]);
        let (c, p) = move_to_level(200, 15);
        assert_eq!((c, p), (0x04, vec![200, 15, 0]));
        assert_eq!(read_attributes(3, &[4, 5]), [0x00, 3, 0x00, 4, 0, 5, 0]);
        let rsp = read_attributes_rsp(
            3,
            &[(4, 0x42, b"\x0eIKEA of Sweden".to_vec()), (5, 0x42, b"\x0cTRADFRI bulb".to_vec()), (0, 0x10, vec![1])],
        );
        let (h, rest) = parse(&rsp).unwrap();
        assert!(h.to_client() && !h.cluster_specific() && h.tsn == 3);
        let attrs = parse_attributes(h.command, rest);
        assert_eq!(attrs[0], (4, Value::Str("IKEA of Sweden".into())));
        assert_eq!(attrs[1], (5, Value::Str("TRADFRI bulb".into())));
        assert_eq!(attrs[2], (0, Value::Bool(true)));
        // An unsupported attribute (status 0x86) has no value.
        let p = [0x07, 0x00, 0x86, 0x08, 0x00, 0x00, 0x30, 0x01];
        assert_eq!(parse_attributes(global::READ_ATTRIBUTES_RSP, &p), [(8, Value::Uint(1))]);
        // A report: id, type, value.
        assert_eq!(parse_attributes(global::REPORT_ATTRIBUTES, &[0, 0, 0x20, 0x7f]), [(0, Value::Uint(127))]);
        // A manufacturer-specific frame.
        let (h, rest) = parse(&[0x05, 0x7c, 0x11, 0x2a, 0x07, 0x01, 0x01, 0x0d, 0x00]).unwrap();
        assert_eq!((h.manufacturer, h.tsn, h.command, rest), (Some(0x117c), 0x2a, 0x07, &[1u8, 1, 0x0d, 0][..]));
    }

    #[test]
    fn colours_and_actions() {
        let (x, y) = rgb_to_xy(255, 0, 0);
        assert!((x - 0.64).abs() < 0.01 && (y - 0.33).abs() < 0.01, "{x} {y}");
        let (x, y) = rgb_to_xy(255, 255, 255);
        assert!((x - 0.3127).abs() < 0.002 && (y - 0.329).abs() < 0.002);
        assert_eq!(rgb_to_xy(0, 0, 0), (0.3127, 0.3290));
        let h = |c| Header { control: fc::CLUSTER_SPECIFIC, manufacturer: None, tsn: 1, command: c };
        assert_eq!(action(cluster::ON_OFF, &h(2), &[]).as_deref(), Some("toggle"));
        assert_eq!(action(cluster::LEVEL, &h(6), &[0, 43, 5, 0]).as_deref(), Some("brightness_up_click"));
        assert_eq!(action(cluster::LEVEL, &h(1), &[1, 83]).as_deref(), Some("brightness_down_hold"));
        let ikea = Header { control: 0x05, manufacturer: Some(0x117c), tsn: 1, command: 7 };
        assert_eq!(action(cluster::SCENES, &ikea, &[1, 1, 13, 0]).as_deref(), Some("arrow_left_click"));
        assert_eq!(action(cluster::SCENES, &ikea, &[0, 1, 13, 0]).as_deref(), Some("arrow_right_click"));
        assert_eq!(action(cluster::SCENES, &ikea, &[2, 0, 0, 0]), None);
        let report = Header { control: fc::TO_CLIENT, manufacturer: None, tsn: 1, command: 0x0a };
        assert_eq!(action(cluster::ON_OFF, &report, &[]), None);
        assert!(actions_of(&[6, 8, 5]).contains(&"arrow_right_click".to_string()));
    }
}
