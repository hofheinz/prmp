//! The deCONZ serial protocol (ConBee II/III, RaspBee): SLIP-framed
//! commands with a checksum, a sequence number to match answers, and the
//! "APS data" commands that carry Zigbee frames to and from the network.
//!
//! Frame: `command, sequence, status, length (u16 LE, whole frame), payload`,
//! then the two's complement of the byte sum (u16 LE); SLIP-escaped and
//! ended (and started) by 0xC0.

pub const END: u8 = 0xC0;
const ESC: u8 = 0xDB;
const ESC_END: u8 = 0xDC;
const ESC_ESC: u8 = 0xDD;

/// Command identifiers.
pub mod cmd {
    pub const APS_DATA_CONFIRM: u8 = 0x04;
    pub const DEVICE_STATE: u8 = 0x07;
    pub const CHANGE_NETWORK_STATE: u8 = 0x08;
    pub const READ_PARAMETER: u8 = 0x0A;
    pub const WRITE_PARAMETER: u8 = 0x0B;
    pub const VERSION: u8 = 0x0D;
    pub const DEVICE_STATE_CHANGED: u8 = 0x0E;
    pub const APS_DATA_REQUEST: u8 = 0x12;
    pub const APS_DATA_INDICATION: u8 = 0x17;
    pub const MAC_POLL: u8 = 0x1C;
}

/// Network parameters (read/write parameter).
pub mod param {
    pub const MAC_ADDRESS: u8 = 0x01;
    pub const NWK_PANID: u8 = 0x05;
    pub const NWK_ADDRESS: u8 = 0x07;
    pub const NWK_EXTENDED_PANID: u8 = 0x08;
    pub const APS_DESIGNED_COORDINATOR: u8 = 0x09;
    pub const CHANNEL_MASK: u8 = 0x0A;
    pub const APS_EXTENDED_PANID: u8 = 0x0B;
    pub const TRUST_CENTER_ADDRESS: u8 = 0x0E;
    pub const SECURITY_MODE: u8 = 0x10;
    /// An endpoint slot of the stick: slot index, then a simple descriptor.
    pub const CONFIGURE_ENDPOINT: u8 = 0x13;
    pub const USE_PREDEFINED_NWK_PANID: u8 = 0x15;
    pub const NETWORK_KEY: u8 = 0x18;
    /// A link key: the partner's IEEE address, then the key.
    pub const LINK_KEY: u8 = 0x19;
    pub const CURRENT_CHANNEL: u8 = 0x1C;
    pub const PERMIT_JOIN: u8 = 0x21;
    pub const PROTOCOL_VERSION: u8 = 0x22;
    pub const NWK_UPDATE_ID: u8 = 0x24;
    pub const WATCHDOG_TTL: u8 = 0x26;
}

/// Bits of the device state byte.
pub mod state {
    /// Bits 0–1: offline 0, joining 1, connected 2, leaving 3.
    pub const NETWORK_MASK: u8 = 0x03;
    pub const CONNECTED: u8 = 0x02;
    pub const OFFLINE: u8 = 0x00;
    pub const APS_CONFIRM: u8 = 0x04;
    pub const APS_INDICATION: u8 = 0x08;
    pub const APS_REQUEST_FREE: u8 = 0x20;
}

/// Status of an answer.
pub const SUCCESS: u8 = 0x00;

pub fn status_text(s: u8) -> &'static str {
    match s {
        0 => "success",
        1 => "failure",
        2 => "busy",
        3 => "timeout",
        4 => "unsupported",
        5 => "error",
        6 => "no network",
        7 => "invalid value",
        _ => "unknown status",
    }
}

/// Checksum: the two's complement of the byte sum.
pub fn checksum(data: &[u8]) -> u16 {
    let sum = data.iter().fold(0u16, |a, &b| a.wrapping_add(b as u16));
    (!sum).wrapping_add(1)
}

/// A frame (without checksum), checksummed, escaped and delimited.
pub fn encode(frame: &[u8]) -> Vec<u8> {
    let mut raw = frame.to_vec();
    raw.extend_from_slice(&checksum(frame).to_le_bytes());
    let mut out = Vec::with_capacity(raw.len() + 4);
    out.push(END);
    for b in raw {
        match b {
            END => out.extend_from_slice(&[ESC, ESC_END]),
            ESC => out.extend_from_slice(&[ESC, ESC_ESC]),
            _ => out.push(b),
        }
    }
    out.push(END);
    out
}

/// Collects bytes into frames; drops frames with a bad checksum.
#[derive(Default)]
pub struct Decoder {
    buf: Vec<u8>,
    esc: bool,
}

