//! PSI/SI sections from MPEG transport stream packets (ISO 13818-1).

use std::collections::HashMap;

pub const PACKET: usize = 188;
/// The largest section (EIT and SDT: 4096 bytes in all).
const MAX_SECTION: usize = 4096;

/// MPEG-2 CRC-32 (polynomial 0x04C11DB7, no reflection): 0 over a whole
/// section, its CRC included, when the section is intact.
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc ^= u32::from(b) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 { (crc << 1) ^ 0x04c1_1db7 } else { crc << 1 };
        }
    }
    crc
}

#[derive(Default)]
struct Buf {
    data: Vec<u8>,
    cc: Option<u8>,
    /// A section start was seen since the last loss.
    synced: bool,
}

/// Reassembles the sections of some PIDs.
pub struct Sections {
    pids: Vec<u16>,
    rest: Vec<u8>,
    bufs: HashMap<u16, Buf>,
    in_sync: bool,
    pub packets: u64,
    pub crc_errors: u64,
}

impl Sections {
    pub fn new(pids: &[u16]) -> Sections {
        Sections {
            pids: pids.to_vec(),
            rest: Vec::new(),
            bufs: HashMap::new(),
            in_sync: false,
            packets: 0,
            crc_errors: 0,
        }
    }

    /// Feed stream bytes (any split); `out` gets each whole section with
    /// its PID. Sections with a section syntax are passed on only with a
    /// good CRC.
    pub fn push(&mut self, data: &[u8], out: &mut impl FnMut(u16, &[u8])) {
        self.rest.extend_from_slice(data);
        let mut i = 0;
        while i + PACKET <= self.rest.len() {
            if self.rest[i] != 0x47 {
                self.in_sync = false;
                i += 1;
                continue;
            }
            // Out of sync: in step again once two more packets follow, or
            // where the data ends with whole packets (an RTP datagram).
            if !self.in_sync {
                let len = self.rest.len();
                if i + 3 * PACKET > len {
                    if (len - i).is_multiple_of(PACKET) && (i..len).step_by(PACKET).all(|k| self.rest[k] == 0x47) {
                        self.in_sync = true;
                    } else {
                        break;
                    }
                } else if self.rest[i + PACKET] != 0x47 || self.rest[i + 2 * PACKET] != 0x47 {
                    i += 1;
                    continue;
                }
                self.in_sync = true;
            }
            let p: [u8; PACKET] = self.rest[i..i + PACKET].try_into().expect("a packet");
            self.packet(&p, out);
            i += PACKET;
        }
        self.rest.drain(..i);
    }

    fn packet(&mut self, p: &[u8; PACKET], out: &mut impl FnMut(u16, &[u8])) {
        self.packets += 1;
        let pid = u16::from(p[1] & 0x1f) << 8 | u16::from(p[2]);
        if p[1] & 0x80 != 0 || !self.pids.contains(&pid) {
            return;
        }
        let start = p[1] & 0x40 != 0;
        let cc = p[3] & 0x0f;
        let payload = match (p[3] >> 4) & 3 {
            1 => &p[4..],
            3 => match p.get(5 + usize::from(p[4])..) {
                Some(rest) if !rest.is_empty() => rest,
                _ => return,
            },
            _ => return,
        };
        let buf = self.bufs.entry(pid).or_default();
        match buf.cc {
            Some(last) if last == cc => return, // a repeated packet
            Some(last) if (last + 1) & 0x0f != cc => {
                buf.data.clear();
                buf.synced = false;
            }
            _ => {}
        }
        buf.cc = Some(cc);
        let mut crc_errors = 0;
        if start {
            let pointer = usize::from(payload[0]);
            let Some(tail) = payload.get(1..1 + pointer) else {
                buf.data.clear();
                buf.synced = false;
                return;
            };
            if buf.synced {
                buf.data.extend_from_slice(tail);
                crc_errors += drain(pid, &mut buf.data, &mut buf.synced, out);
            }
            buf.data.clear();
            buf.data.extend_from_slice(&payload[1 + pointer..]);
            buf.synced = true;
        } else if buf.synced {
            buf.data.extend_from_slice(payload);
        } else {
            return;
        }
        crc_errors += drain(pid, &mut buf.data, &mut buf.synced, out);
        self.crc_errors += crc_errors;
    }
}

/// Pass on the whole sections at the start of `data`; keep the rest.
fn drain(pid: u16, data: &mut Vec<u8>, synced: &mut bool, out: &mut impl FnMut(u16, &[u8])) -> u64 {
    let mut errors = 0;
    loop {
        if data.first() == Some(&0xff) {
            // Stuffing to the end of the packet; the next section starts anew.
            data.clear();
            *synced = false;
            return errors;
        }
        if data.len() < 3 {
            return errors;
        }
        let len = 3 + (usize::from(data[1] & 0x0f) << 8 | usize::from(data[2]));
        if len > MAX_SECTION {
            data.clear();
            *synced = false;
            return errors;
        }
        if data.len() < len {
            return errors;
        }
        let syntax = data[1] & 0x80 != 0;
        if !syntax || (len >= 12 && crc32(&data[..len]) == 0) {
            out(pid, &data[..len]);
        } else {
            errors += 1;
        }
        data.drain(..len);
    }
}

