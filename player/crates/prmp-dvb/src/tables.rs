//! The tables of the guide (EN 300 468): PAT (which program map belongs
//! to which service), SDT (the services' names) and EIT (their events).

use crate::text::{decode, selector_len};

/// The table ids of the EIT: present and following of this transport
/// stream, of others, schedules of this one (0x50…0x5F) and of others.
pub const EIT_PF_ACTUAL: u8 = 0x4e;
pub const EIT_PF_OTHER: u8 = 0x4f;

/// A long section's header: table id extension, version, section
/// number, last section number; the body between header and CRC.
struct Long<'a> {
    table_id: u8,
    ext: u16,
    version: u8,
    current: bool,
    number: u8,
    last: u8,
    body: &'a [u8],
}

fn long(s: &[u8]) -> Option<Long<'_>> {
    if s.len() < 12 || s[1] & 0x80 == 0 {
        return None;
    }
    Some(Long {
        table_id: s[0],
        ext: u16::from_be_bytes([s[3], s[4]]),
        version: (s[5] >> 1) & 0x1f,
        current: s[5] & 1 == 1,
        number: s[6],
        last: s[7],
        body: &s[8..s.len() - 4],
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pat {
    pub tsid: u16,
    /// Service id (program number) and its program map's PID.
    pub programs: Vec<(u16, u16)>,
}

pub fn pat(s: &[u8]) -> Option<Pat> {
    let l = long(s).filter(|l| l.table_id == 0 && l.current)?;
    let programs = l
        .body
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| (u16::from_be_bytes([c[0], c[1]]), u16::from_be_bytes([c[2] & 0x1f, c[3]])))
        .filter(|&(n, _)| n != 0)
        .collect();
    Some(Pat { tsid: l.ext, programs })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    pub id: u16,
    pub name: String,
    pub provider: String,
    /// The service has a schedule, and present/following, in the EIT.
    pub schedule: bool,
    pub present_following: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sdt {
    pub tsid: u16,
    pub onid: u16,
    /// Of this transport stream (else of another).
    pub actual: bool,
    pub services: Vec<Service>,
}

pub fn sdt(s: &[u8]) -> Option<Sdt> {
    let l = long(s).filter(|l| (l.table_id == 0x42 || l.table_id == 0x46) && l.current)?;
    let b = l.body;
    let onid = u16::from_be_bytes([*b.first()?, *b.get(1)?]);
    let mut services = Vec::new();
    let mut i = 3;
    while i + 5 <= b.len() {
        let id = u16::from_be_bytes([b[i], b[i + 1]]);
        let flags = b[i + 2];
        let dlen = usize::from(b[i + 3] & 0x0f) << 8 | usize::from(b[i + 4]);
        let Some(desc) = b.get(i + 5..i + 5 + dlen) else { break };
        let mut sv = Service {
            id,
            name: String::new(),
            provider: String::new(),
            schedule: flags & 2 != 0,
            present_following: flags & 1 != 0,
        };
        for (tag, d) in descriptors(desc) {
            if tag == 0x48 && d.len() >= 2 {
                let pl = usize::from(d[1]);
                let provider = d.get(2..2 + pl).unwrap_or_default();
                let nl = d.get(2 + pl).map_or(0, |&n| usize::from(n));
                let name = d.get(3 + pl..3 + pl + nl).unwrap_or_default();
                sv.provider = decode(provider).trim().to_string();
                sv.name = decode(name).trim().to_string();
            }
        }
        services.push(sv);
        i += 5 + dlen;
    }
    Some(Sdt { tsid: l.ext, onid, actual: l.table_id == 0x42, services })
}

/// The descriptors in a loop: tag and contents.
fn descriptors(mut b: &[u8]) -> impl Iterator<Item = (u8, &[u8])> {
    std::iter::from_fn(move || {
        if b.len() < 2 {
            return None;
        }
        let (tag, len) = (b[0], usize::from(b[1]));
        let d = b.get(2..2 + len)?;
        b = &b[2 + len..];
        Some((tag, d))
    })
}

/// One programme (event).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Event {
    pub id: u16,
    /// Unix seconds; how long, in seconds.
    pub start: i64,
    pub duration: u32,
    /// ISO 639-2 of the short event ("deu").
    pub language: String,
    pub title: String,
    /// The short event's text: a subtitle or a short description.
    pub short: String,
    /// The extended events' text, joined.
    pub extended: String,
    /// The extended events' items ("Regie", "Darsteller").
    pub items: Vec<(String, String)>,
    /// Content nibbles (genre: level 1 in the high, level 2 in the low
    /// half).
    pub content: Vec<u8>,
    /// Age from the parental rating.
    pub min_age: Option<u8>,
    pub subtitles: bool,
    pub audio_description: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EitSection {
    pub table_id: u8,
    pub service: u16,
    pub version: u8,
    pub number: u8,
    pub last: u8,
    pub tsid: u16,
    pub onid: u16,
    pub segment_last: u8,
    pub last_table_id: u8,
    pub events: Vec<Event>,
}

/// BCD byte to its value; `None` if not BCD.
fn bcd(b: u8) -> Option<u32> {
    let (h, l) = (u32::from(b >> 4), u32::from(b & 0x0f));
    (h < 10 && l < 10).then_some(h * 10 + l)
}

/// Modified Julian date and BCD time (UTC) to Unix seconds.
pub fn time(b: &[u8]) -> Option<i64> {
    if b.len() < 5 || b.iter().all(|&x| x == 0xff) {
        return None;
    }
    let mjd = i64::from(u16::from_be_bytes([b[0], b[1]]));
    let (h, m, s) = (bcd(b[2])?, bcd(b[3])?, bcd(b[4])?);
    (h < 24 && m < 60 && s < 60).then(|| (mjd - 40587) * 86400 + i64::from(h * 3600 + m * 60 + s))
}

fn duration(b: &[u8]) -> Option<u32> {
    Some(bcd(b[0])? * 3600 + bcd(b[1])? * 60 + bcd(b[2])?)
}

pub fn eit(s: &[u8]) -> Option<EitSection> {
    let l = long(s).filter(|l| (0x4e..=0x6f).contains(&l.table_id) && l.current)?;
    let b = l.body;
    if b.len() < 6 {
        return None;
    }
    let mut events = Vec::new();
    let mut i = 6;
    while i + 12 <= b.len() {
        let e = &b[i..];
        let dlen = usize::from(e[10] & 0x0f) << 8 | usize::from(e[11]);
        let Some(desc) = e.get(12..12 + dlen) else { break };
        i += 12 + dlen;
        let (Some(start), Some(duration)) = (time(&e[2..7]), duration(&e[7..10])) else { continue };
        let mut ev = Event { id: u16::from_be_bytes([e[0], e[1]]), start, duration, ..Default::default() };
        read_descriptors(&mut ev, desc);
        events.push(ev);
    }
    Some(EitSection {
        table_id: l.table_id,
        service: l.ext,
        version: l.version,
        number: l.number,
        last: l.last,
        tsid: u16::from_be_bytes([b[0], b[1]]),
        onid: u16::from_be_bytes([b[2], b[3]]),
        segment_last: b[4],
        last_table_id: b[5],
        events,
    })
}

fn language(d: &[u8]) -> String {
    d.iter().take(3).map(|&c| char::from(c).to_ascii_lowercase()).filter(char::is_ascii_alphabetic).collect()
}

/// An extended event descriptor's text piece, and its number.
struct Piece {
    number: u8,
    language: String,
    items: Vec<(String, String)>,
    text: Vec<u8>,
}

fn read_descriptors(ev: &mut Event, desc: &[u8]) {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut short_found = false;
    for (tag, d) in descriptors(desc) {
        match tag {
            // Short event: the first one (several are in other languages).
            0x4d if d.len() >= 5 && !short_found => {
                short_found = true;
                ev.language = language(d);
                let nl = usize::from(d[3]);
                ev.title = decode(d.get(4..4 + nl).unwrap_or_default()).trim().to_string();
                let tl = d.get(4 + nl).map_or(0, |&n| usize::from(n));
                ev.short = decode(d.get(5 + nl..5 + nl + tl).unwrap_or_default()).trim().to_string();
            }
            0x4e if d.len() >= 6 => {
                let il = usize::from(d[4]);
                let items_raw = d.get(5..5 + il).unwrap_or_default();
                let mut items = Vec::new();
                let mut j = 0;
                while j < items_raw.len() {
                    let dl = usize::from(items_raw[j]);
                    let k = items_raw.get(j + 1..j + 1 + dl).unwrap_or_default();
                    let vl = items_raw.get(j + 1 + dl).map_or(0, |&n| usize::from(n));
                    let v = items_raw.get(j + 2 + dl..j + 2 + dl + vl).unwrap_or_default();
                    items.push((decode(k).trim().to_string(), decode(v).trim().to_string()));
                    j += 2 + dl + vl;
                }
                let tl = d.get(5 + il).map_or(0, |&n| usize::from(n));
                let text = d.get(6 + il..6 + il + tl).unwrap_or_default().to_vec();
                pieces.push(Piece { number: d[0] >> 4, language: language(&d[1..4]), items, text });
            }
            0x54 => ev.content.extend(d.as_chunks::<2>().0.iter().map(|c| c[0])),
            0x55 => {
                if let Some(r) = d.get(3).filter(|&&r| (1..=0x0f).contains(&r)) {
                    ev.min_age = Some(r + 3);
                }
            }
            0x50 if d.len() >= 2 => {
                let (content, kind) = (d[0] & 0x0f, d[1]);
                match (content, kind) {
                    (0x03, 0x01..=0x05 | 0x10..=0x15 | 0x20..=0x25) => ev.subtitles = true,
                    (0x02 | 0x04 | 0x06 | 0x07, 0x40 | 0x47 | 0x48) => ev.audio_description = true,
                    _ => {}
                }
            }
            _ => {}
        }
    }
    // The extended text, in the order of its pieces, of one language.
    if let Some(lang) = pieces.first().map(|p| p.language.clone()) {
        pieces.retain(|p| p.language == lang);
        pieces.sort_by_key(|p| p.number);
        pieces.dedup_by_key(|p| p.number);
        let selector: Vec<u8> = pieces
            .iter()
            .find(|p| selector_len(&p.text) > 0)
            .map(|p| p.text[..selector_len(&p.text)].to_vec())
            .unwrap_or_default();
        let mut raw = selector;
        for p in &mut pieces {
            raw.extend_from_slice(&p.text[selector_len(&p.text)..]);
            ev.items.append(&mut p.items);
        }
        ev.extended = decode(&raw).trim().to_string();
        ev.items.retain(|(k, v)| !k.is_empty() || !v.is_empty());
        if ev.language.is_empty() {
            ev.language = lang;
        }
    }
}

/// Builders of test streams and a fake SAT>IP box (for tests here and
/// in prmpd: feature `test-support`).
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub mod tests {
    #[cfg(test)]
    use super::*;
    use crate::section::tests::section;

    pub fn pat_section(tsid: u16, programs: &[(u16, u16)]) -> Vec<u8> {
        let mut body = vec![0, 0, 0xe0, 0x10]; // the NIT
        for &(n, pid) in programs {
            body.extend_from_slice(&n.to_be_bytes());
            body.extend_from_slice(&(0xe000 | pid).to_be_bytes());
        }
        section(0, tsid, 0, 0, 0, &body)
    }

    pub fn sdt_section(tsid: u16, services: &[(u16, &str)]) -> Vec<u8> {
        let mut body = vec![0x00, 0x01, 0xff];
        for &(id, name) in services {
            let mut d = vec![0x48, 0, 0x01, 3];
            d.extend_from_slice(b"ZDF");
            d.push(name.len() as u8);
            d.extend_from_slice(name.as_bytes());
            d[1] = (d.len() - 2) as u8;
            body.extend_from_slice(&id.to_be_bytes());
            body.push(0xfc | 3);
            body.extend_from_slice(&(0x8000 | d.len() as u16).to_be_bytes());
            body.extend(d);
        }
        section(0x42, tsid, 0, 0, 0, &body)
    }

    /// An event's bytes: id, start (Unix seconds), duration, descriptors.
    pub fn event(id: u16, start: i64, duration: u32, desc: &[u8]) -> Vec<u8> {
        let mjd = (start.div_euclid(86400) + 40587) as u16;
        let t = start.rem_euclid(86400) as u32;
        let b = |v: u32| (((v / 10) << 4) | (v % 10)) as u8;
        let mut e = id.to_be_bytes().to_vec();
        e.extend_from_slice(&mjd.to_be_bytes());
        e.extend_from_slice(&[b(t / 3600), b(t / 60 % 60), b(t % 60)]);
        e.extend_from_slice(&[b(duration / 3600), b(duration / 60 % 60), b(duration % 60)]);
        e.extend_from_slice(&(0x8000 | desc.len() as u16).to_be_bytes());
        e.extend_from_slice(desc);
        e
    }

    pub fn short(title: &[u8], text: &[u8]) -> Vec<u8> {
        let mut d = vec![0x4d, 0];
        d.extend_from_slice(b"deu");
        d.push(title.len() as u8);
        d.extend_from_slice(title);
        d.push(text.len() as u8);
        d.extend_from_slice(text);
        d[1] = (d.len() - 2) as u8;
        d
    }

    pub fn extended(number: u8, last: u8, items: &[(&str, &str)], text: &[u8]) -> Vec<u8> {
        let mut it = Vec::new();
        for (k, v) in items {
            it.push(k.len() as u8);
            it.extend_from_slice(k.as_bytes());
            it.push(v.len() as u8);
            it.extend_from_slice(v.as_bytes());
        }
        let mut d = vec![0x4e, 0, number << 4 | last];
        d.extend_from_slice(b"deu");
        d.push(it.len() as u8);
        d.extend(it);
        d.push(text.len() as u8);
        d.extend_from_slice(text);
        d[1] = (d.len() - 2) as u8;
        d
    }

    #[allow(clippy::too_many_arguments)]
    pub fn eit_section(
        table_id: u8,
        sid: u16,
        tsid: u16,
        number: u8,
        last: u8,
        segment_last: u8,
        last_table_id: u8,
        events: &[Vec<u8>],
    ) -> Vec<u8> {
        let mut body = tsid.to_be_bytes().to_vec();
        body.extend_from_slice(&[0x00, 0x01, segment_last, last_table_id]);
        for e in events {
            body.extend_from_slice(e);
        }
        section(table_id, sid, 1, number, last, &body)
    }

    #[test]
    fn reads_pat_and_sdt() {
        let p = pat(&pat_section(1079, &[(28006, 0x1f5), (28011, 0x1fa)])).unwrap();
        assert_eq!(p, Pat { tsid: 1079, programs: vec![(28006, 0x1f5), (28011, 0x1fa)] });
        let s = sdt(&sdt_section(1079, &[(28006, "Kanal Eins HD"), (28011, "Kanal Zwei")])).unwrap();
        assert_eq!((s.tsid, s.onid, s.actual), (1079, 1, true));
        assert_eq!(s.services[1].name, "Kanal Zwei");
        assert_eq!(s.services[0].provider, "ZDF");
        assert!(s.services[0].schedule && s.services[0].present_following);
    }

    #[test]
    fn times() {
        // EN 300 468 Annex C: 93/10/13 12:45:00 is 0xC079124500.
        assert_eq!(time(&[0xc0, 0x79, 0x12, 0x45, 0x00]), Some(750_516_300));
        assert_eq!(time(&[0xff; 5]), None);
        assert_eq!(time(&[0xc0, 0x79, 0x1a, 0x45, 0x00]), None);
        assert_eq!(duration(&[0x01, 0x45, 0x30]), Some(6330));
    }

    #[test]
    fn reads_events() {
        let mut desc = short(b"Ein Film", b"Fernsehfilm Deutschland 2024");
        desc.extend(extended(0, 1, &[("Regie", "A. B.")], b"\x05Erster Teil des Textes, "));
        desc.extend(extended(1, 1, &[("Darsteller", "C. D.")], b"\x05zweiter Teil: Gr\xfc\xdfe."));
        desc.extend([0x54, 2, 0x14, 0x00]); // comedy
        desc.extend([0x55, 4, b'D', b'E', b'U', 0x09]); // from 12
        desc.extend([0x50, 6, 0xf3, 0x10, 0x01, b'd', b'e', b'u']); // DVB subtitles
        desc.extend([0x50, 6, 0xf2, 0x47, 0x02, b'd', b'e', b'u']); // audio description
        desc.extend([0x99, 1, 0]); // unknown
        let at = 1_797_966_900;
        let s = eit_section(
            0x50,
            28006,
            1079,
            0,
            0,
            0,
            0x50,
            &[event(42, at, 5400, &desc), event(43, at + 5400, 900, &[])],
        );
        let e = eit(&s).unwrap();
        assert_eq!((e.service, e.tsid, e.onid, e.table_id, e.last_table_id), (28006, 1079, 1, 0x50, 0x50));
        assert_eq!(e.events.len(), 2);
        let ev = &e.events[0];
        assert_eq!((ev.id, ev.start, ev.duration), (42, at, 5400));
        assert_eq!(ev.title, "Ein Film");
        assert_eq!(ev.short, "Fernsehfilm Deutschland 2024");
        assert_eq!(ev.extended, "Erster Teil des Textes, zweiter Teil: Grüße.");
        assert_eq!(ev.items, vec![("Regie".into(), "A. B.".into()), ("Darsteller".into(), "C. D.".into())]);
        assert_eq!(
            (ev.content.clone(), ev.min_age, ev.subtitles, ev.audio_description),
            (vec![0x14], Some(12), true, true)
        );
        assert_eq!(ev.language, "deu");
        assert_eq!(e.events[1].title, "");
    }
}