impl Decoder {
    /// A complete frame (checksum checked and removed), if `b` ended one.
    pub fn push(&mut self, b: u8) -> Option<Vec<u8>> {
        match b {
            END => {
                self.esc = false;
                let f = std::mem::take(&mut self.buf);
                if f.len() < 3 {
                    return None; // a start marker, or noise
                }
                let (body, crc) = f.split_at(f.len() - 2);
                if checksum(body).to_le_bytes() != crc {
                    tracing::debug!("zigbee: frame with a bad checksum dropped");
                    return None;
                }
                Some(body.to_vec())
            }
            ESC => {
                self.esc = true;
                None
            }
            _ => {
                let b = if self.esc {
                    self.esc = false;
                    match b {
                        ESC_END => END,
                        ESC_ESC => ESC,
                        other => other,
                    }
                } else {
                    b
                };
                if self.buf.len() < 4096 {
                    self.buf.push(b);
                }
                None
            }
        }
    }
}

/// A frame to send: header with the total length, then the payload.
pub fn frame(command: u8, seq: u8, payload: &[u8]) -> Vec<u8> {
    let len = (5 + payload.len()) as u16;
    let mut f = vec![command, seq, 0];
    f.extend_from_slice(&len.to_le_bytes());
    f.extend_from_slice(payload);
    f
}

/// A received frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rx {
    pub command: u8,
    pub seq: u8,
    pub status: u8,
    pub payload: Vec<u8>,
}

impl Rx {
    pub fn parse(f: &[u8]) -> Option<Rx> {
        if f.len() < 5 {
            return None;
        }
        let len = u16::from_le_bytes([f[3], f[4]]) as usize;
        let end = len.clamp(5, f.len());
        Some(Rx { command: f[0], seq: f[1], status: f[2], payload: f[5..end].to_vec() })
    }

    /// The device state this answer carries, if it carries one.
    pub fn device_state(&self) -> Option<u8> {
        let p = &self.payload;
        match self.command {
            cmd::DEVICE_STATE | cmd::DEVICE_STATE_CHANGED => p.first().copied(),
            cmd::APS_DATA_REQUEST | cmd::APS_DATA_CONFIRM | cmd::APS_DATA_INDICATION if self.status == SUCCESS => {
                p.get(2).copied()
            }
            _ => None,
        }
    }
}

/// Little-endian reader over a payload.
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Reader { data, pos: 0 }
    }
    pub fn u8(&mut self) -> Option<u8> {
        let b = *self.data.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }
    pub fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.bytes(2)?.try_into().ok()?))
    }
    pub fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.bytes(4)?.try_into().ok()?))
    }
    pub fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.bytes(8)?.try_into().ok()?))
    }
    pub fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.data.get(self.pos..self.pos + n)?;
        self.pos += n;
        Some(s)
    }
    pub fn rest(&mut self) -> &'a [u8] {
        let s = &self.data[self.pos.min(self.data.len())..];
        self.pos = self.data.len();
        s
    }
    pub fn left(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }
}

/// An address on the network.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Addr {
    Group(u16),
    Nwk(u16),
    Ieee(u64),
    /// Both, as indications may give them.
    NwkIeee(u16, u64),
}

impl Addr {
    pub fn nwk(&self) -> Option<u16> {
        match *self {
            Addr::Nwk(n) | Addr::NwkIeee(n, _) => Some(n),
            _ => None,
        }
    }
    pub fn ieee(&self) -> Option<u64> {
        match *self {
            Addr::Ieee(i) | Addr::NwkIeee(_, i) => Some(i),
            _ => None,
        }
    }

    /// Address mode and address (no endpoint).
    pub fn write(&self, out: &mut Vec<u8>) {
        match *self {
            Addr::Group(g) => {
                out.push(0x01);
                out.extend_from_slice(&g.to_le_bytes());
            }
            Addr::Nwk(n) => {
                out.push(0x02);
                out.extend_from_slice(&n.to_le_bytes());
            }
            Addr::Ieee(i) => {
                out.push(0x03);
                out.extend_from_slice(&i.to_le_bytes());
            }
            Addr::NwkIeee(n, i) => {
                out.push(0x04);
                out.extend_from_slice(&n.to_le_bytes());
                out.extend_from_slice(&i.to_le_bytes());
            }
        }
    }

    pub fn read(r: &mut Reader) -> Option<Addr> {
        Some(match r.u8()? {
            0x01 => Addr::Group(r.u16()?),
            0x02 => Addr::Nwk(r.u16()?),
            0x03 => Addr::Ieee(r.u64()?),
            0x04 => {
                let n = r.u16()?;
                Addr::NwkIeee(n, r.u64()?)
            }
            _ => return None,
        })
    }
}

