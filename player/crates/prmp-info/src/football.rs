//! Football: matches and tables, read from OpenLigaDB. What it does not
//! have may come from [`crate::teletext`].

use crate::canvas::Color;
use crate::teletext::stands_for;
use crate::text::parse_iso;
use serde_json::Value;

/// A league: its current matchday and table.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct League {
    /// "19. Spieltag", or a cup's round.
    pub round: String,
    /// The season's first year.
    pub season: u32,
    /// By kick-off.
    pub matches: Vec<Match>,
    /// The table; empty for a cup.
    pub table: Vec<Row>,
}

/// A match.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Match {
    /// Kick-off.
    pub kickoff: i64,
    /// The home team.
    pub home: Team,
    /// The visitors.
    pub away: Team,
    /// The score, once it has begun.
    pub score: Option<(u32, u32)>,
    /// At half-time.
    pub half: Option<(u32, u32)>,
    /// The provider says it is over.
    pub finished: bool,
    /// After extra time or penalties.
    pub decided: Decided,
    /// The goals in order.
    pub goals: Vec<Goal>,
    /// Only the day of the kick-off is known.
    pub untimed: bool,
    /// Without a score nothing is known about it, not even that there were
    /// no goals yet.
    pub unsaid: bool,
}

/// How a match was decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Decided {
    /// In normal time.
    #[default]
    Normal,
    /// In extra time.
    ExtraTime,
    /// On penalties.
    Penalties,
}

/// How far a match is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Not begun.
    Ahead,
    /// Being played.
    Live,
    /// Over.
    Over,
}

/// A team.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Team {
    /// The provider's number.
    pub id: u64,
    /// The whole name.
    pub name: String,
    /// A short name for narrow places.
    pub short: String,
}

/// A goal.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Goal {
    /// The minute, if known.
    pub minute: Option<u32>,
    /// Who scored; may be empty.
    pub by: String,
    /// The score after it.
    pub score: (u32, u32),
    /// From the penalty spot.
    pub penalty: bool,
    /// Into the own net.
    pub own: bool,
}

/// A line of the table.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Row {
    /// The team.
    pub team: Team,
    /// Matches played.
    pub played: u32,
    /// Won, drawn, lost.
    pub results: (u32, u32, u32),
    /// Goals for and against.
    pub goals: (i32, i32),
    /// Points.
    pub points: i32,
}

/// Matches still going on this long after kick-off are taken as over even
/// if the provider has not said so (its helpers may take hours).
const LONGEST: i64 = 150 * 60;

impl Match {
    /// How far it is at `now`.
    pub fn state(&self, now: i64) -> State {
        // Extra time and penalties take longer.
        let longest = if self.decided == Decided::Normal { LONGEST } else { LONGEST + 45 * 60 };
        if self.finished || now >= self.kickoff + longest {
            State::Over
        } else if now >= self.kickoff && !(self.untimed && self.score.is_none()) {
            State::Live
        } else {
            State::Ahead
        }
    }
}

impl League {
    /// Whether matches are being played at `now`, or begin within `soon`
    /// seconds: then the scores are worth asking for often.
    pub fn live(&self, now: i64, soon: i64) -> bool {
        self.matches.iter().any(|m| m.state(now) == State::Live || (now < m.kickoff && m.kickoff <= now + soon))
    }
}

/// The favourite teams of a page, by name: a club has the same one in its
/// league and in a cup, but not always the same number.
#[derive(Debug, Clone, Copy, Default)]
pub struct Favourites<'a>(pub &'a [String]);

impl Favourites<'_> {
    /// Whether `t` is one of them. Teletext abbreviates names, so there the
    /// beginnings of the words are enough.
    pub fn has(&self, t: &Team) -> bool {
        let lower = t.name.to_lowercase();
        self.0.iter().any(|f| {
            let same = f.to_lowercase() == lower;
            same || (t.id == 0 && (stands_for(&t.name, f) || stands_for(f, &t.name)))
        })
    }

    /// Whether one of them plays in `m`.
    pub fn play(&self, m: &Match) -> bool {
        self.has(&m.home) || self.has(&m.away)
    }
}

/// A league the provider has.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Known {
    /// The provider's short name, "bl1".
    pub key: String,
    /// The name without the season.
    pub name: String,
    /// The latest season's first year.
    pub season: u32,
}

const API: &str = "https://api.openligadb.de";

