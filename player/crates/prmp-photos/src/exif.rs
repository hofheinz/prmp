//! The few things needed from a photo's Exif data (a TIFF structure): which
//! way up it is, and when it was taken; and what has to be different in them
//! once a photo's file was turned or cropped.

/// The tag that says which way up the picture is.
const ORIENTATION: u16 = 0x0112;

/// What is known from it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Exif {
    /// 1 (upright) to 8, as in Exif.
    pub orientation: Option<u8>,
    /// `2026-07-12T12:39:10`, by the camera's clock.
    pub taken: Option<String>,
}

/// A date and time as Exif writes it (`2026:07:12 12:39:10`), in the form
/// used here; `None` if it is not one (cameras without a clock write
/// zeros).
fn date(s: &str) -> Option<String> {
    let mut n = s.trim_end_matches('\0').split([':', ' ', '-', '/', 'T']).map(|p| p.trim().parse::<u32>().ok());
    let mut next = || n.next().flatten();
    let (y, mo, d) = (next()?, next()?, next()?);
    let (h, mi, sec) = (next().unwrap_or(0), next().unwrap_or(0), next().unwrap_or(0));
    stamp(y, mo, d, h, mi, sec)
}

/// Date and time as they are kept, if they can be.
pub fn stamp(y: u32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> Option<String> {
    let real = (1800..=2200).contains(&y) && (1..=12).contains(&mo) && (1..=31).contains(&d);
    (real && h < 24 && mi < 60 && s < 61).then(|| format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}"))
}

/// Reads numbers in the byte order of the file.
struct Tiff<'a> {
    data: &'a [u8],
    big: bool,
}

impl Tiff<'_> {
    fn u16(&self, at: usize) -> Option<u16> {
        let b = *self.data.get(at..)?.first_chunk::<2>()?;
        Some(if self.big { u16::from_be_bytes(b) } else { u16::from_le_bytes(b) })
    }

    fn u32(&self, at: usize) -> Option<usize> {
        let b = *self.data.get(at..)?.first_chunk::<4>()?;
        Some(if self.big { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) } as usize)
    }

    /// The entries of the directory at `at`: tag, count, and where the
    /// value field is.
    fn entries(&self, at: usize) -> impl Iterator<Item = (u16, usize, usize)> {
        let n = self.u16(at).unwrap_or(0).min(512) as usize;
        (0..n).filter_map(move |i| {
            let e = at.checked_add(2 + i * 12)?;
            Some((self.u16(e)?, self.u32(e.checked_add(4)?)?, e + 8))
        })
    }

    /// The text of an entry.
    fn text(&self, count: usize, field: usize) -> Option<&str> {
        let at = if count <= 4 { field } else { self.u32(field)? };
        std::str::from_utf8(self.data.get(at..at.checked_add(count.min(64))?)?).ok()
    }
}

/// What Exif data is made of: from its byte order mark on (`II` or `MM`), and
/// where its first directory is.
fn open(data: &[u8]) -> Option<(Tiff<'_>, usize)> {
    let big = match data.first_chunk::<4>()? {
        b"II*\0" => false,
        b"MM\0*" => true,
        _ => return None,
    };
    let t = Tiff { data, big };
    let first = t.u32(4)?;
    Some((t, first))
}

/// Read Exif data. What makes no sense is left out.
pub fn read(data: &[u8]) -> Exif {
    let mut out = Exif::default();
    let Some((t, first)) = open(data) else { return out };
    let mut changed = None;
    let mut more = None;
    for (tag, count, field) in t.entries(first) {
        match tag {
            ORIENTATION => {
                out.orientation = t.u16(field).and_then(|o| u8::try_from(o).ok()).filter(|o| (1..=8).contains(o))
            }
            0x0132 => changed = t.text(count, field).and_then(date),
            0x8769 => more = t.u32(field),
            _ => {}
        }
    }
    // When the picture was taken, else when it was made digital, else when
    // the file was changed last.
    let mut digital = None;
    for (tag, count, field) in more.into_iter().flat_map(|at| t.entries(at)) {
        match tag {
            0x9003 => out.taken = t.text(count, field).and_then(date),
            0x9004 => digital = t.text(count, field).and_then(date),
            _ => {}
        }
    }
    out.taken = out.taken.or(digital).or(changed);
    out
}

/// Writes numbers in the byte order of the file.
#[derive(Clone, Copy)]
struct Order {
    big: bool,
}

impl Order {
    fn u16(self, v: u16) -> [u8; 2] {
        if self.big { v.to_be_bytes() } else { v.to_le_bytes() }
    }

    fn u32(self, v: u32) -> [u8; 4] {
        if self.big { v.to_be_bytes() } else { v.to_le_bytes() }
    }

    /// The entry of a directory that says which way up the picture is.
    fn orientation(self, o: u8) -> [u8; 12] {
        let mut e = [0; 12];
        e[..2].copy_from_slice(&self.u16(ORIENTATION));
        e[2..4].copy_from_slice(&self.u16(3));
        e[4..8].copy_from_slice(&self.u32(1));
        e[8..10].copy_from_slice(&self.u16(o as u16));
        e
    }
}