/// Transmit options of an APS data request.
pub mod tx {
    /// Encrypt with the network key. Every frame in our (secured) network
    /// needs it: without it the ConBee III drops frames (confirm 0xA7),
    /// among them the permit-join broadcast that opens the network.
    pub const NWK_SECURITY: u8 = 0x02;
    pub const APS_ACK: u8 = 0x04;
}

/// An outgoing Zigbee frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApsRequest {
    pub request_id: u8,
    pub dst: Addr,
    /// Destination endpoint (not for groups).
    pub dst_ep: u8,
    pub profile: u16,
    pub cluster: u16,
    pub src_ep: u8,
    pub asdu: Vec<u8>,
    pub tx_options: u8,
    pub radius: u8,
}

impl ApsRequest {
    /// The command's payload.
    pub fn payload(&self) -> Vec<u8> {
        let mut b = vec![self.request_id, 0x00];
        self.dst.write(&mut b);
        if !matches!(self.dst, Addr::Group(_)) {
            b.push(self.dst_ep);
        }
        b.extend_from_slice(&self.profile.to_le_bytes());
        b.extend_from_slice(&self.cluster.to_le_bytes());
        b.push(self.src_ep);
        b.extend_from_slice(&(self.asdu.len() as u16).to_le_bytes());
        b.extend_from_slice(&self.asdu);
        b.push(self.tx_options);
        b.push(self.radius);
        with_length(b)
    }

    pub fn parse(payload: &[u8]) -> Option<ApsRequest> {
        let mut r = Reader::new(payload);
        r.u16()?;
        let request_id = r.u8()?;
        let _flags = r.u8()?;
        let dst = Addr::read(&mut r)?;
        let dst_ep = if matches!(dst, Addr::Group(_)) { 0 } else { r.u8()? };
        let profile = r.u16()?;
        let cluster = r.u16()?;
        let src_ep = r.u8()?;
        let n = r.u16()? as usize;
        let asdu = r.bytes(n)?.to_vec();
        Some(ApsRequest {
            request_id,
            dst,
            dst_ep,
            profile,
            cluster,
            src_ep,
            asdu,
            tx_options: r.u8()?,
            radius: r.u8()?,
        })
    }
}

/// A received Zigbee frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Indication {
    pub dst: Addr,
    pub dst_ep: u8,
    pub src: Addr,
    pub src_ep: u8,
    pub profile: u16,
    pub cluster: u16,
    pub asdu: Vec<u8>,
    pub lqi: u8,
    pub rssi: i8,
}

impl Indication {
    /// From an `aps_data_indication` answer.
    pub fn parse(payload: &[u8]) -> Option<Indication> {
        let mut r = Reader::new(payload);
        r.u16()?;
        let _state = r.u8()?;
        let dst = Addr::read(&mut r)?;
        let dst_ep = r.u8()?;
        let src = Addr::read(&mut r)?;
        let src_ep = r.u8()?;
        let profile = r.u16()?;
        let cluster = r.u16()?;
        let n = r.u16()? as usize;
        let asdu = r.bytes(n)?.to_vec();
        // reserved ×2, lqi, reserved ×4, rssi (absent from old firmware)
        let tail = r.rest();
        let lqi = tail.get(2).copied().unwrap_or(0);
        let rssi = tail.get(7).map(|&b| b as i8).unwrap_or(0);
        Some(Indication { dst, dst_ep, src, src_ep, profile, cluster, asdu, lqi, rssi })
    }

    /// The answer payload the stick sends (for the simulator).
    pub fn payload(&self, device_state: u8) -> Vec<u8> {
        let mut b = vec![device_state];
        self.dst.write(&mut b);
        b.push(self.dst_ep);
        self.src.write(&mut b);
        b.push(self.src_ep);
        b.extend_from_slice(&self.profile.to_le_bytes());
        b.extend_from_slice(&self.cluster.to_le_bytes());
        b.extend_from_slice(&(self.asdu.len() as u16).to_le_bytes());
        b.extend_from_slice(&self.asdu);
        b.extend_from_slice(&[0, 0, self.lqi, 0, 0, 0, 0, self.rssi as u8]);
        with_length(b)
    }
}

/// The result of a sent frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirm {
    pub request_id: u8,
    pub status: u8,
}

