//! A transport stream's guide: its services (PAT, SDT) and the events of
//! its own EIT (present/following and schedule), gathered until each
//! wanted service's schedule is complete.

use crate::section::Sections;
use crate::tables::{self, EIT_PF_ACTUAL, Event};
use std::collections::{BTreeMap, HashMap, HashSet};

/// The PIDs to ask for: PAT, SDT and EIT.
pub const PIDS: [u16; 3] = [0x00, 0x11, 0x12];

/// What came, for a report.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Stats {
    pub packets: u64,
    pub sections: u64,
    pub crc_errors: u64,
    /// EIT sections: present/following of this stream, its schedule, and
    /// other streams' (left out).
    pub present_following: u64,
    pub schedule: u64,
    pub other: u64,
}

/// One schedule table (one table id of one service).
struct Table {
    version: u8,
    last: u8,
    received: [u64; 4],
    segment_last: [Option<u8>; 32],
}

impl Table {
    fn has(&self, n: u8) -> bool {
        self.received[usize::from(n / 64)] & 1 << (n % 64) != 0
    }

    fn complete(&self) -> bool {
        (0..=self.last / 8).all(|seg| match self.segment_last[usize::from(seg)] {
            Some(l) => (seg * 8..=l.max(seg * 8)).all(|n| self.has(n)),
            None => false,
        })
    }
}

#[derive(Default)]
pub struct Collector {
    sections: Option<Sections>,
    /// This stream's id, from its PAT.
    pub tsid: Option<u16>,
    /// Service id to its program map's PID.
    pub programs: BTreeMap<u16, u16>,
    /// This stream's services, from its SDT.
    pub services: BTreeMap<u16, tables::Service>,
    /// Each service's events, by event id.
    pub events: BTreeMap<u16, BTreeMap<u16, Event>>,
    seen: HashSet<(u8, u16, u8, u8)>,
    tables: HashMap<(u16, u8), Table>,
    last_table: HashMap<u16, u8>,
    pub stats: Stats,
}

impl Collector {
    pub fn new() -> Collector {
        Collector { sections: Some(Sections::new(&PIDS)), ..Default::default() }
    }

    /// Feed stream bytes; true if a section not seen before came.
    pub fn push(&mut self, data: &[u8]) -> bool {
        let mut got: Vec<Vec<u8>> = Vec::new();
        let sections = self.sections.get_or_insert_with(|| Sections::new(&PIDS));
        sections.push(data, &mut |_, s| got.push(s.to_vec()));
        self.stats.packets = sections.packets;
        self.stats.crc_errors = sections.crc_errors;
        let mut new = false;
        for s in got {
            new |= self.section(&s);
        }
        new
    }

    fn section(&mut self, s: &[u8]) -> bool {
        self.stats.sections += 1;
        match s[0] {
            0x00 => {
                let Some(p) = tables::pat(s) else { return false };
                let new =
                    self.tsid != Some(p.tsid) || p.programs.iter().any(|(n, pid)| self.programs.get(n) != Some(pid));
                self.tsid = Some(p.tsid);
                self.programs.extend(p.programs);
                new
            }
            0x42 => {
                let Some(t) = tables::sdt(s) else { return false };
                let mut new = false;
                for sv in t.services {
                    new |= self.services.get(&sv.id) != Some(&sv);
                    self.services.insert(sv.id, sv);
                }
                new
            }
            0x4e..=0x6f => self.eit(s),
            _ => false,
        }
    }

    fn eit(&mut self, s: &[u8]) -> bool {
        let Some(e) = tables::eit(s) else { return false };
        let actual = e.table_id == EIT_PF_ACTUAL || (0x50..=0x5f).contains(&e.table_id);
        if !actual {
            self.stats.other += 1;
            return false;
        }
        if e.table_id == EIT_PF_ACTUAL {
            self.stats.present_following += 1;
        } else {
            self.stats.schedule += 1;
        }
        if !self.seen.insert((e.table_id, e.service, e.version, e.number)) {
            return false;
        }
        if e.table_id != EIT_PF_ACTUAL {
            self.last_table.insert(e.service, e.last_table_id);
            let t = self.tables.entry((e.service, e.table_id)).or_insert(Table {
                version: e.version,
                last: e.last,
                received: [0; 4],
                segment_last: [None; 32],
            });
            if t.version != e.version {
                *t = Table { version: e.version, last: e.last, received: [0; 4], segment_last: [None; 32] };
            }
            t.last = e.last;
            t.received[usize::from(e.number / 64)] |= 1 << (e.number % 64);
            t.segment_last[usize::from(e.number / 8)] = Some(e.segment_last);
        }
        let list = self.events.entry(e.service).or_default();
        for ev in e.events {
            // The same event in present/following and the schedule: the
            // fuller one.
            let fuller = |a: &Event| a.extended.len() + a.short.len() + a.items.len();
            match list.get(&ev.id) {
                Some(old) if fuller(old) > fuller(&ev) => {}
                _ => {
                    list.insert(ev.id, ev);
                }
            }
        }
        true
    }

