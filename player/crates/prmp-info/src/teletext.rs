//! Football leagues from a broadcaster's teletext, for those OpenLigaDB
//! does not have: a page with the matches, one with the table, and maybe
//! one with the kick-off times and goals.
//!
//! The pages are made for people, 39 characters wide: names are
//! abbreviated, a date holds for the matches below it, and the result takes
//! the place of the time. What cannot be read is left out.

use crate::football::{Goal, Known, League, Match, Row, Team, shorter};
use crate::text::{days, german, stamp};

/// Where a league is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Source {
    /// Its key among the leagues.
    pub key: &'static str,
    /// Its name.
    pub name: &'static str,
    /// The channel with the teletext.
    pub channel: &'static str,
    /// The teletext's name.
    pub service: &'static str,
    /// The page with the matches.
    pub matches: u16,
    /// The page with the table.
    pub table: u16,
    /// The page with the goals, in subpages.
    pub details: Option<u16>,
}

/// The leagues read from teletext.
pub const SOURCES: [Source; 2] = [
    Source {
        key: "text-rl-suedwest",
        name: "Regionalliga Südwest",
        channel: "SWR",
        service: "SWR Text",
        matches: 231,
        table: 232,
        details: Some(262),
    },
    Source {
        key: "text-rl-west",
        name: "Regionalliga West",
        channel: "WDR",
        service: "WDR Text",
        matches: 289,
        table: 290,
        details: None,
    },
];

/// The source of a league, if it comes from teletext.
pub fn source(key: &str) -> Option<&'static Source> {
    SOURCES.iter().find(|s| s.key == key)
}

/// The leagues for the list to choose from.
pub fn leagues(now: i64) -> impl Iterator<Item = Known> {
    let season = season(now);
    SOURCES.iter().map(move |s| Known { key: s.key.to_owned(), name: s.name.to_owned(), season })
}

/// The first year of the season at `now`: they begin in July or August.
fn season(now: i64) -> u32 {
    let s = stamp(now, german(now));
    (s.year - i64::from(s.month < 7)) as u32
}

/// A match with a score is over this long after kick-off: two halves, the
/// break and some time added.
const LENGTH: i64 = 115 * 60;
/// The usual kick-off, for matches of which only the day is known.
const USUAL: i64 = 14 * 3600;

const MONTHS: [&str; 12] = [
    "januar",
    "februar",
    "märz",
    "april",
    "mai",
    "juni",
    "juli",
    "august",
    "september",
    "oktober",
    "november",
    "dezember",
];

/// "20.30 Uhr", "14:00": seconds since midnight.
fn time(t: &str) -> Option<i64> {
    let t = t.trim().trim_end_matches("Uhr").trim_end();
    let (h, m) = t.split_once([':', '.'])?;
    let two = |s: &str| (s.len() == 2).then(|| s.parse::<i64>().ok()).flatten();
    let (h, m) = (two(h)?, two(m)?);
    (h < 24 && m < 60).then_some(h * 3600 + m * 60)
}

/// "Samstag, 20. Februar", "Freitag, 18.Dezember   20.30 Uhr" or
/// "20.02.2027": the day since 1970, and the time if there is one. Of the
/// years that are not written the nearest is meant.
fn date(line: &str, now: i64) -> Option<(i64, Option<i64>)> {
    let line = match line.split_once(',') {
        Some((day, rest)) if day.trim().chars().all(char::is_alphabetic) => rest,
        _ => line,
    }
    .trim();
    let (day, rest) = line.split_once('.')?;
    let day = day.parse::<i64>().ok().filter(|d| (1..=31).contains(d))?;
    let rest = rest.trim_start();
    let word = rest.split(|c: char| !c.is_alphanumeric()).next()?;
    let after = &rest[word.len()..];
    if let Some(m) = MONTHS.iter().position(|m| *m == word.to_lowercase()) {
        let today = now.div_euclid(86_400);
        let year = stamp(now, 0).year;
        let d = (year - 1..=year + 1).map(|y| days(y, m as i64 + 1, day)).min_by_key(|d| (d - today).abs())?;
        return Some((d, time(after)));
    }
    let month = word.parse::<i64>().ok().filter(|m| word.len() == 2 && (1..=12).contains(m))?;
    let after = after.strip_prefix('.')?;
    let year = after.get(..4)?.parse::<i64>().ok().filter(|y| (2000..2200).contains(y))?;
    Some((days(year, month, day), time(&after[4..])))
}

