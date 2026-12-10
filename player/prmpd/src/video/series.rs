//! Which titles of a disc are episodes. TV series discs usually hold one
//! title per episode, often a "play all" title that strings them together,
//! and extras (trailers, logos, featurettes). A "play all" title plays
//! what two or more other titles play (known from the disc's structure:
//! Blu-ray clips, DVD cells; else guessed from the lengths). Episodes are
//! about as long as the season's episodes usually are: as the episode guide
//! says, as the discs of the season agree, or as this disc's long titles
//! are (`EpisodeLength`).

use super::dvd::{Segment, Title};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// The film on a film disc: the longest title.
    Main,
    Episode,
    PlayAll,
    Extra,
}

/// Lengths within this much count as equal.
fn close(a: u64, b: u64) -> bool {
    let tol = (a.max(b) / 50).max(3_000);
    a.abs_diff(b) <= tol
}

/// Longer than this: a looping or decoy playlist, not the film.
const MAX_FILM_MS: u64 = 5 * 3600 * 1000;

/// Titles this close to the longest one cannot be told apart by length.
const SAME_LENGTH_MS: u64 = 2_000;

/// The film on a film disc: the longest title that is not implausibly long.
/// Also says whether other titles are about as long (as on discs with
/// decoy playlists, or the film in several cuts): then only the user can
/// tell which is right.
pub fn main_title(lengths: &[Option<u64>]) -> (Option<usize>, bool) {
    let all: Vec<(usize, u64)> =
        lengths.iter().enumerate().filter_map(|(i, l)| l.filter(|&l| l > 0).map(|l| (i, l))).collect();
    let plausible: Vec<(usize, u64)> = all.iter().copied().filter(|&(_, l)| l <= MAX_FILM_MS).collect();
    let cand = if plausible.is_empty() { all } else { plausible };
    let Some(max) = cand.iter().map(|&(_, l)| l).max() else { return (None, false) };
    let near: Vec<usize> = cand.iter().filter(|&&(_, l)| max - l <= SAME_LENGTH_MS).map(|&(i, _)| i).collect();
    (near.first().copied(), near.len() > 1)
}

fn median(mut v: Vec<u64>) -> Option<u64> {
    if v.is_empty() {
        return None;
    }
    v.sort_unstable();
    Some(v[v.len() / 2])
}

/// Where the expected length of an episode comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LengthFrom {
    /// The discs of the season, in the range the episode guide's running
    /// time allows.
    Guide,
    /// The discs of the season agree (the typical length over them).
    Season,
    /// This disc alone.
    Disc,
}

/// How long the episodes of a season are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct EpisodeLength {
    pub typical_ms: u64,
    /// Shorter titles are extras.
    pub min_ms: u64,
    pub from: LengthFrom,
}

impl EpisodeLength {
    /// Double episodes are episodes too.
    fn fits(&self, l: u64) -> bool {
        l >= self.min_ms && l * 10 <= self.typical_ms * 22
    }
}

/// The lengths an episode guide's running time allows (TVmaze's `runtime`
/// in minutes, the length of the broadcast slot: an hour's slot holds 42
/// to 55 minutes of a series, a streamed episode may fill it).
pub fn guide_range(runtime_min: u32) -> (u64, u64) {
    let ms = runtime_min as u64 * 60_000;
    (ms * 6 / 10, ms * 11 / 10)
}

/// The episodes' length over the discs of a season (`typicals`: each
/// disc's typical length, `disc_length`) and the range the episode guide
/// allows. Robust to a disc that went wrong: the median.
pub fn season_length(typicals: &[u64], guide: Option<(u64, u64)>) -> Option<EpisodeLength> {
    let typical_ms = median(typicals.to_vec())?;
    let in_guide = guide.filter(|(lo, hi)| (*lo..=*hi).contains(&typical_ms));
    let from = match in_guide {
        Some(_) => LengthFrom::Guide,
        None if typicals.len() > 1 => LengthFrom::Season,
        None => LengthFrom::Disc,
    };
    // Episodes are rarely shorter than 60 % of the usual length.
    let min_ms = (typical_ms * 6 / 10).max(in_guide.map_or(0, |g| g.0));
    Some(EpisodeLength { typical_ms, min_ms, from })
}

