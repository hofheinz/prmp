//! How mpv shows the picture while a video plays (0.7.3): deinterlacing,
//! aspect ratio, zoom (black bars removed, or the screen filled) and
//! scaling quality, chosen in the app's Now playing screen or with the
//! remote; and the automatic removal of black bars (letterbox and
//! windowbox pictures, common on DVDs).
//!
//! Black bars are found with libavfilter's `cropdetect` while the video
//! plays (decoded in software only: the filter cannot read pictures
//! decoded in hardware). The crop is used only when it is stable,
//! symmetric and gives a common picture format, so that a dark scene or a
//! logo does not cut the picture.

use serde::Serialize;

/// The picture settings of the video playing.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct View {
    /// `off`, `auto` (interlaced pictures only) or `on`.
    pub deinterlace: String,
    /// `auto` (the video's own) or one of [`ASPECTS`].
    pub aspect: String,
    /// `normal`, `bars` (black bars removed) or `fill` (zoomed to fill the
    /// screen; the edges are cut).
    pub zoom: String,
    /// `fast`, `normal` (as configured) or `high`.
    pub quality: String,
    /// Sound later (positive) or earlier than the picture.
    pub audio_delay_ms: i64,
    /// The black bars removed: the part of the picture shown (`WxH+X+Y`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crop: Option<String>,
    /// mpv's statistics shown on the TV.
    pub statistics: bool,
}

impl View {
    /// The settings a video starts with: deinterlacing and aspect as
    /// `[mpv] args` set them.
    pub fn from_args(args: &[String]) -> View {
        let arg =
            |name: &str| args.iter().rev().find_map(|a| a.strip_prefix(&format!("--{name}=")).map(str::to_string));
        View {
            deinterlace: match arg("deinterlace").as_deref() {
                Some("yes") => "on",
                Some("auto") => "auto",
                _ => "off",
            }
            .into(),
            aspect: arg("video-aspect-override").filter(|a| ASPECTS.contains(&a.as_str())).unwrap_or("auto".into()),
            zoom: "normal".into(),
            quality: "normal".into(),
            audio_delay_ms: 0,
            crop: None,
            statistics: false,
        }
    }
}

pub const DEINTERLACE: &[&str] = &["off", "auto", "on"];
pub const ASPECTS: &[&str] = &["auto", "16:9", "4:3", "1.85:1", "2.35:1"];
pub const ZOOMS: &[&str] = &["normal", "bars", "fill"];
pub const QUALITIES: &[&str] = &["fast", "normal", "high"];

/// `value` among `values`, or with `cycle` the one after `current`.
pub fn pick<'a>(values: &[&'a str], current: &str, value: &str) -> Option<&'a str> {
    if value == "cycle" {
        let i = values.iter().position(|v| *v == current).map_or(0, |i| (i + 1) % values.len());
        return Some(values[i]);
    }
    values.iter().find(|v| **v == value).copied()
}

/// The value of a picture setting as the TV shows it, in the app's words.
pub fn value_name<'a>(what: &str, value: &'a str, lang: crate::words::Lang) -> &'a str {
    let w = lang.words();
    match (what, value) {
        ("aspect", "auto") => "original",
        (_, "off") => w.off,
        (_, "on") => w.on,
        (_, "fast") => w.fast,
        (_, "high") => w.high,
        (_, "normal") => w.normal,
        (_, v) => v,
    }
}

/// mpv's value for switching deinterlacing.
pub fn deinterlace_property(value: &str) -> &str {
    match value {
        "off" => "no",
        "on" => "yes",
        v => v,
    }
}

/// mpv's value for an aspect setting.
pub fn aspect_property(aspect: &str) -> &str {
    match aspect {
        "auto" => "-1",
        a => a,
    }
}

/// Scaling options for a quality (`normal`: as at the start).
pub const QUALITY_OPTIONS: &[&str] = &["scale", "cscale", "dscale", "deband"];

pub fn quality_values(quality: &str) -> Option<[&'static str; 4]> {
    match quality {
        "fast" => Some(["bilinear", "bilinear", "bilinear", "no"]),
        "high" => Some(["spline36", "spline36", "mitchell", "yes"]),
        _ => None,
    }
}

/// When black bars are removed by themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlackBars {
    Never,
    Always,
    /// DVDs only (often letterboxed or windowboxed in their 4:3 or 16:9
    /// picture).
    #[default]
    Dvd,
}

impl BlackBars {
    pub fn parse(s: &str) -> Option<BlackBars> {
        match s {
            "never" => Some(BlackBars::Never),
            "always" => Some(BlackBars::Always),
            "dvd" => Some(BlackBars::Dvd),
            _ => None,
        }
    }
}

/// Picture formats bars are removed for (width / height as shown).
const FORMATS: &[f64] = &[4.0 / 3.0, 1.37, 1.5, 1.66, 16.0 / 9.0, 1.85, 2.0, 2.2, 2.35, 2.39, 2.4];