/// Exif data that says nothing but which way up the picture is.
pub fn new(orientation: u8) -> Vec<u8> {
    let o = Order { big: false };
    [&b"II*\0"[..], &o.u32(8), &o.u16(1), &o.orientation(orientation), &o.u32(0)].concat()
}

/// The same data with another orientation. All else stays where it is: a
/// camera's own notes count on that. `None`: they are damaged.
pub fn with_orientation(data: &[u8], orientation: u8) -> Option<Vec<u8>> {
    let (t, first) = open(data)?;
    let o = Order { big: t.big };
    let entry = o.orientation(orientation);
    let mut out = data.to_vec();
    if let Some((_, _, field)) = t.entries(first).find(|e| e.0 == ORIENTATION) {
        out.get_mut(field - 8..field + 4)?.copy_from_slice(&entry);
        return Some(out);
    }
    // A longer directory, at the end. It is in the order of the tags.
    let n = t.u16(first)?;
    let from = first.checked_add(2)?;
    let to = from.checked_add(n as usize * 12)?;
    let entries = data.get(from..to)?.as_chunks::<12>().0;
    let tag = |e: &[u8; 12]| if t.big { u16::from_be_bytes([e[0], e[1]]) } else { u16::from_le_bytes([e[0], e[1]]) };
    let (before, after) = entries.split_at(entries.partition_point(|e| tag(e) < ORIENTATION));
    let next = t.u32(to).unwrap_or(0) as u32;
    if !out.len().is_multiple_of(2) {
        out.push(0);
    }
    let at = u32::try_from(out.len()).ok()?;
    out[4..8].copy_from_slice(&o.u32(at));
    out.extend(o.u16(n.checked_add(1)?));
    out.extend(before.as_flattened());
    out.extend(entry);
    out.extend(after.as_flattened());
    out.extend(o.u32(next));
    Some(out)
}

/// The same data for a part of the picture, `width` × `height` pixels large
/// as it is stored: without the small picture in them, which still shows all
/// of it.
pub fn cut(data: &[u8], width: u32, height: u32) -> Vec<u8> {
    let mut out = data.to_vec();
    let Some((t, first)) = open(data) else { return out };
    let o = Order { big: t.big };
    let mut size = |dir: usize, tags: [u16; 2]| {
        let mut more = None;
        for (tag, _, field) in t.entries(dir) {
            let v = match tag {
                0x8769 => {
                    more = t.u32(field);
                    continue;
                }
                _ if tag == tags[0] => width,
                _ if tag == tags[1] => height,
                _ => continue,
            };
            // Two bytes or four, as before.
            let short = t.u16(field - 6) == Some(3);
            let Some(f) = out.get_mut(field..field + 4) else { continue };
            match (short, u16::try_from(v)) {
                (true, Ok(v)) => f[..2].copy_from_slice(&o.u16(v)),
                (true, Err(_)) => {}
                (false, _) => f.copy_from_slice(&o.u32(v)),
            }
        }
        more
    };
    if let Some(more) = size(first, [0x0100, 0x0101]) {
        size(more, [0xa002, 0xa003]);
    }
    // The small picture is in the second directory.
    let link = first.saturating_add(2 + t.u16(first).unwrap_or(0) as usize * 12);
    let Some(second) = t.u32(link).filter(|n| *n > 0) else { return out };
    out[link..link + 4].fill(0);
    let of = |tag| t.entries(second).find(|e| e.0 == tag).and_then(|e| t.u32(e.2));
    if let (Some(at), Some(len)) = (of(0x0201), of(0x0202))
        && let Some(end) = at.checked_add(len).filter(|e| *e <= out.len() && at >= 8)
    {
        out[at..end].fill(0);
        if end == out.len() {
            out.truncate(at);
        }
    }
    out
}

