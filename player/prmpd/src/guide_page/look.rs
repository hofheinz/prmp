//! The look of the illustrated TV guide on the TV: measures, letters and
//! colours (those of the app's guide on a dark ground: a white page would
//! light up the room). All measures are those of a picture 1080 high.

use crate::guide_kind::Kind;
use crate::screen_guide::Lang;
use prmp_info::canvas::{Color, Style};
use prmp_info::font::Weight;

/// Left and right of the columns.
pub const MARGIN: f32 = 36.0;
/// The bar on top with the day and its part, the channels' names under it,
/// and the line at the foot that names the keys.
pub const BAR: f32 = 60.0;
pub const HEAD: f32 = 52.0;
pub const FOOT: f32 = 46.0;
pub const HEIGHT: f32 = 1080.0;
/// The first programme's edge: under the names, with some air.
pub const ABOVE: f32 = BAR + HEAD + 16.0;
/// For the columns between them.
pub const ROOM: f32 = HEIGHT - BAR - HEAD - FOOT;
/// About as wide as a column gets.
pub const COLUMN: f32 = 300.0;
/// In a column at its sides: at the start for the marks of what is on and
/// of recordings.
pub const PAD_START: f32 = 16.0;
pub const PAD_END: f32 = 12.0;
/// Between two programmes, and under a picture.
pub const GAP: f32 = 16.0;
pub const UNDER: f32 = 7.0;
/// The note about programmes left out.
pub const MORE: f32 = 30.0;

pub struct Dark;

impl Dark {
    pub const PAGE: Color = Color::hex(0x121212);
    pub const INK: Color = Color::hex(0xededed);
    pub const GREY: Color = Color::hex(0xababab);
    pub const RULE: Color = Color::hex(0x3a3a3a);
    pub const HEAD: Color = Color::hex(0x2e2e2e);
    pub const BAR: Color = Color::hex(0x242424);
    pub const PRIME_BAR: Color = Color::hex(0xe6be22);
    pub const ON_PRIME_BAR: Color = Color::hex(0x161616);
    pub const PRIME: Color = Color::hex(0x231f10);
    /// What is on now, and recordings.
    pub const NOW: Color = Color::hex(0xff5a5f);
    /// Where a picture is still to come.
    pub const PICTURE: Color = Color::hex(0x2a2a2a);
    /// The programme chosen, and the button.
    pub const CHOSEN: Color = Color::hex(0x1c3654);
    pub const RING: Color = Color::hex(0x5aa9f8);
}

pub const TITLE: Style = Style::new(26.0, Weight::NarrowBold, Dark::INK);
pub const TITLE_LINE: f32 = 31.0;
pub const MAIN_TITLE: Style = Style::new(33.0, Weight::NarrowHeavy, Dark::INK);
pub const MAIN_TITLE_LINE: f32 = 37.0;
pub const KIND: Style = Style { spacing: 0.03, ..Style::new(21.0, Weight::NarrowBold, Dark::INK) };
pub const KIND_LINE: f32 = 26.0;
pub const SECOND: Style = Style::new(22.5, Weight::Narrow, Dark::GREY);
pub const SECOND_LINE: f32 = 27.0;
pub const TEXT: Style = Style::new(24.0, Weight::Narrow, Dark::INK);
pub const TEXT_LINE: f32 = 29.5;

/// The colour of a kind of programme; ink for those without one.
pub fn kind_color(k: Option<Kind>) -> Color {
    match k {
        Some(Kind::Film) => Color::hex(0xff8f96),
        Some(Kind::Series) => Color::hex(0x93c2f5),
        Some(Kind::Documentary) => Color::hex(0xe2b768),
        Some(Kind::Sport) => Color::hex(0x7fcf9c),
        Some(Kind::Show) => Color::hex(0xdda0e8),
        Some(Kind::Children) => Color::hex(0xffb484),
        Some(Kind::Music) => Color::hex(0x72d0d4),
        Some(Kind::News | Kind::Magazine) | None => Dark::INK,
    }
}

pub fn kind_name(k: Kind, lang: Lang) -> &'static str {
    let (en, de) = match k {
        Kind::Film => ("Film", "Film"),
        Kind::Series => ("Series", "Serie"),
        Kind::Documentary => ("Documentary", "Doku"),
        Kind::Sport => ("Sport", "Sport"),
        Kind::Show => ("Show", "Show"),
        Kind::Children => ("Children", "Kinder"),
        Kind::Music => ("Music", "Musik"),
        Kind::News => ("News", "Nachrichten"),
        Kind::Magazine => ("Magazine", "Magazin"),
    };
    if lang == Lang::De { de } else { en }
}

/// "until 21:45".
pub fn until(lang: Lang) -> &'static str {
    if lang == Lang::De { "bis" } else { "until" }
}