/// What `cropdetect` found: the part of the picture that is not black.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub w: i64,
    pub h: i64,
    pub x: i64,
    pub y: i64,
}

impl Found {
    /// From mpv's `vf-metadata/<label>` (values as text).
    pub fn of(meta: &serde_json::Value) -> Option<Found> {
        let n = |k: &str| meta[format!("lavfi.cropdetect.{k}")].as_str()?.parse::<i64>().ok();
        Some(Found { w: n("w")?, h: n("h")?, x: n("x")?, y: n("y")? })
    }

    pub fn crop(&self) -> String {
        format!("{}x{}+{}+{}", self.w, self.h, self.x, self.y)
    }
}

/// The crop for picture `w`×`h` (shown with aspect `dar`) if `f` is worth
/// it: bars of at least 4% of the height or width, on both sides alike,
/// leaving a common picture format.
pub fn judge(w: i64, h: i64, dar: f64, f: Found) -> Option<Found> {
    if w <= 0 || h <= 0 || f.w <= 0 || f.h <= 0 || f.x < 0 || f.y < 0 || f.x + f.w > w || f.y + f.h > h {
        return None;
    }
    let (top, bottom, left, right) = (f.y, h - f.h - f.y, f.x, w - f.w - f.x);
    let bars = (top + bottom) * 25 >= h || (left + right) * 25 >= w;
    let even = |a: i64, b: i64, of: i64| (a - b).abs() <= 4 + of / 100;
    if !bars || !even(top, bottom, h) || !even(left, right, w) {
        return None;
    }
    let shown = dar * (f.w as f64 / w as f64) / (f.h as f64 / h as f64);
    FORMATS.iter().any(|r| (shown / r - 1.0).abs() < 0.03).then_some(f)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn values_have_words() {
        use crate::words::Lang;
        for (what, values) in
            [("deinterlace", DEINTERLACE), ("aspect", ASPECTS), ("zoom", ZOOMS), ("quality", QUALITIES)]
        {
            for v in values {
                let name = value_name(what, v, Lang::De);
                assert!(!["on", "off", "fast", "high"].contains(&name), "{what} {v}: {name}");
            }
        }
        assert_eq!(value_name("quality", "high", Lang::De), "hoch");
        assert_eq!(value_name("aspect", "auto", Lang::En), "original");
        assert_eq!(value_name("aspect", "16:9", Lang::En), "16:9");
    }

    #[test]
    fn settings_cycle() {
        assert_eq!(pick(DEINTERLACE, "off", "cycle"), Some("auto"));
        assert_eq!(pick(DEINTERLACE, "on", "cycle"), Some("off"));
        assert_eq!(pick(ASPECTS, "2.35:1", "cycle"), Some("auto"));
        assert_eq!(pick(ZOOMS, "normal", "fill"), Some("fill"));
        assert_eq!(pick(ZOOMS, "normal", "stretch"), None);
        assert_eq!((aspect_property("auto"), deinterlace_property("on")), ("-1", "yes"));
        let v = View::from_args(&["--deinterlace=auto".into(), "--hwdec=auto".into()]);
        assert_eq!((v.deinterlace.as_str(), v.aspect.as_str()), ("auto", "auto"));
    }

    #[test]
    fn black_bars_are_judged() {
        // A PAL DVD (4:3) with a 16:9 film letterboxed: 576 lines, 432 used.
        let found = Found::of(&json!({"lavfi.cropdetect.w": "720", "lavfi.cropdetect.h": "432",
            "lavfi.cropdetect.x": "0", "lavfi.cropdetect.y": "72"}))
        .unwrap();
        assert_eq!(judge(720, 576, 4.0 / 3.0, found).map(|f| f.crop()), Some("720x432+0+72".into()));
        // Windowboxed: a 4:3 picture with bars all round in a 16:9 frame.
        let f = Found { w: 540, h: 432, x: 90, y: 72 };
        assert!(judge(720, 576, 16.0 / 9.0, f).is_some());
        // A 2.35:1 film on a 16:9 DVD.
        let f = Found { w: 720, h: 436, x: 0, y: 70 };
        assert!(judge(720, 576, 16.0 / 9.0, f).is_some());
        // Bars on one side only (a dark scene): no.
        let f = Found { w: 720, h: 432, x: 0, y: 144 };
        assert_eq!(judge(720, 576, 4.0 / 3.0, f), None);
        // No bars worth it, or an odd format: no.
        assert_eq!(judge(720, 576, 4.0 / 3.0, Found { w: 720, h: 572, x: 0, y: 2 }), None);
        assert_eq!(judge(720, 576, 4.0 / 3.0, Found { w: 720, h: 300, x: 0, y: 138 }), None);
        // Nonsense from black frames: no.
        assert_eq!(judge(720, 576, 4.0 / 3.0, Found { w: -718, h: -574, x: 719, y: 575 }), None);
    }
}