/// Builders of test streams and a fake SAT>IP box (for tests here and
/// in prmpd: feature `test-support`).
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub mod tests {
    use super::*;

    /// A section with header bytes `head` (table id first), a body and
    /// its CRC.
    pub fn section(table_id: u8, ext: u16, version: u8, number: u8, last: u8, body: &[u8]) -> Vec<u8> {
        let len = 5 + body.len() + 4;
        let mut s = vec![table_id, 0xb0 | (len >> 8) as u8, len as u8];
        s.extend_from_slice(&ext.to_be_bytes());
        s.push(0xc1 | (version & 0x1f) << 1);
        s.extend_from_slice(&[number, last]);
        s.extend_from_slice(body);
        let crc = crc32(&s);
        s.extend_from_slice(&crc.to_be_bytes());
        s
    }

    /// Sections as TS packets on `pid`, each section starting a packet;
    /// `cc` counts on.
    pub fn packets(pid: u16, sections: &[Vec<u8>], cc: &mut u8) -> Vec<u8> {
        let mut out = Vec::new();
        for s in sections {
            let mut data = vec![0u8];
            data.extend_from_slice(s);
            for (i, chunk) in data.chunks(PACKET - 4).enumerate() {
                let mut p = vec![0x47, (pid >> 8) as u8 | if i == 0 { 0x40 } else { 0 }, pid as u8, 0x10 | *cc];
                *cc = (*cc + 1) & 0x0f;
                p.extend_from_slice(chunk);
                p.resize(PACKET, 0xff);
                out.extend(p);
            }
        }
        out
    }

    #[test]
    fn crc() {
        assert_eq!(crc32(b"123456789"), 0x0376_e6e7);
        let s = section(0x42, 1, 0, 0, 0, b"abc");
        assert_eq!(crc32(&s), 0);
    }

    #[test]
    fn reassembles() {
        let long: Vec<u8> = (0..900u32).map(|i| i as u8).collect();
        let a = section(0x50, 7, 3, 0, 1, &long);
        let b = section(0x50, 7, 3, 1, 1, b"short");
        let mut cc = 0;
        let mut ts = vec![0x00, 0x12, 0x47, 0x47]; // junk before the first packet
        ts.extend(packets(0x12, &[a.clone(), b.clone()], &mut cc));
        // Another PID in between is left out.
        ts.extend(packets(0x100, &[section(0x02, 1, 0, 0, 0, b"x")], &mut 0));
        let mut s = Sections::new(&[0x12]);
        let mut got = Vec::new();
        for chunk in ts.chunks(100) {
            s.push(chunk, &mut |pid, sec| got.push((pid, sec.to_vec())));
        }
        assert_eq!(got, vec![(0x12, a.clone()), (0x12, b)]);
        // A damaged section is dropped and counted.
        let mut bad = a;
        bad[20] ^= 1;
        let mut s = Sections::new(&[0x12]);
        let mut n = 0;
        s.push(&packets(0x12, &[bad], &mut 0), &mut |_, _| n += 1);
        assert_eq!((n, s.crc_errors), (0, 1));
    }

    #[test]
    fn two_sections_in_a_packet_and_lost_packets() {
        let a = section(0x4e, 1, 0, 0, 1, b"one");
        let b = section(0x4e, 1, 0, 1, 1, b"two");
        let mut both = vec![0u8];
        both.extend_from_slice(&a);
        both.extend_from_slice(&b);
        let mut p = vec![0x47, 0x40, 0x12, 0x10];
        p.extend_from_slice(&both);
        p.resize(PACKET, 0xff);
        let mut s = Sections::new(&[0x12]);
        let mut got = 0;
        s.push(&p, &mut |_, _| got += 1);
        assert_eq!(got, 2);
        // A section across packets whose second packet is lost.
        let long = section(0x50, 1, 0, 0, 0, &[7u8; 400]);
        let mut cc = 1;
        let ts = packets(0x12, std::slice::from_ref(&long), &mut cc);
        let mut lossy = ts[..PACKET].to_vec();
        lossy.extend_from_slice(&ts[2 * PACKET..]);
        let mut got = 0;
        s.push(&lossy, &mut |_, _| got += 1);
        assert_eq!(got, 0);
        s.push(&packets(0x12, &[long], &mut cc), &mut |_, _| got += 1);
        assert_eq!(got, 1, "found again at the next section start");
    }
}
