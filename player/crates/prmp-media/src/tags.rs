//! Tag names: everything is stored under Vorbis comment names, the scheme
//! the library already reads (and the one MusicBrainz Picard documents for
//! all formats).

use prmp_ogg::picture::Picture;

/// Tags and pictures read from a file.
#[derive(Debug, Default)]
pub(crate) struct Found {
    pub entries: Vec<(String, String)>,
    pub pictures: Vec<Picture>,
}

impl Found {
    pub(crate) fn add(&mut self, key: &str, value: &str) {
        let value = value.trim_end_matches('\0').trim();
        if !value.is_empty() {
            self.entries.push((key.to_ascii_uppercase(), value.to_string()));
        }
    }

    pub(crate) fn into_tags(self) -> prmp_ogg::Tags {
        prmp_ogg::Tags { vendor: String::new(), entries: self.entries }
    }
}

/// Free-form tag names (ID3 `TXXX` descriptions, MP4 `----` names) as
/// Picard writes them, mapped to the Vorbis names. Others are upper-cased.
pub(crate) fn freeform_key(name: &str) -> String {
    const MAP: &[(&str, &str)] = &[
        ("musicbrainz track id", "MUSICBRAINZ_TRACKID"),
        ("musicbrainz release track id", "MUSICBRAINZ_RELEASETRACKID"),
        ("musicbrainz album id", "MUSICBRAINZ_ALBUMID"),
        ("musicbrainz release group id", "MUSICBRAINZ_RELEASEGROUPID"),
        ("musicbrainz artist id", "MUSICBRAINZ_ARTISTID"),
        ("musicbrainz album artist id", "MUSICBRAINZ_ALBUMARTISTID"),
        ("musicbrainz work id", "MUSICBRAINZ_WORKID"),
        ("musicbrainz album type", "RELEASETYPE"),
        ("musicbrainz album status", "RELEASESTATUS"),
        ("musicbrainz album release country", "RELEASECOUNTRY"),
        ("originalyear", "ORIGINALYEAR"),
        ("original year", "ORIGINALYEAR"),
        ("originaldate", "ORIGINALDATE"),
        ("artists", "ARTISTS"),
        ("barcode", "BARCODE"),
        ("catalognumber", "CATALOGNUMBER"),
        ("asin", "ASIN"),
    ];
    let lower = name.trim().to_ascii_lowercase();
    MAP.iter()
        .find(|(k, _)| *k == lower)
        .map(|(_, v)| v.to_string())
        .unwrap_or_else(|| lower.to_ascii_uppercase().replace(' ', "_"))
}

/// The front cover if one is marked as such, else the first picture.
pub(crate) fn best(mut pictures: Vec<Picture>) -> Option<Picture> {
    let i = pictures.iter().position(|p| p.kind == 3).unwrap_or(0);
    if pictures.is_empty() { None } else { Some(pictures.swap_remove(i)) }
}

/// The MIME type of image data, from its signature.
pub(crate) fn image_mime(data: &[u8]) -> &'static str {
    if data.starts_with(b"\x89PNG") { "image/png" } else { "image/jpeg" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freeform_names() {
        assert_eq!(freeform_key("MusicBrainz Album Id"), "MUSICBRAINZ_ALBUMID");
        assert_eq!(freeform_key("MusicBrainz Release Track Id"), "MUSICBRAINZ_RELEASETRACKID");
        assert_eq!(freeform_key("replaygain_track_gain"), "REPLAYGAIN_TRACK_GAIN");
        assert_eq!(freeform_key("Some Thing"), "SOME_THING");
    }
}
