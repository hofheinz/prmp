//! The football views.

use super::{Drawing, age, missing, nothing, on_card, title};
use crate::Lang;
use crate::canvas::{Canvas, Rect};
use crate::football::{Decided, Favourites, League, Match, State, Team, colors};
use crate::icons::Mark;
use crate::page::{Fetched, LeagueRef};
use crate::theme::{self, ACCENT, BAD, FAINT, INK, LINE, RAISED, SOFT};
use tiny_skia::PathBuilder;

/// A team's badge: its two colours.
fn badge(c: &mut Canvas, x: f32, y: f32, r: f32, t: &Team) {
    let (a, b) = colors(&t.name);
    let (a, b) = (on_card(a), on_card(b));
    c.circle(x, y, r, a);
    // The second colour as a band from the lower left to the upper right.
    let mut p = PathBuilder::new();
    let k = r * 0.985;
    let point = |deg: f32| (x + k * deg.to_radians().cos(), y + k * deg.to_radians().sin());
    let (s, e) = (point(-24.0), point(-66.0));
    p.move_to(s.0, s.1);
    p.line_to(point(114.0).0, point(114.0).1);
    // Round along the edge.
    for d in [124.0, 135.0, 146.0, 156.0] {
        p.line_to(point(d).0, point(d).1);
    }
    p.line_to(e.0, e.1);
    for d in [-56.0, -45.0, -34.0] {
        p.line_to(point(d).0, point(d).1);
    }
    p.close();
    if let Some(p) = p.finish() {
        c.fill(&p, b);
    }
    c.ring(x, y, r, 1.6, INK.alpha(0.35));
}

fn score(m: &Match, d: &Drawing) -> (String, State) {
    let s = m.state(d.look.now);
    let t = match (s, m.score) {
        (State::Ahead, _) => String::new(),
        (_, Some((a, b))) => format!("{a} : {b}"),
        (State::Live, None) if !m.unsaid => "0 : 0".to_owned(),
        // Over, but nobody has entered a result.
        (_, None) => "– : –".to_owned(),
    };
    (t, s)
}

/// The goals of a match in one line: "12. Name, 60. Name (P)".
fn scorers(m: &Match, lang: Lang) -> String {
    // Minutes alone, without any name, say little.
    if m.goals.iter().all(|g| g.by.trim().is_empty()) {
        return String::new();
    }
    let mut before = (0, 0);
    let (mut home, mut away): (Vec<String>, Vec<String>) = (vec![], vec![]);
    for g in &m.goals {
        let by = g.by.split_whitespace().last().unwrap_or("").trim_end_matches(',');
        let minute =
            g.minute.map(|m| if lang == Lang::De { format!("{m}.") } else { format!("{m}’") }).unwrap_or_default();
        let note = if g.own {
            lang.pick(" (o.g.)", " (ET)")
        } else if g.penalty {
            lang.pick(" (pen.)", " (FE)")
        } else {
            ""
        };
        let t = format!("{minute} {by}{note}");
        if g.score.0 > before.0 {
            home.push(t)
        } else {
            away.push(t)
        }
        before = g.score;
    }
    let join = |v: Vec<String>| v.iter().map(|t| t.trim()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", ");
    match (join(home), join(away)) {
        (a, b) if a.is_empty() => b,
        (a, b) if b.is_empty() => a,
        (a, b) => format!("{a}  –  {b}"),
    }
}

/// The mark of a favourite team behind its match or its line in the table.
fn favourite(c: &mut Canvas, r: Rect) {
    c.rrect(r, 8.0, ACCENT.alpha(0.17));
    c.rrect(Rect::new(r.x, r.y + 3.0, 5.0, r.h - 6.0), 2.5, ACCENT);
}