/// Exif data for tests: orientation and date, in either byte order.
#[cfg(test)]
pub fn sample(big: bool, orientation: u16, taken: &str) -> Vec<u8> {
    let u2 = |v: u16| if big { v.to_be_bytes() } else { v.to_le_bytes() };
    let u4 = |v: u32| if big { v.to_be_bytes() } else { v.to_le_bytes() };
    let mut d = if big { b"MM\0*".to_vec() } else { b"II*\0".to_vec() };
    d.extend(u4(8));
    // The first directory: orientation, and where the second is.
    d.extend(u2(2));
    d.extend([&u2(0x0112)[..], &u2(3), &u4(1), &u2(orientation), &[0, 0]].concat());
    d.extend([&u2(0x8769)[..], &u2(4), &u4(1), &u4(38)].concat());
    d.extend(u4(0));
    // The second at 38: the date, whose text follows.
    d.extend(u2(1));
    d.extend([&u2(0x9003)[..], &u2(2), &u4(taken.len() as u32 + 1), &u4(56)].concat());
    d.extend(u4(0));
    d.extend(taken.as_bytes());
    d.push(0);
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_byte_orders() {
        for big in [false, true] {
            let e = read(&sample(big, 6, "2026:07:12 12:39:10"));
            assert_eq!(e, Exif { orientation: Some(6), taken: Some("2026-07-12T12:39:10".into()) });
        }
    }

    /// Exif data as a camera writes them: without an orientation if `o` is 0;
    /// with the size, a date and a small picture.
    fn full(big: bool, o: u16) -> Vec<u8> {
        let w = Order { big };
        let e = |tag: u16, kind: u16, count: u32, value: u32| {
            let short = kind == 3;
            let v = if short { [w.u16(value as u16), [0, 0]].concat() } else { w.u32(value).to_vec() };
            [&w.u16(tag)[..], &w.u16(kind), &w.u32(count), &v].concat()
        };
        let start = if big { b"MM\0*" } else { b"II*\0" };
        let mut dir = vec![e(0x0100, 4, 1, 4000), e(0x0101, 3, 1, 3000)];
        if o > 0 {
            dir.push(e(ORIENTATION, 3, 1, o as u32));
        }
        let more = 8 + 2 + (dir.len() as u32 + 1) * 12 + 4;
        dir.push(e(0x8769, 4, 1, more));
        let second = more + 2 + 3 * 12 + 4 + 20;
        let small = second + 2 + 2 * 12 + 4;
        [
            &start[..],
            &w.u32(8),
            &w.u16(dir.len() as u16),
            &dir.concat(),
            &w.u32(second),
            &w.u16(3),
            &e(0x9003, 2, 20, second - 20),
            &e(0xa002, 3, 1, 4000),
            &e(0xa003, 4, 1, 3000),
            &w.u32(0),
            b"2026:07:12 12:39:10\0",
            &w.u16(2),
            &e(0x0201, 4, 1, small),
            &e(0x0202, 4, 1, 7),
            &w.u32(0),
            b"picture",
        ]
        .concat()
    }

    #[test]
    fn another_orientation() {
        for big in [false, true] {
            // It is there: nothing but its number changes.
            let before = full(big, 6);
            let after = with_orientation(&before, 8).unwrap();
            let e = read(&after);
            assert_eq!((e.orientation, e.taken.as_deref()), (Some(8), Some("2026-07-12T12:39:10")));
            assert_eq!(before.iter().zip(&after).filter(|(a, b)| a != b).count(), 1);
            assert_eq!(with_orientation(&after, 6).unwrap(), before);
            // It is not there yet.
            let before = full(big, 0);
            assert_eq!(read(&before).orientation, None);
            let after = with_orientation(&before, 3).unwrap();
            assert_eq!(read(&after), Exif { orientation: Some(3), taken: Some("2026-07-12T12:39:10".into()) });
            assert_eq!(&after[8..before.len()], &before[8..]);
            let (t, first) = open(&after).unwrap();
            let tags: Vec<u16> = t.entries(first).map(|e| e.0).collect();
            assert_eq!(tags, [0x0100, 0x0101, ORIENTATION, 0x8769]);
        }
        assert_eq!(read(&new(6)), Exif { orientation: Some(6), taken: None });
        assert_eq!(with_orientation(b"nothing", 1), None);
    }

    #[test]
    fn exif_data_of_a_part() {
        for big in [false, true] {
            let after = cut(&full(big, 6), 1000, 750);
            assert_eq!(read(&after), read(&full(big, 6)));
            let (t, first) = open(&after).unwrap();
            let size: Vec<_> =
                t.entries(first).filter(|e| e.0 < ORIENTATION).map(|e| (t.u16(e.2), t.u32(e.2))).collect();
            assert_eq!((size[0].1, size[1].0), (Some(1000), Some(750)));
            // The small picture is gone.
            assert!(!after.windows(7).any(|w| w == b"picture"));
            assert_eq!(t.u32(first + 2 + 4 * 12), Some(0));
        }
    }

    #[test]
    fn damaged_data_do_no_harm() {
        for all in [full(true, 6), full(false, 0)] {
            for n in 0..all.len() {
                let _ = (with_orientation(&all[..n], 3), cut(&all[..n], 10, 10));
                let mut bad = all.clone();
                bad[n] = 0xff;
                let _ = (with_orientation(&bad, 3), cut(&bad, 10, 10));
            }
        }
    }

    #[test]
    fn leaves_nonsense_out() {
        assert_eq!(read(b""), Exif::default());
        assert_eq!(read(b"II*\0\xff\xff\xff\xff"), Exif::default());
        assert_eq!(read(&sample(true, 9, "0000:00:00 00:00:00")), Exif::default());
        // Cut off anywhere: no panic.
        let all = sample(false, 3, "2026:07:12 12:39:10");
        for n in 0..all.len() {
            read(&all[..n]);
        }
    }
}