impl Confirm {
    pub fn parse(payload: &[u8]) -> Option<Confirm> {
        let mut r = Reader::new(payload);
        r.u16()?;
        let _state = r.u8()?;
        let request_id = r.u8()?;
        let dst = Addr::read(&mut r)?;
        if !matches!(dst, Addr::Group(_)) {
            r.u8()?;
        }
        let _src_ep = r.u8()?;
        Some(Confirm { request_id, status: r.u8()? })
    }

    /// The answer payload the stick sends (for the simulator).
    pub fn payload(&self, device_state: u8, dst: Addr, dst_ep: u8) -> Vec<u8> {
        let mut b = vec![device_state, self.request_id];
        dst.write(&mut b);
        if !matches!(dst, Addr::Group(_)) {
            b.push(dst_ep);
        }
        b.push(1);
        b.push(self.status);
        b.extend_from_slice(&[0, 0, 0, 0]);
        with_length(b)
    }
}

/// Prefix a payload with its length (u16 LE).
pub fn with_length(body: Vec<u8>) -> Vec<u8> {
    let mut b = (body.len() as u16).to_le_bytes().to_vec();
    b.extend(body);
    b
}

/// `read_parameter` payload (with extra bytes for indexed parameters).
pub fn read_param(id: u8, extra: &[u8]) -> Vec<u8> {
    let mut b = vec![id];
    b.extend_from_slice(extra);
    with_length(b)
}

/// `write_parameter` payload.
pub fn write_param(id: u8, value: &[u8]) -> Vec<u8> {
    let mut b = vec![id];
    b.extend_from_slice(value);
    with_length(b)
}

/// The value in a `read_parameter` answer.
pub fn param_value(payload: &[u8]) -> Option<&[u8]> {
    payload.get(3..)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framing() {
        // The version request as zigpy-deconz sends it.
        let f = frame(cmd::VERSION, 1, &[0, 0, 0, 0]);
        assert_eq!(f, [0x0D, 0x01, 0x00, 0x09, 0x00, 0, 0, 0, 0]);
        assert_eq!(checksum(&f), 0xFFE9);
        let wire = encode(&f);
        assert_eq!(wire, [0xC0, 0x0D, 0x01, 0x00, 0x09, 0x00, 0, 0, 0, 0, 0xE9, 0xFF, 0xC0]);
        let mut d = Decoder::default();
        let got: Vec<_> = wire.iter().filter_map(|&b| d.push(b)).collect();
        assert_eq!(got, std::slice::from_ref(&f));
        // Escapes, and a corrupted frame is dropped.
        let f2 = frame(cmd::WRITE_PARAMETER, 0xC0, &[0xDB, 0xC0]);
        let mut wire2 = encode(&f2);
        assert!(wire2[1..wire2.len() - 1].iter().all(|&b| b != END));
        assert_eq!(wire2.iter().filter_map(|&b| d.push(b)).collect::<Vec<_>>(), [f2]);
        wire2[3] ^= 1;
        assert!(wire2.iter().filter_map(|&b| d.push(b)).next().is_none());
        let rx = Rx::parse(&frame(cmd::DEVICE_STATE_CHANGED, 7, &[0x22, 0])).unwrap();
        assert_eq!((rx.seq, rx.device_state()), (7, Some(0x22)));
    }

    #[test]
    fn aps_frames() {
        let req = ApsRequest {
            request_id: 5,
            dst: Addr::Nwk(0x1234),
            dst_ep: 1,
            profile: 0x0104,
            cluster: 0x0006,
            src_ep: 1,
            asdu: vec![0x11, 0x01, 0x01],
            tx_options: tx::APS_ACK,
            radius: 0,
        };
        let p = req.payload();
        assert_eq!(&p[..2], &((p.len() - 2) as u16).to_le_bytes());
        assert_eq!(ApsRequest::parse(&p), Some(req));
        let g = ApsRequest { dst: Addr::Group(7), dst_ep: 0, ..ApsRequest::parse(&p).unwrap() };
        assert_eq!(ApsRequest::parse(&g.payload()), Some(g));
        let ind = Indication {
            dst: Addr::Nwk(0),
            dst_ep: 1,
            src: Addr::NwkIeee(0x4321, 0x00124b0001020304),
            src_ep: 1,
            profile: 0x0104,
            cluster: 0x0008,
            asdu: vec![1, 2, 3],
            lqi: 200,
            rssi: -60,
        };
        assert_eq!(Indication::parse(&ind.payload(0x22)), Some(ind));
        let c = Confirm { request_id: 9, status: 0xA7 };
        assert_eq!(Confirm::parse(&c.payload(0x26, Addr::Nwk(5), 1)), Some(c.clone()));
        assert_eq!(Confirm::parse(&c.payload(0x26, Addr::Group(5), 0)), Some(c));
    }
}
