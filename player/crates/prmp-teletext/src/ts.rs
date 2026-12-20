//! MPEG transport stream to teletext data units (EN 300 472): the
//! teletext stream is found in the program map (teletext descriptor), or
//! failing that by its PES packets (private stream 1 with a teletext data
//! identifier).

use std::collections::{HashMap, HashSet};

const PACKET: usize = 188;
/// A PES packet larger than this is not teletext (a few hundred bytes a
/// frame).
const MAX_PES: usize = 64 * 1024;

/// What the stream says about its teletext.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Info {
    pub pid: Option<u16>,
    /// The initial page of the teletext descriptor (type 1).
    pub initial_page: Option<u16>,
    /// Its language (ISO 639-2).
    pub language: Option<String>,
}

#[derive(Default)]
pub struct Demux {
    rest: Vec<u8>,
    pmt_pids: HashSet<u16>,
    /// Private data streams of the program map, looked at for teletext
    /// when the map names none (a missing descriptor).
    private: HashSet<u16>,
    pub info: Info,
    /// The program map was read (else PES packets are looked at).
    mapped: bool,
    pes: HashMap<u16, Vec<u8>>,
}

impl Demux {
    /// Feed bytes; `unit` gets each teletext data unit's 42 bytes (in
    /// transmission bit order).
    pub fn push(&mut self, data: &[u8], unit: &mut impl FnMut(&[u8; 42])) {
        self.rest.extend_from_slice(data);
        let mut i = 0;
        while i + PACKET <= self.rest.len() {
            if self.rest[i] != 0x47 {
                i += 1;
                continue;
            }
            // Resynchronised: the next packet must start with 0x47 too, if
            // there is one already.
            if i + 2 * PACKET <= self.rest.len() && self.rest[i + PACKET] != 0x47 {
                i += 1;
                continue;
            }
            let mut p = [0u8; PACKET];
            p.copy_from_slice(&self.rest[i..i + PACKET]);
            self.packet(&p, unit);
            i += PACKET;
        }
        self.rest.drain(..i);
    }

    fn packet(&mut self, p: &[u8; PACKET], unit: &mut impl FnMut(&[u8; 42])) {
        if p[1] & 0x80 != 0 {
            return;
        }
        let start = p[1] & 0x40 != 0;
        let pid = u16::from(p[1] & 0x1f) << 8 | u16::from(p[2]);
        let payload = match (p[3] >> 4) & 3 {
            1 => &p[4..],
            3 => {
                let skip = 5 + usize::from(p[4]);
                if skip >= PACKET {
                    return;
                }
                &p[skip..]
            }
            _ => return,
        };
        if pid == 0 {
            if start {
                self.pat(payload);
            }
            return;
        }
        if self.pmt_pids.contains(&pid) {
            if start {
                self.pmt(payload);
            }
            return;
        }
        if pid == 0x1fff {
            return;
        }
        let wanted = match self.info.pid {
            Some(t) => t == pid,
            None => !self.mapped || self.private.contains(&pid),
        };
        if !wanted {
            return;
        }
        if start {
            if let Some(done) = self.pes.remove(&pid) {
                self.pes_done(pid, &done, unit);
            }
            self.pes.insert(pid, payload.to_vec());
        } else if let Some(buf) = self.pes.get_mut(&pid) {
            if buf.len() + payload.len() > MAX_PES {
                self.pes.remove(&pid);
            } else {
                buf.extend_from_slice(payload);
            }
        }
        // Teletext PES packets say how long they are (EN 300 472): done
        // as soon as all of it is there, not only when the next one starts.
        let complete = self.pes.get(&pid).is_some_and(|b| {
            let len = b.get(4..6).map_or(0, |l| usize::from(l[0]) << 8 | usize::from(l[1]));
            len != 0 && b.len() >= 6 + len
        });
        if complete && let Some(done) = self.pes.remove(&pid) {
            self.pes_done(pid, &done, unit);
        }
    }

