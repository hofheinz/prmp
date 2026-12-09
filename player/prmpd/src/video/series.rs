//! Which titles of a disc are episodes. TV series discs usually hold one
//! title per episode, often a "play all" title that strings them together,
//! and short extras (trailers, logos, featurettes). Episodes are about
//! equally long; a "play all" title is as long as a run of consecutive
//! other titles, and clearly longer than each of them.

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

/// Roles of titles with the given lengths (in disc order), for a disc of a
/// series (`series`) or of a film.
#[cfg(test)]
pub fn classify(lengths: &[Option<u64>], series: bool) -> Vec<Role> {
    classify_titles(lengths, series, true)
}

/// As `classify`; `same_length_extra`: a title exactly as long as an
/// earlier one is a duplicate (DVD title sets), not another episode (Blu-ray
/// playlists are told apart by their clips instead).
pub fn classify_titles(lengths: &[Option<u64>], series: bool, same_length_extra: bool) -> Vec<Role> {
    let n = lengths.len();
    let mut roles = vec![Role::Extra; n];
    let max = lengths.iter().flatten().copied().max().unwrap_or(0);
    if max == 0 {
        return roles;
    }
    if !series {
        if let (Some(i), _) = main_title(lengths) {
            roles[i] = Role::Main;
        }
        return roles;
    }
    // "Play all": as long as a run of at least two consecutive other titles.
    let len = |i: usize| lengths[i].unwrap_or(0);
    for (t, role) in roles.iter_mut().enumerate() {
        let target = len(t);
        if target == 0 {
            continue;
        }
        let found = (0..n).any(|start| {
            let (mut sum, mut count, mut biggest) = (0, 0, 0);
            for i in start..n {
                if i == t {
                    break;
                }
                sum += len(i);
                count += 1;
                biggest = biggest.max(len(i));
                // Clearly longer than each part: not an episode plus an extra.
                if count >= 2 && close(sum, target) && target * 10 >= biggest * 18 {
                    return true;
                }
                if sum > target + target / 20 {
                    break;
                }
            }
            false
        });
        if found {
            *role = Role::PlayAll;
        }
    }
    // Episodes: around the typical length of the long titles; double
    // episodes count too. Exact duplicates (same length and position in
    // another title set) are extras.
    let rest: Vec<usize> = (0..n).filter(|&i| roles[i] != Role::PlayAll && len(i) > 0).collect();
    let longest = rest.iter().map(|&i| len(i)).max().unwrap_or(0);
    let Some(m) = median(rest.iter().map(|&i| len(i)).filter(|&l| l * 5 >= longest * 2).collect()) else {
        return roles;
    };
    let mut seen: Vec<u64> = Vec::new();
    for &i in &rest {
        let l = len(i);
        if l * 2 >= m && l * 10 <= m * 22 {
            if same_length_extra && seen.contains(&l) {
                continue;
            }
            seen.push(l);
            roles[i] = Role::Episode;
        }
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

    #[test]
    fn film_disc() {
        let l = [min(2.0), min(121.0), min(15.0)];
        assert_eq!(classify(&l, false), [Extra, Main, Extra]);
    }
}
