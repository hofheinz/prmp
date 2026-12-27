//! What the two TV guides on the TV share (0.8.53), the list
//! ([`crate::screen_guide`]) and the illustrated one
//! ([`crate::guide_page`]): which programmes are to be recorded, and the
//! buttons under a programme's details.

use crate::recordings::Recording;
use crate::screen_guide::Lang;
use crate::tv_guide::Programme;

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
