//! What the player's place lets it play: many of the broadcasters' videos
//! are sent only to their own country, or to those that share the language.
//! Nothing in a programme's description says so reliably, so the player
//! asks for the first byte of the video itself, as mpv would, and takes the
//! answer for what it is. Nothing is done about a refusal; the lists only
//! say it beforehand.

use crate::mediathek::fetchable;
use crate::net::Net;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// Asked at the same time.
const AT_ONCE: usize = 12;
/// An answer counts for this long: the player stays where it is.
const KEEP: Duration = Duration::from_secs(3 * 3600);
const KEPT: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Plays,
    /// The server refuses it here.
    NotHere,
    /// There is no such video (any more).
    Gone,
}

/// What an HTTP status says of it; `None`: nothing.
fn verdict(status: u16) -> Option<Verdict> {
    match status {
        200..300 => Some(Verdict::Plays),
        403 | 451 => Some(Verdict::NotHere),
        404 | 410 => Some(Verdict::Gone),
        _ => None,
    }
}

pub struct Reach {
    net: Net,
    known: Mutex<HashMap<String, (Verdict, Instant)>>,
}

impl Reach {
    pub fn new() -> Reach {
        Reach { net: Net::new(&crate::config::DownloadsConfig::default()), known: Mutex::default() }
    }

    /// What is known of each of `urls`, asked now as far as it is not yet
    /// and the answers come `within` this time.
    pub fn of(&self, urls: &[&str], within: Duration) -> Vec<Option<Verdict>> {
        let known = |u: &str| self.known.lock().unwrap().get(u).filter(|k| k.1.elapsed() < KEEP).map(|k| k.0);
        let mut ask: Vec<&str> = urls.iter().copied().filter(|u| fetchable(u) && known(u).is_none()).collect();
        ask.sort_unstable();
        ask.dedup();
        let until = Instant::now() + within;
        let next = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..AT_ONCE.min(ask.len()) {
                s.spawn(|| {
                    while let Some(url) = ask.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let left = until.saturating_duration_since(Instant::now());
                        if left.is_zero() {
                            return;
                        }
                        let said = self.net.first_byte(url, left).ok().and_then(verdict);
                        if let Some(v) = said {
                            self.keep(url, v);
                        }
                    }
                });
            }
        });
        urls.iter().map(|u| known(u)).collect()
    }

    fn keep(&self, url: &str, v: Verdict) {
        let mut k = self.known.lock().unwrap();
        if k.len() >= KEPT {
            k.retain(|_, (_, t)| t.elapsed() < KEEP / 4);
        }
        if k.len() < KEPT {
            k.insert(url.to_string(), (v, Instant::now()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_status_says() {
        assert_eq!([200, 206].map(verdict), [Some(Verdict::Plays); 2]);
        assert_eq!([403, 451].map(verdict), [Some(Verdict::NotHere); 2]);
        assert_eq!([404, 410].map(verdict), [Some(Verdict::Gone); 2]);
        // A server in trouble, or one that wants something else, says
        // nothing of the place.
        assert_eq!([302, 400, 401, 429, 500, 503].map(verdict), [None; 6]);
    }

    #[test]
    fn known_answers_are_not_asked_for_again() {
        let r = Reach::new();
        r.keep("https://a.example.org/de/1.mp4", Verdict::NotHere);
        r.keep("https://a.example.org/2.mp4", Verdict::Plays);
        let t = Instant::now();
        // The third is no address to ask at.
        let urls = ["https://a.example.org/2.mp4", "https://a.example.org/de/1.mp4", "http://192.168.1.1/3.mp4"];
        assert_eq!(r.of(&urls, Duration::from_secs(5)), [Some(Verdict::Plays), Some(Verdict::NotHere), None]);
        assert!(t.elapsed() < Duration::from_secs(1));
        for i in 0..KEPT + 10 {
            r.keep(&format!("https://a.example.org/{i}"), Verdict::Plays);
        }
        assert!(r.known.lock().unwrap().len() <= KEPT);
    }
}
