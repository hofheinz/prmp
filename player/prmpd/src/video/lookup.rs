//! Details of films and series, fetched by the player when an app asks
//! (since 0.6.14; before, the apps fetched them and uploaded the result):
//! Wikidata by IMDb ID (property P345) for the facts, the Wikipedia
//! summary in the asked language for the plot, the English article's lead
//! image as the poster, and TVmaze (by IMDb ID) for a series' episodes.
//! Nothing is fetched on its own: only `POST /videos/{id}/lookup`, a title
//! search and the "fetch all missing" job do. What is stored is exactly
//! what the apps used to upload, in the metadata folder.

use crate::net::{Net, NetError, encode};
use crate::video::{Video, VideoLibrary};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

const DIRECTOR: &str = "P57";
const CAST: &str = "P161";
const GENRE: &str = "P136";
const COUNTRY: &str = "P495";
const DURATION: &str = "P2047";
const PUBLISHED: &str = "P577";
const IMDB: &str = "P345";
const MAX_CAST: usize = 12;
const MAX_POSTER: u64 = 8 << 20;

/// Where the answers come from (other addresses only in tests).
#[derive(Clone)]
pub struct Sources {
    /// The Wikidata API (`…/w/api.php`).
    pub wikidata: String,
    /// The Wikipedia REST API; `{lang}` is replaced by the language.
    pub wikipedia: String,
    pub tvmaze: String,
}

impl Default for Sources {
    fn default() -> Self {
        Sources {
            wikidata: "https://www.wikidata.org/w/api.php".into(),
            wikipedia: "https://{lang}.wikipedia.org/api/rest_v1".into(),
            tvmaze: "https://api.tvmaze.com".into(),
        }
    }
}

/// A film or series found by title, for the user to pick.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hit {
    pub qid: String,
    pub imdb: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
}

/// An episode as TVmaze describes it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Episode {
    pub season: i32,
    pub number: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub airdate: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime_min: Option<i32>,
}

fn is_wikidata(s: &&str) -> bool {
    *s == "wikidata"
}

/// The stored details (`details.json`): absent values and empty lists are
/// left out, as the apps did.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Details {
    #[serde(skip_serializing_if = "is_wikidata")]
    pub source: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wikidata: Option<String>,
    /// The IMDb ID the details were found by.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imdb: Option<String>,
    /// Language of the texts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub directors: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cast: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub genres: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub countries: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_min: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wikipedia_url: Option<String>,
    /// A series' episodes (TVmaze), for the seasons in the library.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub episodes: Vec<Episode>,
    /// The series' id at TVmaze.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tvmaze: Option<i64>,
}

