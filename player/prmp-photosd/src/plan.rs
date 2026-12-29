//! What is to be done so that the copy on the player is like the library.
//!
//! Files are compared by their path, size and time of change, as rsync does.
//! Nothing is kept about what was done before, so nothing can be wrong about
//! it: each time, both sides are looked at.

use prmp_photos::library::Found;
use prmp_serve::photos::copies::{Move, is_album};
use std::collections::{HashMap, HashSet};

/// The player's disk may keep only every second second (exFAT).
const APART: i64 = 2;
/// More files than this, and more than [`MANY_OF`] says, do not go from the
/// copy without a question.
const MANY: usize = 20;
/// One in so many.
const MANY_OF: usize = 10;

/// What is to be done, in this order.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Files that moved in the library.
    pub moves: Vec<Move>,
    /// Files that are no longer in it.
    pub remove: Vec<String>,
    /// New files, and new versions; album files first, then the latest.
    pub send: Vec<Found>,
}

/// Whether two files are the same, as far as can be seen from outside.
pub fn same(a: &Found, b: &Found) -> bool {
    a.bytes == b.bytes && (a.modified - b.modified).abs() <= APART
}

fn name(file: &str) -> &str {
    file.rsplit('/').next().unwrap_or(file)
}

/// Compare the library (`here`) with its copy (`there`). `print` gives the
/// fingerprint of a file of the library, or none if it cannot be read.
pub fn plan(here: &[Found], there: &[Found], print: impl Fn(&str) -> Option<String>) -> Plan {
    let copy: HashMap<&str, &Found> = there.iter().map(|f| (f.file.as_str(), f)).collect();
    let files: HashSet<&str> = here.iter().map(|f| f.file.as_str()).collect();
    let mut gone: Vec<&Found> = there.iter().filter(|f| !files.contains(f.file.as_str())).collect();
    gone.sort_by(|a, b| a.file.cmp(&b.file));
    // Those that may have moved, by their size.
    let mut by_size: HashMap<i64, Vec<&Found>> = HashMap::new();
    for f in gone.iter().filter(|f| !is_album(&f.file)) {
        by_size.entry(f.bytes).or_default().push(f);
    }
    let mut p = Plan::default();
    let mut moved: HashSet<&str> = HashSet::new();
    for f in here {
        if let Some(c) = copy.get(f.file.as_str()) {
            if !same(f, c) {
                p.send.push(f.clone());
            }
            continue;
        }
        let before = by_size.get(&f.bytes).into_iter().flatten();
        let before = before.filter(|c| same(f, c) && !moved.contains(c.file.as_str()) && !is_album(&f.file));
        // Two of the same size and time: rather the one with this name.
        let before = before.max_by_key(|c| (name(&c.file) == name(&f.file), std::cmp::Reverse(&c.file)));
        match before.and_then(|c| Some((c, print(&f.file)?))) {
            Some((c, fingerprint)) => {
                moved.insert(&c.file);
                p.moves.push(Move { from: c.file.clone(), to: f.file.clone(), fingerprint });
            }
            None => p.send.push(f.clone()),
        }
    }
    p.remove = gone.iter().filter(|f| !moved.contains(f.file.as_str())).map(|f| f.file.clone()).collect();
    p.send.sort_by(|a, b| {
        let key = |f: &Found| (!is_album(&f.file), std::cmp::Reverse(f.modified));
        key(a).cmp(&key(b)).then_with(|| a.file.cmp(&b.file))
    });
    p
}

/// Whether so many files may go from a copy of `all` without a question:
/// then most likely a disk is not there, or a folder was moved out of the
/// library by mistake.
pub fn is_many(remove: usize, all: usize, here: usize) -> bool {
    remove > 0 && (here == 0 || (remove > MANY && remove * MANY_OF > all))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(file: &str, bytes: i64, modified: i64) -> Found {
        Found { file: file.into(), bytes, modified }
    }

    fn sent(p: &Plan) -> Vec<&str> {
        p.send.iter().map(|f| f.file.as_str()).collect()
    }

    #[test]
    fn new_changed_and_gone() {
        let here = [f("a.jpg", 1, 10), f("b.jpg", 2, 20), f("c.jpg", 3, 31), f("Albums/x.toml", 9, 1)];
        let there = [f("b.jpg", 2, 90), f("c.jpg", 3, 30), f("d.jpg", 4, 40)];
        let p = plan(&here, &there, |_| None);
        // An album first, then the latest; c is the same but for a second.
        assert_eq!(sent(&p), ["Albums/x.toml", "b.jpg", "a.jpg"]);
        assert_eq!((p.remove.as_slice(), p.moves.len()), (&["d.jpg".to_string()][..], 0));
        assert_eq!(plan(&here, &here, |_| panic!("nothing to look at")), Plan::default());
    }

    #[test]
    fn moved_files_are_not_sent_again() {
        let there = [f("New/1.jpg", 5, 50), f("New/2.jpg", 5, 50), f("Albums/a.toml", 7, 70), f("x.jpg", 6, 60)];
        // The folder has another name now, and x was changed on the way.
        let here = [f("Sea/1.jpg", 5, 50), f("Sea/2.jpg", 5, 50), f("Albums/b.toml", 7, 70), f("y.jpg", 6, 99)];
        let p = plan(&here, &there, |f| Some(format!("print of {f}")));
        let moves: Vec<_> = p.moves.iter().map(|m| (m.from.as_str(), m.to.as_str())).collect();
        assert_eq!(moves, [("New/1.jpg", "Sea/1.jpg"), ("New/2.jpg", "Sea/2.jpg")]);
        assert_eq!(p.moves[0].fingerprint, "print of Sea/1.jpg");
        assert_eq!(
            (sent(&p), p.remove.as_slice()),
            (vec!["Albums/b.toml", "y.jpg"], &["Albums/a.toml".into(), "x.jpg".into()][..])
        );
        // One that cannot be read is sent, which says why it cannot.
        assert_eq!(plan(&here[..1], &there[..1], |_| None).moves, []);
        // A copy of a photo that stays is new.
        let p = plan(&[f("a.jpg", 5, 50), f("b.jpg", 5, 50)], &[f("a.jpg", 5, 50)], |_| Some("p".into()));
        assert_eq!((sent(&p), p.moves.len()), (vec!["b.jpg"], 0));
    }

    #[test]
    fn many_at_once_are_asked_about() {
        assert!(!is_many(0, 100, 0) && !is_many(5, 10, 5) && !is_many(20, 100, 80) && !is_many(90, 1000, 910));
        assert!(is_many(21, 100, 79) && is_many(500, 1000, 500));
        // Nothing left: whatever the number.
        assert!(is_many(1, 1, 0));
    }
}
