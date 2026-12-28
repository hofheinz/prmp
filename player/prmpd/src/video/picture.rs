//! The picture of a video: which display mode shows it and which mpv
//! options suit it.
//!
//! The display mode is a player setting: "auto" follows the video (its
//! frame rate, and its size from 1080 lines up, as far as known before
//! mpv starts; see [`choose_mode`]), any
//! other value is one of the TV's modes (`3840x2160@23.98`), fixed.
//!
//! mpv option profiles are chosen by simple rules from the kind of video:
//! `hevc` (decoded in hardware on the Pi 5: cheap scaling, no debanding),
//! `software` (any other codec: more decoder threads, frames dropped
//! rather than late), `software-hd` (in addition for software-decoded HD
//! and larger: faster decoding), `software-hd-local` (in addition for such
//! files and discs: no deblocking, which their high bitrates need little;
//! streams keep it, as SD does, they would look blocky without it),
//! `hdr` (HDR on an SDR output: cheap tone mapping). `[mpv.profiles]` replaces their options; `[mpv] args`
//! apply to every video and win over the profiles.

use prmp_display::Mode;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Mutex;

/// The setting value that follows the video.
pub const AUTO: &str = "auto";

/// What is known of a video's picture before mpv shows it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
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
    /// The HDR is HLG (broadcast HDR), not PQ (HDR10, discs).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hlg: bool,
}

impl Source {
    /// Pictures per second after deinterlacing (mpv shows each field).
    pub fn picture_rate(&self) -> Option<f64> {
        self.fps.filter(|f| *f > 1.0).map(|f| if self.interlaced { f * 2.0 } else { f })
    }

    /// Of the same size and rate as `other`, whose rate may be rounded (30
    /// for 29.97), as far as both are known.
    pub fn is_like(&self, other: &Source) -> bool {
        let rates = self.fps.zip(other.fps);
        (self.width, self.height) == (other.width, other.height) && rates.is_none_or(|(a, b)| (a - b).abs() < 0.5)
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
            s += if self.hlg { " HDR (HLG)" } else { " HDR" };
        }
        s
    }
}

/// The pictures of streams (live TV channels, online videos) as mpv found
/// them, by URL: a stream says nothing before it plays, so the display mode
/// follows what it was the last time. Kept in the cache folder.
pub struct StreamFormats {
    path: PathBuf,
    map: Mutex<HashMap<String, Source>>,
}

/// Streams remembered at most.
const STREAMS_KEPT: usize = 1000;

impl StreamFormats {
    pub fn open(path: PathBuf) -> Self {
        let map = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        StreamFormats { path, map: Mutex::new(map) }
    }

    pub fn get(&self, url: &str) -> Option<Source> {
        self.map.lock().unwrap().get(url).cloned()
    }

    /// Forget `url`.
    pub fn forget(&self, url: &str) {
        self.map.lock().unwrap().remove(url);
    }

    /// Remember what `url` showed; written only when it changed.
    pub fn set(&self, url: &str, source: Source) {
        let mut map = self.map.lock().unwrap();
        if map.get(url) == Some(&source) {
            return;
        }
        if map.len() >= STREAMS_KEPT {
            map.clear();
        }
        map.insert(url.to_string(), source);
        let json = serde_json::to_vec(&*map).unwrap_or_default();
        if let Err(e) = crate::files::write(&self.path, &json, crate::files::Keep::Again) {
            tracing::debug!("{}: {e}", self.path.display());
        }
    }
}

/// The highest refresh rate considered (higher modes cost the Pi too much).
const MAX_RATE: f64 = 60.5;

