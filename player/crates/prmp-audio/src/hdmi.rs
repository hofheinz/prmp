//! What the device on the HDMI output (TV, soundbar, AV receiver) decodes,
//! from the ELD (EDID-Like Data) the kernel exposes as the ALSA control
//! "ELD". Compressed formats sent there undecoded (mpv's `--audio-spdif`)
//! play as silence when the device lacks the decoder, as for DTS on many
//! TVs and soundbars; the HDMI driver checks only rates and channels.

/// The audio formats an HDMI sink announces.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HdmiSink {
    /// The monitor name from the ELD (e.g. the TV's model).
    pub name: String,
    /// CEA-861 audio format codes (1 = PCM, 2 = AC-3, 7 = DTS, 10 = E-AC-3,
    /// 11 = DTS-HD, 12 = MLP/TrueHD) with the most channels for each.
    pub formats: Vec<(u8, u8)>,
}

impl HdmiSink {
    /// Whether the sink decodes mpv's passthrough format `codec` (`ac3`,
    /// `eac3`, `dts`, `dts-hd`, `truehd`); unknown names count as decoded.
    pub fn decodes(&self, codec: &str) -> bool {
        match passthrough_code(codec) {
            Some(code) => self.formats.iter().any(|f| f.0 == code),
            None => true,
        }
    }

    /// The most PCM channels the sink takes (2 if none is announced).
    pub fn pcm_channels(&self) -> u8 {
        self.formats.iter().filter(|f| f.0 == 1).map(|f| f.1).max().unwrap_or(2)
    }

    /// Short names of the compressed formats, e.g. "AC-3, E-AC-3".
    pub fn describe(&self) -> String {
        let mut names: Vec<&str> = self.formats.iter().filter_map(|f| format_name(f.0)).collect();
        names.dedup();
        if names.is_empty() { "no compressed formats".into() } else { names.join(", ") }
    }
}

fn passthrough_code(codec: &str) -> Option<u8> {
    Some(match codec.trim().to_ascii_lowercase().as_str() {
        "ac3" => 2,
        "dts" => 7,
        "eac3" => 10,
        "dts-hd" => 11,
        "truehd" => 12,
        _ => return None,
    })
}

fn format_name(code: u8) -> Option<&'static str> {
    Some(match code {
        2 => "AC-3",
        7 => "DTS",
        10 => "E-AC-3",
        11 => "DTS-HD",
        12 => "TrueHD",
        _ => return None,
    })
}

/// Parse an ELD (HDA specification, as filled in by the kernel's HDMI
/// drivers). `None` when no device is connected (an empty ELD).
pub fn parse_eld(eld: &[u8]) -> Option<HdmiSink> {
    if eld.len() < 20 || eld.iter().all(|&b| b == 0) {
        return None;
    }
    let mnl = (eld[4] & 0x1f) as usize;
    let sad_count = (eld[5] >> 4) as usize;
    let name_end = (20 + mnl).min(eld.len());
    let name = String::from_utf8_lossy(&eld[20..name_end]).trim_matches(char::from(0)).trim().to_string();
    let mut formats = Vec::new();
    for i in 0..sad_count {
        let at = 20 + mnl + 3 * i;
        let Some(sad) = eld.get(at..at + 3) else { break };
        let code = (sad[0] >> 3) & 0x0f;
        let channels = (sad[0] & 0x07) + 1;
        if code != 0 {
            formats.push((code, channels));
        }
    }
    Some(HdmiSink { name, formats })
}

/// The ALSA card of a device name like `hdmi:CARD=vc4hdmi0,DEV=0`,
/// `hw:vc4hdmi0,0` or `plughw:1`, and its device number.
pub fn card_of(device: &str) -> Option<(String, u32)> {
    let (_, rest) = device.split_once(':')?;
    let mut card = None;
    let mut dev = 0;
    for (i, part) in rest.split(',').enumerate() {
        match part.split_once('=') {
            Some(("CARD", c)) => card = Some(c.to_string()),
            Some(("DEV", d)) => dev = d.parse().unwrap_or(0),
            None if i == 0 => card = Some(part.to_string()),
            None if i == 1 => dev = part.parse().unwrap_or(0),
            _ => {}
        }
    }
    card.filter(|c| !c.is_empty()).map(|c| (c, dev))
}

