//! CUE sheets: one audio file per disc, with the track boundaries and
//! titles in a `.cue` file next to it (or in a `CUESHEET` tag).

/// A parsed CUE sheet. Tags use Vorbis comment names: the sheet's `TITLE`
/// becomes `ALBUM`, its `PERFORMER` `ALBUMARTIST`; `REM` lines keep their
/// key (`REM DATE 1999` → `DATE`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CueSheet {
    /// Disc-level tags, in sheet order.
    pub tags: Vec<(String, String)>,
    /// The `FILE` entries that have at least one audio track, in sheet order.
    pub files: Vec<CueFile>,
}

/// One `FILE` entry of a CUE sheet: an audio file and its tracks.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CueFile {
    /// The file name as written in the sheet.
    pub name: String,
    /// Its audio tracks (data tracks are dropped), sorted by start.
    pub tracks: Vec<CueTrack>,
}

/// One audio `TRACK` of a CUE sheet. It ends where the next track of the
/// same file starts, or at the end of the file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CueTrack {
    /// Track number as written (0 if it is not a number).
    pub number: u32,
    /// `TITLE` and `ARTIST` (from `PERFORMER`), `ISRC`, `REM` lines.
    pub tags: Vec<(String, String)>,
    /// `INDEX 01`, in CD frames (1/75 s) from the start of the file.
    pub start: u64,
}

impl CueTrack {
    /// The start in samples at `rate`.
    pub fn start_sample(&self, rate: u32) -> u64 {
        self.start * rate as u64 / 75
    }
}

/// Text of a `.cue` file: UTF-8 (with or without BOM), else Windows-1252.
pub fn decode_text(b: &[u8]) -> String {
    let b = b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(b);
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => b.iter().map(|&c| cp1252(c)).collect(),
    }
}

fn cp1252(c: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘',
        '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    if (0x80..0xa0).contains(&c) { HIGH[(c - 0x80) as usize] } else { c as char }
}

/// Split a line into words; `"quoted text"` is one word.
fn words(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut it = line.trim().chars().peekable();
    while let Some(&c) = it.peek() {
        if c.is_whitespace() {
            it.next();
        } else if c == '"' {
            it.next();
            let mut w = String::new();
            for c in it.by_ref() {
                if c == '"' {
                    break;
                }
                w.push(c);
            }
            out.push(w);
        } else {
            let mut w = String::new();
            while let Some(&c) = it.peek() {
                if c.is_whitespace() {
                    break;
                }
                w.push(c);
                it.next();
            }
            out.push(w);
        }
    }
    out
}

/// `mm:ss:ff` → CD frames.
fn msf(s: &str) -> Option<u64> {
    let mut p = s.split(':').map(|x| x.parse::<u64>().ok());
    let (m, sec, f) = (p.next()??, p.next()??, p.next()??);
    (sec < 60 && f < 75).then_some((m * 60 + sec) * 75 + f)
}

/// Rest of the line after the first `n` words (for unquoted values with spaces).
fn rest(line: &str, n: usize) -> String {
    let mut s = line.trim();
    for _ in 0..n {
        s = s.trim_start();
        s = s.find(char::is_whitespace).map(|i| &s[i..]).unwrap_or("");
    }
    let s = s.trim();
    s.strip_prefix('"').and_then(|x| x.strip_suffix('"')).unwrap_or(s).to_string()
}

