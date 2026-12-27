//! What the two TV guides on the TV share (0.8.53), the list
//! ([`crate::screen_guide`]) and the illustrated one
//! ([`crate::guide_page`]): which programmes are to be recorded, what is said
//! about a programme and how, and the buttons under its details.

use crate::guide_kind::Kind;
use crate::recordings::Recording;
use crate::tv_guide::Programme;
use crate::words::Lang;

/// A recording planned or running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    pub id: i64,
    pub channel: i64,
    pub title: String,
    pub start: i64,
    pub stop: i64,
    pub running: bool,
}

/// Those of all recordings that are planned or running.
pub fn planned(all: Vec<Recording>) -> Vec<Planned> {
    let active = all.into_iter().filter(|r| r.state == "scheduled" || r.state == "recording");
    active
        .map(|r| Planned {
            id: r.id,
            channel: r.channel_id,
            title: r.title,
            start: r.start,
            stop: r.stop,
            running: r.state == "recording",
        })
        .collect()
}

/// The recording of programme `p` on `channel`, which has the programmes
/// `guide`; as the app finds it. A programme on air is recorded from the
/// moment that was asked for, so only the end is the same. An entry of the
/// guide may begin earlier and end with the next one ("News; then Film"):
/// of those a recording fits it belongs to the ones with its title, and of
/// them to the last.
pub fn recording<'a>(all: &'a [Planned], channel: i64, p: &Programme, guide: &[Programme]) -> Option<&'a Planned> {
    let fits = |r: &Planned, p: &Programme| r.stop == p.stop && r.start >= p.start - 60 && r.start < p.stop;
    all.iter().filter(|r| r.channel == channel && fits(r, p)).find(|r| {
        let others = || guide.iter().filter(|o| fits(r, o) && o.start != p.start);
        let named = p.title == r.title;
        !others().any(|o| match (named, o.title == r.title) {
            (true, false) => false,
            (false, true) => true,
            _ => o.start > p.start,
        })
    })
}

/// What the record key does to programme `p`, whose recording is `rec`;
/// `None`: nothing, as it is over.
pub fn record_hint(p: &Programme, rec: Option<&Planned>, now: i64, lang: Lang) -> Option<&'static str> {
    let w = lang.words();
    let does = match rec {
        None => w.does_record,
        Some(r) if r.running => w.does_stop_record,
        Some(_) => w.does_not_record,
    };
    (p.stop > now).then_some(does)
}

/// A programme that ends this soon after the time shown gives way to the
/// one after it: at 20:15, the film that begins at 20:20.
pub const SOON: i64 = 600;

/// What is on air at `t` in the programmes `l` (sorted by start).
pub fn on_air(l: &[Programme], t: i64) -> Option<&Programme> {
    let n = l.partition_point(|p| p.start <= t);
    l[..n].iter().rev().take(3).find(|p| p.stop > t)
}

/// Whole minutes, rounded up.
pub fn minutes(s: i64) -> i64 {
    (s.max(0) + 59) / 60
}

/// Whether a subtitle is only the day of the programme ("Sendung vom
/// 24.12.2026", "2026-12-24").
fn only_a_date(s: &str) -> bool {
    let s = s.trim();
    let Some(at) = s.find(|c: char| c.is_ascii_digit()) else { return false };
    let (before, date) = s.split_at(at);
    let word = before.chars().count() <= 21
        && before.chars().all(|c| c.is_alphabetic() || c == ' ' || c == ':')
        && (before.is_empty() || before.ends_with([' ', ':']));
    let number = |t: &str, digits: &[usize]| digits.contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit());
    let german = date.split('.').map(str::trim).collect::<Vec<_>>();
    let iso = date.split('-').collect::<Vec<_>>();
    word && (matches!(german[..], [d, m, y] if number(d, &[1, 2]) && number(m, &[1, 2]) && number(y, &[2, 4]))
        || matches!(iso[..], [y, m, d] if number(y, &[4]) && number(m, &[2]) && number(d, &[2])))
}

/// What the guide says about a programme in words. ARD's texts begin with
/// "Spielfilm Deutschland 2022 +++": that is not part of the text, and a
/// subtitle that is only the programme's day says nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct About<'a> {
    pub subtitle: Option<&'a str>,
    pub intro: Option<&'a str>,
    /// With its own line breaks.
    pub text: Option<&'a str>,
}