/// The sink on the HDMI output that ALSA device `device` plays to; `None`
/// if the device is not HDMI, nothing is connected or the ELD is unreadable.
#[cfg(feature = "alsa")]
pub fn hdmi_sink(device: &str) -> Option<HdmiSink> {
    use alsa::ctl::{Ctl, ElemIface, ElemType, ElemValue};
    let (card, dev) = card_of(device)?;
    let ctl = Ctl::new(&format!("hw:{card}"), false).ok()?;
    let list = ctl.elem_list().ok()?;
    let mut best = None;
    for i in 0..list.get_used() {
        if list.get_name(i).ok() != Some("ELD") || list.get_interface(i).ok() != Some(ElemIface::PCM) {
            continue;
        }
        let id = list.get_id(i).ok()?;
        let exact = id.get_device() == dev;
        if exact || best.is_none() {
            best = Some(id);
        }
        if exact {
            break;
        }
    }
    let id = best?;
    let mut value = ElemValue::new(ElemType::Bytes).ok()?;
    value.set_id(&id);
    ctl.elem_read(&mut value).ok()?;
    parse_eld(value.get_bytes()?)
}

#[cfg(not(feature = "alsa"))]
pub fn hdmi_sink(_device: &str) -> Option<HdmiSink> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An ELD as the kernel builds it: header, name "TV", SADs.
    fn eld(name: &str, sads: &[[u8; 3]]) -> Vec<u8> {
        let mut e = vec![0u8; 20];
        e[0] = 2 << 3; // ELD version 2
        e[4] = (3 << 5) | name.len() as u8; // CEA-861-D, name length
        e[5] = (sads.len() as u8) << 4;
        e.extend_from_slice(name.as_bytes());
        for s in sads {
            e.extend_from_slice(s);
        }
        e.resize(128, 0);
        e[2] = ((e.len() - 4) / 4) as u8;
        e
    }

    #[test]
    fn eld_formats() {
        // PCM 8 channels, AC-3 6, E-AC-3 8; no DTS.
        let sink =
            parse_eld(&eld("Soundbar", &[[(1 << 3) | 7, 0x7f, 7], [(2 << 3) | 5, 7, 80], [(10 << 3) | 7, 7, 1]]))
                .unwrap();
        assert_eq!(sink.name, "Soundbar");
        assert_eq!(sink.formats, vec![(1, 8), (2, 6), (10, 8)]);
        assert!(sink.decodes("ac3") && sink.decodes("eac3") && !sink.decodes("dts") && !sink.decodes("truehd"));
        assert!(sink.decodes("something-new"));
        assert_eq!(sink.pcm_channels(), 8);
        assert_eq!(sink.describe(), "AC-3, E-AC-3");
        let dts = parse_eld(&eld("AVR", &[[(1 << 3) | 1, 7, 7], [(7 << 3) | 5, 6, 192]])).unwrap();
        assert!(dts.decodes("dts") && !dts.decodes("ac3"));
        assert_eq!(dts.pcm_channels(), 2);
        // Nothing connected: an empty ELD.
        assert_eq!(parse_eld(&[0u8; 128]), None);
        assert_eq!(parse_eld(&[]), None);
        // A truncated SAD list ends early.
        let mut short = eld("TV", &[[(2 << 3) | 5, 7, 80]]);
        short[5] = 4 << 4;
        short.truncate(25);
        assert_eq!(parse_eld(&short).unwrap().formats, vec![(2, 6)]);
    }

    #[test]
    fn alsa_card_names() {
        assert_eq!(card_of("hdmi:CARD=vc4hdmi0,DEV=0"), Some(("vc4hdmi0".into(), 0)));
        assert_eq!(card_of("hw:vc4hdmi1,0"), Some(("vc4hdmi1".into(), 0)));
        assert_eq!(card_of("plughw:1,3"), Some(("1".into(), 3)));
        assert_eq!(card_of("iec958:CARD=x,DEV=2"), Some(("x".into(), 2)));
        assert_eq!(card_of("default"), None);
        assert_eq!(card_of("pulse"), None);
    }
}