/// The address of the list of all leagues.
pub fn leagues_url() -> String {
    format!("{API}/getavailableleagues")
}

/// Football leagues with a season from `since` on, each once with its
/// latest season; the well-known German ones first. Anyone may add a league
/// there: those made for trying it out are left out.
pub fn parse_leagues(v: &Value, since: u32) -> Vec<Known> {
    let mut all: Vec<Known> = Vec::new();
    for l in v.as_array().into_iter().flatten() {
        let sport = l["sport"]["sportName"].as_str().unwrap_or("");
        let season = &l["leagueSeason"];
        let season =
            season.as_str().and_then(|s| s.get(..4)?.parse().ok()).or_else(|| season.as_u64().map(|s| s as u32));
        let (Some(key), Some(name), Some(season)) = (l["leagueShortcut"].as_str(), l["leagueName"].as_str(), season)
        else {
            continue;
        };
        let key = key.trim().to_lowercase();
        if key.contains("test") || name.contains("TEST") || name.to_lowercase().contains("testliga") {
            continue;
        }
        if !sport.to_lowercase().starts_with("fu") || season < since || key.is_empty() || !usable(&key) {
            continue;
        }
        let known = Known { name: without_season(name), key, season };
        match all.iter_mut().find(|k| k.key == known.key) {
            Some(k) if k.season < season => *k = known,
            Some(_) => {}
            None => all.push(known),
        }
    }
    sort(&mut all);
    all
}

/// Put the leagues in the order of the list: the well-known German ones
/// first, then by name.
pub fn sort(all: &mut [Known]) {
    let rank = |k: &Known| {
        let first = ["bl1", "bl2", "bl3", "dfb"];
        match first.iter().position(|f| *f == k.key) {
            Some(i) => i,
            None if k.name.contains("Regionalliga") => 10,
            None if k.name.contains("Bundesliga") => 11,
            None => 20,
        }
    };
    all.sort_by_key(|k| (rank(k), k.name.to_lowercase()));
}

/// Whether a league's key can be put into an address as it is.
pub fn usable(key: &str) -> bool {
    !key.is_empty() && key.len() <= 40 && key.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

/// "1. Fußball-Bundesliga 2025/2026" without the season.
fn without_season(name: &str) -> String {
    let words = name.split_whitespace().filter(|w| {
        let w = w.trim_matches(|c: char| "()[],-–".contains(c));
        let digits = w.chars().filter(char::is_ascii_digit).count();
        let season = digits >= 4 && w.starts_with("20") && w.chars().all(|c| c.is_ascii_digit() || "/-–.".contains(c));
        let short = w.len() == 5 && w.as_bytes()[2] == b'/' && digits == 4;
        !season && !short && w != "Saison"
    });
    let t = words.collect::<Vec<_>>().join(" ");
    t.trim_end_matches([' ', '-', '–', ',']).to_owned()
}

/// The address of the matches of a league's current matchday (its round).
pub fn current_url(key: &str) -> String {
    format!("{API}/getmatchdata/{key}")
}

/// The address of the list of a league's teams.
pub fn teams_url(key: &str, season: u32) -> String {
    format!("{API}/getavailableteams/{key}/{season}")
}

/// Read the answer to [`teams_url`]: the names, in the order of the
/// alphabet.
pub fn parse_teams(v: &Value) -> Vec<String> {
    let name = |t: &Value| t["teamName"].as_str().map(|n| n.trim().to_owned()).filter(|n| !n.is_empty());
    let mut all: Vec<String> = v.as_array().into_iter().flatten().filter_map(name).collect();
    all.sort_by_key(|n| n.to_lowercase());
    all.dedup();
    all
}

/// Which matchday an answer to [`current_url`] is about.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Round {
    /// The season's first year.
    pub season: u32,
    /// Its number, for [`changed_url`].
    pub number: u32,
    /// Its name.
    pub name: String,
}

impl Round {
    /// Whether the league has a table: matchdays do, a cup's rounds do
    /// not.
    pub fn counted(&self) -> bool {
        let n = self.name.to_lowercase();
        ["spieltag", "matchday", "ligaphase"].iter().any(|w| n.contains(w))
            || n.chars().all(|c| c.is_ascii_digit() || c == '.')
    }
}

