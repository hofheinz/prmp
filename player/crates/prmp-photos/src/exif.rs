//! The few things needed from a photo's Exif data (a TIFF structure): which
//! way up it is, and when it was taken.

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

/// Read Exif data, from its byte order mark on (`II` or `MM`). What makes no
/// sense is left out.
pub fn read(data: &[u8]) -> Exif {
    let mut out = Exif::default();
    let big = match data.first_chunk::<4>() {
        Some(b"II*\0") => false,
        Some(b"MM\0*") => true,
        _ => return out,
    };
    let t = Tiff { data, big };
    let Some(first) = t.u32(4) else { return out };
    let mut changed = None;
    let mut more = None;
    for (tag, count, field) in t.entries(first) {
        match tag {
            0x0112 => out.orientation = t.u16(field).and_then(|o| u8::try_from(o).ok()).filter(|o| (1..=8).contains(o)),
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