/// How much of what `a` plays (in ms) `b` plays too.
fn shared_ms(a: &[Segment], b: &[Segment]) -> u64 {
    let mut total = 0;
    for sa in a {
        let len = sa.end.saturating_sub(sa.start);
        if len == 0 {
            continue;
        }
        let mut cuts: Vec<(u64, u64)> = b
            .iter()
            .filter(|sb| sb.src == sa.src)
            .map(|sb| (sb.start.max(sa.start), sb.end.min(sa.end)))
            .filter(|(s, e)| s < e)
            .collect();
        cuts.sort_unstable();
        let (mut covered, mut reach) = (0, sa.start);
        for (s, e) in cuts {
            let s = s.max(reach);
            if e > s {
                covered += e - s;
                reach = e;
            }
        }
        total += (sa.ms as u128 * covered as u128 / len as u128) as u64;
    }
    total
}

/// What a disc's titles are, before their lengths are compared with the
/// episodes' length: "play all" titles (candidates) and copies of earlier
/// titles.
struct Shape {
    play_all: Vec<bool>,
    copy: Vec<bool>,
}

fn shape(titles: &[Title]) -> Shape {
    let n = titles.len();
    let lengths: Vec<u64> = titles.iter().map(|t| t.length_ms.unwrap_or(0)).collect();
    let structured =
        lengths.iter().any(|l| *l > 0) && titles.iter().zip(&lengths).all(|(t, l)| *l == 0 || !t.segments.is_empty());
    if !structured {
        return Shape { play_all: play_all_by_length(&lengths), copy: vec![false; n] };
    }
    let ms: Vec<u64> = titles.iter().map(|t| t.segments.iter().map(|s| s.ms).sum()).collect();
    let shared = |a: usize, b: usize| shared_ms(&titles[a].segments, &titles[b].segments);
    // All that `p` plays is in `t`, which plays more.
    let inside = |p: usize, t: usize| p != t && ms[p] > 0 && ms[p] * 20 < ms[t] * 19 && shared(p, t) * 20 >= ms[p] * 19;
    let play_all: Vec<bool> = (0..n)
        .map(|t| {
            if ms[t] == 0 {
                return false;
            }
            let parts: Vec<usize> = (0..n).filter(|&p| inside(p, t)).collect();
            // The largest parts: not inside another part, each content once.
            let mut outer: Vec<usize> = Vec::new();
            for &p in &parts {
                let in_other = parts.iter().any(|&q| q != p && ms[q] > ms[p] && inside(p, q));
                let again = outer.iter().any(|&q| shared(p, q) * 20 >= ms[p] * 19 && shared(q, p) * 20 >= ms[q] * 19);
                if !in_other && !again {
                    outer.push(p);
                }
            }
            let largest = outer.iter().map(|&p| ms[p]).max().unwrap_or(0);
            let segments: Vec<Segment> = outer.iter().flat_map(|&p| titles[p].segments.iter().copied()).collect();
            // Two or more titles, none most of it (an episode with an extra
            // after it is no "play all"), and together nearly all of it.
            outer.len() >= 2 && largest * 10 <= ms[t] * 7 && shared_ms(&titles[t].segments, &segments) * 5 >= ms[t] * 4
        })
        .collect();
    // Another version of an earlier title (seamless branching: other
    // effects, credits or language) plays mostly the same.
    let mut copy = vec![false; n];
    for i in 0..n {
        if play_all[i] || ms[i] == 0 {
            continue;
        }
        copy[i] = (0..i).any(|j| {
            !play_all[j] && !copy[j] && ms[j] > 0 && shared(i, j).min(shared(j, i)) * 100 >= ms[i].max(ms[j]) * 85
        });
    }
    Shape { play_all, copy }
}

/// Without the disc's structure: a "play all" title is as long as a run of
/// at least two consecutive other titles of similar length (double
/// episodes allowed), clearly longer than each of them, and of a kind: if
/// other titles are about as long, they are episodes and the run adding up
/// to them (extras, perhaps) a coincidence.
fn play_all_by_length(lengths: &[u64]) -> Vec<bool> {
    let n = lengths.len();
    (0..n)
        .map(|t| {
            let target = lengths[t];
            if target == 0 || (0..n).any(|j| j != t && lengths[j] > 0 && lengths[j].abs_diff(target) * 10 <= target) {
                return false;
            }
            (0..n).any(|start| {
                let (mut sum, mut count, mut big, mut small) = (0, 0, 0, u64::MAX);
                for (i, &l) in lengths.iter().enumerate().skip(start) {
                    if i == t {
                        break;
                    }
                    if l == 0 {
                        continue;
                    }
                    sum += l;
                    count += 1;
                    big = big.max(l);
                    small = small.min(l);
                    if count >= 2 && close(sum, target) && target * 10 >= big * 18 && big * 10 <= small * 22 {
                        return true;
                    }
                    if sum > target + target / 20 {
                        break;
                    }
                }
                false
            })
        })
        .collect()
}

