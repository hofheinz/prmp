//! Small helpers for what comes from outside: addresses, texts, ids.

/// The longest address accepted.
pub const MAX_URL: usize = 2048;

/// An http(s) address with a host, without spaces.
pub fn web_url(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https")
        && !host.is_empty()
        && !host.starts_with('-')
        && url.len() <= MAX_URL
        && !url.chars().any(|c| c.is_control() || c.is_whitespace())
}

/// A text of one line: at most `max` characters, without control
/// characters and without spaces around it.
pub fn clip(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(max).collect::<String>().trim().to_string()
}

/// The same, or `None` if nothing is left.
pub fn clip_opt(s: Option<&str>, max: usize) -> Option<String> {
    s.map(|s| clip(s, max)).filter(|s| !s.is_empty())
}

/// The same for a text that may have several lines.
pub fn clip_text(s: Option<&str>, max: usize) -> Option<String> {
    let s: String = s?.trim().chars().filter(|c| !c.is_control() || *c == '\n').take(max).collect();
    Some(s.trim().to_string()).filter(|s| !s.is_empty())
}

/// A MusicBrainz ID: 36 characters, hex digits and dashes.
pub fn is_mbid(s: &str) -> bool {
    let fits = |(i, c): (usize, char)| if matches!(i, 8 | 13 | 18 | 23) { c == '-' } else { c.is_ascii_hexdigit() };
    s.len() == 36 && s.chars().enumerate().all(fits)
}

/// For `skip_serializing_if`.
pub fn is_false(b: &bool) -> bool {
    !*b
}

/// For `deserialize_with`: a field that is there, even as null, is `Some`.
pub fn present<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    T::deserialize(d).map(Some)
}

/// When a file was changed (Unix seconds; 0 if unknown).
pub fn mtime(md: &std::fs::Metadata) -> i64 {
    let t = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    t.map_or(0, |d| d.as_secs() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_addresses() {
        for good in ["https://example.org", "HTTP://127.0.0.1:17880/epg/guide.xml.gz", "http://a.example/?q=1"] {
            assert!(web_url(good), "{good}");
        }
        let long = format!("https://x/{}", "a".repeat(MAX_URL));
        for bad in
            ["", "ftp://x/", "http://", "http:///x", "https://-o/x", "https://x/a b", "file:///etc/passwd", &long]
        {
            assert!(!web_url(bad), "{bad}");
        }
    }

    #[test]
    fn texts() {
        assert_eq!(clip(" a\tb\u{7}c ", 4), "abc");
        assert_eq!(clip_opt(Some("  "), 9), None);
        assert_eq!(clip_text(Some(" one\r\ntwo\n"), 99).as_deref(), Some("one\ntwo"));
        assert!(is_mbid("5b11f4ce-a62d-471e-81fc-a69a8278c7da") && !is_mbid("5b11f4ce-a62d-471e-81fc-a69a8278c7d"));
    }
}
