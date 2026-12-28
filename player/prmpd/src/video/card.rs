//! The messages on the TV: play and pause, seeks, a channel's banner, track
//! and picture settings. Drawn by prmpd as a card in the style of the TV
//! guide (`screen_guide`): a dark, slightly transparent panel with an
//! accent stripe, so they stay readable on a light picture, instead of
//! mpv's plain outlined text. ASS events for mpv's `osd-overlay` on the
//! guide's 1920×1080 canvas.

use crate::ass::{ACCENT, Align, GREY, HEIGHT, LIGHT, PANEL, WHITE, WIDTH, cut, rect, text};
use crate::screen_guide::PANEL_Y0 as GUIDE_TOP;

/// What the card says, from the top: a small heading (`kicker`), the
/// title with an icon or a badge (a channel's number), a detail line, a
/// progress bar with its two ends, a grey line and an accent note.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Card {
    pub icon: Icon,
    pub badge: Option<String>,
    pub kicker: Option<String>,
    pub title: String,
    /// A bar next to the title (the volume), 0 to 100.
    pub level: Option<u8>,
    pub detail: Option<String>,
    pub progress: Option<Progress>,
    pub more: Option<String>,
    pub note: Option<String>,
    /// A number being typed: `badge` large in the upper right corner, where
    /// nothing else is drawn, with the kicker above it and the title below.
    pub number: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Icon {
    #[default]
    None,
    Play,
    Pause,
    Speaker,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Progress {
    /// 0 to 1.
    pub done: f64,
    pub left: String,
    pub right: String,
}

impl Card {
    /// A setting changed: "Aspect ratio" over "16:9".
    pub fn notice(kicker: &str, value: &str) -> Card {
        Card { kicker: Some(kicker.to_string()), title: value.to_string(), ..Default::default() }
    }

    /// The volume: `text` the level or a word, `level` the bar.
    pub fn volume(kicker: &str, text: &str, level: Option<u8>) -> Card {
        Card { icon: Icon::Speaker, level, ..Card::notice(kicker, text) }
    }

    /// Something that takes a moment to start; `wait`: for so long the site
    /// makes it wait.
    pub fn starts(title: &str, lang: crate::words::Lang, wait: Option<std::time::Duration>) -> Card {
        Card {
            detail: wait.map(|w| lang.starts_in(w.as_secs_f64().ceil() as u64)),
            ..Card::notice(lang.words().starting, title)
        }
    }

    /// The number typed so far, and what it stands for.
    pub fn number(kicker: &str, digits: &str, title: &str) -> Card {
        Card { badge: Some(digits.to_string()), number: true, ..Card::notice(kicker, title) }
    }
}

impl Card {
    /// The card in few words, for a place that shows cards in its own
    /// style (an information page): a heading, a text, a level (0 to 100).
    pub fn brief(&self) -> (String, String, Option<u8>) {
        let done = self.progress.as_ref().map(|p| (p.done.clamp(0.0, 1.0) * 100.0).round() as u8);
        let title = match &self.badge {
            Some(b) => format!("{b}  {}", self.title),
            None => self.title.clone(),
        };
        let Some(text) = self.more.as_ref().or(self.detail.as_ref()) else {
            return (self.kicker.clone().unwrap_or_default(), title, self.level);
        };
        let detail = self.more.as_ref().and(self.detail.as_deref());
        let heading: Vec<&str> =
            [self.kicker.as_deref(), Some(&title), detail].into_iter().flatten().filter(|t| !t.is_empty()).collect();
        (cut(&heading.join(" · "), 70), text.clone(), done.or(self.level))
    }
}

/// The card is this wide, centred, its bottom this far above the screen's.
const CARD_W: i32 = 1240;
const BOTTOM: i32 = 72;
const PAD: i32 = 26;
const STRIPE: i32 = 8;
/// Rows: their heights.
const KICKER_H: i32 = 38;
const TITLE_H: i32 = 62;
const DETAIL_H: i32 = 46;
const BAR_H: i32 = 46;
const MORE_H: i32 = 40;
const NOTE_H: i32 = 42;
/// Room for a level's number ("100") before its bar.
const LEVEL_W: i32 = 116;
/// The panel a little more transparent than the guide's: a message, not a page.
const CARD_ALPHA: &str = "20";

/// A number typed: this far from the right and the upper edge.
const NUMBER_X: i32 = 72;
const NUMBER_Y: i32 = 64;
const DIGITS_H: i32 = 168;

/// The card as ASS events. `above_guide`: above the TV guide's list, which
/// leaves the upper fifth of the screen free.
pub fn render(c: &Card, above_guide: bool) -> String {
    if c.number {
        return render_number(c);
    }
    let w = width(c);
    let x0 = (WIDTH - w) / 2;
    let x1 = x0 + w;
    let rows = [
        (c.kicker.is_some(), KICKER_H),
        (true, TITLE_H),
        (c.detail.is_some(), DETAIL_H),
        (c.progress.is_some(), BAR_H),
        (c.more.is_some(), MORE_H),
        (c.note.is_some(), NOTE_H),
    ];
    let pad = if above_guide { PAD / 2 } else { PAD };
    let h = pad * 2 + rows.iter().filter(|(on, _)| *on).map(|(_, h)| h).sum::<i32>();
    let y1 = if above_guide { GUIDE_TOP - pad } else { HEIGHT - BOTTOM };
    let y0 = y1 - h;
    let mut out = vec![
        rounded(x0, y0, x1, y1, PANEL, CARD_ALPHA, 18),
        // The accent stripe on the left, as the guide's highlight.
        rounded(x0, y0, x0 + STRIPE, y1, ACCENT, "10", 4),
    ];
    let tx = x0 + STRIPE + PAD + 6;
    let right = x1 - PAD;
    let mut y = y0 + pad;
    if let Some(k) = &c.kicker {
        out.push(text(tx, y + KICKER_H / 2, Align::Left, 28, ACCENT, &cut(&k.to_uppercase(), 60), None, true));
        y += KICKER_H;
    }
    // The title, after an icon or a badge.
    let cy = y + TITLE_H / 2;
    let mut title_x = tx;
    match c.icon {
        Icon::Play => {
            out.push(play_icon(tx, cy));
            title_x += 62;
        }
        Icon::Pause => {
            out.extend(pause_icon(tx, cy));
            title_x += 62;
        }
        Icon::Speaker => {
            out.push(speaker_icon(tx, cy));
            title_x += 62;
        }
        Icon::None => {}
    }
    if let Some(b) = &c.badge {
        let b = cut(b, 5);
        let w = 34 + 24 * b.chars().count() as i32;
        out.push(rounded(title_x, cy - 26, title_x + w, cy + 26, ACCENT, "00", 10));
        out.push(text(title_x + w / 2, cy, Align::Center, 38, PANEL, &b, None, true));
        title_x += w + 20;
    }
    let chars = ((right - title_x) / 24).max(8) as usize;
    out.push(text(title_x, cy, Align::Left, 46, WHITE, &cut(&c.title, chars), Some((title_x, right)), true));
    if let Some(l) = c.level {
        let bx0 = title_x + LEVEL_W;
        let done = i32::from(l.min(100)) * (right - bx0) / 100;
        out.push(rounded(bx0, cy - 7, right, cy + 7, GREY, "90", 7));
        if done > 0 {
            out.push(rounded(bx0, cy - 7, bx0 + done, cy + 7, ACCENT, "00", 7));
        }
    }
    y += TITLE_H;
    if let Some(d) = &c.detail {
        out.push(text(tx, y + DETAIL_H / 2, Align::Left, 34, LIGHT, &cut(d, 62), Some((tx, right)), false));
        y += DETAIL_H;
    }
    if let Some(p) = &c.progress {
        let cy = y + BAR_H / 2;
        let (bx0, bx1) = (tx + 150, right - 150);
        out.push(text(tx, cy, Align::Left, 30, GREY, &p.left, None, false));
        out.push(text(right, cy, Align::Right, 30, GREY, &p.right, None, false));
        let done = (p.done.clamp(0.0, 1.0) * (bx1 - bx0) as f64).round() as i32;
        out.push(rounded(bx0, cy - 5, bx1, cy + 5, GREY, "90", 5));
        if done > 0 {
            out.push(rounded(bx0, cy - 5, bx0 + done, cy + 5, ACCENT, "00", 5));
        }
        y += BAR_H;
    }
    if let Some(m) = &c.more {
        out.push(text(tx, y + MORE_H / 2, Align::Left, 30, GREY, &cut(m, 70), Some((tx, right)), false));
        y += MORE_H;
    }
    if let Some(n) = &c.note {
        out.push(text(tx, y + NOTE_H / 2, Align::Left, 32, ACCENT, &cut(n, 66), Some((tx, right)), true));
    }
    out.join("\n")
}

fn render_number(c: &Card) -> String {
    let (kicker, digits) = (c.kicker.as_deref().unwrap_or_default(), c.badge.as_deref().unwrap_or_default());
    let title = cut(&c.title, 28);
    let len = |s: &str| s.chars().count() as i32;
    let inner = (122 * len(digits)).max(31 * len(&title) + 12).max(22 * len(kicker)).max(280);
    let x1 = WIDTH - NUMBER_X;
    let x0 = x1 - (STRIPE + PAD + 6 + inner + PAD);
    let y0 = NUMBER_Y;
    let y1 = y0 + PAD + KICKER_H + DIGITS_H + TITLE_H + PAD - 8;
    let tx = x0 + STRIPE + PAD + 6;
    let mut y = y0 + PAD;
    let mut out =
        vec![rounded(x0, y0, x1, y1, PANEL, CARD_ALPHA, 18), rounded(x0, y0, x0 + STRIPE, y1, ACCENT, "10", 4)];
    out.push(text(tx, y + KICKER_H / 2, Align::Left, 28, ACCENT, &cut(&kicker.to_uppercase(), 40), None, true));
    y += KICKER_H;
    out.push(text(tx, y + DIGITS_H / 2, Align::Left, 190, WHITE, &cut(digits, 5), None, true));
    y += DIGITS_H;
    out.push(text(tx, y + TITLE_H / 2, Align::Left, 46, WHITE, &title, Some((tx, x1 - PAD)), true));
    out.join("\n")
}

/// Short messages get a narrower card, sized roughly to their text; a card
/// with a progress bar or more rows uses the full width.
fn width(c: &Card) -> i32 {
    if c.progress.is_some() || c.more.is_some() || c.note.is_some() {
        return CARD_W;
    }
    let len = |s: &str| s.chars().count() as i32;
    let icon = if c.icon == Icon::None { 0 } else { 62 };
    let badge = c.badge.as_deref().map_or(0, |b| 54 + 24 * len(&cut(b, 5)));
    let text = [
        c.kicker.as_deref().map_or(0, |k| 20 * len(k)),
        icon + badge + 27 * len(&c.title),
        c.detail.as_deref().map_or(0, |d| 19 * len(d)),
    ];
    let inner = text.into_iter().max().unwrap_or(0);
    (STRIPE + PAD + 6 + inner + PAD + 40).clamp(CARD_W / 2, CARD_W)
}

/// A rectangle with rounded corners (radius `r`).
fn rounded(x0: i32, y0: i32, x1: i32, y1: i32, c: &str, alpha: &str, r: i32) -> String {
    let r = r.min((x1 - x0) / 2).min((y1 - y0) / 2).max(0);
    if r == 0 {
        return rect(x0, y0, x1, y1, c, alpha);
    }
    format!(
        "{{\\an7\\pos(0,0)\\bord0\\shad0\\1c&H{c}&\\1a&H{alpha}&\\p1}}m {a} {y0} l {b} {y0} b {x1} {y0} {x1} {y0} {x1} {c0} l {x1} {d} b {x1} {y1} {x1} {y1} {b} {y1} l {a} {y1} b {x0} {y1} {x0} {y1} {x0} {d} l {x0} {c0} b {x0} {y0} {x0} {y0} {a} {y0}{{\\p0}}",
        a = x0 + r,
        b = x1 - r,
        c0 = y0 + r,
        d = y1 - r,
    )
}

/// ▶ drawn, 40 px high, its left edge at `x`.
fn play_icon(x: i32, cy: i32) -> String {
    format!(
        "{{\\an7\\pos(0,0)\\bord0\\shad0\\1c&H{WHITE}&\\1a&H00&\\p1}}m {x} {} l {} {cy} l {x} {}{{\\p0}}",
        cy - 20,
        x + 36,
        cy + 20
    )
}

/// ❚❚ drawn, 40 px high.
fn pause_icon(x: i32, cy: i32) -> [String; 2] {
    [rect(x + 2, cy - 20, x + 14, cy + 20, WHITE, "00"), rect(x + 24, cy - 20, x + 36, cy + 20, WHITE, "00")]
}

/// A loudspeaker drawn, 40 px high.
fn speaker_icon(x: i32, cy: i32) -> String {
    format!(
        "{{\\an7\\pos(0,0)\\bord0\\shad0\\1c&H{WHITE}&\\1a&H00&\\p1}}m {x} {a} l {b} {a} {c} {d} {c} {e} {b} {f} {x} {f}{{\\p0}}",
        a = cy - 9,
        b = x + 14,
        c = x + 34,
        d = cy - 20,
        e = cy + 20,
        f = cy + 9,
    )
}

/// A track for the card: its title, else its language, else its number.
pub fn track_name(title: Option<&str>, lang: Option<&str>, id: i64) -> String {
    let title = title.map(str::trim).filter(|t| !t.is_empty());
    let lang = lang.map(str::trim).filter(|l| !l.is_empty());
    match (title, lang) {
        (Some(t), Some(l)) if !t.to_lowercase().contains(&l.to_lowercase()) => format!("{t} ({l})"),
        (Some(t), _) => t.to_string(),
        (None, Some(l)) => l.to_string(),
        (None, None) => format!("#{id}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(c: &Card) -> String {
        render(c, false)
    }

    /// Over the TV guide's list, a message leaves its text free.
    #[test]
    fn above_the_guide() {
        let c = Card { detail: Some("Recording planned  20:15–21:45".into()), ..Card::notice("Recording", "Film") };
        let edges = |above: bool| {
            let ass = render(&c, above);
            let panel = ass.lines().next().unwrap().split("}m ").nth(1).unwrap().to_string();
            let y: Vec<i32> = panel.split(' ').filter_map(|w| w.parse().ok()).skip(1).step_by(2).collect();
            (*y.iter().min().unwrap(), *y.iter().max().unwrap())
        };
        assert_eq!(edges(false).1, HEIGHT - BOTTOM);
        let (top, bottom) = edges(true);
        assert!(top >= 24 && bottom < GUIDE_TOP, "{top}–{bottom}");
    }

    #[test]
    fn something_starts() {
        use crate::words::Lang;
        let c = Card::starts("A video", Lang::En, None);
        assert_eq!(c.brief(), ("Starting – one moment".into(), "A video".into(), None));
        // Rounded up: at the end "1 s", not "0 s".
        let c = Card::starts("Ein Video", Lang::De, Some(std::time::Duration::from_millis(5_100)));
        let ass = shown(&c);
        assert!(ass.contains("STARTET – EINEN MOMENT") && ass.contains("Startet in etwa 6 s"), "{ass}");
    }

    #[test]
    fn layouts() {
        let small = shown(&Card::notice("Aspect ratio", "16:9"));
        assert!(small.contains("ASPECT RATIO") && small.contains("16:9"), "{small}");
        let full = shown(&Card {
            icon: Icon::Pause,
            badge: Some("12".into()),
            kicker: Some("Paused".into()),
            title: "A {very} long title ".repeat(10),
            level: None,
            detail: Some("Chapter 3 / 12".into()),
            progress: Some(Progress { done: 0.25, left: "0:30:00".into(), right: "2:00:00".into() }),
            more: Some("Next 20:15 News".into()),
            note: Some("Live (paused too long)".into()),
            number: false,
        });
        // Text from outside cannot become override codes; long text is cut.
        assert!(!full.contains("{very}") && full.contains("(very)"), "{full}");
        assert!(full.contains('…'));
        // The panel grows with the rows and ends above the screen's bottom.
        let top = |s: &str| {
            let m = s.lines().next().unwrap();
            let pos = m.find("}m ").unwrap() + 3;
            m[pos..].split(' ').nth(1).unwrap().parse::<i32>().unwrap()
        };
        assert!(top(&full) < top(&small), "{} {}", top(&full), top(&small));
        // A short message gets a narrower card, a long one the full width.
        assert_eq!(width(&Card::notice("Aspect ratio", "16:9")), CARD_W / 2);
        assert_eq!(width(&Card::notice("Audio track", &"x".repeat(80))), CARD_W);
        assert_eq!(
            width(&Card {
                progress: Some(Progress { done: 0.5, left: String::new(), right: String::new() }),
                ..Default::default()
            }),
            CARD_W
        );
        assert!(small.lines().next().unwrap().contains(&format!(" {}", HEIGHT - BOTTOM)));
        // The bar: a quarter done.
        let x0 = (WIDTH - CARD_W) / 2 + STRIPE + PAD + 6 + 150;
        let x1 = (WIDTH - CARD_W) / 2 + CARD_W - PAD - 150;
        assert!(full.contains(&format!("m {} ", x0 + 5)), "{full}");
        let _ = x1;
        // The volume: a narrow card with its level as a bar.
        let vol = Card::volume("Volume", "40", Some(40));
        assert_eq!(width(&vol), CARD_W / 2);
        let vol = shown(&vol);
        assert_eq!(vol.matches(&format!("&H{ACCENT}&")).count(), 3, "stripe, heading, bar: {vol}");
        let zero = shown(&Card::volume("Volume", "0", Some(0)));
        assert_eq!(zero.matches(&format!("&H{ACCENT}&")).count(), 2, "{zero}");
        // Nothing done: no accent bar.
        let none = shown(&Card {
            title: "t".into(),
            progress: Some(Progress { done: 0.0, left: String::new(), right: String::new() }),
            ..Default::default()
        });
        assert_eq!(none.matches(&format!("&H{ACCENT}&")).count(), 1, "only the stripe: {none}");
    }

    /// Large, in the upper right corner, whatever its length.
    #[test]
    fn numbers() {
        for (digits, title) in [("1", "Sender 1"), ("155", "…"), ("1234", &"x".repeat(60))] {
            let s = shown(&Card::number("Channel", digits, title));
            assert!(s.contains("CHANNEL") && s.contains(digits), "{s}");
            let panel = s.lines().next().unwrap();
            let at: Vec<i32> =
                panel[panel.find("}m ").unwrap() + 3..].split(' ').take(2).map(|n| n.parse().unwrap()).collect();
            // The longest names reach a little beyond the middle.
            assert!(at[0] > WIDTH * 9 / 20 && at[1] == NUMBER_Y, "{panel}");
            assert!(panel.contains(&format!(" {} ", WIDTH - NUMBER_X)), "{panel}");
        }
        let c = Card::number("Channel", "15", "Sender 15");
        assert_eq!(c.brief(), ("Channel".into(), "15  Sender 15".into(), None));
    }

    #[test]
    fn in_few_words() {
        let c = Card::notice("Aspect ratio", "16:9");
        assert_eq!(c.brief(), ("Aspect ratio".into(), "16:9".into(), None));
        assert_eq!(Card::volume("Volume", "35", Some(35)).brief(), ("Volume".into(), "35".into(), Some(35)));
        let mut film = Card {
            icon: Icon::Pause,
            kicker: Some("Paused".into()),
            title: "A film".into(),
            detail: Some("Chapter 3 / 12".into()),
            progress: Some(Progress { done: 0.25, left: "0:30:00".into(), right: "−1:30:00".into() }),
            more: Some("0:30:00 / 2:00:00".into()),
            ..Default::default()
        };
        let text = "0:30:00 / 2:00:00".to_string();
        assert_eq!(film.brief(), ("Paused · A film · Chapter 3 / 12".into(), text.clone(), Some(25)));
        (film.kicker, film.detail) = (None, None);
        assert_eq!(film.brief(), ("A film".into(), text, Some(25)));
        let live = Card { title: "Channel".into(), detail: Some("Live".into()), ..Default::default() };
        assert_eq!(live.brief(), ("Channel".into(), "Live".into(), None));
    }

    #[test]
    fn words() {
        assert_eq!(track_name(Some("Director's comments"), Some("eng"), 2), "Director's comments (eng)");
        assert_eq!(track_name(Some("English"), Some("en"), 2), "English");
        assert_eq!(track_name(None, Some("deu"), 2), "deu");
        assert_eq!(track_name(Some(" "), None, 3), "#3");
    }
}

/// The cards as files, to look at them in mpv: `PRMP_CARD_DIR=dir cargo
/// test -p prmpd -- --ignored dump_cards`.
#[cfg(test)]
mod look {
    use super::*;

    #[test]
    #[ignore]
    fn dump_cards() {
        let Ok(dir) = std::env::var("PRMP_CARD_DIR") else { return };
        let cards = [
            (
                "pause",
                Card {
                    icon: Icon::Pause,
                    kicker: Some("Paused".into()),
                    title: "The Grand Budapest Hotel".into(),
                    detail: Some("Chapter 7 / 28 · The Society of the Crossed Keys".into()),
                    progress: Some(Progress { done: 0.42, left: "0:41:07".into(), right: "−0:58:31".into() }),
                    more: Some("0:41:07 / 1:39:38".into()),
                    ..Default::default()
                },
            ),
            (
                "live",
                Card {
                    icon: Icon::Play,
                    title: "12  SRF 1".into(),
                    detail: Some("3 min behind live".into()),
                    ..Default::default()
                },
            ),
            (
                "banner",
                Card {
                    badge: Some("12".into()),
                    title: "SRF 1".into(),
                    detail: Some("Tagesschau  ·  14 min left".into()),
                    progress: Some(Progress { done: 0.55, left: "20:00".into(), right: "20:15".into() }),
                    more: Some("Next  20:15  Meteo".into()),
                    note: Some("Live (paused too long)".into()),
                    ..Default::default()
                },
            ),
            ("notice", Card::notice("Aspect ratio", "16:9")),
            ("volume", Card::volume("Volume", "35", Some(35))),
            ("muted", Card::volume("Volume", "Muted", None)),
        ];
        for (name, c) in cards {
            std::fs::write(format!("{dir}/{name}.ass"), render(&c, false)).unwrap();
        }
    }
}