/// Read the matchday of the answer to [`current_url`]; `None` if there are
/// no matches.
pub fn parse_round(v: &Value) -> Option<Round> {
    let m = v.as_array()?.first()?;
    let season = &m["leagueSeason"];
    let season = season.as_u64().or_else(|| season.as_str()?.get(..4)?.parse().ok())? as u32;
    let g = &m["group"];
    Some(Round {
        season,
        number: g["groupOrderID"].as_u64()? as u32,
        name: g["groupName"].as_str().unwrap_or("").trim().to_owned(),
    })
}

/// The address of the time of the last change to a matchday.
pub fn changed_url(key: &str, season: u32, round: u32) -> String {
    format!("{API}/getlastchangedate/{key}/{season}/{round}")
}

/// The address of a league's table.
pub fn table_url(key: &str, season: u32) -> String {
    format!("{API}/getbltable/{key}/{season}")
}

fn team(t: &Value, id: &str) -> Team {
    let name = t["teamName"].as_str().unwrap_or("").trim().to_owned();
    let short = t["shortName"].as_str().map(str::trim).filter(|s| s.chars().count() > 2);
    Team { id: t[id].as_u64().unwrap_or(0), short: short.map_or_else(|| shorter(&name), str::to_owned), name }
}

/// A club's name without the parts that say little: "1. FC", "e.V.".
pub(crate) fn shorter(name: &str) -> String {
    let filler = |w: &&str| {
        let w = w.trim_matches('.');
        let number = w.len() < 4 && w.chars().all(|c| c.is_ascii_digit());
        let kinds = ["FC", "SV", "SC", "TSV", "VfB", "VfL", "FSV", "SpVgg", "TSG", "SSV", "eV", "e.V"];
        !number && !kinds.contains(&w)
    };
    let t = name.split_whitespace().filter(filler).collect::<Vec<_>>().join(" ");
    if t.chars().count() < 3 { name.to_owned() } else { t }
}

/// Read a matchday.
pub fn parse_matches(v: &Value) -> Vec<Match> {
    let mut all: Vec<Match> = v
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let kickoff = m["matchDateTimeUTC"].as_str().or_else(|| m["matchDateTime"].as_str())?;
            let count = |v: &Value| v.as_u64().map(|n| n as u32);
            let result = |kind: u64| {
                let r = m["matchResults"].as_array()?.iter().find(|r| r["resultTypeID"].as_u64() == Some(kind))?;
                Some((count(&r["pointsTeam1"])?, count(&r["pointsTeam2"])?))
            };
            let mut goals: Vec<Goal> = m["goals"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|g| {
                    Some(Goal {
                        minute: count(&g["matchMinute"]).filter(|m| *m > 0),
                        by: g["goalGetterName"].as_str().unwrap_or("").trim().to_owned(),
                        score: (count(&g["scoreTeam1"])?, count(&g["scoreTeam2"])?),
                        penalty: g["isPenalty"].as_bool() == Some(true),
                        own: g["isOwnGoal"].as_bool() == Some(true),
                    })
                })
                .collect();
            goals.sort_by_key(|g| g.score.0 + g.score.1);
            let finished = m["matchIsFinished"].as_bool() == Some(true);
            // 1 half-time, 2 end, 3 after extra time, 4 after penalties.
            let (extra, shootout) = (result(3), result(4));
            let end = shootout.or(extra).or_else(|| result(2));
            let score = if finished { end } else { goals.last().map(|g| g.score).or(end) };
            Some(Match {
                kickoff: parse_iso(kickoff, |_| 0)?,
                home: team(&m["team1"], "teamId"),
                away: team(&m["team2"], "teamId"),
                score,
                half: result(1),
                finished,
                decided: match (shootout, extra) {
                    (Some(_), _) => Decided::Penalties,
                    (_, Some(_)) => Decided::ExtraTime,
                    _ => Decided::Normal,
                },
                goals,
                untimed: false,
                unsaid: false,
            })
        })
        .collect();
    all.sort_by(|a, b| (a.kickoff, &a.home.name).cmp(&(b.kickoff, &b.home.name)));
    all
}

/// Read a table.
pub fn parse_table(v: &Value) -> Vec<Row> {
    let n = |v: &Value| v.as_i64().unwrap_or(0) as i32;
    v.as_array()
        .into_iter()
        .flatten()
        .map(|r| Row {
            team: team(r, "teamInfoId"),
            played: n(&r["matches"]) as u32,
            results: (n(&r["won"]) as u32, n(&r["draw"]) as u32, n(&r["lost"]) as u32),
            goals: (n(&r["goals"]), n(&r["opponentGoals"])),
            points: n(&r["points"]),
        })
        .collect()
}