impl Details {
    fn empty(source: &'static str) -> Details {
        Details {
            source,
            wikidata: None,
            imdb: None,
            language: None,
            label: None,
            description: None,
            directors: vec![],
            cast: vec![],
            genres: vec![],
            countries: vec![],
            duration_min: None,
            release_date: None,
            summary: None,
            wikipedia_url: None,
            episodes: vec![],
            tvmaze: None,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LookupError {
    #[error("{0} is not in Wikidata")]
    NotFound(String),
    #[error("{0}")]
    Net(NetError),
    #[error("{0}")]
    Store(String),
}

impl From<NetError> for LookupError {
    fn from(e: NetError) -> Self {
        LookupError::Net(e)
    }
}

/// A language for the texts: two or three lowercase letters (it becomes
/// part of a host name), else English.
pub fn language(lang: &str) -> String {
    let ok = (2..=3).contains(&lang.len()) && lang.bytes().all(|b| b.is_ascii_lowercase());
    if ok { lang.to_string() } else { "en".into() }
}

fn langs(lang: &str) -> Vec<String> {
    let mut l = vec![language(lang)];
    if l[0] != "en" {
        l.push("en".into());
    }
    l
}

pub struct Lookup<'a> {
    net: &'a Net,
    src: Sources,
}

impl<'a> Lookup<'a> {
    pub fn new(net: &'a Net, src: Sources) -> Self {
        Lookup { net, src }
    }

    /// A JSON answer; 404 is a failure here, not "not found".
    fn json(&self, url: &str) -> Result<Value, NetError> {
        self.net.get_json(url).map_err(|e| match e {
            NetError::NotFound => NetError::Failed(format!("{}: HTTP 404", url.split('?').next().unwrap_or(url))),
            e => e,
        })
    }

    fn wikidata(&self, params: &[(&str, &str)]) -> Result<Value, NetError> {
        let mut url = self.src.wikidata.clone() + "?";
        for (k, v) in params {
            url += &format!("{k}={}&", encode(v));
        }
        url += "format=json";
        self.json(&url)
    }

    /// Films and series in Wikidata matching `query` (a title, perhaps with
    /// a year), best first; only items with an IMDb ID.
    pub fn search(&self, query: &str, lang: &str) -> Result<Vec<Hit>, NetError> {
        let q = query.replace(['"', '\\'], " ").trim().to_string();
        if q.is_empty() {
            return Ok(vec![]);
        }
        let find = |text: &str| -> Result<Vec<String>, NetError> {
            let srsearch = format!("{text} haswbstatement:P345");
            Ok(search_hits(&self.wikidata(&[
                ("action", "query"),
                ("list", "search"),
                ("srsearch", &srsearch),
                ("srlimit", "12"),
            ])?))
        };
        // A year helps only if Wikidata's texts mention it: else search without it.
        let without_year = strip_year(&q);
        let mut ids = find(&q)?;
        if ids.is_empty() && without_year != q && !without_year.trim().is_empty() {
            ids = find(&without_year)?;
        }
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let langs = langs(lang);
        let entities = self.wikidata(&[
            ("action", "wbgetentities"),
            ("ids", &ids.join("|")),
            ("props", "labels|descriptions|claims"),
            ("languages", &langs.join("|")),
        ])?;
        Ok(hits(&entities, &ids, &langs))
    }

    /// Details in `lang` (falling back to English), and the poster (JPEG
    /// or PNG) if there is one.
    pub fn lookup(&self, imdb: &str, lang: &str) -> Result<(Details, Option<Vec<u8>>), LookupError> {
        let srsearch = format!("haswbstatement:P345={imdb}");
        let search =
            self.wikidata(&[("action", "query"), ("list", "search"), ("srsearch", &srsearch), ("srlimit", "1")])?;
        let qid = search_hits(&search).into_iter().next().ok_or_else(|| LookupError::NotFound(imdb.into()))?;
        let langs = langs(lang);
        let all = self.wikidata(&[
            ("action", "wbgetentities"),
            ("ids", &qid),
            ("props", "labels|descriptions|claims|sitelinks"),
            ("languages", &langs.join("|")),
        ])?;
        let entity = all["entities"][&qid].clone();
        if !entity.is_object() {
            return Err(NetError::Failed(format!("Wikidata: no entity {qid}")).into());
        }
        let refs = references(&entity);
        let labels = if refs.is_empty() {
            HashMap::new()
        } else {
            let ids: Vec<&str> = refs.iter().take(50).map(String::as_str).collect();
            labels(
                &self.wikidata(&[
                    ("action", "wbgetentities"),
                    ("ids", &ids.join("|")),
                    ("props", "labels"),
                    ("languages", &langs.join("|")),
                ])?,
                &langs,
            )
        };
        let mut d = details(&qid, &entity, &labels, &langs);
        d.imdb = Some(imdb.to_string());
        // Wikipedia: the summary in the first language with an article.
        let sitelinks = &entity["sitelinks"];
        let article = langs.iter().find_map(|l| sitelink(sitelinks, l).map(|t| (l.clone(), t)));
        let mut en_summary = None;
        if let Some((l, title)) = article {
            if let Some(s) = self.summary(&l, &title)? {
                d.summary = s["extract"].as_str().map(str::to_string);
                d.wikipedia_url = s["content_urls"]["desktop"]["page"].as_str().map(str::to_string);
                d.language = Some(l.clone());
                if l == "en" {
                    en_summary = Some(s);
                }
            }
        }
        if en_summary.is_none() {
            if let Some(title) = sitelink(sitelinks, "en") {
                en_summary = self.summary("en", &title)?;
            }
        }
        let poster = en_summary.as_ref().and_then(poster_url).and_then(|u| self.image(&u));
        Ok((d, poster))
    }

    /// The page summary; `None` if the request fails (only switched-off
    /// downloads are an error).
    fn summary(&self, lang: &str, title: &str) -> Result<Option<Value>, NetError> {
        let base = self.src.wikipedia.replace("{lang}", lang);
        match self.net.get_json(&format!("{base}/page/summary/{}", encode(title))) {
            Ok(v) if v.is_object() => Ok(Some(v)),
            Err(NetError::Disabled) => Err(NetError::Disabled),
            _ => Ok(None),
        }
    }

    /// A JPEG or PNG image, at most 8 MB; anything else is no poster.
    fn image(&self, url: &str) -> Option<Vec<u8>> {
        let b = self.net.get(url, MAX_POSTER).ok()?;
        (b.starts_with(&[0xff, 0xd8]) || b.starts_with(&[0x89, b'P'])).then_some(b)
    }

    /// A series' TVmaze id and its episodes of `seasons` (all if empty).
    /// Texts are in English.
    pub fn episodes(&self, imdb: &str, seasons: &BTreeSet<i32>) -> Result<(i64, Vec<Episode>), LookupError> {
        let tv = &self.src.tvmaze;
        let show = match self.net.get_json(&format!("{tv}/lookup/shows?imdb={}", encode(imdb))) {
            Err(NetError::NotFound) => return Err(LookupError::NotFound(imdb.into())),
            r => r?,
        };
        let id = show_id(&show).ok_or_else(|| LookupError::NotFound(imdb.into()))?;
        let list = match self.net.get_json(&format!("{tv}/shows/{id}/episodes")) {
            Err(NetError::NotFound) => return Ok((id, vec![])),
            r => r?,
        };
        let eps = episodes(&list);
        // Only the seasons in the library; all if the guide has none of
        // them (it numbers seasons otherwise, e.g. by year; 0.7.13).
        let ours = eps.iter().any(|e| seasons.contains(&e.season));
        let eps = eps.into_iter().filter(|e| !ours || seasons.contains(&e.season)).collect();
        Ok((id, eps))
    }
}

/// What a lookup stored.
pub struct Stored {
    pub details: Value,
    pub poster: bool,
}

/// Look `video` up by `imdb` and store the details (and the poster, if
/// `put_poster`), as the apps did: for a disc of a series also the
/// episodes of the seasons in the library, and the details even if only
/// TVmaze knows the series. Blocking.
pub fn fetch(
    net: &Net,
    src: Sources,
    lib: &VideoLibrary,
    video: &Video,
    imdb: &str,
    lang: &str,
    put_poster: bool,
) -> Result<Stored, LookupError> {
    let l = Lookup::new(net, src);
    let (details, poster) = if video.series {
        let key = series_key(video);
        let all = lib.list("").map_err(|e| LookupError::Store(e.to_string()))?;
        // Each disc's season, or seasons (`S5+6D2`).
        let seasons_of = |v: &Video| v.season.map(|s| s..=v.last_season.unwrap_or(s)).into_iter().flatten();
        let mut seasons: BTreeSet<i32> = all.iter().filter(|v| series_key(v) == key).flat_map(seasons_of).collect();
        if seasons.is_empty() {
            seasons.extend(seasons_of(video));
        }
        let wiki = l.lookup(imdb, lang);
        let show = l.episodes(imdb, &seasons);
        let (mut d, p) = match (wiki, &show) {
            (Err(e), Err(_)) => return Err(e),
            (Ok(r), _) => r,
            (Err(_), Ok(_)) => (Details::empty("tvmaze"), None),
        };
        d.imdb = Some(imdb.to_string());
        if let Ok((id, eps)) = show {
            d.tvmaze = Some(id);
            d.episodes = eps;
        }
        (d, p)
    } else {
        l.lookup(imdb, lang)?
    };
    let value = serde_json::to_value(&details).map_err(|e| LookupError::Store(e.to_string()))?;
    lib.set_details(video, &value).map_err(|e| LookupError::Store(e.to_string()))?;
    let mut stored_poster = false;
    if let Some(p) = poster.filter(|_| put_poster) {
        lib.set_poster(video, &p).map_err(|e| LookupError::Store(e.to_string()))?;
        stored_poster = true;
    }
    let details = lib.details(video).map_err(|e| LookupError::Store(e.to_string()))?.unwrap_or(value);
    Ok(Stored { details, poster: stored_poster })
}

/// Discs of one series belong together (as in the apps).
pub fn series_key(v: &Video) -> String {
    v.imdb.clone().unwrap_or_else(|| format!("title:{}", v.title))
}

/// `q` without a year at its end ("Alien 1979", "Alien (1979)").
fn strip_year(q: &str) -> String {
    let b = q.as_bytes();
    let mut end = b.len();
    if end > 0 && b[end - 1] == b')' {
        end -= 1;
    }
    if end < 4 {
        return q.to_string();
    }
    let y = &b[end - 4..end];
    if !(y.iter().all(u8::is_ascii_digit) && (y.starts_with(b"19") || y.starts_with(b"20"))) {
        return q.to_string();
    }
    let mut start = end - 4;
    if start > 0 && b[start - 1] == b'(' {
        start -= 1;
    }
    q[..start].trim_end().to_string()
}

// ---- reading Wikidata and Wikipedia answers ----

fn s(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string)
}

/// A JSON primitive's content (strings as they are, numbers as text).
fn content(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

pub fn search_hits(o: &Value) -> Vec<String> {
    o["query"]["search"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|h| s(&h["title"]).filter(|t| t.starts_with('Q')))
        .collect()
}

fn claims<'v>(entity: &'v Value, prop: &str) -> &'v [Value] {
    entity["claims"][prop].as_array().map(Vec::as_slice).unwrap_or(&[])
}

