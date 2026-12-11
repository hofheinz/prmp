//! The picture of a video: which display mode shows it and which mpv
//! options suit it.
//!
//! The display mode is a player setting: "auto" follows the video (its
//! resolution and frame rate, as far as known before mpv starts), any
//! other value is one of the TV's modes (`3840x2160@23.98`), fixed.
//!
//! mpv option profiles are chosen by simple rules from the kind of video:
//! `hevc` (decoded in hardware on the Pi 5: cheap scaling, no debanding),
//! `software` (any other codec: more decoder threads, faster decoding,
//! frames dropped rather than late), `hdr` (HDR on an SDR output: cheap
//! tone mapping). `[mpv.profiles]` replaces their options; `[mpv] args`
//! apply to every video and win over the profiles.

use prmp_display::Mode;
use serde::Serialize;
use std::collections::BTreeMap;

/// The setting value that follows the video.
pub const AUTO: &str = "auto";

/// What is known of a video's picture before mpv shows it.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Source {
    pub width: u32,
    pub height: u32,
    /// Frames per second (for interlaced video: frames, not fields).
    pub fps: Option<f64>,
    pub interlaced: bool,
    /// mpv's codec name: `hevc`, `h264`, `mpeg2video`, `vc1`, …
    pub codec: Option<String>,
    /// HDR (PQ or HLG); `None`: not known yet.
    pub hdr: Option<bool>,
}

impl Source {
    /// Pictures per second after deinterlacing (mpv shows each field).
    pub fn picture_rate(&self) -> Option<f64> {
        self.fps.filter(|f| *f > 1.0).map(|f| if self.interlaced { f * 2.0 } else { f })
    }

    pub fn describe(&self) -> String {
        let mut s = format!("{}x{}", self.width, self.height);
        if self.interlaced {
            s.push('i');
        }
        if let Some(f) = self.fps {
            s += &format!(" {f:.3} fps");
        }
        if let Some(c) = &self.codec {
            s += &format!(" {c}");
        }
        if self.hdr == Some(true) {
            s += " HDR";
        }
        s
    }
}

/// The display mode for `source` among the TV's `modes`: the smallest
/// resolution the picture fits in (the largest if it fits in none), then
/// the refresh rate that is a whole multiple of the picture rate (25 and
/// 30 fps prefer twice the rate, which also shows interlaced video field by
/// field), else the TV's preferred rate.
pub fn choose_mode<'a>(modes: &'a [Mode], source: &Source) -> Option<&'a Mode> {
    let progressive: Vec<&Mode> = modes.iter().filter(|m| !m.interlaced).collect();
    let fits = |m: &Mode| m.width + 8 >= source.width && m.height + 8 >= source.height;
    let area = |m: &Mode| m.width as u64 * m.height as u64;
    let size = progressive
        .iter()
        .filter(|m| fits(m))
        .min_by_key(|m| area(m))
        .or_else(|| progressive.iter().max_by_key(|m| area(m)))
        .map(|m| (m.width, m.height))?;
    let at_size: Vec<&Mode> = progressive.into_iter().filter(|m| (m.width, m.height) == size).collect();
    let usual = |m: &&&Mode| m.refresh <= 60.5;
    let fallback = || {
        at_size
            .iter()
            .find(|m| m.preferred)
            .or_else(|| at_size.iter().filter(usual).max_by(|a, b| a.refresh.total_cmp(&b.refresh)))
            .or(at_size.first())
            .copied()
    };
    let Some(rate) = source.picture_rate() else { return fallback() };
    let multiples: &[f64] = if (24.5..31.0).contains(&rate) { &[2.0, 1.0, 4.0] } else { &[1.0, 2.0, 3.0, 4.0, 5.0] };
    for k in multiples {
        let want = rate * k;
        if let Some(m) = at_size.iter().find(|m| (m.refresh - want).abs() <= want * 0.0005) {
            return Some(m);
        }
    }
    // No exact multiple: of the usual rates, one of the same family
    // (23.976, 29.97, 59.94 are 1000/1001 of a whole rate).
    let ntsc = |r: f64| (r * 1.001 - (r * 1.001).round()).abs() < 0.01 && (r - r.round()).abs() > 0.01;
    at_size
        .iter()
        .filter(usual)
        .filter(|m| ntsc(m.refresh) == ntsc(rate))
        .max_by(|a, b| a.refresh.total_cmp(&b.refresh))
        .copied()
        .or_else(fallback)
}