/// Colours of clubs, by a part of the name: ground and second colour.
/// Crests are the clubs' marks; two colours are enough to find a team.
const CLUBS: [(&str, u32, u32); 86] = [
    ("Bayern München", 0xdc052d, 0xffffff),
    ("Dortmund", 0xfde100, 0x111111),
    ("Leverkusen", 0xe32221, 0x111111),
    ("RB Leipzig", 0xffffff, 0xdd0741),
    ("Eintracht Frankfurt", 0x111111, 0xe1000f),
    ("Freiburg", 0xffffff, 0xc4161c),
    ("Hoffenheim", 0x1c63b7, 0xffffff),
    ("Wolfsburg", 0x65b32e, 0xffffff),
    ("Mönchengladbach", 0xffffff, 0x118a46),
    ("Mainz 05", 0xc3141e, 0xffffff),
    ("Augsburg", 0xffffff, 0xba3733),
    ("Werder Bremen", 0x1d9053, 0xffffff),
    ("Union Berlin", 0xeb1923, 0xffe600),
    ("Heidenheim", 0xe2001a, 0x003d7c),
    ("VfB Stuttgart", 0xffffff, 0xe32219),
    ("Stuttgarter Kickers", 0x0062ac, 0xffffff),
    ("Bochum", 0x005ca9, 0xffffff),
    ("Köln", 0xffffff, 0xed1c24),
    ("Darmstadt", 0x004e9e, 0xffffff),
    ("St. Pauli", 0x6b4226, 0xffffff),
    ("Holstein Kiel", 0x0061a8, 0xffffff),
    ("Hamburger SV", 0x0a5aa6, 0xffffff),
    ("Hertha", 0x004d9e, 0xffffff),
    ("Schalke", 0x004d9d, 0xffffff),
    ("Hannover 96", 0x111111, 0x2c9c3d),
    ("Düsseldorf", 0xd9000d, 0xffffff),
    ("Paderborn", 0x005ca8, 0x111111),
    ("Nürnberg", 0x9b1c31, 0xffffff),
    ("Fürth", 0x009a44, 0xffffff),
    ("Karlsruher", 0x0051a0, 0xffffff),
    ("Kaiserslautern", 0xe2001a, 0xffffff),
    ("Magdeburg", 0x0d5cab, 0xffffff),
    ("Braunschweig", 0xffde00, 0x00488f),
    ("Elversberg", 0x111111, 0xffffff),
    ("Preußen Münster", 0x0a7b4b, 0x111111),
    ("Ulm", 0x111111, 0xffffff),
    ("Regensburg", 0xffffff, 0xd40f19),
    ("Bielefeld", 0x004e95, 0xffffff),
    ("Dresden", 0xfdd303, 0x111111),
    ("Rostock", 0x0064b0, 0xffffff),
    ("Osnabrück", 0x5b2583, 0xffffff),
    ("Wehen Wiesbaden", 0xe30613, 0x111111),
    ("Sandhausen", 0x111111, 0xffffff),
    ("Aue", 0x5a2d82, 0xffffff),
    ("Ingolstadt", 0xe2001a, 0x111111),
    ("1860 München", 0x5eb6e4, 0xffffff),
    ("Duisburg", 0x0065a4, 0xffffff),
    ("Rot-Weiss Essen", 0xe30613, 0xffffff),
    ("Rot-Weiß Essen", 0xe30613, 0xffffff),
    ("Saarbrücken", 0x003c8f, 0x111111),
    ("Mannheim", 0x005ca9, 0x111111),
    ("Verl", 0x111111, 0xffffff),
    ("Viktoria Köln", 0xd2001a, 0x111111),
    ("Cottbus", 0xd40028, 0xffffff),
    ("Aachen", 0xffdd00, 0x111111),
    ("Unterhaching", 0xd2001c, 0x24509a),
    ("Hoffenheim II", 0x1c63b7, 0xffffff),
    ("Kickers Offenbach", 0xe2001a, 0xffffff),
    ("FSV Frankfurt", 0x111111, 0x1a4f9c),
    ("Homburg", 0x009640, 0xffffff),
    ("Trier", 0x0057a8, 0x111111),
    ("Steinbach", 0xd40f14, 0x003b7c),
    ("Freiberg", 0x0a4da2, 0xffffff),
    ("Astoria Walldorf", 0x0069b4, 0xffffff),
    ("Fulda", 0x003f87, 0xffffff),
    ("Kassel", 0xd30f15, 0xffffff),
    ("Gießen", 0xd2001c, 0xffffff),
    ("Koblenz", 0x1c4f9c, 0x111111),
    ("Worms", 0xe2001a, 0xffffff),
    ("Siegen", 0xd2001c, 0xffffff),
    ("Oberhausen", 0xe2001a, 0xffffff),
    ("Wuppertaler", 0xd2001c, 0x1c4f9c),
    ("Fortuna Köln", 0xd2001c, 0xffffff),
    ("Lübeck", 0x009640, 0xffffff),
    ("Meppen", 0x1c4f9c, 0xffffff),
    ("Oldenburg", 0x1c4f9c, 0xffffff),
    ("Halle", 0xd2001c, 0xffffff),
    ("Zwickau", 0xd2001c, 0xffffff),
    ("Erfurt", 0xd2001c, 0xffffff),
    ("Jena", 0x0057a8, 0xffd500),
    ("Lokomotive Leipzig", 0x0a4da2, 0xffdd00),
    ("Chemie Leipzig", 0x009640, 0xffffff),
    ("Chemnitz", 0x5eb6e4, 0xffffff),
    ("Würzburg", 0xe2001a, 0xffffff),
    ("Bayreuth", 0xffdd00, 0x111111),
    ("Greuther", 0x009a44, 0xffffff),
];