/// The display mode for `source` among the TV's `modes`.
///
/// Only progressive modes of the TV's own shape (that of its preferred
/// mode, usually 16:9) from 1080 lines up count: SD modes (720x576,
/// 720x480) have no square pixels, which mpv assumes, and a 4:3 mode
/// stretches a wide picture; mpv scales any picture into a 16:9 mode with
/// the right shape. Of these, the smallest size class the picture fits in
/// (1080p for SD and HD, 2160p above), and there the rate comes first: a
/// whole multiple of the picture rate (field rate for interlaced video; 25
/// and 30 fps prefer twice the rate), else that rate in another size, else
/// a rate of the same family (23.976, 29.97, 59.94 are 1000/1001 of a
/// whole rate), else the TV's preferred mode.
pub fn choose_mode<'a>(modes: &'a [Mode], source: &Source) -> Option<&'a Mode> {
    let area = |m: &Mode| m.width as u64 * m.height as u64;
    let progressive = || modes.iter().filter(|m| !m.interlaced);
    let preferred = modes
        .iter()
        .find(|m| m.preferred && !m.interlaced)
        .or_else(|| progressive().max_by_key(|m| area(m)))
        .or_else(|| modes.iter().max_by_key(|m| area(m)))?;
    let shape = preferred.width as f64 / preferred.height.max(1) as f64;
    let same_shape = |m: &&Mode| ((m.width as f64 / m.height.max(1) as f64) / shape - 1.0).abs() < 0.03;
    let mut usable: Vec<&Mode> =
        modes.iter().filter(|m| !m.interlaced && m.refresh <= MAX_RATE).filter(same_shape).collect();
    if usable.iter().any(|m| m.height >= 1080) {
        usable.retain(|m| m.height >= 1080);
    }
    if usable.is_empty() {
        return Some(preferred);
    }
    // Size classes, smallest first; the one the picture fits in first, then
    // the larger ones, then the smaller ones.
    let mut sizes: Vec<(u32, u32)> = usable.iter().map(|m| (m.width, m.height)).collect();
    sizes.sort_by_key(|&(w, h)| w as u64 * h as u64);
    sizes.dedup();
    let fits = |&(w, h): &(u32, u32)| w + 8 >= source.width && h + 8 >= source.height;
    let chosen = sizes.iter().position(fits).unwrap_or(sizes.len() - 1);
    let order: Vec<(u32, u32)> = sizes[chosen..].iter().chain(sizes[..chosen].iter().rev()).copied().collect();
    let at = |size: (u32, u32)| usable.iter().copied().filter(move |m| (m.width, m.height) == size);
    let Some(rate) = source.picture_rate() else {
        // Rate unknown: the preferred rate at that size (the region's, 50
        // or 60 Hz), unless that is a film rate (some TVs prefer 4K at 24
        // or 30 Hz, which would make TV judder); else the highest.
        return at(order[0])
            .find(|m| (m.refresh - preferred.refresh).abs() < 0.01 && m.refresh >= 49.0)
            .or_else(|| at(order[0]).max_by(|a, b| a.refresh.total_cmp(&b.refresh)));
    };
    // Interlaced video: field rate, else frame rate (every other field).
    let multiples: &[f64] = if source.interlaced {
        &[1.0, 0.5]
    } else if (24.5..31.0).contains(&rate) {
        &[2.0, 1.0]
    } else {
        &[1.0, 2.0, 3.0, 4.0, 5.0]
    };
    for size in &order {
        for k in multiples {
            let want = rate * k;
            if let Some(m) = at(*size).find(|m| (m.refresh - want).abs() <= want * 0.0005) {
                return Some(m);
            }
        }
    }
    let ntsc = |r: f64| (r * 1.001 - (r * 1.001).round()).abs() < 0.01 && (r - r.round()).abs() > 0.01;
    at(order[0])
        .filter(|m| ntsc(m.refresh) == ntsc(rate))
        .max_by(|a, b| a.refresh.total_cmp(&b.refresh))
        .or(Some(preferred))
}

/// The largest picture the TV shows in a mode [`choose_mode`] may choose
/// (progressive, up to 60 Hz): a larger picture is only scaled down.
pub fn largest_mode(modes: &[Mode]) -> Option<(u32, u32)> {
    modes
        .iter()
        .filter(|m| !m.interlaced && m.refresh <= MAX_RATE)
        .map(|m| (m.width, m.height))
        .max_by_key(|&(w, h)| w as u64 * h as u64)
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
    ("software", &["--vd-lavc-threads=4", "--framedrop=decoder+vo"]),
    ("software-hd", &["--vd-lavc-fast"]),
    ("software-hd-local", &["--vd-lavc-skiploopfilter=all"]),
    ("hdr", &["--tone-mapping=clip", "--hdr-compute-peak=no"]),
];