/// One match in a row: teams left and right of the score.
fn row(d: &mut Drawing, r: Rect, m: &Match, size: f32, details: bool, date: bool) {
    let lang = d.look.lang;
    let (t, state) = score(m, d);
    let boxed = size * if date { 4.6 } else { 3.7 };
    let (note, y) = match details.then(|| notes(m, state, lang)).filter(|t| !t.is_empty()) {
        Some(t) => (t, r.y + r.h * 0.36),
        None => (String::new(), r.cy()),
    };
    let ink = if state == State::Over { SOFT } else { INK };
    let names = theme::semi(size).color(if state == State::Ahead { INK } else { ink });
    let br = size * 0.52;
    let b = Rect::new(r.cx() - boxed / 2.0, y - size * 0.78, boxed, size * 1.56);
    let room = r.w / 2.0 - boxed / 2.0 - br * 2.0 - 34.0;
    let name = |t: &Team| if names.width(&t.name) <= room { t.name.clone() } else { names.fit(&t.short, room) };
    d.c.text_mid(b.x - br * 2.0 - 26.0, y, &name(&m.home), &names.right());
    badge(d.c, b.x - br - 14.0, y, br, &m.home);
    d.c.text_mid(b.right() + br * 2.0 + 26.0, y, &name(&m.away), &names);
    badge(d.c, b.right() + br + 14.0, y, br, &m.away);
    match state {
        State::Ahead => {
            let s = d.look.local(m.kickoff);
            let ahead = s.date - d.look.local(d.look.now).date;
            let t = match (date && ahead > 0, m.untimed) {
                // A weekday alone would mean this week's.
                (true, _) if ahead > 6 => lang.date_short(&s),
                (true, true) => lang.weekday_short(&s).to_owned(),
                (true, false) => format!("{} {}", lang.weekday_short(&s), lang.time(&s)),
                (false, true) => "– : –".to_owned(),
                (false, false) => lang.time(&s),
            };
            d.c.text_mid(b.cx(), y, &t, &theme::medium(size * 0.86).color(SOFT).center().tabular());
        }
        State::Live => {
            d.c.rrect(b, 9.0, BAD);
            d.c.text_mid(b.cx(), y, &t, &theme::bold(size * 1.05).center().tabular());
        }
        State::Over => {
            d.c.rrect(b, 9.0, RAISED);
            d.c.text_mid(b.cx(), y, &t, &theme::bold(size * 1.05).center().tabular());
        }
    }
    if !note.is_empty() {
        let s = theme::regular((size * 0.74).max(16.0)).color(FAINT).center();
        d.c.text_mid(r.cx(), r.y + r.h * 0.79, &s.fit(&note, r.w - 60.0), &s);
    }
}

/// The line below a match: its goals, or the score at half-time.
fn notes(m: &Match, state: State, lang: Lang) -> String {
    if state == State::Ahead {
        return String::new();
    }
    let goals = scorers(m, lang);
    let how = match m.decided {
        Decided::Normal => "",
        Decided::ExtraTime => lang.pick("after extra time", "nach Verlängerung"),
        Decided::Penalties => lang.pick("after penalties", "nach Elfmeterschießen"),
    };
    match (how.is_empty(), goals.is_empty()) {
        (false, true) => how.to_owned(),
        (false, false) => format!("{how} · {goals}"),
        (true, false) => goals,
        (true, true) => match m.half.filter(|h| state == State::Over && *h != (0, 0)) {
            Some(h) => format!("{} {}:{}", lang.pick("half-time", "Halbzeit"), h.0, h.1),
            None => String::new(),
        },
    }
}

/// Matches one below the other that begin at the same time.
struct Group<'a> {
    kickoff: i64,
    /// Not only the day is known.
    timed: bool,
    /// Matches of favourite teams.
    favourite: bool,
    matches: Vec<&'a Match>,
}

fn by_time<'a>(l: &[&'a Match], teams: Favourites) -> Vec<Group<'a>> {
    let mut out: Vec<Group> = Vec::new();
    for m in l {
        let favourite = teams.play(m);
        match out.last_mut() {
            Some(g) if (g.kickoff, g.timed, g.favourite) == (m.kickoff, !m.untimed, favourite) => g.matches.push(m),
            _ => out.push(Group { kickoff: m.kickoff, timed: !m.untimed, favourite, matches: vec![m] }),
        }
    }
    out
}

/// What a league in full shows.
pub(crate) struct Show<'a> {
    pub table: bool,
    pub teams: Favourites<'a>,
    /// The favourite teams stand out in the table.
    pub highlight: bool,
}