/// A mode setting (`WxH@R`) among the TV's modes, within 0.01 Hz as mpv
/// matches it.
pub fn find_mode<'a>(modes: &'a [Mode], name: &str) -> Option<&'a Mode> {
    modes.iter().filter(|m| !m.interlaced).find(|m| m.name() == name)
}

/// A setting value: "auto" or `WxH@R`.
pub fn valid_setting(s: &str) -> bool {
    if s == AUTO {
        return true;
    }
    let Some((size, rate)) = s.split_once('@') else { return false };
    let Some((w, h)) = size.split_once('x') else { return false };
    w.parse::<u32>().is_ok() && h.parse::<u32>().is_ok() && rate.parse::<f64>().is_ok_and(|r| r > 0.0)
}

/// The profiles and their options.
pub const PROFILES: &[(&str, &[&str])] = &[
    ("hevc", &["--deband=no", "--scale=bilinear", "--cscale=bilinear", "--dscale=bilinear"]),
    ("software", &["--vd-lavc-threads=4", "--vd-lavc-skiploopfilter=all", "--vd-lavc-fast", "--framedrop=decoder+vo"]),
    ("hdr", &["--tone-mapping=clip", "--hdr-compute-peak=no"]),
];

/// What the profiles are chosen from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facts {
    pub codec: Option<String>,
    /// Decoded in hardware; `None`: not known yet.
    pub hardware: Option<bool>,
    pub hdr: Option<bool>,
    /// The output shows HDR itself (`[mpv] args` ask for a PQ/HLG target).
    pub hdr_output: bool,
}

/// The profiles for a video, in the order their options are given.
pub fn profiles_for(f: &Facts) -> Vec<&'static str> {
    let mut out = Vec::new();
    if let Some(c) = &f.codec {
        let hardware = f.hardware.unwrap_or(c == "hevc");
        out.push(if hardware && c == "hevc" {
            "hevc"
        } else if hardware {
            ""
        } else {
            "software"
        });
    }
    if f.hdr == Some(true) && !f.hdr_output {
        out.push("hdr");
    }
    out.retain(|p| !p.is_empty());
    out
}

/// The option name of an mpv argument: `--foo=bar`, `--foo`, `--no-foo` → `foo`.
pub fn option_name(arg: &str) -> Option<&str> {
    let a = arg.strip_prefix("--")?;
    let name = a.split_once('=').map_or(a, |(n, _)| n);
    Some(if a.contains('=') { name } else { name.strip_prefix("no-").unwrap_or(name) })
}

/// An argument as a property change (`set` name value).
pub fn as_property(arg: &str) -> Option<(String, String)> {
    let a = arg.strip_prefix("--")?;
    Some(match a.split_once('=') {
        Some((n, v)) => (n.to_string(), v.to_string()),
        None => match a.strip_prefix("no-") {
            Some(n) => (n.to_string(), "no".to_string()),
            None => (a.to_string(), "yes".to_string()),
        },
    })
}

/// The options of `profiles` (configured ones replace the built-in ones),
/// without those `user` (`[mpv] args`) sets itself.
pub fn profile_args(profiles: &[&str], configured: &BTreeMap<String, Vec<String>>, user: &[String]) -> Vec<String> {
    let own: Vec<&str> = user.iter().filter_map(|a| option_name(a)).collect();
    profiles
        .iter()
        .flat_map(|p| match configured.get(*p) {
            Some(args) => args.clone(),
            None => PROFILES
                .iter()
                .find(|(n, _)| n == p)
                .map(|(_, a)| a.iter().map(|s| s.to_string()).collect())
                .unwrap_or_default(),
        })
        .filter(|a| option_name(a).is_none_or(|n| !own.contains(&n)))
        .collect()
}

/// `[mpv] args` ask mpv for an HDR output itself.
pub fn hdr_output(user: &[String]) -> bool {
    user.iter().any(|a| matches!(a.as_str(), "--target-trc=pq" | "--target-trc=hlg" | "--target-colorspace-hint=yes"))
}

/// What mpv shows a video with: the display mode chosen and the
/// profiles; reported in the log and the status.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Picture {
    /// The source, as far as known before mpv started.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    /// The display mode prmpd asked mpv for (`None`: mpv's default, the
    /// TV's preferred mode).
    pub mode: Option<String>,
    /// "auto" or a fixed mode.
    pub setting: String,
    pub profiles: Vec<String>,
}