/// The typical length of the episodes on a disc: the median of its long
/// titles (at least 40 % of the longest), not counting "play all" titles
/// and copies; with the episode guide's range (`guide_range`), of the
/// titles in it if there are any.
pub fn disc_length(titles: &[Title], guide: Option<(u64, u64)>) -> Option<u64> {
    typical(titles, &shape(titles), guide)
}

fn typical(titles: &[Title], s: &Shape, guide: Option<(u64, u64)>) -> Option<u64> {
    let rest: Vec<u64> = titles
        .iter()
        .enumerate()
        .filter(|(i, _)| !s.play_all[*i] && !s.copy[*i])
        .filter_map(|(_, t)| t.length_ms.filter(|l| *l > 0))
        .collect();
    if let Some((lo, hi)) = guide {
        if let Some(m) = median(rest.iter().copied().filter(|l| (lo..=hi).contains(l)).collect()) {
            return Some(m);
        }
    }
    let longest = rest.iter().copied().max()?;
    median(rest.into_iter().filter(|&l| l * 5 >= longest * 2).collect())
}

/// Roles of titles with the given lengths (in disc order), for a disc of a
/// series (`series`) or of a film.
#[cfg(test)]
pub fn classify(lengths: &[Option<u64>], series: bool) -> Vec<Role> {
    let titles: Vec<Title> = lengths
        .iter()
        .enumerate()
        .map(|(i, l)| Title { id: i as i64, length_ms: *l, chapters: 0, segments: Vec::new() })
        .collect();
    classify_titles(&titles, series, true, None)
}

/// Roles of the titles of a disc (in disc order). `same_length_extra`: a
/// title exactly as long as an earlier one is a duplicate (DVD title sets),
/// not another episode (Blu-ray playlists are told apart by their clips).
/// `expect`: the season's episode length (`season_length`); else this
/// disc's alone.
pub fn classify_titles(
    titles: &[Title],
    series: bool,
    same_length_extra: bool,
    expect: Option<EpisodeLength>,
) -> Vec<Role> {
    let n = titles.len();
    let lengths: Vec<Option<u64>> = titles.iter().map(|t| t.length_ms).collect();
    let mut roles = vec![Role::Extra; n];
    let max = lengths.iter().flatten().copied().max().unwrap_or(0);
    if max == 0 {
        return roles;
    }
    if !series {
        if let (Some(i), _) = main_title(&lengths) {
            roles[i] = Role::Main;
        }
        return roles;
    }
    let s = shape(titles);
    let len = |i: usize| lengths[i].unwrap_or(0);
    let expect = expect.or_else(|| season_length(&typical(titles, &s, None).into_iter().collect::<Vec<_>>(), None));
    for (i, role) in roles.iter_mut().enumerate() {
        // A "play all" is longer than an episode and a half: else it is an
        // episode whose parts are titles of their own as well.
        if s.play_all[i] && expect.is_none_or(|e| len(i) * 2 > e.typical_ms * 3) {
            *role = Role::PlayAll;
        }
    }
    let Some(e) = expect else { return roles };
    // Episodes: about as long as the season's (double episodes count too).
    // Exact duplicates (same length and position in another title set)
    // are extras.
    let mut seen: Vec<u64> = Vec::new();
    for (i, role) in roles.iter_mut().enumerate() {
        let l = len(i);
        if *role == Role::PlayAll || s.copy[i] || l == 0 || !e.fits(l) {
            continue;
        }
        if same_length_extra && seen.contains(&l) {
            continue;
        }
        seen.push(l);
        *role = Role::Episode;
    }
    roles
}

#[cfg(test)]
mod tests {
    use super::*;
    use Role::*;

    fn min(m: f64) -> Option<u64> {
        Some((m * 60_000.0) as u64)
    }

    #[test]
    fn film_main_title() {
        // Extras and the film.
        let l = [min(2.0), min(118.0), min(12.0)];
        assert_eq!(main_title(&l), (Some(1), false));
        assert_eq!(classify(&l, false), [Extra, Main, Extra]);
        // A looping 11-hour playlist is not the film.
        let l = [min(660.0), min(101.0), min(3.0)];
        assert_eq!(main_title(&l), (Some(1), false));
        // Decoy playlists of (nearly) the same length: ambiguous.
        let l = [min(1.0), min(132.0), min(132.01), min(131.99), min(95.0)];
        assert_eq!(main_title(&l), (Some(1), true));
        // Only one title, however long; nothing known.
        assert_eq!(main_title(&[min(400.0)]), (Some(0), false));
        assert_eq!(main_title(&[None]), (None, false));
    }