impl<'a> About<'a> {
    pub fn of(p: &'a Programme) -> About<'a> {
        let filled = |s: &'a str| Some(s.trim()).filter(|s| !s.is_empty());
        let text = p.desc.as_deref().and_then(filled);
        let cut = text.and_then(|t| t.split_once("+++"));
        let (intro, text) = match cut.filter(|(i, _)| (1..=100).contains(&i.trim().chars().count())) {
            Some((intro, text)) => (filled(intro), filled(text)),
            None => (None, text),
        };
        About { subtitle: p.subtitle.as_deref().and_then(filled).filter(|s| !only_a_date(s)), intro, text }
    }

    /// The line above the text.
    pub fn heading(&self) -> Option<&'a str> {
        self.subtitle.or(self.intro)
    }

    /// The text's paragraphs, with an empty one where it has an empty line.
    pub fn paragraphs(&self) -> impl Iterator<Item = &'a str> {
        let intro = self.intro.filter(|_| self.subtitle.is_some());
        intro.into_iter().flat_map(|i| [i, ""]).chain(self.text.into_iter().flat_map(str::lines))
    }
}

/// An episode as shown: "S2 E5", or a bare number with the word for it.
pub fn episode(e: &str, lang: Lang) -> String {
    if !e.is_empty() && e.bytes().all(|b| b.is_ascii_digit()) {
        format!("{} {e}", if lang == Lang::De { "Folge" } else { "Episode" })
    } else {
        e.to_string()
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

/// What it is (the guide's own word is more exact) and its year.
pub fn facts(p: &Programme, lang: Lang) -> Vec<String> {
    let kind = p.category.clone().or_else(|| p.kind.map(|k| kind_name(k, lang).to_string()));
    [kind, p.year.map(|y| y.to_string())].into_iter().flatten().collect()
}

/// What comes with it.
pub fn extras(p: &Programme, now: i64, lang: Lang) -> Vec<&'static str> {
    let w = lang.words();
    let mediathek = p.mediathek.as_ref().is_some_and(|m| m.to.is_none_or(|t| t > now));
    let all = [(p.subtitles, w.with_subtitles), (p.audio_description, w.with_ad), (mediathek, w.in_mediathek)];
    all.into_iter().filter(|a| a.0).map(|a| a.1).collect()
}

/// The buttons under a programme's details.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// To the channel.
    Watch,
    /// Record it, or no longer.
    Record,
}

impl Button {
    pub fn label(self, p: &Programme, now: i64, rec: Option<&Planned>, lang: Lang) -> &'static str {
        let w = lang.words();
        let on = p.start <= now && p.stop > now;
        match (self, rec) {
            (Button::Watch, _) if on => w.watch,
            (Button::Watch, _) => w.to_channel,
            (Button::Record, None) if on && p.start < now - 60 => w.record_rest,
            (Button::Record, None) => w.record,
            (Button::Record, Some(r)) if r.running => w.record_stop,
            (Button::Record, Some(_)) => w.record_cancel,
        }
    }
}

/// The buttons for `p`; `can_record`: the player records at all.
pub fn buttons(p: &Programme, now: i64, can_record: bool) -> &'static [Button] {
    if can_record && p.stop > now { &[Button::Watch, Button::Record] } else { &[Button::Watch] }
}

/// The button to start with: what is on is watched, what comes recorded.
pub fn first_button(p: &Programme, now: i64, can_record: bool) -> usize {
    usize::from(p.start > now && buttons(p, now, can_record).len() > 1)
}