/// What prmpd asks of mpv for one video's picture.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub picture: Picture,
    /// `--drm-…` options for the display mode.
    pub mode_args: Vec<String>,
    /// The options of the profiles chosen before the start.
    pub profile_args: Vec<String>,
    /// `[mpv.profiles]`.
    pub configured: BTreeMap<String, Vec<String>>,
    /// `[mpv] args`.
    pub user: Vec<String>,
}

impl Plan {
    pub fn args(&self) -> Vec<String> {
        self.mode_args.iter().chain(&self.profile_args).cloned().collect()
    }

    /// Profiles the decoder, as mpv reports it, calls for that were not
    /// chosen before the start (e.g. HDR, known only once decoded), and
    /// their options (as `set` name value).
    pub fn more_profiles(&self, d: &super::mpv::Decoder) -> (Vec<&'static str>, Vec<(String, String)>) {
        let facts = Facts {
            codec: d.codec.clone(),
            hardware: d.hwdec.as_ref().map(|_| !d.software()),
            hdr: d.hdr(),
            hdr_output: hdr_output(&self.user),
        };
        let new: Vec<&'static str> =
            profiles_for(&facts).into_iter().filter(|p| !self.picture.profiles.iter().any(|q| q == p)).collect();
        let sets = profile_args(&new, &self.configured, &self.user).iter().filter_map(|a| as_property(a)).collect();
        (new, sets)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(w: u32, h: u32, r: f64) -> Mode {
        Mode { width: w, height: h, refresh: r, preferred: false, interlaced: false }
    }

    fn tv() -> Vec<Mode> {
        let mut modes = vec![
            m(3840, 2160, 60.0),
            m(3840, 2160, 59.94),
            m(3840, 2160, 50.0),
            m(3840, 2160, 30.0),
            m(3840, 2160, 25.0),
            m(3840, 2160, 24.0),
            m(3840, 2160, 23.976),
            m(1920, 1080, 60.0),
            m(1920, 1080, 59.94),
            m(1920, 1080, 50.0),
            m(1920, 1080, 24.0),
            m(1920, 1080, 23.976),
            Mode { interlaced: true, ..m(1920, 1080, 50.0) },
            m(1280, 720, 60.0),
            m(1280, 720, 50.0),
            m(720, 576, 50.0),
            m(720, 480, 59.94),
        ];
        modes[0].preferred = true;
        modes
    }

    fn src(w: u32, h: u32, fps: Option<f64>, interlaced: bool) -> Source {
        Source { width: w, height: h, fps, interlaced, ..Default::default() }
    }

    fn pick(s: &Source) -> String {
        choose_mode(&tv(), s).unwrap().name()
    }

    #[test]
    fn auto_follows_resolution_and_rate() {
        assert_eq!(pick(&src(3840, 2160, Some(24000.0 / 1001.0), false)), "3840x2160@23.98");
        assert_eq!(pick(&src(3840, 2160, Some(24.0), false)), "3840x2160@24.00");
        assert_eq!(pick(&src(1920, 1080, Some(24000.0 / 1001.0), false)), "1920x1080@23.98");
        // Cinemascope and anamorphic pictures fit into 1080.
        assert_eq!(pick(&src(1920, 800, Some(24.0), false)), "1920x1080@24.00");
        assert_eq!(pick(&src(1440, 1080, Some(25.0), true)), "1920x1080@50.00");
        // 1088 lines (coded height) still fit.
        assert_eq!(pick(&src(1920, 1088, Some(50.0), false)), "1920x1080@50.00");
        // 25 fps prefers 50 Hz; PAL DVDs (interlaced) too.
        assert_eq!(pick(&src(1920, 1080, Some(25.0), false)), "1920x1080@50.00");
        assert_eq!(pick(&src(720, 576, Some(25.0), true)), "720x576@50.00");
        assert_eq!(pick(&src(720, 480, Some(30000.0 / 1001.0), true)), "720x480@59.94");
        assert_eq!(pick(&src(1280, 720, Some(50.0), false)), "1280x720@50.00");
        // No 23.976 at 720: the same family is not there either; preferred
        // rate missing at that size → the highest usual rate.
        assert_eq!(pick(&src(1280, 720, Some(24000.0 / 1001.0), false)), "1280x720@60.00");
        // Larger than any mode: the largest.
        assert_eq!(pick(&src(4096, 2160, Some(24.0), false)), "3840x2160@24.00");
        // Rate unknown: the preferred mode at that size, else the highest.
        assert_eq!(pick(&src(3840, 2160, None, false)), "3840x2160@60.00");
        assert_eq!(pick(&src(1920, 1080, None, false)), "1920x1080@60.00");
    }

    #[test]
    fn ntsc_family_fallback() {
        let modes = vec![m(1920, 1080, 60.0), m(1920, 1080, 59.94), m(1920, 1080, 50.0)];
        let s = src(1920, 1080, Some(24000.0 / 1001.0), false);
        assert_eq!(choose_mode(&modes, &s).unwrap().name(), "1920x1080@59.94");
        let s = src(1920, 1080, Some(24.0), false);
        assert_eq!(choose_mode(&modes, &s).unwrap().name(), "1920x1080@60.00");
    }

    #[test]
    fn setting_values() {
        assert!(valid_setting("auto"));
        assert!(valid_setting("1920x1080@50.00"));
        assert!(!valid_setting("1920x1080"));
        assert!(!valid_setting("preferred"));
        assert!(!valid_setting("axb@1"));
    }

    #[test]
    fn fixed_modes_by_name() {
        let modes = tv();
        assert_eq!(find_mode(&modes, "1920x1080@23.98"), Some(&modes[11]));
        assert_eq!(find_mode(&modes, "1920x1080@25.00"), None);
    }

    #[test]
    fn profiles_by_kind() {
        let f = |codec: &str, hw: Option<bool>, hdr: Option<bool>| Facts {
            codec: Some(codec.into()),
            hardware: hw,
            hdr,
            hdr_output: false,
        };
        assert_eq!(profiles_for(&f("hevc", None, Some(true))), ["hevc", "hdr"]);
        assert_eq!(profiles_for(&f("hevc", Some(false), None)), ["software"]);
        assert_eq!(profiles_for(&f("h264", None, None)), ["software"]);
        assert_eq!(profiles_for(&f("h264", Some(true), None)), Vec::<&str>::new());
        assert_eq!(profiles_for(&Facts { hdr: Some(true), ..Default::default() }), ["hdr"]);
        assert_eq!(
            profiles_for(&Facts { hdr: Some(true), hdr_output: true, ..Default::default() }),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn user_args_win_over_profiles() {
        let mut configured = BTreeMap::new();
        configured.insert("hdr".to_string(), vec!["--tone-mapping=mobius".to_string(), "--no-deband".to_string()]);
        let user = vec!["--deinterlace=auto".to_string(), "--scale=ewa_lanczos".to_string()];
        let args = profile_args(&["hevc", "hdr"], &configured, &user);
        assert_eq!(
            args,
            ["--deband=no", "--cscale=bilinear", "--dscale=bilinear", "--tone-mapping=mobius", "--no-deband"]
        );
        assert!(profile_args(&["software"], &BTreeMap::from([("software".into(), vec![])]), &[]).is_empty());
    }

    #[test]
    fn profiles_added_while_playing() {
        let mut plan = Plan::default();
        plan.picture.profiles = vec!["hevc".into()];
        let d = super::super::mpv::Decoder {
            hwdec: Some("drm".into()),
            codec: Some("hevc".into()),
            gamma: Some("pq".into()),
            ..Default::default()
        };
        let (new, sets) = plan.more_profiles(&d);
        assert_eq!(new, ["hdr"]);
        assert_eq!(sets[0], ("tone-mapping".to_string(), "clip".to_string()));
        // A stream, unknown before: decoded in software.
        let plan = Plan::default();
        let d = super::super::mpv::Decoder {
            hwdec: Some("no".into()),
            codec: Some("h264".into()),
            gamma: Some("bt.1886".into()),
            ..Default::default()
        };
        assert_eq!(plan.more_profiles(&d).0, ["software"]);
    }

    #[test]
    fn arguments_as_properties() {
        assert_eq!(option_name("--vd-lavc-fast"), Some("vd-lavc-fast"));
        assert_eq!(option_name("--no-deband"), Some("deband"));
        assert_eq!(option_name("--framedrop=decoder+vo"), Some("framedrop"));
        assert_eq!(option_name("-v"), None);
        assert_eq!(as_property("--vd-lavc-fast"), Some(("vd-lavc-fast".into(), "yes".into())));
        assert_eq!(as_property("--no-deband"), Some(("deband".into(), "no".into())));
        assert_eq!(as_property("--tone-mapping=clip"), Some(("tone-mapping".into(), "clip".into())));
        assert!(hdr_output(&["--target-trc=pq".into()]));
    }
}