/// The name shown with the profiles when an HDR film goes to the TV
/// unconverted.
pub const PASSTHROUGH: &str = "hdr-passthrough";

/// mpv's options for that (`[mpv] hdr_mode = "passthrough"`), after all
/// others: the decoded frames go to a plane of their own as they are (no
/// conversion by the GPU, which draws only the on-screen display, on the
/// plane above), and the TV is told the video's colour space (prmp's mpv
/// patch). [`passthrough_args`] adds the transfer the on-screen display
/// is drawn in.
pub const PASSTHROUGH_ARGS: &[&str] = &[
    // The overlay path exists only in vo_gpu; gpu-next shows 10-bit video
    // pink on the Pi 5.
    "--vo=gpu",
    "--hwdec=drm",
    "--gpu-hwdec-interop=drmprime-overlay",
    "--drm-draw-plane=overlay",
    "--drm-drmprime-video-plane=primary",
    "--drm-video-colorspace=yes",
    "--target-prim=bt.2020",
];

/// [`PASSTHROUGH_ARGS`] for a video in PQ or (`hlg`) HLG: the on-screen
/// display is drawn in the same transfer as the video, so that its white
/// is not the TV's peak and the TV reads both alike.
pub fn passthrough_args(hlg: bool) -> Vec<String> {
    let mut args: Vec<String> = PASSTHROUGH_ARGS.iter().map(|a| a.to_string()).collect();
    args.push(format!("--target-trc={}", if hlg { "hlg" } else { "pq" }));
    args
}

/// Whether an HDR video can go to the TV unconverted: the TV announces its
/// kind of HDR (HDR10 for PQ, HLG for HLG) and mpv has prmp's patch; else
/// why not.
pub fn passthrough(tv: prmp_display::Hdr, hlg: bool, mpv_has_option: bool) -> Result<(), &'static str> {
    if hlg && !tv.hlg {
        return Err("the TV announces no HLG (EDID)");
    }
    if !hlg && !tv.pq {
        return Err("the TV announces no HDR10 (EDID)");
    }
    if !mpv_has_option {
        return Err("this mpv lacks --drm-video-colorspace (prmp-mpv-rpi has it)");
    }
    Ok(())
}