impl CueSheet {
    /// Parses the text of a CUE sheet (see [`decode_cue_text`](crate::decode_cue_text)
    /// for the bytes). Never fails: unknown commands and malformed lines are
    /// ignored, and a track without a valid `INDEX 01` starts at 0.
    pub fn parse(text: &str) -> CueSheet {
        let mut sheet = CueSheet::default();
        // Tracks of non-audio type are read but dropped at the end.
        let mut in_track = false;
        let mut audio = true;
        for line in text.lines() {
            let w = words(line);
            let Some(cmd) = w.first().map(|c| c.to_ascii_uppercase()) else { continue };
            let arg = w.get(1).cloned().unwrap_or_default();
            let tags = match (in_track, sheet.files.last_mut().and_then(|f| f.tracks.last_mut())) {
                (true, Some(t)) => &mut t.tags,
                _ => &mut sheet.tags,
            };
            match cmd.as_str() {
                "FILE" => {
                    sheet.files.push(CueFile { name: arg, tracks: Vec::new() });
                    in_track = false;
                }
                "TRACK" => {
                    let Some(f) = sheet.files.last_mut() else { continue };
                    if !audio {
                        f.tracks.pop();
                    }
                    audio = w.get(2).is_none_or(|t| t.eq_ignore_ascii_case("AUDIO"));
                    f.tracks.push(CueTrack { number: arg.parse().unwrap_or(0), ..Default::default() });
                    in_track = true;
                }
                "INDEX" => {
                    if let (true, Some(t)) = (in_track, sheet.files.last_mut().and_then(|f| f.tracks.last_mut()))
                        && arg.parse::<u32>() == Ok(1)
                        && let Some(fr) = w.get(2).and_then(|s| msf(s))
                    {
                        t.start = fr;
                    }
                }
                "TITLE" => tags.push((if in_track { "TITLE" } else { "ALBUM" }.into(), arg)),
                "PERFORMER" => tags.push((if in_track { "ARTIST" } else { "ALBUMARTIST" }.into(), arg)),
                "SONGWRITER" => tags.push(("COMPOSER".into(), arg)),
                "ISRC" => tags.push(("ISRC".into(), arg)),
                "CATALOG" => tags.push(("BARCODE".into(), arg)),
                "REM" if w.len() >= 3 => {
                    let key = crate::tags::freeform_key(&w[1]);
                    // Values may be unquoted with spaces (REM COMMENT some text).
                    tags.push((key, rest(line, 2)));
                }
                _ => {}
            }
        }
        if !audio && let Some(f) = sheet.files.last_mut() {
            f.tracks.pop();
        }
        for f in &mut sheet.files {
            f.tracks.sort_by_key(|t| t.start);
        }
        sheet.files.retain(|f| !f.tracks.is_empty());
        sheet
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHEET: &str = r#"REM GENRE "Progressive Rock"
REM DATE 1973
REM DISCNUMBER 1
REM MUSICBRAINZ_ALBUMID 0a1b2c3d-0000-4000-8000-000000000001
PERFORMER "Some Band"
TITLE "An Album"
FILE "Some Band - An Album.flac" WAVE
  TRACK 01 AUDIO
    TITLE "Opening"
    PERFORMER "Some Band"
    INDEX 01 00:00:00
  TRACK 02 AUDIO
    TITLE "Second, with pregap"
    INDEX 00 03:58:20
    INDEX 01 04:00:15
  TRACK 03 DATA
    INDEX 01 10:00:00
"#;

    #[test]
    fn parses_a_disc() {
        let s = CueSheet::parse(SHEET);
        let tag = |t: &[(String, String)], k: &str| t.iter().find(|(a, _)| a == k).map(|(_, v)| v.clone());
        assert_eq!(tag(&s.tags, "ALBUM").as_deref(), Some("An Album"));
        assert_eq!(tag(&s.tags, "ALBUMARTIST").as_deref(), Some("Some Band"));
        assert_eq!(tag(&s.tags, "GENRE").as_deref(), Some("Progressive Rock"));
        assert_eq!(tag(&s.tags, "DATE").as_deref(), Some("1973"));
        assert_eq!(tag(&s.tags, "MUSICBRAINZ_ALBUMID").as_deref(), Some("0a1b2c3d-0000-4000-8000-000000000001"));
        assert_eq!(s.files.len(), 1);
        let f = &s.files[0];
        assert_eq!(f.name, "Some Band - An Album.flac");
        assert_eq!(f.tracks.len(), 2, "the data track is dropped");
        assert_eq!(tag(&f.tracks[1].tags, "TITLE").as_deref(), Some("Second, with pregap"));
        assert_eq!(f.tracks[1].start, (4 * 60) * 75 + 15);
        // 4:00 + 15/75 s at 44.1 kHz.
        assert_eq!(f.tracks[1].start_sample(44_100), 240 * 44_100 + 15 * 588);
    }

    #[test]
    fn latin1() {
        assert_eq!(decode_text(b"TITLE \"Caf\xe9 \x93x\x94\""), "TITLE \"Café “x”\"");
        assert_eq!(decode_text("\u{feff}TITLE \"Café\"".as_bytes()), "TITLE \"Café\"");
    }
}