/// The colours of a team's badge.
pub fn colors(name: &str) -> (Color, Color) {
    let known = CLUBS.iter().filter(|c| name.contains(c.0)).max_by_key(|c| c.0.len());
    match known {
        Some(c) => (Color::hex(c.1), Color::hex(c.2)),
        None => {
            // Always the same quiet colour for the same name.
            const REST: [u32; 6] = [0x4a6fa5, 0x5b7f6b, 0x8a6a9e, 0xa0674b, 0x4f8a94, 0x7a7f8c];
            let h = name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
            (Color::hex(REST[h as usize % REST.len()]), Color::hex(0xffffff))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn one(finished: bool, results: Value, goals: Value) -> Match {
        let v = json!([{
            "matchDateTime": "2026-02-28T15:30:00", "matchDateTimeUTC": "2026-02-28T14:30:00Z",
            "team1": {"teamId": 1, "teamName": "1. FC Beispielstadt", "shortName": ""},
            "team2": {"teamId": 2, "teamName": "SV Musterdorf", "shortName": "Musterdorf"},
            "matchIsFinished": finished, "matchResults": results, "goals": goals
        }]);
        parse_matches(&v).remove(0)
    }

    #[test]
    fn a_match_has_the_score_of_its_last_goal_until_it_is_over() {
        let goals = json!([
            {"scoreTeam1": 1, "scoreTeam2": 1, "matchMinute": 60, "goalGetterName": "B", "isPenalty": true},
            {"scoreTeam1": 1, "scoreTeam2": 0, "matchMinute": 12, "goalGetterName": "A"},
        ]);
        let m = one(false, json!([]), goals.clone());
        assert_eq!((m.score, m.goals[1].penalty, m.goals[0].minute), (Some((1, 1)), true, Some(12)));
        assert_eq!((m.home.short.as_str(), m.away.short.as_str()), ("Beispielstadt", "Musterdorf"));
        let k = m.kickoff;
        assert_eq!(k, 1_772_289_000);
        assert_eq!(
            [m.state(k - 1), m.state(k), m.state(k + 5000), m.state(k + 9000)],
            [State::Ahead, State::Live, State::Live, State::Over]
        );
        let r = json!([{"resultTypeID": 2, "pointsTeam1": 2, "pointsTeam2": 1},
                       {"resultTypeID": 1, "pointsTeam1": 1, "pointsTeam2": 0}]);
        let m = one(true, r, goals);
        assert_eq!((m.score, m.half, m.state(k + 60)), (Some((2, 1)), Some((1, 0)), State::Over));
        let r = json!([{"resultTypeID": 2, "pointsTeam1": 1, "pointsTeam2": 1},
                       {"resultTypeID": 4, "pointsTeam1": 5, "pointsTeam2": 4}]);
        let m = one(true, r, json!([]));
        assert_eq!((m.score, m.decided), (Some((5, 4)), Decided::Penalties));
        assert_eq!(one(false, json!([]), json!([])).score, None);
        let l = League { matches: vec![one(false, json!([]), json!([]))], ..League::default() };
        assert!(l.live(k + 60, 0) && l.live(k - 60, 600) && !l.live(k - 3600, 600) && !l.live(k + 20_000, 600));
    }

    #[test]
    fn leagues_are_listed_once_with_their_latest_season() {
        let l = |key: &str, name: &str, season: &str, sport: &str| json!({"leagueShortcut": key, "leagueName": name, "leagueSeason": season, "sport": {"sportName": sport}});
        let v = json!([
            l("hbl", "Handball-Bundesliga 2025/2026", "2025", "Handball"),
            l("rlx", "Regionalliga Beispiel 2025/26", "2025", "Fußball"),
            l("bl2", "2. Fußball-Bundesliga 2024/2025", "2024", "Fußball"),
            l("bl2", "2. Fußball-Bundesliga 2025/2026", "2025", "Fußball"),
            l("bl1", "1. Fußball-Bundesliga 2025/2026", "2025", "Fußball"),
            l("old", "Alte Liga 2011/2012", "2011", "Fußball"),
            l("a/b", "Seltsam 2025", "2025", "Fußball"),
            l("bl1test", "Bundesliga", "2025", "Fußball"),
            l("bl200", "Bundesliga TEST2", "2025", "Fußball"),
            l("xy1", "Testliga XY", "2025", "Fußball"),
        ]);
        let k = parse_leagues(&v, 2025);
        let names: Vec<(&str, &str, u32)> = k.iter().map(|k| (k.key.as_str(), k.name.as_str(), k.season)).collect();
        assert_eq!(
            names,
            [
                ("bl1", "1. Fußball-Bundesliga", 2025),
                ("bl2", "2. Fußball-Bundesliga", 2025),
                ("rlx", "Regionalliga Beispiel", 2025)
            ]
        );
        let round = |name: &str| {
            parse_round(&json!([{"leagueSeason": 2025, "group": {"groupName": name, "groupOrderID": 3}}])).unwrap()
        };
        assert_eq!(round("3. Spieltag "), Round { season: 2025, number: 3, name: "3. Spieltag".into() });
        assert!(round("3. Spieltag").counted() && round("3").counted() && !round("Achtelfinale").counted());
        assert_eq!(parse_round(&json!([])), None);
    }

    #[test]
    fn a_table_is_read_and_clubs_have_colours() {
        let v = json!([{"teamInfoId": 40, "teamName": "FC Beispiel", "shortName": "Beispiel", "points": 40, "goals": 41,
                        "opponentGoals": 20, "matches": 19, "won": 12, "lost": 3, "draw": 4, "goalDiff": 21}]);
        let t = parse_table(&v);
        assert_eq!((t[0].points, t[0].results, t[0].goals, t[0].played), (40, (12, 4, 3), (41, 20), 19));
        assert_eq!(colors("Borussia Dortmund").0, Color::hex(0xfde100));
        assert_eq!(colors("FC Viktoria Köln").0, Color::hex(0xd2001a));
        assert_eq!(colors("SV Musterdorf"), colors("SV Musterdorf"));
    }

    #[test]
    fn favourites_are_found_by_their_names() {
        let chosen = ["1.FC Probe".to_owned(), "SG Muster-Beispielstadt".to_owned()];
        let f = Favourites(&chosen);
        let team = |id: u64, name: &str| Team { id, name: name.into(), short: name.into() };
        assert!(f.has(&team(7, "1.FC Probe")) && f.has(&team(0, "1.fc probe")));
        // Teletext shortens names; a provider with numbers for teams does not.
        assert!(f.has(&team(0, "Muster-Beisp.")));
        assert!(!f.has(&team(9, "Muster-Beisp.")));
        assert!(!f.has(&team(7, "1.FC Probe II")));
        let m = Match { home: team(1, "Andere"), away: team(7, "1.FC Probe"), ..Match::default() };
        assert!(f.play(&m) && !Favourites::default().play(&m));
        let v =
            json!([{"teamName": "b Muster"}, {"teamName": "A Muster "}, {"teamName": ""}, {"teamName": "A Muster"}]);
        assert_eq!(parse_teams(&v), ["A Muster", "b Muster"]);
    }
}