    #[test]
    fn series_disc() {
        // Play all, four episodes, a trailer, a menu loop.
        let l = [min(176.5), min(44.1), min(43.8), min(45.0), min(43.6), min(2.1), min(0.3)];
        assert_eq!(classify(&l, true), [PlayAll, Episode, Episode, Episode, Episode, Extra, Extra]);
        // The play-all title at the end, a double episode, no lengths for one title.
        let l = [min(44.0), min(88.5), min(43.0), None, min(175.5)];
        assert_eq!(classify(&l, true), [Episode, Episode, Episode, Extra, PlayAll]);
        // A featurette of 20 minutes among 45-minute episodes.
        let l = [min(45.0), min(46.0), min(20.0), min(44.0)];
        assert_eq!(classify(&l, true), [Episode, Episode, Extra, Episode]);
        // The same episode twice (another angle): once.
        let l = [min(45.0), min(46.0), min(46.0)];
        assert_eq!(classify(&l, true), [Episode, Episode, Extra]);
        // Short episodes (a sitcom) with a play-all title.
        let l = [min(22.0), min(21.5), min(22.2), min(65.7)];
        assert_eq!(classify(&l, true), [Episode, Episode, Episode, PlayAll]);
        assert_eq!(classify(&[None, None], true), [Extra, Extra]);
    }

    /// A title playing pieces of clips: (clip, from, to) in minutes.
    fn played(id: i64, pieces: &[(u64, f64, f64)]) -> Title {
        let ms = |m: f64| (m * 60_000.0) as u64;
        let segments: Vec<Segment> =
            pieces.iter().map(|&(src, a, b)| Segment { src, start: ms(a), end: ms(b), ms: ms(b) - ms(a) }).collect();
        Title { id, length_ms: Some(segments.iter().map(|s| s.ms).sum()), chapters: 0, segments }
    }

    fn roles(titles: &[Title], expect: Option<EpisodeLength>) -> Vec<Role> {
        classify_titles(titles, true, false, expect)
    }

    /// As on the first season's fifth Blu-ray of an old series: four
    /// episodes of about 50 minutes, "play all", and two extras that add
    /// up to an episode's length (which once made the episodes "play all").
    fn fifty_minutes() -> Vec<Title> {
        let eps = [50.2, 50.4, 50.7, 49.9];
        let mut t = vec![played(0, &eps.iter().enumerate().map(|(i, &m)| (i as u64 + 1, 0.0, m)).collect::<Vec<_>>())];
        t.extend(eps.iter().enumerate().map(|(i, &m)| played(i as i64 + 1, &[(i as u64 + 1, 0.0, m)])));
        t.push(played(5, &[(5, 0.0, 24.8)]));
        t.push(played(6, &[(6, 0.0, 25.5)]));
        t
    }

    #[test]
    fn play_all_by_structure() {
        use crate::video::series::LengthFrom::*;
        let t = fifty_minutes();
        let want = [PlayAll, Episode, Episode, Episode, Episode, Extra, Extra];
        assert_eq!(roles(&t, None), want);
        // By the lengths alone (titles from mpv) too: the 50-minute titles
        // are four, so they are not "play all".
        let lengths: Vec<_> = t.iter().map(|t| t.length_ms).collect();
        assert_eq!(classify(&lengths, true), want);
        // With the episode guide (an hour's slot) and other discs.
        let guide = Some(guide_range(60));
        let typical = disc_length(&t, guide).unwrap();
        assert_eq!(typical, 50 * 60_000 + 24_000);
        let e = season_length(&[typical, 51 * 60_000, 20 * 60_000], guide).unwrap();
        assert_eq!((e.typical_ms, e.min_ms, e.from), (typical, 36 * 60_000, Guide));
        assert_eq!(roles(&t, Some(e)), want);

        // One big clip, episodes as parts of it; the "play all" at the end,
        // a recap before each episode only in "play all".
        let t = vec![
            played(1, &[(1, 1.0, 45.0)]),
            played(2, &[(1, 46.0, 90.5)]),
            played(3, &[(1, 91.0, 134.0)]),
            played(4, &[(1, 0.0, 134.0)]),
            played(5, &[(2, 0.0, 12.0)]),
        ];
        assert_eq!(roles(&t, None), [Episode, Episode, Episode, PlayAll, Extra]);
        // A double episode among them, and an episode with the next one's
        // preview (no "play all": the episode is most of it).
        let t = vec![
            played(0, &[(1, 0.0, 44.0), (2, 0.0, 88.0), (3, 0.0, 45.0)]),
            played(1, &[(1, 0.0, 44.0)]),
            played(2, &[(2, 0.0, 88.0)]),
            played(3, &[(3, 0.0, 45.0), (4, 0.0, 1.0)]),
            played(4, &[(3, 0.0, 45.0)]),
            played(5, &[(4, 0.0, 1.0)]),
        ];
        assert_eq!(roles(&t, None), [PlayAll, Episode, Episode, Episode, Extra, Extra]);
    }