/// A league filling the screen: matches and table.
pub(crate) fn full(d: &mut Drawing, r: Rect, leagues: &[LeagueRef], all: &[Fetched<League>], show: &Show, view: usize) {
    let (Some(at), Some(f)) = (leagues.get(view), all.get(view)) else { return };
    let lang = d.look.lang;
    let Some(l) = f.value.as_deref() else {
        theme::card(d.c, r, false);
        nothing(d.c, r, &missing(f, lang));
        return;
    };
    let with_table = show.table && !l.table.is_empty();
    let (a, b) = if with_table { r.split_left(r.w - 760.0 - 24.0, 24.0) } else { (r, r) };
    theme::card(d.c, a, false);
    let name = if l.round.is_empty() { at.name.clone() } else { format!("{} · {}", at.name, l.round) };
    let y = title(d.c, a, Mark::Ball, &name, &age(f, d.look, 3 * 3600));
    let body = Rect::new(a.x + 24.0, y, a.w - 48.0, a.bottom() - y - 14.0);
    if l.matches.is_empty() {
        nothing(d.c, body, lang.pick("No matches are listed.", "Es sind keine Spiele eingetragen."));
    }
    let mut list: Vec<&Match> = l.matches.iter().collect();
    list.sort_by_key(|m| !show.teams.play(m));
    // A cup's round may have more matches than fit below each other.
    let columns = if list.len() > 12 { 2 } else { 1 };
    let per = list.len().div_ceil(columns);
    for (part, c) in list.chunks(per.max(1)).zip(body.columns(columns, 30.0)) {
        let groups = by_time(part, show.teams);
        // The times stand on lines of their own, or, with several of them,
        // beside the matches: these get larger then.
        let beside = columns == 1 && groups.len() > 1;
        let (head, left) = if beside { (0.0, 148.0) } else { (42.0, 0.0) };
        // Matches with a line below them take half as much more.
        let noted = |m: &Match| !notes(m, m.state(d.look.now), lang).is_empty();
        let with = part.iter().filter(|m| noted(m)).count() as f32;
        let free = c.h - head * groups.len() as f32;
        let one = (free / (part.len() as f32 + 0.55 * with)).min(62.0);
        let details = one >= 40.0;
        let one = if details { one } else { (free / part.len() as f32).min(62.0) };
        let size = (one * 0.47).clamp(17.0, 27.0);
        let mut y = c.y;
        for (i, g) in groups.into_iter().enumerate() {
            let Group { kickoff: t, timed, matches: ms, .. } = g;
            let tall = |m: &Match| if details && noted(m) { one * 1.55 } else { one };
            if g.favourite {
                let h = ms.iter().map(|m| tall(m)).sum::<f32>();
                favourite(d.c, Rect::new(c.x - 10.0, y + head + 1.0, c.w + 20.0, h - 2.0));
            }
            let s = d.look.local(t);
            let today = d.look.local(d.look.now).date;
            let live = ms.iter().any(|m| m.state(d.look.now) == State::Live);
            let near = (s.date - today).abs() < 2;
            if beside {
                if i > 0 {
                    d.c.line((c.x, y), (c.right(), y), 1.2, LINE);
                }
                let when = theme::semi(21.0).color(if live { INK } else { FAINT });
                let day = match (near, s.date == today) {
                    (_, true) => lang.pick("Today", "Heute").to_owned(),
                    (true, _) => lang.day(&s, today).to_owned(),
                    _ => format!("{} {}", lang.weekday_short(&s), lang.date_short(&s)),
                };
                // Matches ahead have the time between the teams. In a row
                // without a second line both share its middle.
                let time = timed && ms.iter().any(|m| m.state(d.look.now) != State::Ahead);
                let up = if time && !(details && ms.first().is_some_and(|m| noted(m))) { 13.5 } else { 0.0 };
                let mid = y + one * 0.5 - up;
                d.c.text_mid(c.x + 6.0, mid, &when.fit(&day, left - 12.0), &when);
                if time {
                    d.c.text_mid(c.x + 6.0, mid + 27.0, &lang.time(&s), &when.tabular());
                }
            } else {
                let day = if near { lang.day(&s, today) } else { lang.weekday(&s) };
                let time = if timed { format!(" · {}", lang.time(&s)) } else { String::new() };
                let text = format!("{day}, {}{time}", lang.date_short(&s));
                let w = d.c.text_mid(
                    c.x + 6.0,
                    y + head / 2.0 + 3.0,
                    &text,
                    &theme::semi(21.0).color(if live { INK } else { FAINT }),
                );
                if live {
                    theme::chip(
                        d.c,
                        c.x + 6.0 + w + 16.0,
                        y + head / 2.0 + 3.0,
                        lang.pick("live", "live"),
                        17.0,
                        BAD,
                        INK,
                    );
                }
                d.c.line((c.x, y + head - 1.0), (c.right(), y + head - 1.0), 1.2, LINE);
            }
            y += head;
            for m in ms {
                let h = tall(m);
                row(d, Rect::new(c.x + left, y, c.w - left, h), m, size, details, false);
                y += h;
            }
        }
    }
    if with_table {
        theme::card(d.c, b, false);
        standings(d, b, l, if show.highlight { show.teams } else { Favourites::default() });
    }
}

