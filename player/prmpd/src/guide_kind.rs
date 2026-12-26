//! What kind of programme an entry of the TV guide is: a film, a series, the
//! news… (0.8.51), for the headings and colours of the illustrated TV guide.
//!
//! The sources say little about it, each in its own words: the ARD guide
//! with the description's first line ("Fernsehfilm Deutschland 2018"), the
//! cable signal with a genre ("Krimi" for a film and a series alike), and an
//! XMLTV guide with several categories in any language or, for most
//! channels, with none. So the length, an episode number and the title count
//! too. What stays unclear has no kind: a missing heading is better than a
//! wrong one.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Film,
    Series,
    Documentary,
    News,
    Sport,
    Show,
    Magazine,
    Children,
    Music,
}

/// What a source says about a programme.
#[derive(Debug, Default, Clone, Copy)]
pub struct Facts<'a> {
    pub title: &'a str,
    pub subtitle: Option<&'a str>,
    pub categories: &'a [String],
    /// As shown ("S2 E5").
    pub episode: Option<&'a str>,
    pub year: Option<i32>,
    /// Its times (unix seconds; `stop` 0: not known).
    pub start: i64,
    pub stop: i64,
    /// On a channel that shows documentaries only.
    pub documentaries: bool,
}

/// A film with nothing cut lasts at least this long (minutes), an episode
/// less.
const FILM_MIN: i64 = 75;

/// What a category says: the kind, or a story of some genre, told in a film
/// or a series.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hint {
    Is(Kind),
    Story,
}

fn any(s: &str, parts: &[&str]) -> bool {
    parts.iter().any(|p| s.contains(p))
}