    /// Whether the schedules of all `services` came whole (each table up
    /// to the last one, each segment up to its last section).
    pub fn complete(&self, services: &[u16]) -> bool {
        self.tsid.is_some()
            && services.iter().all(|sid| {
                let Some(&last) = self.last_table.get(sid) else { return false };
                (0x50..=last.clamp(0x50, 0x5f)).all(|t| self.tables.get(&(*sid, t)).is_some_and(Table::complete))
            })
    }

    /// The service whose program map is on one of `pids` (a FRITZ!Box
    /// names it in the channel's address).
    pub fn service_by_pids(&self, pids: &[u16]) -> Option<u16> {
        self.programs.iter().find(|(_, pmt)| pids.contains(pmt)).map(|(&sid, _)| sid)
    }

    /// The service of that name (case, spaces and "HD" aside).
    pub fn service_by_name(&self, name: &str) -> Option<u16> {
        let key = |s: &str| {
            let k: String = s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
            k.strip_suffix("hd").map(str::to_string).unwrap_or(k)
        };
        let want = key(name);
        self.services.values().find(|s| !want.is_empty() && key(&s.name) == want).map(|s| s.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::section::tests::packets;
    use crate::tables::tests::*;

    #[test]
    fn collects_a_stream() {
        let at = 1_797_966_900;
        let mut cc = [0u8; 3];
        let mut ts = packets(0, &[pat_section(1079, &[(28006, 0x1f5), (28011, 0x1fa)])], &mut cc[0]);
        ts.extend(packets(0x11, &[sdt_section(1079, &[(28006, "Kanal Eins HD"), (28011, "Kanal Zwei")])], &mut cc[1]));
        let pf = eit_section(0x4e, 28006, 1079, 0, 1, 1, 0x4e, &[event(1, at, 3600, &short(b"Jetzt", b"kurz"))]);
        let s0 = eit_section(
            0x50,
            28006,
            1079,
            0,
            8,
            0,
            0x50,
            &[event(1, at, 3600, &[short(b"Jetzt", b"kurz"), extended(0, 0, &[], b"lang und breit")].concat())],
        );
        let s8 = eit_section(0x50, 28006, 1079, 8, 8, 8, 0x50, &[event(2, at + 3600, 1800, &short(b"Danach", b""))]);
        let other = eit_section(0x60, 5, 9, 0, 0, 0, 0x60, &[event(9, at, 60, &short(b"Woanders", b""))]);
        ts.extend(packets(0x12, &[pf.clone(), s0, other], &mut cc[2]));
        let mut c = Collector::new();
        assert!(c.push(&ts));
        assert_eq!(c.tsid, Some(1079));
        assert_eq!(c.service_by_pids(&[0, 17, 18, 0x1fa, 0x1fb]), Some(28011));
        assert_eq!(c.service_by_name("Kanal Eins"), Some(28006));
        assert_eq!(c.service_by_name("kanal eins hd"), Some(28006));
        assert!(!c.complete(&[28006]), "section 8 is missing");
        assert_eq!(c.stats.other, 1);
        let ev = &c.events[&28006][&1];
        assert_eq!(ev.extended, "lang und breit");
        // Again: nothing new. The fuller event stays.
        assert!(!c.push(&packets(0x12, &[pf], &mut cc[2])));
        assert_eq!(c.events[&28006][&1].extended, "lang und breit");
        assert!(c.push(&packets(0x12, &[s8], &mut cc[2])));
        assert!(c.complete(&[28006]));
        assert!(!c.complete(&[28006, 28011]));
        assert_eq!(c.events[&28006].len(), 2);
        assert_eq!(c.stats.present_following, 2);
    }
}
