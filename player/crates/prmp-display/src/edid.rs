//! What the TV announces in its EDID about HDR: the HDR Static Metadata
//! data block of the CTA-861 extension lists the transfer functions
//! (EOTFs) it accepts.

use std::path::Path;

/// HDR signals the TV accepts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Hdr {
    /// SMPTE ST 2084 (PQ): HDR10.
    pub pq: bool,
    /// Hybrid Log-Gamma.
    pub hlg: bool,
}

impl Hdr {
    /// Whether the TV accepts any HDR signal.
    pub fn any(&self) -> bool {
        self.pq || self.hlg
    }
}

/// The EDID of `connector` (e.g. `HDMI-A-1`) on `card` (e.g.
/// `/dev/dri/card1`), from sysfs; `None` if unreadable.
pub fn read(card: &Path, connector: &str) -> Option<Vec<u8>> {
    let card = card.file_name()?.to_str()?;
    let edid = std::fs::read(format!("/sys/class/drm/{card}-{connector}/edid")).ok()?;
    (!edid.is_empty()).then_some(edid)
}

/// The HDR signals an EDID announces (none if it has no HDR block).
pub fn hdr(edid: &[u8]) -> Hdr {
    let mut out = Hdr::default();
    // After the 128-byte base block, the extensions, 128 bytes each.
    for ext in edid.as_chunks::<128>().0.iter().skip(1) {
        // CTA-861 extension: tag 2; data blocks from byte 4 up to the
        // offset of the detailed timings (byte 2).
        if ext[0] != 0x02 {
            continue;
        }
        let end = (ext[2] as usize).clamp(4, 127);
        let mut i = 4;
        while i < end {
            let tag = ext[i] >> 5;
            let len = (ext[i] & 0x1f) as usize;
            let block = &ext[(i + 1).min(end)..(i + 1 + len).min(end)];
            // Extended tag 6: HDR Static Metadata; its first byte the EOTFs.
            if tag == 7 && block.len() >= 2 && block[0] == 0x06 {
                out.pq |= block[1] & 0x04 != 0;
                out.hlg |= block[1] & 0x08 != 0;
            }
            i += 1 + len;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A base block and a CTA extension with these data blocks.
    fn edid(blocks: &[&[u8]]) -> Vec<u8> {
        let mut e = vec![0u8; 256];
        e[..8].copy_from_slice(&[0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0]);
        e[126] = 1;
        let ext = &mut e[128..];
        ext[0] = 0x02;
        ext[1] = 3;
        let mut i = 4;
        for b in blocks {
            ext[i..i + b.len()].copy_from_slice(b);
            i += b.len();
        }
        ext[2] = i as u8;
        e
    }

    #[test]
    fn finds_the_hdr_block() {
        // Video block (tag 2), audio block (tag 1), then HDR: SDR + PQ + HLG.
        let tv = edid(&[&[0x43, 0x10, 0x04, 0x03], &[0x23, 0x09, 0x07, 0x07], &[0xe3, 0x06, 0x0d, 0x01]]);
        assert_eq!(hdr(&tv), Hdr { pq: true, hlg: true });
        // HDR10 only.
        assert_eq!(hdr(&edid(&[&[0xe3, 0x06, 0x05, 0x01]])), Hdr { pq: true, hlg: false });
        // An SDR TV: other extended blocks (colorimetry, tag 5), no HDR.
        let sdr = edid(&[&[0x43, 0x10, 0x04, 0x03], &[0xe3, 0x05, 0xc0, 0x00]]);
        assert!(!hdr(&sdr).any());
        // The base block alone, a cut-off or a broken block: nothing, no panic.
        assert!(!hdr(&sdr[..128]).any());
        assert!(!hdr(&sdr[..200]).any());
        // An HDR block cut off by the end of the data blocks.
        assert!(!hdr(&edid(&[&[0xe5, 0x06]])).any());
        let mut past = edid(&[&[0x43, 0x10, 0x04, 0x03]]);
        past[130] = 255;
        assert!(!hdr(&past).any());
    }
}
