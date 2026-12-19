//! Lyrics that come with the music: an `.lrc` file next to the track, or a
//! lyrics tag in the audio file.

use crate::{Library, Result};
use serde::Serialize;
use std::io::Read;
use std::path::Path;

/// Lyrics found in the library.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Lyrics {
    /// Plain text, or LRC (`[mm:ss.xx]` time tags) if `synced`.
    pub text: String,
    /// Whether `text` is LRC (see [`is_lrc`]).
    pub synced: bool,
    /// "file" (`.lrc` next to the track) or "tag".
    pub source: &'static str,
}

const MAX_LRC: u64 = 256 * 1024;
const TAG_KEYS: [&str; 4] = ["LYRICS", "SYNCEDLYRICS", "UNSYNCEDLYRICS", "UNSYNCED LYRICS"];

/// Does the text carry LRC time tags (`[mm:ss]` or `[mm:ss.xx]` at a line start)?
pub fn is_lrc(text: &str) -> bool {
    text.lines().filter(|l| has_time_tag(l.trim_start())).take(2).count() >= 2
}

fn has_time_tag(l: &str) -> bool {
    let b = l.as_bytes();
    let Some(close) = l.find(']') else { return false };
    if b.first() != Some(&b'[') || close < 5 {
        return false;
    }
    let inner = &l[1..close];
    let (m, s) = match inner.split_once(':') {
        Some(x) => x,
        None => return false,
    };
    !m.is_empty()
        && m.bytes().all(|c| c.is_ascii_digit())
        && s.split(['.', ':']).all(|p| !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit()))
}

fn clean(text: &str) -> Option<String> {
    let t = text.replace("\r\n", "\n").replace('\r', "\n");
    let t = t.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn sidecar(audio: &Path) -> Option<String> {
    let lrc = audio.with_extension("lrc");
    let f = std::fs::File::open(&lrc).ok()?;
    let mut s = String::new();
    f.take(MAX_LRC).read_to_string(&mut s).ok()?;
    clean(s.trim_start_matches('\u{feff}'))
}

impl Library {
    /// Lyrics for a track from the library itself, if any. A `.lrc` file
    /// wins over tags; synced tag lyrics win over plain ones.
    pub fn lyrics(&self, id: i64) -> Result<Option<Lyrics>> {
        let src = self.track_source(id)?;
        let whole = src.seg_start == 0 && src.seg_end.is_none();
        // An .lrc next to a disc image or book would not fit one track.
        if let Some(text) = whole.then(|| sidecar(&src.file)).flatten() {
            let synced = is_lrc(&text);
            return Ok(Some(Lyrics { text, synced, source: "file" }));
        }
        let mut found: Vec<String> = Vec::new();
        if whole {
            // From the file itself: the index keeps only short tag values.
            let Ok(info) = prmp_media::probe(&src.file) else { return Ok(None) };
            for key in TAG_KEYS {
                found.extend(info.tags.get_all(key).filter_map(clean));
            }
        } else {
            for (k, v) in self.track_tags(id)? {
                if TAG_KEYS.contains(&k.as_str()) {
                    found.extend(clean(&v));
                }
            }
        }
        let best = found.iter().find(|t| is_lrc(t)).or(found.first()).cloned();
        Ok(best.map(|text| Lyrics { synced: is_lrc(&text), text, source: "tag" }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_lrc() {
        assert!(is_lrc("[ti:Song]\n[00:01.00]One\n[00:05.50]Two"));
        assert!(is_lrc("[01:02]a\n[1:03.123]b"));
        assert!(!is_lrc("Just words\n[Chorus]\nMore words"));
        assert!(!is_lrc("[00:01.00] only one line"));
    }
}