    fn pat(&mut self, payload: &[u8]) {
        let Some(s) = section(payload, 0x00) else { return };
        // Entries from byte 8 up to the CRC.
        for e in s[8..s.len() - 4].as_chunks::<4>().0 {
            let program = u16::from(e[0]) << 8 | u16::from(e[1]);
            if program != 0 {
                self.pmt_pids.insert(u16::from(e[2] & 0x1f) << 8 | u16::from(e[3]));
            }
        }
    }

    fn pmt(&mut self, payload: &[u8]) {
        let Some(s) = section(payload, 0x02) else { return };
        if s.len() < 16 {
            return;
        }
        let info_len = usize::from(s[10] & 0x0f) << 8 | usize::from(s[11]);
        let mut i = 12 + info_len;
        let end = s.len() - 4;
        self.mapped = true;
        while i + 5 <= end {
            let stream_type = s[i];
            let pid = u16::from(s[i + 1] & 0x1f) << 8 | u16::from(s[i + 2]);
            let es_len = usize::from(s[i + 3] & 0x0f) << 8 | usize::from(s[i + 4]);
            if stream_type == 0x06 {
                self.private.insert(pid);
            }
            let mut d = i + 5;
            let d_end = (d + es_len).min(end);
            while d + 2 <= d_end {
                let (tag, len) = (s[d], usize::from(s[d + 1]));
                let body = &s[(d + 2).min(d_end)..(d + 2 + len).min(d_end)];
                if stream_type == 0x06 && (tag == 0x56 || tag == 0x46) && self.info.pid.is_none_or(|p| p == pid) {
                    self.info.pid = Some(pid);
                    for e in body.as_chunks::<5>().0 {
                        let kind = e[3] >> 3;
                        let m = e[3] & 7;
                        let (tens, units) = (e[4] >> 4, e[4] & 15);
                        if kind == 1 && tens <= 9 && units <= 9 {
                            let m = if m == 0 { 8 } else { m };
                            self.info.initial_page = Some(u16::from(m) * 100 + u16::from(tens) * 10 + u16::from(units));
                            self.info.language = std::str::from_utf8(&e[..3]).ok().map(str::to_string);
                        }
                    }
                }
                d += 2 + len;
            }
            i = d_end;
        }
    }

    fn pes_done(&mut self, pid: u16, pes: &[u8], unit: &mut impl FnMut(&[u8; 42])) {
        // Private stream 1, with its header.
        if pes.len() < 9 || pes[..4] != [0, 0, 1, 0xbd] {
            return;
        }
        let len = usize::from(pes[4]) << 8 | usize::from(pes[5]);
        let end = if len == 0 { pes.len() } else { (6 + len).min(pes.len()) };
        let data = 9 + usize::from(pes[8]);
        if data >= end || !(0x10..=0x1f).contains(&pes[data]) {
            return;
        }
        if self.info.pid.is_none() {
            // Teletext found without a program map.
            self.info.pid = Some(pid);
            self.pes.retain(|p, _| *p == pid);
        }
        let mut i = data + 1;
        while i + 2 <= end {
            let (id, len) = (pes[i], usize::from(pes[i + 1]));
            if i + 2 + len > end {
                break;
            }
            if (id == 0x02 || id == 0x03) && len == 44 {
                let mut b = [0u8; 42];
                for (o, v) in b.iter_mut().zip(&pes[i + 4..i + 46]) {
                    *o = v.reverse_bits();
                }
                unit(&b);
            }
            i += 2 + len;
        }
    }
}

/// A PSI section of `table` starting in this payload (pointer field
/// first), checked for its length.
fn section(payload: &[u8], table: u8) -> Option<&[u8]> {
    let pointer = usize::from(*payload.first()?);
    let s = payload.get(1 + pointer..)?;
    if s.len() < 12 || s[0] != table {
        return None;
    }
    let len = usize::from(s[1] & 0x0f) << 8 | usize::from(s[2]);
    s.get(..3 + len).filter(|s| s.len() >= 12)
}