fn standings(d: &mut Drawing, r: Rect, l: &League, teams: Favourites) {
    let lang = d.look.lang;
    let right = r.right() - 30.0;
    // Points, difference, goals, matches played: from the right.
    let (pts, diff, goals, played) = (right, right - 86.0, right - 160.0, right - 268.0);
    let y = r.y + 34.0;
    let s = theme::medium(20.0).color(FAINT).right();
    d.c.text_mid(r.x + 30.0, y, lang.pick("Table", "Tabelle"), &theme::semi(26.0));
    for (x, t) in [
        (pts, lang.pick("Pts", "Pkt")),
        (diff, lang.pick("GD", "Diff")),
        (goals, lang.pick("Goals", "Tore")),
        (played, lang.pick("P", "Sp")),
    ] {
        d.c.text_mid(x, y, t, &s);
    }
    let top = r.y + 60.0;
    let n = l.table.len().max(16) as f32;
    let h = ((r.bottom() - 12.0 - top) / n).min(52.0);
    let size = (h * 0.56).clamp(15.0, 25.0);
    for (i, t) in l.table.iter().enumerate() {
        let y = top + (i as f32 + 0.5) * h;
        if y + h / 2.0 > r.bottom() {
            break;
        }
        let line = Rect::new(r.x + 14.0, y - h / 2.0, r.w - 28.0, h);
        if teams.has(&t.team) {
            favourite(d.c, line);
        } else if i % 2 == 0 {
            d.c.rrect(line, 8.0, RAISED.alpha(0.35));
        }
        let num = theme::medium(size).color(SOFT).right().tabular();
        d.c.text_mid(r.x + 58.0, y, &format!("{}", i + 1), &num);
        badge(d.c, r.x + 86.0, y, size * 0.5, &t.team);
        let ns = theme::semi(size);
        let room = played - 44.0 - (r.x + 112.0);
        let name = if ns.width(&t.team.name) <= room { t.team.name.clone() } else { ns.fit(&t.team.short, room) };
        d.c.text_mid(r.x + 112.0, y, &name, &ns);
        let gd = t.goals.0 - t.goals.1;
        d.c.text_mid(played, y, &t.played.to_string(), &num);
        d.c.text_mid(goals, y, &format!("{}:{}", t.goals.0, t.goals.1), &num);
        let sign = if gd > 0 { "+" } else { "" };
        d.c.text_mid(diff, y, &format!("{sign}{}", lang.number(gd as f32, 0)), &num);
        d.c.text_mid(pts, y, &t.points.to_string(), &theme::bold(size * 1.04).right().tabular());
    }
}

/// The matches that matter most now, `n` of them: those of favourite teams,
/// live ones, then those nearest in time; favourites first, then in the
/// order of kick-off.
fn matter<'a>(l: &'a League, now: i64, n: usize, teams: Favourites) -> Vec<&'a Match> {
    let mut v: Vec<&Match> = l.matches.iter().collect();
    v.sort_by_key(|m| (!teams.play(m), m.state(now) != State::Live, (m.kickoff - now).abs()));
    v.truncate(n);
    v.sort_by(|a, b| (!teams.play(a), a.kickoff, &a.home.name).cmp(&(!teams.play(b), b.kickoff, &b.home.name)));
    v
}

/// How many leagues a tile of this height shows at once: with fewer than
/// three matches each they would say little.
fn at_once(h: f32) -> usize {
    ((h / 170.0) as usize).max(1)
}

/// How long a tile shows the same leagues, in seconds, if it cannot show
/// all of them.
pub const TURN: i64 = 12;

/// Whether a tile of this height takes turns with its leagues.
pub(crate) fn turns(r: Rect, leagues: usize) -> bool {
    leagues > at_once(r.h - 86.0)
}