/// "2:1".
fn result(t: &str) -> Option<(u32, u32)> {
    let (a, b) = t.split_once(':')?;
    let n = |s: &str| (s.len() <= 2).then(|| s.parse::<u32>().ok()).flatten();
    Some((n(a)?, n(b)?))
}

/// A team's name with the abbreviations that are no help written out and a
/// space after each full stop.
fn name(t: &str) -> String {
    let mut out = String::new();
    for w in t.split_whitespace() {
        let w = w
            .replace("M'gladbach", "Mönchengladbach")
            .replace("K'lautern", "Kaiserslautern")
            .replace("K'lt.", "Kaiserslautern ")
            .replace("Ffm.", "Frankfurt ");
        if !out.is_empty() {
            out.push(' ');
        }
        let mut rest = w.trim().chars().peekable();
        while let Some(c) = rest.next() {
            out.push(c);
            if c == '.' && rest.peek().is_some_and(|n| n.is_alphanumeric()) {
                out.push(' ');
            }
        }
    }
    out
}

fn team(t: &str) -> Team {
    let name = name(t);
    Team { id: 0, short: shorter(&name), name }
}

/// A line with a match: its teams, the time if it says one, the score and
/// that at half-time.
fn pairing(line: &str) -> Option<(Team, Team, Option<i64>, Match)> {
    let line = line.trim();
    let (home, rest) = line.split_once(" - ").or_else(|| line.split_once(" -")).or_else(|| line.split_once("- "))?;
    let mut rest = rest.trim();
    let mut m = Match::default();
    if let Some((before, half)) = rest.strip_suffix(')').and_then(|r| r.rsplit_once('(')) {
        m.half = result(half.split(',').next().unwrap_or(""));
        rest = before.trim_end();
    }
    let mut at = None;
    if let Some((before, last)) = rest.rsplit_once(' ') {
        let known = match (time(last).filter(|_| last.contains(':')), result(last)) {
            // "14:00" is a time: no one scores that much.
            (Some(t), _) => {
                at = Some(t);
                true
            }
            (_, Some(s)) => {
                m.score = Some(s);
                true
            }
            // "-:-", or a word: "abges.", "verl.".
            _ => last == "-:-" || ["abg", "ausg", "verl", "annu"].iter().any(|w| last.to_lowercase().starts_with(w)),
        };
        if known {
            rest = before.trim_end();
        }
    }
    // Dots fill the space up to the result: "Bremen ... 2:0", "Leipzig.... ".
    let bare = rest.trim_end_matches('.');
    if rest.len() > bare.len() + 1 || bare.ends_with(' ') {
        rest = bare.trim_end();
    }
    let (home, away) = (team(home), team(rest));
    let named = |t: &Team| t.name.chars().filter(|c| c.is_alphabetic()).count() > 1;
    (named(&home) && named(&away)).then_some((home, away, at, m))
}

/// The goals of a line "1:0 Muster (13.), 1:1 Beispiel (FE, 66.)".
fn goals(t: &str) -> Vec<Goal> {
    let mut out: Vec<Goal> = Vec::new();
    let mut text = String::new();
    let close = |g: Option<&mut Goal>, text: &mut String| {
        if let Some(g) = g {
            let (by, note) = text.split_once('(').unwrap_or((text.as_str(), ""));
            g.by = by.trim().trim_end_matches(',').trim_end().to_owned();
            let digits: String =
                note.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
            g.minute = digits.parse().ok().filter(|m| (1..=130).contains(m));
            let has = |w: &[&str]| note.split(|c: char| !c.is_alphabetic()).any(|n| w.contains(&n));
            g.penalty = has(&["FE", "HE", "Foulelfmeter", "Handelfmeter", "Elfmeter"]);
            g.own = has(&["ET", "Eigentor"]);
        }
        text.clear();
    };
    for w in t.split_whitespace() {
        match result(w) {
            Some(score) => {
                close(out.last_mut(), &mut text);
                out.push(Goal { score, ..Default::default() });
            }
            None => {
                text.push_str(w);
                text.push(' ');
            }
        }
    }
    close(out.last_mut(), &mut text);
    out
}