/// What left or right does at button `at` of `n`: another button, or
/// (`None`) on to the programme before or after.
pub fn beside(at: usize, n: usize, right: bool) -> Option<usize> {
    if right { (at + 1 < n).then_some(at + 1) } else { at.checked_sub(1) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(start: i64, stop: i64, title: &str) -> Programme {
        Programme { start, stop, title: title.into(), ..Default::default() }
    }

    fn r(channel: i64, start: i64, stop: i64, title: &str) -> Planned {
        Planned { id: 1, channel, title: title.into(), start, stop, running: false }
    }

    #[test]
    fn a_recording_belongs_to_one_programme() {
        let guide = [p(0, 1000, "News"), p(1000, 5000, "Film"), p(5000, 6000, "Talk")];
        let of = |all: &[Planned], i: usize| recording(all, 7, &guide[i], &guide).is_some();
        // As planned, and begun while it was on.
        for start in [1000, 940, 2500] {
            let all = [r(7, start, 5000, "Film")];
            assert_eq!([of(&all, 0), of(&all, 1), of(&all, 2)], [false, true, false], "{start}");
        }
        assert!(!of(&[r(8, 1000, 5000, "Film")], 1), "another channel");
        assert!(!of(&[r(7, 5000, 5900, "Talk")], 2), "another end: the guide changed");
        // An entry that takes in the next one.
        let guide = [p(0, 5000, "News; then Film"), p(1000, 5000, "Film")];
        let of = |t: &str, i: usize| recording(&[r(7, 1000, 5000, t)], 7, &guide[i], &guide).is_some();
        assert_eq!([of("Film", 0), of("Film", 1)], [false, true]);
        assert_eq!([of("News; then Film", 0), of("News; then Film", 1)], [true, false]);
        assert_eq!([of("Renamed", 0), of("Renamed", 1)], [false, true]);
    }

    #[test]
    fn what_the_guide_says_in_words() {
        let q = |subtitle: Option<&str>, desc: &str| Programme {
            subtitle: subtitle.map(String::from),
            desc: Some(desc.into()),
            ..p(0, 100, "a")
        };
        let words = |p: &Programme| {
            let a = About::of(p);
            (a.heading().unwrap_or("-").to_string(), a.paragraphs().collect::<Vec<_>>().join("|"))
        };
        let of = |s: Option<&str>, d: &str| words(&q(s, d));
        assert_eq!(of(None, "Spielfilm 2022 +++ Text.\nRegie: X"), ("Spielfilm 2022".into(), "Text.|Regie: X".into()));
        assert_eq!(of(Some("Teil 2"), "Doku 2022 +++ Text."), ("Teil 2".into(), "Doku 2022||Text.".into()));
        assert_eq!(of(Some("Sendung vom 24.12.2026"), "Text."), ("-".into(), "Text.".into()));
        assert_eq!(of(Some(" "), " "), ("-".into(), String::new()));
    }

    #[test]
    fn what_the_record_key_does() {
        let (on, over) = (p(0, 100, "a"), p(-100, 10, "c"));
        let planned = r(1, 0, 100, "a");
        let hint = |p: &Programme, r: Option<&Planned>| record_hint(p, r, 50, Lang::En);
        assert_eq!([hint(&on, None), hint(&over, None)], [Some("record"), None]);
        assert_eq!(hint(&on, Some(&planned)), Some("do not record"));
        assert_eq!(hint(&on, Some(&Planned { running: true, ..planned })), Some("stop recording"));
        assert_eq!([minutes(260), minutes(0), minutes(-5)], [5, 0, 0]);
    }

    #[test]
    fn the_buttons_fit_the_programme() {
        let (on, later, over) = (p(0, 100, "a"), p(100, 200, "b"), p(-100, 10, "c"));
        let labels = |p: &Programme, rec: Option<&Planned>| -> Vec<&str> {
            buttons(p, 50, true).iter().map(|b| b.label(p, 50, rec, Lang::De)).collect()
        };
        assert_eq!(labels(&on, None), ["Ansehen", "Aufnehmen"]);
        assert_eq!(labels(&p(-100, 100, "a"), None), ["Ansehen", "Den Rest aufnehmen"]);
        assert_eq!(labels(&later, None), ["Zum Sender", "Aufnehmen"]);
        assert_eq!(labels(&later, Some(&r(1, 100, 200, "b"))), ["Zum Sender", "Aufnahme absagen"]);
        assert_eq!(labels(&on, Some(&Planned { running: true, ..r(1, 0, 100, "a") })), ["Ansehen", "Aufnahme beenden"]);
        assert_eq!(labels(&over, None), ["Zum Sender"]);
        assert_eq!(buttons(&later, 50, false), [Button::Watch]);
        assert_eq!(
            [first_button(&on, 50, true), first_button(&later, 50, true), first_button(&later, 50, false)],
            [0, 1, 0]
        );
        // Through the buttons, then on to the next programme.
        assert_eq!([beside(0, 2, true), beside(1, 2, true)], [Some(1), None]);
        assert_eq!([beside(1, 2, false), beside(0, 2, false), beside(0, 1, true)], [Some(0), None, None]);
    }
}