    #[test]
    fn episode_length() {
        use crate::video::series::LengthFrom::*;
        let min = 60_000;
        // One disc that went wrong does not decide.
        let e = season_length(&[44 * min, 45 * min, 20 * min, 44 * min], None).unwrap();
        assert_eq!((e.typical_ms, e.min_ms, e.from), (44 * min, 44 * min * 6 / 10, Season));
        assert_eq!(season_length(&[50 * min, 22 * min], None).unwrap().typical_ms, 50 * min);
        assert_eq!(season_length(&[50 * min], Some(guide_range(30))).unwrap().from, Disc);
        assert_eq!(season_length(&[], None), None);
        // The guide picks which of the disc's long titles are episodes.
        let t: Vec<Title> = [22.0, 23.0, 21.0, 45.0, 46.0]
            .iter()
            .enumerate()
            .map(|(i, &m)| played(i as i64, &[(i as u64, 0.0, m)]))
            .collect();
        assert_eq!(disc_length(&t, None), Some(23 * min));
        assert_eq!(disc_length(&t, Some(guide_range(60))), Some(46 * min));
        // A disc of extras only, in a season of 50-minute episodes.
        let t: Vec<Title> =
            [12.0, 8.0, 25.0, 3.0].iter().enumerate().map(|(i, &m)| played(i as i64, &[(i as u64, 0.0, m)])).collect();
        let e = season_length(&[50 * min, 50 * min], None);
        assert_eq!(roles(&t, e), [Extra, Extra, Extra, Extra]);
        // An episode whose two halves are titles as well: with the
        // season's length it is an episode, the halves extras.
        let t = vec![
            played(0, &[(1, 0.0, 24.0), (2, 0.0, 25.0)]),
            played(1, &[(1, 0.0, 24.0)]),
            played(2, &[(2, 0.0, 25.0)]),
        ];
        assert_eq!(roles(&t, e), [Episode, Extra, Extra]);
    }

    #[test]
    fn versions_of_an_episode() {
        // Seamless branching: the same episode with other effects shots.
        let t = vec![
            played(1, &[(1, 0.0, 20.0), (2, 0.0, 0.5), (1, 20.5, 50.0)]),
            played(2, &[(1, 0.0, 20.0), (3, 0.0, 0.5), (1, 20.5, 50.0)]),
            played(3, &[(4, 0.0, 49.0)]),
        ];
        assert_eq!(roles(&t, None), [Episode, Extra, Episode]);
    }

    #[test]
    fn dvd_play_all_pgc() {
        use crate::video::dvd::{TestPgc, test_image_cells, test_time};
        // PGC 1 plays the cells of PGCs 2 to 4 (three episodes), PGC 5 is
        // an extra; title 5 plays PGC 3 again (another title set entry).
        let min = 60_000;
        let ep = [44 * min, 45 * min + 30_000, 43 * min];
        let cells = [(0, 999), (1000, 2999), (3000, 4499)];
        let all: Vec<_> = ep.iter().zip(cells).map(|(&ms, (a, b))| (test_time(ms), a, b)).collect();
        let mut pgcs: Vec<TestPgc> = vec![(test_time(ep.iter().sum()), all.clone())];
        pgcs.extend(all.iter().map(|c| (c.0, vec![*c])));
        pgcs.push((test_time(23 * min), vec![(test_time(23 * min), 5000, 5999)]));
        let img = test_image_cells(&[&[1], &[2], &[3], &[4], &[5], &[3]], &pgcs);
        let t = crate::video::dvd::titles(&mut std::io::Cursor::new(img)).unwrap();
        assert_eq!(classify_titles(&t, true, true, None), [PlayAll, Episode, Episode, Episode, Extra, Extra]);
    }

    #[test]
    fn film_disc() {
        let l = [min(2.0), min(121.0), min(15.0)];
        assert_eq!(classify(&l, false), [Extra, Main, Extra]);
    }
}