/// The matches on a page, by kick-off, and the matchday's name if it says
/// so.
pub fn parse_matches(lines: &[String], now: i64) -> (Vec<Match>, String) {
    let mut all: Vec<Match> = Vec::new();
    let mut round = String::new();
    let mut day = None;
    let mut hour = None;
    // The text after "Tore:", which may go on in the next lines.
    let mut scored: Option<String> = None;
    for line in lines {
        let l = line.trim();
        if let Some(t) = &mut scored {
            let more = !l.is_empty() && !l.starts_with("Zuschauer") && !l.starts_with("---");
            if more {
                t.push(' ');
                t.push_str(l);
                continue;
            }
            if let Some(m) = all.last_mut() {
                m.goals = goals(t);
            }
            scored = None;
        }
        if let Some(t) = l.strip_prefix("Tore:") {
            scored = Some(t.to_owned());
        } else if let Some((d, t)) = date(l, now) {
            (day, hour) = (Some(d), t);
        } else if let Some(t) = time(l).filter(|_| l.ends_with("Uhr")) {
            hour = Some(t);
        } else if let Some(n) = l.strip_suffix("Spieltag").map(|n| n.trim_end().trim_end_matches('.')) {
            if n.parse::<u32>().is_ok() {
                round = format!("{n}. Spieltag");
            }
        } else if let Some(day) = day
            && let Some((home, away, at, m)) = pairing(l)
        {
            let at = at.or(hour);
            let local = day * 86_400 + at.unwrap_or(USUAL);
            let kickoff = local - i64::from(german(local - 3600));
            all.push(Match { kickoff, home, away, untimed: at.is_none(), unsaid: m.score.is_none(), ..m });
        }
    }
    if let (Some(t), Some(m)) = (scored, all.last_mut()) {
        m.goals = goals(&t);
    }
    // Only a time that was read says how long a match has been going on.
    for m in &mut all {
        m.finished = m.score.is_some() && (m.untimed || now >= m.kickoff + LENGTH);
    }
    all.sort_by_key(|m| m.kickoff);
    (all, round)
}

/// The table on a page: " 1. Muster 05   18 29:14  38", maybe with the
/// matches won, drawn and lost before the goals.
pub fn parse_table(lines: &[String]) -> Vec<Row> {
    lines.iter().filter_map(|l| table_line(l)).collect()
}

fn table_line(l: &str) -> Option<Row> {
    let (rank, rest) = l.trim_start().split_once('.')?;
    if !rank.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut words: Vec<&str> = rest.split_whitespace().collect();
    let points = words.pop()?.parse().ok()?;
    let (a, b) = words.pop()?.split_once(':')?;
    let goals = (a.parse().ok()?, b.parse().ok()?);
    let n = |i: usize| words.len().checked_sub(i).and_then(|i| words.get(i)?.parse::<u32>().ok());
    let (played, results) = match (n(4), n(3), n(2), n(1)) {
        // A number before them may belong to the name: "Muster 05 18 …".
        (Some(p), Some(w), Some(d), Some(l)) if p == w + d + l => {
            words.truncate(words.len() - 4);
            (p, (w, d, l))
        }
        (_, _, _, Some(p)) => {
            words.pop();
            (p, (0, 0, 0))
        }
        _ => return None,
    };
    let team = team(&words.join(" "));
    (!team.name.is_empty()).then_some(Row { team, played, results, goals, points })
}