/// What the profiles are chosen from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facts {
    pub codec: Option<String>,
    /// Decoded in hardware; `None`: not known yet.
    pub hardware: Option<bool>,
    pub hdr: Option<bool>,
    /// Lines of the picture, if known.
    pub height: Option<u32>,
    /// The output shows HDR itself (`[mpv] args` ask for a PQ/HLG target).
    pub hdr_output: bool,
    /// A stream (live TV, online video, a web page's stream), not a file
    /// or a disc: a low bitrate, where skipping the deblocking shows.
    pub stream: bool,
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
        if !hardware && f.height.is_some_and(|h| h > 720) {
            out.push("software-hd");
            if !f.stream {
                out.push("software-hd-local");
            }
        }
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
    /// The display mode was changed on the black screen just before.
    pub switched: bool,
    /// An HDR film goes to the TV unconverted ([`PASSTHROUGH_ARGS`]).
    pub passthrough: bool,
    /// Options after all others (the passthrough's).
    pub hdr_args: Vec<String>,
    /// Do not remember what the stream showed: its address is a new one
    /// each time (a web page's stream, with its token).
    pub once: bool,
    /// The video is a stream ([`Facts::stream`]).
    pub stream: bool,
    /// yt-dlp's answer for an online video, asked before the start for its
    /// picture: mpv's yt-dlp hook reads it in place of asking again.
    pub ytdl_info: Option<std::path::PathBuf>,
    /// The yt-dlp format to play from that answer, in place of
    /// `[online_video] format` (a live stream's).
    pub ytdl_format: Option<String>,
    /// The cookie file for mpv's yt-dlp hook, where the video is played
    /// signed in.
    pub ytdl_cookies: Option<std::path::PathBuf>,
    /// The site wants a sign-in that prmpd does not have: there is nothing
    /// to play, and mpv is not started to ask once more.
    pub refused: Option<crate::online::OnlineError>,
    /// An online video that is live now, or is not: as yt-dlp said just
    /// before the start. `None`: not asked.
    pub live: Option<bool>,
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
            height: d.height.map(|h| h as u32),
            hdr_output: hdr_output(&self.user) || self.passthrough,
            stream: self.stream,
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
    fn like_the_picture_measured() {
        let p = |height, fps| Source { width: 1920, height, fps, ..Source::default() };
        assert!(p(1080, Some(29.97)).is_like(&p(1080, Some(30.0))));
        assert!(p(1080, Some(29.97)).is_like(&p(1080, None)));
        assert!(!p(1080, Some(29.97)).is_like(&p(1080, Some(60.0))));
        assert!(!p(1080, Some(30.0)).is_like(&p(800, Some(30.0))));
    }

    #[test]
    fn largest_mode_of_the_tv() {
        assert_eq!(largest_mode(&tv()), Some((3840, 2160)));
        // A mode above 60 Hz is not one the player chooses.
        let hd = vec![m(1920, 1080, 60.0), m(3840, 2160, 120.0), m(1280, 720, 60.0)];
        assert_eq!(largest_mode(&hd), Some((1920, 1080)));
        assert_eq!(largest_mode(&[]), None);
    }

    #[test]
    fn hdr_passthrough() {
        let hdr10 = prmp_display::Hdr { pq: true, hlg: false };
        let hlg = prmp_display::Hdr { pq: false, hlg: true };
        assert_eq!(passthrough(hdr10, false, true), Ok(()));
        assert!(passthrough(hdr10, false, false).unwrap_err().contains("drm-video-colorspace"));
        assert!(passthrough(hlg, false, true).is_err());
        assert!(passthrough(Default::default(), false, true).unwrap_err().contains("EDID"));
        // HLG needs a TV that announces HLG; the menu is drawn in HLG.
        assert_eq!(passthrough(hlg, true, true), Ok(()));
        assert!(passthrough(hdr10, true, true).unwrap_err().contains("HLG"));
        assert!(passthrough_args(true).contains(&"--target-trc=hlg".to_string()));
        assert!(passthrough_args(false).contains(&"--target-trc=pq".to_string()));
        // Passed through: no tone mapping, also not once mpv reports HDR.
        let plan = Plan { passthrough: true, ..Default::default() };
        let d = super::super::mpv::Decoder { gamma: Some("pq".into()), ..Default::default() };
        assert!(!plan.more_profiles(&d).0.contains(&"hdr"));
        let plan = Plan::default();
        assert_eq!(plan.more_profiles(&d).0, ["hdr"]);
        // The passthrough's options replace decoding and output options.
        let names: Vec<_> = PASSTHROUGH_ARGS.iter().filter_map(|a| option_name(a)).collect();
        assert!(names.contains(&"hwdec") && names.contains(&"drm-video-colorspace"));
        assert!(PASSTHROUGH_ARGS.contains(&"--vo=gpu"), "also when [mpv] args name gpu-next");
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
        // 25 fps prefers 50 Hz; interlaced video shows its fields.
        assert_eq!(pick(&src(1920, 1080, Some(25.0), false)), "1920x1080@50.00");
        // Larger than any mode: the largest.
        assert_eq!(pick(&src(4096, 2160, Some(24.0), false)), "3840x2160@24.00");
        // Rate unknown: the preferred rate at that size, else the highest.
        assert_eq!(pick(&src(3840, 2160, None, false)), "3840x2160@60.00");
        assert_eq!(pick(&src(1920, 1080, None, false)), "1920x1080@60.00");
        // A TV preferring 4K at 30 Hz: not 30 Hz for a rate not known.
        let mut modes = vec![m(3840, 2160, 30.0), m(1920, 1080, 30.0), m(1920, 1080, 60.0), m(1920, 1080, 50.0)];
        modes[0].preferred = true;
        assert_eq!(choose_mode(&modes, &src(1920, 1080, None, false)).unwrap().name(), "1920x1080@60.00");
        // No progressive preferred mode: the largest progressive one.
        let modes = vec![Mode { interlaced: true, preferred: true, ..m(1920, 1080, 50.0) }, m(1280, 720, 50.0)];
        assert_eq!(choose_mode(&modes, &src(1280, 720, Some(50.0), false)).unwrap().name(), "1280x720@50.00");
    }

    #[test]
    fn sd_and_720p_show_in_1080p() {
        // No SD modes (their pixels are not square), no 720p: 1080p at the
        // field rate.
        assert_eq!(pick(&src(720, 576, Some(25.0), true)), "1920x1080@50.00");
        assert_eq!(pick(&src(720, 576, Some(25.0), false)), "1920x1080@50.00");
        assert_eq!(pick(&src(720, 480, Some(30000.0 / 1001.0), true)), "1920x1080@59.94");
        assert_eq!(pick(&src(1280, 720, Some(50.0), false)), "1920x1080@50.00");
        assert_eq!(pick(&src(1280, 720, Some(24000.0 / 1001.0), false)), "1920x1080@23.98");
    }

    #[test]
    fn rate_before_size() {
        // A TV without 1080p at 24 Hz: 24 Hz in 2160p rather than 60 Hz.
        let mut modes = vec![m(3840, 2160, 60.0), m(3840, 2160, 24.0), m(1920, 1080, 60.0), m(1920, 1080, 50.0)];
        modes[0].preferred = true;
        assert_eq!(choose_mode(&modes, &src(1920, 1080, Some(24.0), false)).unwrap().name(), "3840x2160@24.00");
        // No 50 Hz anywhere for 25 fps: 25 Hz.
        let modes = vec![m(1920, 1080, 60.0), m(1920, 1080, 25.0)];
        assert_eq!(choose_mode(&modes, &src(720, 576, Some(25.0), true)).unwrap().name(), "1920x1080@25.00");
        // A 4:3 mode never: a 16:9 TV's 1440x1080 is passed over.
        let mut modes = vec![m(1920, 1080, 50.0), m(1440, 1080, 50.0), m(1024, 768, 60.0)];
        modes[0].preferred = true;
        assert_eq!(choose_mode(&modes, &src(1024, 768, Some(25.0), false)).unwrap().name(), "1920x1080@50.00");
        // Above 60 Hz: not chosen.
        let mut modes = vec![m(1920, 1080, 60.0), m(1920, 1080, 120.0)];
        modes[0].preferred = true;
        assert_eq!(choose_mode(&modes, &src(1920, 1080, Some(24.0), false)).unwrap().name(), "1920x1080@60.00");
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
    fn stream_formats_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("streams.json");
        let f = StreamFormats::open(path.clone());
        assert_eq!(f.get("http://tv/1"), None);
        let sd = Source { codec: Some("h264".into()), ..src(720, 576, Some(25.0), false) };
        f.set("http://tv/1", sd.clone());
        assert_eq!(StreamFormats::open(path).get("http://tv/1"), Some(sd));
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
            height: Some(1080),
            hdr_output: false,
            stream: false,
        };
        assert_eq!(profiles_for(&f("hevc", None, Some(true))), ["hevc", "hdr"]);
        assert_eq!(profiles_for(&f("hevc", Some(false), None)), ["software", "software-hd", "software-hd-local"]);
        assert_eq!(profiles_for(&f("h264", None, None)), ["software", "software-hd", "software-hd-local"]);
        // A stream keeps the deblocking (YouTube's H.264 looks blocky without).
        assert_eq!(profiles_for(&Facts { stream: true, ..f("h264", None, None) }), ["software", "software-hd"]);
        // SD decoded in software: no rougher decoding (it would look blocky).
        assert_eq!(profiles_for(&Facts { height: Some(576), ..f("h264", None, None) }), ["software"]);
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
        let plan = Plan { stream: true, ..Default::default() };
        let d = super::super::mpv::Decoder {
            hwdec: Some("no".into()),
            codec: Some("h264".into()),
            gamma: Some("bt.1886".into()),
            ..Default::default()
        };
        assert_eq!(plan.more_profiles(&d).0, ["software"]);
        let d = super::super::mpv::Decoder { height: Some(1080), ..d };
        assert_eq!(plan.more_profiles(&d).0, ["software", "software-hd"]);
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