/// Football as one of several items: matches of the leagues chosen, in
/// turns if there are many.
pub(crate) fn tile(d: &mut Drawing, r: Rect, leagues: &[LeagueRef], all: &[Fetched<League>], teams: Favourites) {
    let lang = d.look.lang;
    let mut have: Vec<(&LeagueRef, &League)> =
        leagues.iter().zip(all).filter_map(|(a, f)| Some((a, f.value.as_deref()?))).collect();
    let old = all.iter().map(|f| age(f, d.look, 3 * 3600)).find(|a| !a.is_empty()).unwrap_or_default();
    let n = at_once(r.h - 86.0);
    // Leagues being played come first; if there are enough, only they
    // take turns.
    let plays = |l: &League| l.matches.iter().any(|m| m.state(d.look.now) == State::Live && teams.play(m));
    have.sort_by_key(|(_, l)| (!plays(l), !l.live(d.look.now, 0)));
    let live = have.iter().filter(|(_, l)| l.live(d.look.now, 0)).count();
    if live >= n {
        have.truncate(live);
    }
    let groups = have.len().div_ceil(n);
    let turn = if groups > 1 { (d.look.now / TURN) as usize % groups } else { 0 };
    let have: Vec<_> = have.into_iter().skip(turn * n).take(n).collect();
    let name = match &have[..] {
        [(a, l)] if !l.round.is_empty() => format!("{} · {}", a.name, l.round),
        [(a, _)] => a.name.clone(),
        _ => lang.pick("Football", "Fußball").to_owned(),
    };
    let y = title(d.c, r, Mark::Ball, &name, &old);
    for i in 0..if old.is_empty() && groups > 1 { groups } else { 0 } {
        let x = r.right() - 34.0 - (groups - 1 - i) as f32 * 18.0;
        d.c.circle(x, r.y + 40.0, 4.5, if i == turn { INK } else { RAISED });
    }
    let b = Rect::new(r.x + 24.0, y, r.w - 48.0, r.bottom() - y - 14.0);
    if have.is_empty() {
        let t = all.first().map(|f| missing(f, lang)).unwrap_or_default();
        nothing(d.c, b, &t);
        return;
    }
    let several = have.len() > 1;
    let head = if several { 38.0 } else { 0.0 };
    let mut rows = ((b.h - head * have.len() as f32) / 38.0) as usize;
    // Room is shared: what one league does not need the others get.
    let mut give = vec![0usize; have.len()];
    loop {
        let before = rows;
        for (g, (_, l)) in give.iter_mut().zip(&have) {
            if rows > 0 && *g < l.matches.len() {
                *g += 1;
                rows -= 1;
            }
        }
        if rows == before {
            break;
        }
    }
    let total: usize = give.iter().sum();
    if total == 0 {
        nothing(d.c, b, lang.pick("No matches are listed.", "Es sind keine Spiele eingetragen."));
        return;
    }
    let h = ((b.h - head * have.len() as f32) / total as f32).min(62.0);
    let size = (h * 0.52).clamp(18.0, 27.0);
    let mut y = b.y;
    for ((at, l), n) in have.iter().zip(give) {
        if several {
            let t = if l.round.is_empty() { at.name.clone() } else { format!("{} · {}", at.name, l.round) };
            let s = theme::semi(20.0).color(FAINT);
            d.c.text_mid(b.x + 6.0, y + head / 2.0 + 3.0, &s.fit(&t, b.w - 12.0), &s);
            d.c.line((b.x, y + head - 1.0), (b.right(), y + head - 1.0), 1.2, LINE);
            y += head;
        }
        for m in matter(l, d.look.now, n, teams) {
            if teams.play(m) {
                favourite(d.c, Rect::new(b.x - 10.0, y + 1.0, b.w + 20.0, h - 2.0));
            }
            row(d, Rect::new(b.x, y, b.w, h), m, size, false, true);
            y += h;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::football::Goal;

    #[test]
    fn live_matches_come_first_and_goals_stand_with_their_side() {
        let m = |k: i64, name: &str| Match {
            kickoff: k,
            home: Team { name: name.into(), ..Team::default() },
            ..Match::default()
        };
        let l =
            League { matches: vec![m(0, "A"), m(90_000, "B"), m(100_000, "C"), m(200_000, "D")], ..League::default() };
        let names = |now: i64, n: usize| {
            matter(&l, now, n, Favourites::default()).iter().map(|m| m.home.name.clone()).collect::<String>()
        };
        assert_eq!(names(100_100, 2), "BC");
        assert_eq!(names(100_100, 1), "C");
        assert_eq!(names(195_000, 2), "CD");
        // A favourite's match first, however far away it is.
        let teams = ["b".to_owned()];
        let names =
            |n| matter(&l, 195_000, n, Favourites(&teams)).iter().map(|m| m.home.name.clone()).collect::<String>();
        assert_eq!((names(1), names(2), names(4)), ("B".into(), "BD".into(), "BACD".into()));
        let g = |minute: u32, by: &str, score: (u32, u32), own: bool| Goal {
            minute: Some(minute),
            by: by.into(),
            score,
            own,
            penalty: false,
        };
        let one = Match {
            goals: vec![g(3, "Max Muster", (1, 0), false), g(40, "Beispiel", (1, 1), true), g(80, "", (2, 1), false)],
            ..Match::default()
        };
        assert_eq!(scorers(&one, Lang::De), "3. Muster, 80.  –  40. Beispiel (ET)");
        assert_eq!(scorers(&Match::default(), Lang::En), "");
    }
}