/// A league of what its pages say. The matches' names are shorter than the
/// table's: they get those where it is clear which team is meant.
pub fn league(matches: Vec<Match>, round: String, table: Vec<Row>, now: i64) -> League {
    let mut l = League { round, season: season(now), matches, table };
    let mut names: Vec<String> = Vec::new();
    for m in &l.matches {
        for t in [&m.home, &m.away] {
            if !names.contains(&t.name) {
                names.push(t.name.clone());
            }
        }
    }
    let mut left: Vec<&Team> = l.table.iter().map(|r| &r.team).collect();
    let mut found: Vec<(String, Team)> = Vec::new();
    let mut take = |names: &mut Vec<String>, left: &mut Vec<&Team>, meant: &dyn Fn(&str, &str) -> bool| {
        loop {
            let one = names.iter().enumerate().find_map(|(i, n)| {
                let mut fits = left.iter().enumerate().filter(|(_, t)| meant(n, &t.name));
                let (k, _) = fits.next()?;
                fits.next().is_none().then_some((i, k))
            });
            let Some((i, k)) = one else { break };
            found.push((names.remove(i), left.remove(k).clone()));
        }
    };
    take(&mut names, &mut left, &|n, t| n == t);
    take(&mut names, &mut left, &stands_for);
    // The last one left must be the other one left.
    if names.len() == 1 && left.len() == 1 {
        take(&mut names, &mut left, &|_, _| true);
    }
    for m in &mut l.matches {
        for t in [&mut m.home, &mut m.away] {
            if let Some((_, whole)) = found.iter().find(|(n, _)| *n == t.name) {
                *t = whole.clone();
            }
        }
    }
    l
}