fn value(claim: &Value) -> &Value {
    &claim["mainsnak"]["datavalue"]["value"]
}

fn item_ids(entity: &Value, prop: &str, max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for id in claims(entity, prop).iter().filter_map(|c| s(&value(c)["id"])) {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out.truncate(max);
    out
}

/// Entities whose names are needed: directors, cast, genres, countries.
pub fn references(entity: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let all = [
        item_ids(entity, DIRECTOR, 5),
        item_ids(entity, CAST, MAX_CAST),
        item_ids(entity, GENRE, 5),
        item_ids(entity, COUNTRY, 3),
    ];
    for id in all.into_iter().flatten() {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

pub fn label(entity: &Value, field: &str, langs: &[String]) -> Option<String> {
    let m = entity[field].as_object()?;
    langs.iter().find_map(|l| m.get(l).and_then(|x| s(&x["value"])))
}

pub fn labels(o: &Value, langs: &[String]) -> HashMap<String, String> {
    o["entities"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(id, e)| label(e, "labels", langs).map(|l| (id.clone(), l)))
        .collect()
}

pub fn sitelink(sitelinks: &Value, lang: &str) -> Option<String> {
    s(&sitelinks[format!("{lang}wiki")]["title"])
}

/// The year of a Wikidata time ("+1981-09-17T00:00:00Z").
fn year(time: &str) -> Option<i32> {
    time.trim_start_matches('+').chars().take(4).collect::<String>().parse().ok()
}

/// Search hits in the search's order, each with its IMDb ID (title IDs
/// only) and year.
pub fn hits(entities: &Value, order: &[String], langs: &[String]) -> Vec<Hit> {
    let Some(all) = entities["entities"].as_object() else { return vec![] };
    order
        .iter()
        .filter_map(|qid| {
            let e = all.get(qid).filter(|e| e.is_object())?;
            let imdb = claims(e, IMDB).iter().find_map(|c| s(value(c)).filter(|v| v.starts_with("tt")))?;
            let label = label(e, "labels", langs)?;
            let year = claims(e, PUBLISHED).iter().filter_map(|c| year(value(c)["time"].as_str()?)).min();
            Some(Hit { qid: qid.clone(), imdb, label, description: self::label(e, "descriptions", langs), year })
        })
        .collect()
}

pub fn details(qid: &str, entity: &Value, labels: &HashMap<String, String>, langs: &[String]) -> Details {
    let names = |prop: &str, max: usize| -> Vec<String> {
        item_ids(entity, prop, max).iter().filter_map(|id| labels.get(id).cloned()).collect()
    };
    // Running time: an amount in minutes (Q7727), seconds (Q11574) or hours (Q25235).
    let minutes = claims(entity, DURATION).iter().find_map(|c| {
        let v = value(c);
        let amount: f64 = content(&v["amount"])?.parse().ok()?;
        match v["unit"].as_str()?.rsplit('/').next()? {
            "Q7727" => Some(amount),
            "Q11574" => Some(amount / 60.0),
            "Q25235" => Some(amount * 60.0),
            _ => None,
        }
    });
    // The earliest publication date, as precise as stated.
    let date = claims(entity, PUBLISHED)
        .iter()
        .filter_map(|c| {
            let v = value(c);
            let t = v["time"].as_str()?.trim_start_matches('+');
            let n = match v["precision"].as_i64().unwrap_or(11) {
                11..=14 => 10,
                10 => 7,
                _ => 4,
            };
            Some(t.chars().take(n).collect::<String>())
        })
        .min();
    Details {
        wikidata: Some(qid.to_string()),
        language: langs.first().cloned(),
        label: label(entity, "labels", langs),
        description: label(entity, "descriptions", langs),
        directors: names(DIRECTOR, 5),
        cast: names(CAST, MAX_CAST),
        genres: names(GENRE, 5),
        countries: names(COUNTRY, 3),
        duration_min: minutes.map(|m| (m + 0.5).floor() as i32),
        release_date: date,
        ..Details::empty("wikidata")
    }
}

/// The article's lead image (the poster on English Wikipedia), not too
/// large, never SVG.
pub fn poster_url(summary: &Value) -> Option<String> {
    let original = summary["originalimage"].as_object();
    let thumb = summary["thumbnail"].as_object();
    let fits =
        |o: &&serde_json::Map<String, Value>| (1..=1600).contains(&o.get("width").and_then(Value::as_i64).unwrap_or(0));
    let pick = original.filter(fits).or(thumb)?;
    pick.get("source").and_then(s).filter(|u| !u.to_ascii_lowercase().ends_with(".svg"))
}

// ---- reading TVmaze answers ----

pub fn show_id(o: &Value) -> Option<i64> {
    content(&o["id"])?.parse().ok()
}

pub fn episodes(a: &Value) -> Vec<Episode> {
    a.as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            e.as_object()?;
            let field = |k: &str| content(&e[k]).filter(|x| !x.trim().is_empty());
            Some(Episode {
                season: field("season")?.parse().ok()?,
                number: field("number")?.parse().ok()?,
                name: field("name"),
                summary: field("summary")
                    .map(|h| plain_text(&h))
                    .filter(|t| !t.is_empty())
                    .map(|t| t.chars().take(2000).collect()),
                airdate: field("airdate"),
                runtime_min: field("runtime").and_then(|r| r.parse().ok()),
            })
        })
        .collect()
}

/// `s[i..]` starts with `pat`, ignoring ASCII case.
fn starts_ci(s: &str, i: usize, pat: &str) -> bool {
    s.get(i..i + pat.len()).is_some_and(|x| x.eq_ignore_ascii_case(pat))
}

/// The length of a `</p>\s*<p>` or `<br\s*/?>` at `i`.
fn paragraph_break(s: &str, i: usize) -> Option<usize> {
    let ws = |mut j: usize| {
        while s[j..].starts_with(|c: char| c.is_whitespace()) {
            j += s[j..].chars().next().unwrap().len_utf8();
        }
        j
    };
    if starts_ci(s, i, "</p>") {
        let j = ws(i + 4);
        return starts_ci(s, j, "<p>").then_some(j + 3 - i);
    }
    if starts_ci(s, i, "<br") {
        let mut j = ws(i + 3);
        if s[j..].starts_with('/') {
            j += 1;
        }
        return s[j..].starts_with('>').then_some(j + 1 - i);
    }
    None
}

/// TVmaze summaries are HTML (`<p>…</p>`): plain text, paragraphs kept.
pub fn plain_text(html: &str) -> String {
    let mut breaks = String::with_capacity(html.len());
    let mut i = 0;
    while i < html.len() {
        if html[i..].starts_with('<') {
            if let Some(n) = paragraph_break(html, i) {
                breaks.push('\n');
                i += n;
                continue;
            }
        }
        let c = html[i..].chars().next().unwrap();
        breaks.push(c);
        i += c.len_utf8();
    }
    let mut text = String::with_capacity(breaks.len());
    let mut rest = breaks.as_str();
    while let Some(lt) = rest.find('<') {
        text.push_str(&rest[..lt]);
        match rest[lt..].find('>') {
            Some(gt) => rest = &rest[lt + gt + 1..],
            None => {
                text.push_str(&rest[lt..]);
                rest = "";
            }
        }
    }
    text.push_str(rest);
    let text = text
        .replace("&nbsp;", " ")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    let lines: Vec<&str> = text.split("\r\n").flat_map(|l| l.split(['\n', '\r'])).map(str::trim).collect();
    lines.join("\n").trim().to_string()
}

// ---- "fetch all missing": one job at a time, in the background ----

#[derive(Debug, Clone, Default, Serialize)]
pub struct FillFailure {
    pub id: i64,
    pub title: String,
    pub error: String,
}

/// The job's progress (`GET /videos/lookup_missing`, and `video_lookup`
/// events).
#[derive(Debug, Clone, Default, Serialize)]
pub struct FillState {
    pub running: bool,
    /// Films and series handled so far, of `total`.
    pub done: usize,
    pub total: usize,
    /// Of those, found and stored.
    pub found: usize,
    pub failed: usize,
    /// Ran to the end.
    pub finished: bool,
    pub cancelled: bool,
    /// Why the job stopped early.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The first failures (at most 50).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<FillFailure>,
}

#[derive(Default)]
pub struct Fill {
    state: Mutex<FillState>,
    cancel: AtomicBool,
}

impl Fill {
    pub fn state(&self) -> FillState {
        self.state.lock().unwrap().clone()
    }

    /// Mark the job as running; false if one already is.
    pub fn begin(&self) -> bool {
        let mut s = self.state.lock().unwrap();
        if s.running {
            return false;
        }
        *s = FillState { running: true, ..Default::default() };
        self.cancel.store(false, Ordering::SeqCst);
        true
    }

    pub fn update(&self, f: impl FnOnce(&mut FillState)) -> FillState {
        let mut s = self.state.lock().unwrap();
        f(&mut s);
        s.clone()
    }

    pub fn cancel(&self) {
        if self.state.lock().unwrap().running {
            self.cancel.store(true, Ordering::SeqCst);
        }
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
}

/// What the job looks up: videos with an IMDb ID and no details, one per
/// film or series (discs of a series share their details).
pub fn missing(all: Vec<Video>) -> Vec<Video> {
    let mut seen = BTreeSet::new();
    all.into_iter().filter(|v| v.imdb.is_some() && !v.has_details).filter(|v| seen.insert(series_key(v))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn langs(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| s.to_string()).collect()
    }

    fn item(ids: &[&str]) -> Value {
        Value::Array(
            ids.iter()
                .map(|id| json!({"mainsnak": {"datavalue": {"value": {"entity-type": "item", "id": id}}}}))
                .collect(),
        )
    }

    fn entity() -> Value {
        json!({"id": "Q152531",
         "labels": {"de": {"language": "de", "value": "Das Boot"}, "en": {"language": "en", "value": "Das Boot"}},
         "descriptions": {"en": {"language": "en", "value": "1981 film by Wolfgang Petersen"}},
         "claims": {
           "P57": item(&["Q57397"]),
           "P161": item(&["Q78736", "Q90142", "Q78736"]),
           "P136": item(&["Q369747"]),
           "P495": item(&["Q183"]),
           "P2047": [{"mainsnak": {"datavalue": {"value": {"amount": "+149", "unit": "http://www.wikidata.org/entity/Q7727"}}}},
                     {"mainsnak": {"datavalue": {"value": {"amount": "+12480", "unit": "http://www.wikidata.org/entity/Q11574"}}}}],
           "P577": [{"mainsnak": {"datavalue": {"value": {"time": "+1982-02-10T00:00:00Z", "precision": 11}}}},
                    {"mainsnak": {"datavalue": {"value": {"time": "+1981-09-17T00:00:00Z", "precision": 11}}}},
                    {"mainsnak": {"datavalue": {"value": {"time": "+1981-00-00T00:00:00Z", "precision": 9}}}}]
         },
         "sitelinks": {"dewiki": {"site": "dewiki", "title": "Das Boot (Film)"}, "enwiki": {"site": "enwiki", "title": "Das Boot"}}})
    }

    fn labels_answer() -> Value {
        json!({"entities": {
          "Q57397": {"labels": {"en": {"value": "Wolfgang Petersen"}}},
          "Q78736": {"labels": {"en": {"value": "Jürgen Prochnow"}}},
          "Q90142": {"labels": {"de": {"value": "Herbert Grönemeyer"}, "en": {"value": "Herbert Groenemeyer"}}},
          "Q369747": {"labels": {"de": {"value": "Kriegsfilm"}, "en": {"value": "war film"}}},
          "Q183": {"labels": {"de": {"value": "Deutschland"}}}}})
    }

    #[test]
    fn wikidata() {
        let e = entity();
        assert_eq!(search_hits(&json!({"query": {"search": [{"ns": 0, "title": "Q152531"}]}})), ["Q152531"]);
        assert!(search_hits(&json!({"query": {"search": []}})).is_empty());
        assert_eq!(references(&e), ["Q57397", "Q78736", "Q90142", "Q369747", "Q183"]);
        let labels = labels(&labels_answer(), &langs(&["de", "en"]));
        assert_eq!(labels["Q90142"], "Herbert Grönemeyer");
        let d = details("Q152531", &e, &labels, &langs(&["de", "en"]));
        assert_eq!(d.label.as_deref(), Some("Das Boot"));
        assert_eq!(d.description.as_deref(), Some("1981 film by Wolfgang Petersen"));
        assert_eq!(d.directors, ["Wolfgang Petersen"]);
        assert_eq!(d.cast, ["Jürgen Prochnow", "Herbert Grönemeyer"]);
        assert_eq!(d.genres, ["Kriegsfilm"]);
        assert_eq!(d.countries, ["Deutschland"]);
        assert_eq!(d.duration_min, Some(149));
        assert_eq!(d.release_date.as_deref(), Some("1981"));
        assert_eq!(sitelink(&e["sitelinks"], "de").as_deref(), Some("Das Boot (Film)"));
        assert_eq!(sitelink(&e["sitelinks"], "fr"), None);
        // Stored as the apps did: no source for Wikidata, no empty lists or nulls.
        let v = serde_json::to_value(&d).unwrap();
        assert_eq!(v["wikidata"], "Q152531");
        assert_eq!(v["language"], "de");
        assert!(v.get("source").is_none() && v.get("episodes").is_none() && v.get("summary").is_none());
        assert_eq!(serde_json::to_value(Details::empty("tvmaze")).unwrap(), json!({"source": "tvmaze"}));
    }

    #[test]
    fn running_time_in_seconds_or_hours() {
        let e = |amount: &str, unit: &str| json!({"claims": {"P2047": [{"mainsnak": {"datavalue": {"value": {"amount": amount, "unit": format!("http://www.wikidata.org/entity/{unit}")}}}}]}});
        let l = langs(&["en"]);
        assert_eq!(details("Q1", &e("+5370", "Q11574"), &HashMap::new(), &l).duration_min, Some(90));
        assert_eq!(details("Q1", &e("+1.5", "Q25235"), &HashMap::new(), &l).duration_min, Some(90));
        assert_eq!(details("Q1", &e("+90", "Q1"), &HashMap::new(), &l).duration_min, None);
    }

    #[test]
    fn poster() {
        let big = json!({"originalimage": {"source": "https://upload.wikimedia.org/a/Big.jpg", "width": 4000, "height": 6000},
                "thumbnail": {"source": "https://upload.wikimedia.org/a/320px-Big.jpg", "width": 320, "height": 480}});
        assert_eq!(poster_url(&big).as_deref(), Some("https://upload.wikimedia.org/a/320px-Big.jpg"));
        let ok = json!({"originalimage": {"source": "https://upload.wikimedia.org/a/Poster.jpg", "width": 260, "height": 400}});
        assert_eq!(poster_url(&ok).as_deref(), Some("https://upload.wikimedia.org/a/Poster.jpg"));
        assert_eq!(poster_url(&json!({"originalimage": {"source": "https://x/Logo.svg", "width": 200}})), None);
        assert_eq!(poster_url(&json!({"title": "No image"})), None);
    }

    #[test]
    fn title_search_hits() {
        let search =
            json!({"query": {"search": [{"title": "Q2"}, {"title": "Property:P1"}, {"title": "Q1"}, {"title": "Q3"}]}});
        assert_eq!(search_hits(&search), ["Q2", "Q1", "Q3"]);
        let imdb = |id: &str| json!({"mainsnak": {"datavalue": {"value": id}}});
        let entities = json!({"entities": {
          "Q1": {"labels": {"en": {"value": "Das Boot"}}, "descriptions": {"de": {"value": "Film von 1981"}},
                 "claims": {"P345": [imdb("tt0082096")], "P577": [{"mainsnak": {"datavalue": {"value": {"time": "+1982-02-10T00:00:00Z"}}}},
                                                                {"mainsnak": {"datavalue": {"value": {"time": "+1981-09-17T00:00:00Z"}}}}]}},
          "Q2": {"labels": {"de": {"value": "Das Boot (Serie)"}}, "claims": {"P345": [imdb("tt5830254")]}},
          "Q3": {"labels": {"en": {"value": "A person"}}, "claims": {"P345": [imdb("nm0000001")]}}
        }});
        let h = hits(&entities, &langs(&["Q2", "Q1", "Q3"]), &langs(&["de", "en"]));
        // Search order kept; names (nm…) left out.
        assert_eq!(h.iter().map(|h| h.qid.as_str()).collect::<Vec<_>>(), ["Q2", "Q1"]);
        assert_eq!(
            h[1],
            Hit {
                qid: "Q1".into(),
                imdb: "tt0082096".into(),
                label: "Das Boot".into(),
                description: Some("Film von 1981".into()),
                year: Some(1981)
            }
        );
        assert_eq!(h[0].year, None);
        assert_eq!(
            serde_json::to_value(&h[0]).unwrap(),
            json!({"qid": "Q2", "imdb": "tt5830254", "label": "Das Boot (Serie)"})
        );
    }

    #[test]
    fn year_and_language() {
        assert_eq!(strip_year("Das Boot 1981"), "Das Boot");
        assert_eq!(strip_year("Das Boot (1981)"), "Das Boot");
        assert_eq!(strip_year("2001"), "");
        assert_eq!(strip_year("Blade Runner 2049"), "Blade Runner");
        assert_eq!(strip_year("Ocean's 11"), "Ocean's 11");
        assert_eq!(strip_year("Room 1800"), "Room 1800");
        assert_eq!(language("de"), "de");
        assert_eq!(language("x.evil"), "en");
        assert_eq!(super::langs("en"), ["en"]);
        assert_eq!(super::langs("de"), ["de", "en"]);
    }

    /// Answers shaped like api.tvmaze.com's (shortened).
    #[test]
    fn tvmaze() {
        assert_eq!(show_id(&json!({"id": 43, "name": "Star Trek: Voyager"})), Some(43));
        let list = json!([
            {"id": 1, "name": "The 37's", "season": 2, "number": 1, "type": "regular", "airdate": "1995-08-28", "runtime": 60,
             "summary": "<p>The crew finds a <b>1936</b> truck &amp; Amelia Earhart.</p><p>Second part.</p>", "image": null},
            {"id": 2, "name": "Special", "season": 2, "number": null, "summary": null},
            {"id": 3, "name": "Initiations", "season": 2, "number": 2, "airdate": "", "runtime": null, "summary": ""}
        ]);
        assert_eq!(
            episodes(&list),
            [
                Episode {
                    season: 2,
                    number: 1,
                    name: Some("The 37's".into()),
                    summary: Some("The crew finds a 1936 truck & Amelia Earhart.\nSecond part.".into()),
                    airdate: Some("1995-08-28".into()),
                    runtime_min: Some(60)
                },
                Episode {
                    season: 2,
                    number: 2,
                    name: Some("Initiations".into()),
                    summary: None,
                    airdate: None,
                    runtime_min: None
                },
            ]
        );
        assert_eq!(plain_text("<p>a &lt;b&gt; c</p>"), "a <b> c");
        assert_eq!(plain_text("<P>one</P>\n <p>two<BR/>three<br >four</p>"), "one\ntwo\nthree\nfour");
        assert_eq!(
            serde_json::to_value(&episodes(&list)[1]).unwrap(),
            json!({"season": 2, "number": 2, "name": "Initiations"})
        );
    }

    /// A local HTTP server standing in for Wikidata, Wikipedia, TVmaze and
    /// the image host: answers by path and query (`BASE` in an answer
    /// becomes the server's address).
    fn serve(routes: Vec<(&'static str, &'static str, Vec<u8>)>) -> (String, std::sync::Arc<Mutex<Vec<String>>>) {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let me = base.clone();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(mut s) = s else { continue };
                let mut buf = vec![0u8; 8192];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let target = req.split_whitespace().nth(1).unwrap_or("").to_string();
                log.lock().unwrap().push(target.clone());
                let hit = routes.iter().find(|(p, q, _)| {
                    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
                    path == *p && query.contains(q)
                });
                let (status, body) = match hit {
                    Some((_, _, b)) => match std::str::from_utf8(b) {
                        Ok(t) => ("200 OK", t.replace("BASE", &me).into_bytes()),
                        Err(_) => ("200 OK", b.clone()),
                    },
                    None => ("404 Not Found", vec![]),
                };
                let _ = write!(s, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(&body);
            }
        });
        (base, seen)
    }

    fn sources(base: &str) -> Sources {
        Sources {
            wikidata: format!("{base}/w/api.php"),
            wikipedia: format!("{base}/{{lang}}/api"),
            tvmaze: format!("{base}/tvmaze"),
        }
    }

    #[test]
    fn lookup_from_local_server() {
        let jpeg = vec![0xff, 0xd8, 0xff, 0xe0, 1, 2, 3];
        let mut e = entity();
        e["id"] = "Q152531".into();
        let (base, seen) = serve(vec![
            ("/w/api.php", "srsearch=haswbstatement%3AP345%3Dtt0082096", br#"{"query": {"search": [{"title": "Q152531"}]}}"#.to_vec()),
            ("/w/api.php", "srsearch=haswbstatement%3AP345%3D", br#"{"query": {"search": []}}"#.to_vec()),
            (
                "/w/api.php",
                "ids=Q152531&props=labels%7Cdescriptions%7Cclaims%7Csitelinks",
                json!({"entities": {"Q152531": e}}).to_string().into_bytes(),
            ),
            ("/w/api.php", "action=wbgetentities&ids=Q57397", labels_answer().to_string().into_bytes()),
            (
                "/de/api/page/summary/Das%20Boot%20%28Film%29",
                "",
                br#"{"extract": "Ein U-Boot.", "content_urls": {"desktop": {"page": "https://de.wikipedia.org/wiki/Das_Boot_(Film)"}}}"#
                    .to_vec(),
            ),
            ("/en/api/page/summary/Das%20Boot", "", br#"{"extract": "A U-boat.", "originalimage": {"source": "BASE/poster.jpg", "width": 300}}"#.to_vec()),
            ("/poster.jpg", "", jpeg.clone()),
        ]);
        let src = sources(&base);
        let net = Net::new(&crate::config::DownloadsConfig::default());
        let l = Lookup::new(&net, src.clone());
        let (d, poster) = l.lookup("tt0082096", "de").unwrap();
        assert_eq!(d.summary.as_deref(), Some("Ein U-Boot."));
        assert_eq!(d.wikipedia_url.as_deref(), Some("https://de.wikipedia.org/wiki/Das_Boot_(Film)"));
        assert_eq!(d.language.as_deref(), Some("de"));
        assert_eq!(d.imdb.as_deref(), Some("tt0082096"));
        assert_eq!(d.cast, ["Jürgen Prochnow", "Herbert Grönemeyer"]);
        assert_eq!(poster, Some(jpeg));
        assert!(seen.lock().unwrap().iter().any(|t| t == "/en/api/page/summary/Das%20Boot"));
        assert!(matches!(l.lookup("tt0000001", "de"), Err(LookupError::NotFound(_))));
        assert!(l.image(&format!("{base}/nothing.jpg")).is_none());
        // Off: nothing is fetched.
        let off = Net::new(&crate::config::DownloadsConfig { enabled: false, ..Default::default() });
        assert!(matches!(Lookup::new(&off, src).lookup("tt0082096", "de"), Err(LookupError::Net(NetError::Disabled))));
    }

    #[test]
    fn episodes_from_local_server() {
        let (base, _) = serve(vec![
            ("/tvmaze/lookup/shows", "imdb=tt0112178", br#"{"id": 43}"#.to_vec()),
            (
                "/tvmaze/shows/43/episodes",
                "",
                br#"[{"season": 1, "number": 1, "name": "Caretaker"}, {"season": 2, "number": 1, "name": "The 37's"}]"#
                    .to_vec(),
            ),
        ]);
        let net = Net::new(&crate::config::DownloadsConfig::default());
        let l = Lookup::new(&net, sources(&base));
        let (id, eps) = l.episodes("tt0112178", &BTreeSet::from([2])).unwrap();
        assert_eq!((id, eps.len(), eps[0].name.as_deref()), (43, 1, Some("The 37's")));
        assert_eq!(l.episodes("tt0112178", &BTreeSet::new()).unwrap().1.len(), 2);
        assert!(matches!(l.episodes("tt0000001", &BTreeSet::new()), Err(LookupError::NotFound(_))));
        // Wikidata does not know it: the series' details come from TVmaze alone.
        assert!(matches!(l.lookup("tt0112178", "en"), Err(LookupError::Net(NetError::Failed(_)))));
    }

    #[test]
    fn title_search_from_local_server() {
        let imdb = json!({"mainsnak": {"datavalue": {"value": "tt0082096"}}});
        let (base, seen) = serve(vec![
            ("/w/api.php", "srsearch=Das%20Boot%20%281981%29%20", br#"{"query": {"search": []}}"#.to_vec()),
            (
                "/w/api.php",
                "srsearch=Das%20Boot%20haswbstatement",
                br#"{"query": {"search": [{"title": "Q1"}]}}"#.to_vec(),
            ),
            (
                "/w/api.php",
                "action=wbgetentities&ids=Q1&",
                json!({"entities": {"Q1": {"labels": {"en": {"value": "Das Boot"}}, "claims": {"P345": [imdb]}}}})
                    .to_string()
                    .into_bytes(),
            ),
        ]);
        let net = Net::new(&crate::config::DownloadsConfig::default());
        let l = Lookup::new(&net, sources(&base));
        let h = l.search(" Das Boot (1981) ", "en").unwrap();
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].imdb, "tt0082096");
        assert!(l.search("  ", "en").unwrap().is_empty());
        assert_eq!(seen.lock().unwrap().len(), 3, "searched with the year, then without");
    }

    /// The whole lookup, stored in the library as the apps stored it: a
    /// film with its poster, a series' episodes of the seasons on disc.
    #[test]
    fn fetch_and_store() {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let r = root.path();
        let show = |season: i32| {
            format!(
                "<show><title>Star Trek: Voyager</title><season>{season}</season><uniqueid type=\"imdb\">tt0112178</uniqueid></show>"
            )
        };
        for season in [1, 2] {
            std::fs::write(r.join(format!("Voyager-S{season}D1.mkv")), b"x").unwrap();
            std::fs::write(r.join(format!("Voyager-S{season}D1.nfo")), show(season)).unwrap();
        }
        std::fs::write(r.join("Boot.mkv"), b"x").unwrap();
        std::fs::write(
            r.join("Boot.nfo"),
            "<movie><title>Das Boot</title><uniqueid type=\"imdb\">tt0082096</uniqueid></movie>",
        )
        .unwrap();
        let meta = std::sync::Arc::new(crate::metadata::MetaStore::open(&state.path().join("metadata")).unwrap());
        let lib = VideoLibrary::open(r, state.path(), meta).unwrap();
        lib.scan().unwrap();
        let all = lib.list("").unwrap();
        assert_eq!(missing(all.clone()).len(), 2, "one film, one series");

        let mut e = entity();
        e["sitelinks"] = json!({"enwiki": {"title": "Das Boot"}});
        let (base, _) = serve(vec![
            (
                "/w/api.php",
                "srsearch=haswbstatement%3AP345%3Dtt0082096",
                br#"{"query": {"search": [{"title": "Q152531"}]}}"#.to_vec(),
            ),
            ("/w/api.php", "ids=Q152531&", json!({"entities": {"Q152531": e}}).to_string().into_bytes()),
            ("/w/api.php", "action=wbgetentities&ids=Q57397", labels_answer().to_string().into_bytes()),
            ("/w/api.php", "srsearch=haswbstatement", br#"{"query": {"search": []}}"#.to_vec()),
            (
                "/en/api/page/summary/Das%20Boot",
                "",
                br#"{"extract": "A U-boat.", "thumbnail": {"source": "BASE/p.png"}}"#.to_vec(),
            ),
            ("/p.png", "", b"\x89PNG\r\n".to_vec()),
            ("/tvmaze/lookup/shows", "imdb=tt0112178", br#"{"id": 43}"#.to_vec()),
            (
                "/tvmaze/shows/43/episodes",
                "",
                br#"[{"season": 1, "number": 1, "name": "Caretaker"}, {"season": 2, "number": 1, "name": "The 37's"},
                    {"season": 3, "number": 1, "name": "Basics, Part II"}]"#
                    .to_vec(),
            ),
        ]);
        let net = Net::new(&crate::config::DownloadsConfig::default());
        let boot = all.iter().find(|v| v.title == "Das Boot").unwrap();
        let st = fetch(&net, sources(&base), &lib, boot, "tt0082096", "en", true).unwrap();
        assert!(st.poster);
        assert_eq!(st.details["summary"], "A U-boat.");
        assert_eq!(st.details["imdb"], "tt0082096");
        assert_eq!(st.details["language"], "en");
        assert!(st.details["fetched"].is_i64() && st.details.get("source").is_none());
        let boot = lib.get(boot.id).unwrap().unwrap();
        assert!(boot.has_details && boot.has_poster);

        let disc = all.iter().find(|v| v.series).unwrap();
        let st = fetch(&net, sources(&base), &lib, disc, "tt0112178", "de", false).unwrap();
        assert!(!st.poster);
        let d = &st.details;
        assert_eq!(
            (d["source"].as_str(), d["tvmaze"].as_i64(), d["imdb"].as_str()),
            (Some("tvmaze"), Some(43), Some("tt0112178"))
        );
        let names: Vec<_> = d["episodes"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Caretaker", "The 37's"], "the seasons in the library");
        assert!(missing(lib.list("").unwrap()).is_empty());
        // Neither Wikidata nor TVmaze knows it.
        assert!(matches!(
            fetch(&net, sources(&base), &lib, disc, "tt0000001", "de", false),
            Err(LookupError::NotFound(_))
        ));
    }
}