/// The hint of one category, in German or English (and what is alike in
/// French).
fn hint(category: &str) -> Option<Hint> {
    let c = category.trim().to_lowercase();
    let c = c.as_str();
    use Hint::{Is, Story};
    use Kind::*;
    Some(if any(c, &["docusoap", "doku-soap", "dokusoap", "soap", "telenovela", "sitcom"]) {
        Is(Series)
    } else if any(c, &["science fiction", "science-fiction", "sci-fi"]) {
        Story
    } else if any(c, &["docu", "doku", "reportage", "true crime", "naturfilm", "tierfilm"]) {
        Is(Documentary)
    } else if any(c, &["kinder", "kids", "children", "enfant", "teenager", "good night"]) {
        Is(Children)
    } else if c.ends_with("film") || c.starts_with("film") || any(c, &["movie"]) {
        Is(Film)
    } else if any(
        c,
        &[
            "sport",
            "fußball",
            "fussball",
            "football",
            "soccer",
            "skiing",
            "ski jumping",
            "tennis",
            "cycl",
            "boxing",
            "wrestling",
            "olympi",
            "biathlon",
            "handball",
        ],
    ) {
        Is(Sport)
    } else if any(c, &["news", "nachricht", "weather", "wetter"]) {
        Is(News)
    } else if any(c, &["show", "quiz", "entertainment", "unterhaltung", "talk", "kabarett", "cabaret", "reality"]) {
        Is(Show)
    } else if c.ends_with("serie") || any(c, &["series", "anime"]) {
        Is(Series)
    } else if any(c, &["music", "musik", "concert", "konzert", "opera"]) || c == "oper" {
        Is(Music)
    } else if any(
        c,
        &["animal", "nature", "history", "geschichte", "science", "wissenschaft", "exploration", "travel", "reisen"],
    ) {
        Is(Documentary)
    } else if any(
        c,
        &[
            "magazin",
            "lifestyle",
            "education",
            "culture",
            "kultur",
            "gesellschaft",
            "society",
            "wissen",
            "factual",
            "freizeit",
            "leisure",
            "politic",
            "business",
            "diskussion",
            "discussion",
            "interview",
            "debate",
            "cooking",
            "health",
            "consumer",
        ],
    ) {
        Is(Magazine)
    } else if any(
        c,
        &[
            "krimi",
            "crime",
            "murder",
            "drama",
            "comed",
            "comédie",
            "komöd",
            "thriller",
            "roman",
            "action",
            "adventure",
            "abenteuer",
            "western",
            "horror",
            "fantasy",
            "mystery",
            "family",
            "animation",
            "zeichentrick",
            "fiction",
        ],
    ) {
        Story
    } else {
        return None;
    })
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// What the title says for sure.
fn by_title(title: &str) -> Option<Kind> {
    let w = words(title);
    let is = |x: &str| w.iter().any(|w| w == x);
    let ends = |x: &str| w.iter().any(|w| w.ends_with(x));
    let begins = |x: &str| w.iter().any(|w| w.starts_with(x));
    let all = w.join(" ");
    // "heute", "heute Xpress", "heute journal", "heute - in Deutschland";
    // not the "heute-show".
    let today = match w.iter().position(|w| w == "heute") {
        Some(i) if i <= 1 => {
            w.len() == i + 1 || matches!(w[i + 1].as_str(), "journal" | "xpress") || all.contains("heute in ")
        }
        _ => false,
    };
    if today
        || begins("tagesschau")
        || begins("tagesthemen")
        || is("newstime")
        || is("nachrichten")
        || ends("nachrichten")
        || is("news")
        || is("wetter")
        || is("zib")
        || is("nachtjournal")
        || is("10vor10")
        || any(&all, &["10 vor 10", "zeit im bild", "rtl aktuell", "arte journal"])
    {
        return Some(Kind::News);
    }
    // The two old series of films of their own.
    if w.first().is_some_and(|w| w == "tatort") || all.starts_with("polizeiruf 110") {
        return Some(Kind::Film);
    }
    if begins("sportschau")
        || begins("sportstudio")
        || begins("skisprung")
        || begins("skispringen")
        || begins("weltcup")
        || is("nfl")
        || is("wwe")
        || is("aew")
        || is("darts")
        || is("wrestling")
        || begins("biathlon")
        || begins("bundesliga")
        || begins("länderspiel")
        || any(&all, &["champions league", "europa league", "ski alpin", "ski weltcup", "formel 1", "dfb pokal"])
        || w.first().is_some_and(|w| w == "fußball" || w == "fussball" || w == "handball" || w == "tennis")
    {
        return Some(Kind::Sport);
    }
    if is("sandmännchen") || all.contains("sendung mit der maus") {
        return Some(Kind::Children);
    }
    // Quiz shows the guides list as series.
    let quizzes = ["wer weiß denn sowas", "gefragt gejagt", "wer wird millionär", "meister des alltags"];
    if ends("quiz") || ends("show") || ends("gala") || quizzes.iter().any(|q| all.starts_with(q)) {
        return Some(Kind::Show);
    }
    if ends("magazin") {
        return Some(Kind::Magazine);
    }
    if ends("reportage")
        || ends("doku")
        || is("dokumentation")
        || begins("dokumentarfilm")
        || all.starts_with("srf dok")
        || all.starts_with("terra x")
    {
        return Some(Kind::Documentary);
    }
    if ends("konzert") {
        return Some(Kind::Music);
    }
    None
}

/// Titles of shows, retrospectives and concerts, which look like films by
/// their length.
fn no_film(title: &str) -> bool {
    let w = words(title);
    const WORDS: [&str; 15] = [
        "live",
        "best",
        "besten",
        "beste",
        "promi",
        "supercut",
        "kultnacht",
        "comedy",
        "comedians",
        "hits",
        "tour",
        "spezial",
        "special",
        "sommerhits",
        "xxl",
    ];
    w.iter().any(|w| WORDS.contains(&w.as_str()) || w.starts_with("schlager") || w.ends_with("rückblick"))
}

/// What the start of a subtitle says: "Dokumentation", "Spielfilm D 2020",
/// "Magazin", "Ein Film von …" (a documentary, in German).
fn by_subtitle(subtitle: &str) -> Option<Hint> {
    let w = words(subtitle);
    if w.windows(2).take(3).any(|p| p[0] == "film" && p[1] == "von") {
        return Some(Hint::Is(Kind::Documentary));
    }
    let first = w.first()?;
    let telling = ["film", "serie", "dokumentation", "reportage", "doku", "magazin", "show", "quiz", "konzert"];
    telling.iter().any(|t| first.ends_with(t)).then(|| hint(first)).flatten()
}

/// The kind of a programme, if what is known of it says so.
pub fn of(f: &Facts) -> Option<Kind> {
    let minutes = if f.stop > f.start { (f.stop - f.start) / 60 } else { 60 };
    // "S2026 E6": numbered by year, as magazines are.
    let by_year = f.episode.is_some_and(|e| {
        let n: String = e.trim_start_matches('S').chars().take_while(char::is_ascii_digit).collect();
        n.len() == 4 && (n.starts_with("19") || n.starts_with("20"))
    });
    let story = if minutes >= FILM_MIN { Kind::Film } else { Kind::Series };
    let settle = |h: Hint| match h {
        // A series may be called a film, as by the cable signal.
        Hint::Is(Kind::Film) if minutes < 60 => Kind::Series,
        Hint::Is(k) => k,
        Hint::Story => story,
    };
    if let Some(k @ (Kind::News | Kind::Children)) = by_title(f.title) {
        return Some(k);
    }
    let hints: Vec<Hint> = f.categories.iter().filter_map(|c| hint(c)).collect();
    use Kind::*;
    let order = [Film, Sport, News, Children, Documentary, Music, Show, Series, Magazine].map(Hint::Is);
    if let Some(&h) = order.iter().chain([&Hint::Story]).find(|h| hints.contains(h)) {
        return Some(settle(h));
    }
    if let Some(k) = by_title(f.title) {
        return Some(k);
    }
    if let Some(h) = f.subtitle.and_then(by_subtitle) {
        return Some(settle(h));
    }
    if f.episode.is_some() {
        return match () {
            _ if f.documentaries => Some(Documentary),
            _ if by_year || minutes >= FILM_MIN => None,
            _ => Some(Series),
        };
    }
    if f.documentaries {
        return (minutes >= 25).then_some(Documentary);
    }
    // Long, on its own and from an earlier year: a film. (Shows are of
    // this year; in the first months of a year, of the last one too.)
    let shows = 1970 + ((f.start - 90 * 86400) / 31_556_952) as i32;
    let old = f.year.is_some_and(|y| (1900..shows).contains(&y));
    (old && (FILM_MIN..=300).contains(&minutes) && !no_film(f.title)).then_some(Film)
}

/// Whether a channel with this name or guide id shows documentaries only.
pub fn documentaries(name: &str) -> bool {
    const ONLY: [&str; 14] = [
        "zdfinfo",
        "ntv",
        "welt",
        "n24doku",
        "kabeleinsdoku",
        "phoenix",
        "dmax",
        "spiegelgeschichte",
        "geotelevision",
        "planet",
        "nationalgeographic",
        "natgeowild",
        "history",
        "discoverychannel",
    ];
    crate::xmltv::key(name).is_some_and(|k| ONLY.contains(&k.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a guide file gives for the channels named, to look at:
    /// PRMP_GUIDE=file PRMP_GUIDE_CHANNELS="A,B" cargo test … -- --ignored --nocapture
    #[test]
    #[ignore]
    fn dump() {
        let Ok(path) = std::env::var("PRMP_GUIDE") else { return };
        let names = std::env::var("PRMP_GUIDE_CHANNELS").unwrap_or_default();
        let channels: Vec<_> =
            names.split(',').enumerate().map(|(i, n)| crate::xmltv::tests::channel(i as i64 + 1, n, None)).collect();
        let xml = crate::xmltv::unpack(std::fs::File::open(path).unwrap()).unwrap();
        let g = crate::xmltv::read(xml, &crate::xmltv::Matcher::new(&channels), 0, i64::MAX).unwrap();
        for c in &channels {
            for p in g.programmes.get(&c.id).into_iter().flatten() {
                println!("{}", serde_json::json!({"channel": c.name, "programme": p}));
            }
        }
    }

    /// 2026-12-22 20:15 (UTC).
    const START: i64 = 1_798_056_900;

    fn kind(title: &str, minutes: i64, categories: &[&str], episode: Option<&str>, year: Option<i32>) -> Option<Kind> {
        let categories: Vec<String> = categories.iter().map(|c| c.to_string()).collect();
        of(&Facts {
            title,
            categories: &categories,
            episode,
            year,
            start: START,
            stop: START + minutes * 60,
            ..Default::default()
        })
    }

    #[test]
    fn from_categories() {
        let k = |c: &[&str], minutes| kind("Beispiel", minutes, c, None, None);
        assert_eq!(k(&["Krimi"], 90), Some(Kind::Film));
        assert_eq!(k(&["Krimi"], 45), Some(Kind::Series));
        assert_eq!(k(&["Film"], 45), Some(Kind::Series), "as the cable signal calls a series");
        assert_eq!(k(&["Fernsehfilm"], 90), Some(Kind::Film));
        assert_eq!(k(&["Dokumentarfilm"], 90), Some(Kind::Documentary));
        assert_eq!(k(&["Drama", "Series"], 100), Some(Kind::Series));
        assert_eq!(k(&["Comedy", "Talk-Show"], 60), Some(Kind::Show));
        assert_eq!(k(&["Soap Opera"], 25), Some(Kind::Series));
        assert_eq!(k(&["Docusoap"], 60), Some(Kind::Series));
        assert_eq!(k(&["Science Fiction"], 120), Some(Kind::Film));
        assert_eq!(k(&["Science"], 45), Some(Kind::Documentary));
        assert_eq!(k(&["Sports magazine"], 45), Some(Kind::Sport));
        assert_eq!(k(&["Zeichentrickserie"], 25), Some(Kind::Series));
        assert_eq!(k(&["Kinder"], 25), Some(Kind::Children));
        assert_eq!(k(&["Radio"], 60), None);
        assert_eq!(kind("Tagesschau", 15, &["Magazine"], None, None), Some(Kind::News));
    }

    #[test]
    fn without_categories() {
        let k = |t, minutes, e, y| kind(t, minutes, &[], e, y);
        assert_eq!(k("Tagesschau", 15, None, None), Some(Kind::News));
        assert_eq!(k("heute", 20, None, None), Some(Kind::News));
        assert_eq!(k("ZDF heute journal", 30, None, None), Some(Kind::News));
        assert_eq!(k("heute - in Deutschland", 15, None, None), Some(Kind::News));
        assert_eq!(k("heute-show", 30, None, None), Some(Kind::Show));
        assert_eq!(k("Tatortreiniger", 30, Some("S2 E3"), None), Some(Kind::Series));
        assert_eq!(k("Wer weiß denn sowas?", 45, Some("S11 E70"), None), Some(Kind::Show));
        assert_eq!(k("Gefragt - Gejagt", 50, Some("S11 E70"), None), Some(Kind::Show));
        assert_eq!(k("Was machen wir heute Abend?", 120, None, Some(2019)), Some(Kind::Film));
        assert_eq!(k("SAT.1 :newstime", 20, None, Some(2026)), Some(Kind::News));
        assert_eq!(k("Wetterleuchten", 95, None, Some(2015)), Some(Kind::Film));
        assert_eq!(k("Das Motormagazin", 120, Some("S22 E698"), None), Some(Kind::Magazine));
        assert_eq!(k("Beispiel", 25, Some("S19 E2"), Some(2007)), Some(Kind::Series));
        assert_eq!(k("Beispiel", 200, Some("S9 E19"), Some(2026)), None, "a show or a film, who knows");
        assert_eq!(k("Beispiel", 60, Some("S2026 E6"), Some(2026)), None);
        // This year's long programmes are shows more often than films.
        assert_eq!(k("Beispiel", 175, None, Some(2026)), None);
        assert_eq!(k("Beispiel", 145, None, Some(2025)), Some(Kind::Film));
        assert_eq!(k("Beispiel", 60, None, Some(1995)), None);
        assert_eq!(k("Sportschau", 100, None, Some(2025)), Some(Kind::Sport));
        assert_eq!(k("NFL Beispiel", 45, Some("S1 E3"), Some(2026)), Some(Kind::Sport));
        assert_eq!(k("Die Kultnacht der Schlagerstars", 120, None, Some(2006)), None);
        assert_eq!(k("Tatort", 90, Some("S1 E99"), Some(2026)), Some(Kind::Film));
        assert_eq!(k("Terra X", 45, Some("S1 E9"), Some(2026)), Some(Kind::Documentary));
    }

    #[test]
    fn from_subtitle_and_channel() {
        let f = |subtitle, documentaries, episode| {
            of(&Facts {
                title: "Beispiel",
                subtitle,
                documentaries,
                episode,
                start: START,
                stop: START + 45 * 60,
                ..Default::default()
            })
        };
        assert_eq!(f(Some("Ein Film von Erika Muster"), false, None), Some(Kind::Documentary));
        assert_eq!(f(Some("Reportage aus dem Hafen"), false, None), Some(Kind::Documentary));
        assert_eq!(f(Some("Krimiserie"), false, None), Some(Kind::Series));
        assert_eq!(f(Some("Der Showmaster"), false, None), None);
        assert_eq!(f(None, true, Some("S1 E2")), Some(Kind::Documentary));
        assert!(documentaries("ZDFinfo HD") && documentaries("n-tv") && !documentaries("ZDF HD"));
    }
}