/// Whether `short` may stand for `whole`: each of its words begins one of
/// the whole name's, in order; second teams only for second teams.
pub(crate) fn stands_for(short: &str, whole: &str) -> bool {
    let words = |t: &str| -> Vec<String> {
        t.to_lowercase()
            .split(|c: char| !c.is_alphanumeric() && c != '\'')
            .filter(|w| !w.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let (s, w) = (words(short), words(whole));
    let second = |v: &[String]| v.last().is_some_and(|w| w == "ii" || w == "u23");
    if second(&s) != second(&w) {
        return false;
    }
    let mut rest = w.iter();
    !s.is_empty() && s.iter().all(|s| rest.any(|w| w.starts_with(s.as_str())))
}

/// Add to `l` what is known from elsewhere about the same matches: from the
/// page with the goals, or from an earlier look, when the time still stood
/// where the result is now.
pub fn complete(l: &mut [Match], known: &[Match], now: i64) {
    for m in l.iter_mut() {
        let day = |m: &Match| stamp(m.kickoff, german(m.kickoff)).date;
        let same = known.iter().find(|k| day(k) == day(m) && k.home.name == m.home.name && k.away.name == m.away.name);
        let Some(k) = same else { continue };
        if m.untimed && !k.untimed {
            (m.kickoff, m.untimed) = (k.kickoff, false);
            m.finished = m.score.is_some() && now >= m.kickoff + LENGTH;
        }
        if m.half.is_none() {
            m.half = k.half;
        }
        // Goals that do not add up to the score are older than it.
        let whole = |g: &[Goal]| g.last().is_some_and(|g| Some(g.score) == m.score);
        if !whole(&m.goals) {
            m.goals = if whole(&k.goals) { k.goals.clone() } else { vec![] };
        }
    }
    l.sort_by_key(|m| m.kickoff);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::football::State;

    fn lines(t: &str) -> Vec<String> {
        t.lines().map(str::to_owned).collect()
    }

    /// 21 February 2027, 13:00 UTC: a Sunday.
    const NOW: i64 = 1_803_214_800;

    #[test]
    fn dates_and_times_are_read() {
        let day = |y, m, d| days(y, m, d);
        assert_eq!(stamp(NOW, 0).day, 21);
        assert_eq!(date("Samstag, 20. Februar", NOW), Some((day(2027, 2, 20), None)));
        assert_eq!(date("Freitag, 18.Dezember          20.30 Uhr", NOW), Some((day(2026, 12, 18), Some(73_800))));
        assert_eq!(date("Mittwoch, 24. März", NOW), Some((day(2027, 3, 24), None)));
        assert_eq!(date("20.02.2027", NOW), Some((day(2027, 2, 20), None)));
        for t in ["1. FC Muster 19 30:20 33", "1.FC Muster - SV Beispiel 2:0", "Spiele 231", "", "20.30 Uhr"] {
            assert_eq!(date(t, NOW), None, "{t}");
        }
        assert_eq!(
            (time("14:00"), time("2:1"), time("20.30 Uhr"), time("25:00")),
            (Some(50_400), None, Some(73_800), None)
        );
    }

    #[test]
    fn a_matchday_is_read() {
        let page = "  XYZ >>  FUSSBALL\n\n Regionalliga Nirgends\n\n Samstag, 20. Februar\n \
                    SG Muster    - 1.FC Probe     2:1\n Beispiel II  - K. Vorbild   14:00\n \
                    Sonntag, 21. Februar\n Neust. K.    - FSV Altst.   13:30\n \
                    TSV Dorf     - SV Stadt    abges.\n\n    Statistik 262            Tabelle 232";
        let (m, round) = parse_matches(&lines(page), NOW);
        assert_eq!((m.len(), round.as_str()), (4, ""));
        let at = |i: usize| (m[i].home.name.as_str(), m[i].away.name.as_str(), m[i].score, m[i].untimed);
        assert_eq!(at(0), ("SG Muster", "1. FC Probe", Some((2, 1)), true));
        assert_eq!(at(1), ("Beispiel II", "K. Vorbild", None, false));
        assert_eq!(at(2), ("Neust. K.", "FSV Altst.", None, false));
        assert_eq!(at(3), ("TSV Dorf", "SV Stadt", None, true));
        // 13:30 in Germany, half an hour ago: being played, score unknown.
        assert_eq!((m[2].kickoff, m[2].state(NOW), m[2].unsaid), (NOW - 1800, State::Live, true));
        assert_eq!(m[0].state(NOW), State::Over);
        // Called off: nothing says that it is being played.
        assert_eq!((m[3].state(NOW + 2 * 3600), m[3].state(NOW + 4 * 3600)), (State::Ahead, State::Over));
    }

    #[test]
    fn times_may_stand_above_and_dots_before_the_result() {
        let page = "       Fußball: RL Irgendwo\n 19.Spieltag\n Samstag, 20.Februar           14.00 Uhr\n \
                    SG Muster - 1.FC Probe ...... 2:0 (1:0)\n 1.FC Probe II - St.Beispiel   -:- (-:-)\n                               \
                    16.30 Uhr\n Vorbild-Neustadt - Altstadt.. 0:0 (0:0)\n  200 < Sport        weitere Meldungen >";
        let (m, round) = parse_matches(&lines(page), NOW);
        assert_eq!((m.len(), round.as_str()), (3, "19. Spieltag"));
        assert_eq!((m[0].away.name.as_str(), m[0].score, m[0].half), ("1. FC Probe", Some((2, 0)), Some((1, 0))));
        assert_eq!((m[1].away.name.as_str(), m[1].score, m[1].half), ("St. Beispiel", None, None));
        assert_eq!((m[2].home.name.as_str(), m[2].away.name.as_str()), ("Vorbild-Neustadt", "Altstadt"));
        assert_eq!(m[2].kickoff - m[0].kickoff, 9000);
        assert!(m.iter().all(|m| !m.untimed) && m[0].finished && !m[1].finished);
    }

    #[test]
    fn tables_are_read_with_and_without_the_results() {
        let t = parse_table(&lines(
            "  XYZ >>  FUSSBALL RL\n  1. SV Muster Kickers      18 29:14  38\n  2. Probe 1846             19 34:22  36\n  \
             3.1.FC Beispiel 05 18  9  2  7 40:18 29\n   . FSV Vorbild II  2  0  0  2 1:10 -3\n    Statistik 262             Spiele 231",
        ));
        let at = |i: usize| (t[i].team.name.as_str(), t[i].played, t[i].results, t[i].goals, t[i].points);
        assert_eq!(t.len(), 4);
        assert_eq!(at(0), ("SV Muster Kickers", 18, (0, 0, 0), (29, 14), 38));
        assert_eq!(at(1), ("Probe 1846", 19, (0, 0, 0), (34, 22), 36));
        assert_eq!(at(2), ("1. FC Beispiel 05", 18, (9, 2, 7), (40, 18), 29));
        assert_eq!(at(3), ("FSV Vorbild II", 2, (0, 0, 2), (1, 10), -3));
    }

    #[test]
    fn matches_get_the_names_of_the_table() {
        let page = "Samstag, 20. Februar\n Muster - K. Probe 14:00\n FC Beisp. II - SVX Vorbild 14:00\n FC Beisp. - Neustadt 14:00";
        let table = " 1. SV Muster 05 1 1:0 3\n 2. Kickers Probe 1 1:0 3\n 3. FC Beispiel II 1 1:0 3\n \
                     4. SV Xanten Vorbild 1 1:0 3\n 5. FC Beispiel 1 1:0 3\n 6. SpVgg Alt-Neustadt 1 1:0 3";
        let (m, round) = parse_matches(&lines(page), NOW);
        let l = league(m, round, parse_table(&lines(table)), NOW);
        let names: Vec<_> = l.matches.iter().flat_map(|m| [m.home.name.as_str(), m.away.name.as_str()]).collect();
        let all = [
            "SV Muster 05",
            "Kickers Probe",
            "FC Beispiel II",
            "SV Xanten Vorbild",
            "FC Beispiel",
            "SpVgg Alt-Neustadt",
        ];
        assert_eq!(names, all);
        assert_eq!(l.season, 2026);
        // Which one is meant is not clear: as it was.
        let (m, _) = parse_matches(&lines("Samstag, 20. Februar\n Neust. - Dorf 14:00"), NOW);
        let l = league(m, String::new(), parse_table(&lines(" 1. SV Neustadt 1 1:0 3\n 2. FC Neustadt 1 1:0 3")), NOW);
        assert_eq!(l.matches[0].home.name, "Neust.");
    }

    #[test]
    fn times_and_goals_come_from_the_other_page() {
        let (mut m, _) = parse_matches(&lines("Sonntag, 21. Februar\n SG Muster - 1.FC Probe 2:1"), NOW);
        assert!(m[0].untimed);
        let page = " 21.02.2027\n                               13:30 Uhr\n SG Muster - 1.FC Probe     2:1 (1:1)\n\n \
                    Tore: 1:0 Muster (13.), 1:1 Beispiel\n (FE, 44.), 2:1 Vorbild (45.+2)\n\n Zuschauer: 850\n -------\n \
                    TSV Dorf - SV Stadt     -:- (-:-)\n\n Tore:\n\n Zuschauer:";
        let (d, _) = parse_matches(&lines(page), NOW);
        assert_eq!((d.len(), d[1].goals.len()), (2, 0));
        complete(&mut m, &d, NOW);
        assert_eq!((m[0].kickoff, m[0].untimed, m[0].half), (NOW - 1800, false, Some((1, 1))));
        assert_eq!(m[0].state(NOW), State::Live);
        let g: Vec<_> = m[0].goals.iter().map(|g| (g.by.as_str(), g.minute, g.penalty, g.score)).collect();
        let all = [
            ("Muster", Some(13), false, (1, 0)),
            ("Beispiel", Some(44), true, (1, 1)),
            ("Vorbild", Some(45), false, (2, 1)),
        ];
        assert_eq!(g, all);
        // A later score: the goals are not all there.
        m[0].score = Some((3, 1));
        m[0].goals.clear();
        complete(&mut m, &d, NOW);
        assert!(m[0].goals.is_empty());
    }

    #[test]
    fn the_leagues_have_usable_keys() {
        for l in leagues(NOW) {
            assert!(crate::football::usable(&l.key) && source(&l.key).is_some(), "{}", l.key);
            assert_eq!(l.season, 2026);
        }
        assert_eq!(source("bl1"), None);
    }
}
