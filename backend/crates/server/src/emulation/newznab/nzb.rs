//! Fake NZB byte format (E42-E44).
//!
//! The format is a minimal XML document whose shape is pinned by the byte-stable
//! fixture test below. The spec requires:
//! - XML declaration
//! - `<nzb xmlns="http://www.newznab.com/DTD/2010/nzb">`
//! - `<head>` with `<meta>` lines indented 8 spaces, in this order:
//!   `fshare_url` or `torrent_info_hash` or `prowlarr_ref`, then `tmdb_id`,
//!   `tvdb_id`, `title`, `media_type`, `season`, `episode`, `category`
//!   (absent fields omitted).
//! - One `<file>` with a fixed poster, date and subject.
//!
//! Encoding validates the Fshare URL (E43). Decoding requires exactly one source
//! meta (E44).
//!
//! ADR 0012: a third source kind `prowlarr_ref` carries the 32-hex opaque
//! reference from `ProwlarrSource` when the indexer answered without an info
//! hash. The SABnzbd addfile handler resolves it at grab time through the
//! `ProwlarrResolver` extension and creates the acquisition with a real
//! torrent locator.

use flasharr_core::domain::info_hash::InfoHash;

/// The parsed contents of a fake NZB.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeNzb {
    pub source: NzbSource,
    pub tmdb_id: Option<String>,
    pub tvdb_id: Option<String>,
    pub title: Option<String>,
    pub media_type: Option<String>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub category: Option<String>,
    /// Trackers of the original candidate, in order, as bare announce URLs.
    ///
    /// Written after `category` so the pinned order of the fields the legacy
    /// format had is unchanged. Empty for an Fshare source and for a torrent
    /// whose candidate carried none (B-EMU-20).
    pub trackers: Vec<String>,
}

/// The download source encoded in the NZB.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NzbSource {
    Fshare(String),
    Torrent(String),
    /// An opaque reference into `ProwlarrResolver` (ADR 0012). Resolved at
    /// grab time: the resolver fetches the `.torrent` and reads the info hash.
    ProwlarrRef(String),
}

impl FakeNzb {
    /// Encodes to XML. Returns `None` when the source is invalid.
    pub fn encode(&self) -> Option<String> {
        let (source_tag, subject) = match &self.source {
            NzbSource::Fshare(url) if is_fshare_url(url) => (
                format!("        <meta type=\"fshare_url\">{url}</meta>\n"),
                "Fshare_Download",
            ),
            NzbSource::Torrent(hash) => {
                let hash = normalize_hash(hash)?;
                (
                    format!("        <meta type=\"torrent_info_hash\">{hash}</meta>\n"),
                    "Torrent_Download",
                )
            }
            NzbSource::ProwlarrRef(reference) => {
                if !is_prowlarr_reference(reference) {
                    return None;
                }
                (
                    format!("        <meta type=\"prowlarr_ref\">{reference}</meta>\n"),
                    "Torrent_Download",
                )
            }
            _ => return None,
        };

        let mut tags = source_tag;
        for (name, value) in [
            ("tmdb_id", self.tmdb_id.clone()),
            ("tvdb_id", self.tvdb_id.clone()),
            ("title", self.title.clone()),
            ("media_type", self.media_type.clone()),
            ("season", self.season.map(|v| v.to_string())),
            ("episode", self.episode.map(|v| v.to_string())),
            ("category", self.category.clone()),
        ] {
            if let Some(v) = value {
                tags.push_str(&format!(
                    "        <meta type=\"{name}\">{}</meta>\n",
                    xml_escape(&v)
                ));
            }
        }
        for tracker in &self.trackers {
            tags.push_str(&format!(
                "        <meta type=\"tracker\">{}</meta>\n",
                xml_escape(tracker)
            ));
        }

        Some(format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<nzb xmlns="http://www.newznab.com/DTD/2010/nzb">
    <head>
{tags}    </head>
    <file poster="Flasharr" date="1706534400" subject="{subject}">
        <groups><group>alt.binaries.test</group></groups>
        <segments><segment bytes="1" number="1">fake</segment></segments>
    </file>
</nzb>"#
        ))
    }

    /// Decodes from XML. Returns `None` when the document does not meet E44.
    pub fn decode(content: &str) -> Option<Self> {
        let fshare_urls = extract_all(content, "fshare_url");
        let hashes = extract_all(content, "torrent_info_hash");
        let prowlarr_refs = extract_all(content, "prowlarr_ref");

        let source = match (
            fshare_urls.as_slice(),
            hashes.as_slice(),
            prowlarr_refs.as_slice(),
        ) {
            ([url], [], []) if is_fshare_url(url) => NzbSource::Fshare(url.clone()),
            ([], [hash], []) => NzbSource::Torrent(normalize_hash(hash)?),
            ([], [], [reference]) if is_prowlarr_reference(reference) => {
                NzbSource::ProwlarrRef(reference.clone())
            }
            _ => return None,
        };

        Some(Self {
            source,
            tmdb_id: extract_first(content, "tmdb_id"),
            tvdb_id: extract_first(content, "tvdb_id"),
            title: extract_first(content, "title"),
            media_type: extract_first(content, "media_type"),
            season: extract_first(content, "season").and_then(|v| v.parse().ok()),
            episode: extract_first(content, "episode").and_then(|v| v.parse().ok()),
            category: extract_first(content, "category"),
            trackers: extract_all(content, "tracker"),
        })
    }
}

/// True when the URL is a valid Fshare file or folder URL (E43).
pub fn is_fshare_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host_end = rest.find('/').unwrap_or(rest.len());
    let host = &rest[..host_end];
    if host != "fshare.vn" && host != "www.fshare.vn" {
        return false;
    }
    let path = &rest[host_end..];
    let Some(id) = path
        .strip_prefix("/file/")
        .or_else(|| path.strip_prefix("/folder/"))
    else {
        return false;
    };
    !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

/// Normalizes a torrent info hash to 40-hex lowercase.
///
/// Accepts both 40-character hex and 32-character base32 (the two forms
/// magnets commonly use). Delegates to [`InfoHash::parse`], which already
/// handles both.
fn normalize_hash(value: &str) -> Option<String> {
    InfoHash::parse(value.trim())
        .ok()
        .map(|h| h.as_str().to_owned())
}

/// True when the value looks like a `DownloadRefs` reference: 32 lowercase
/// hex chars (16 random bytes from `new_reference`).
pub fn is_prowlarr_reference(value: &str) -> bool {
    let value = value.trim();
    value.len() == 32 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '\'' => out.push_str("&apos;"),
            '"' => out.push_str("&quot;"),
            other => out.push(other),
        }
    }
    out
}

fn extract_all(content: &str, meta_type: &str) -> Vec<String> {
    let tag = format!(r#"<meta type="{meta_type}">"#);
    let mut remainder = content;
    let mut values = Vec::new();
    while let Some(start) = remainder.find(&tag) {
        let after_tag = &remainder[start + tag.len()..];
        let Some(end) = after_tag.find("</meta>") else {
            return Vec::new();
        };
        let raw = &after_tag[..end];
        let value = xml_unescape(raw);
        values.push(value);
        remainder = &remainder[start + tag.len() + end + "</meta>".len()..];
    }
    values
}

fn extract_first(content: &str, meta_type: &str) -> Option<String> {
    extract_all(content, meta_type).into_iter().next()
}

fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&apos;", "'")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full_tv_nzb() -> FakeNzb {
        FakeNzb {
            source: NzbSource::Fshare("https://www.fshare.vn/file/ABCDEF123456".to_owned()),
            tmdb_id: Some("84".to_owned()),
            tvdb_id: Some("42".to_owned()),
            title: Some("Test Series".to_owned()),
            media_type: Some("tv".to_owned()),
            season: Some(2),
            episode: Some(7),
            category: Some("tv".to_owned()),
            trackers: Vec::new(),
        }
    }

    #[test]
    fn byte_stable_fixture_fshare() {
        let nzb = full_tv_nzb();
        let encoded = nzb.encode().expect("encode");
        let expected = r#"<?xml version="1.0" encoding="UTF-8"?>
<nzb xmlns="http://www.newznab.com/DTD/2010/nzb">
    <head>
        <meta type="fshare_url">https://www.fshare.vn/file/ABCDEF123456</meta>
        <meta type="tmdb_id">84</meta>
        <meta type="tvdb_id">42</meta>
        <meta type="title">Test Series</meta>
        <meta type="media_type">tv</meta>
        <meta type="season">2</meta>
        <meta type="episode">7</meta>
        <meta type="category">tv</meta>
    </head>
    <file poster="Flasharr" date="1706534400" subject="Fshare_Download">
        <groups><group>alt.binaries.test</group></groups>
        <segments><segment bytes="1" number="1">fake</segment></segments>
    </file>
</nzb>"#;
        assert_eq!(encoded, expected);
    }

    #[test]
    fn byte_stable_fixture_torrent() {
        let hash = "aabbccddeeff00112233445566778899aabbccdd";
        let nzb = FakeNzb {
            source: NzbSource::Torrent(hash.to_uppercase()),
            tmdb_id: None,
            tvdb_id: Some("42".to_owned()),
            title: Some("Show.S01.mkv".to_owned()),
            media_type: Some("tv".to_owned()),
            season: Some(1),
            episode: None,
            category: Some("tv".to_owned()),
            trackers: Vec::new(),
        };
        let encoded = nzb.encode().expect("torrent encode");
        assert!(
            encoded.contains("subject=\"Torrent_Download\""),
            "{encoded}"
        );
        assert!(encoded.contains(&format!("<meta type=\"torrent_info_hash\">{hash}</meta>")));
        // season present, episode absent
        assert!(
            encoded.contains("<meta type=\"season\">1</meta>"),
            "{encoded}"
        );
        assert!(!encoded.contains("<meta type=\"episode\">"), "{encoded}");
    }

    #[test]
    fn round_trip() {
        let nzb = full_tv_nzb();
        let encoded = nzb.encode().expect("encode");
        let decoded = FakeNzb::decode(&encoded).expect("decode");
        assert_eq!(decoded, nzb);
    }

    #[test]
    fn hash_normalized_to_lowercase() {
        let hash_upper = "AABBCCDDEEFF00112233445566778899AABBCCDD";
        let nzb = FakeNzb {
            source: NzbSource::Torrent(hash_upper.to_owned()),
            tmdb_id: None,
            tvdb_id: None,
            title: None,
            media_type: None,
            season: None,
            episode: None,
            category: None,
            trackers: Vec::new(),
        };
        let encoded = nzb.encode().expect("encode");
        assert!(encoded.contains("aabbccddeeff00112233445566778899aabbccdd"));
    }

    #[test]
    fn rejects_exactly_one_source_rule() {
        // no source
        assert!(FakeNzb::decode("<nzb><head></head></nzb>").is_none());
        // bad hash
        assert!(FakeNzb::decode("<meta type=\"torrent_info_hash\">bad</meta>").is_none());
        // http fshare url
        assert!(
            FakeNzb::decode("<meta type=\"fshare_url\">http://www.fshare.vn/file/ABC</meta>")
                .is_none()
        );
        // both fshare + torrent
        let both = r#"<meta type="fshare_url">https://www.fshare.vn/file/ABC</meta>
<meta type="torrent_info_hash">aabbccddeeff00112233445566778899aabbccdd</meta>"#;
        assert!(FakeNzb::decode(both).is_none());
    }

    #[test]
    fn source_urls_require_a_single_safe_identifier() {
        for value in [
            "https://fshare.vn/file/",
            "https://fshare.vn/file/../secret",
            "https://fshare.vn/file/A\"B",
            "https://fshare.vn/file/A&B",
            "https://fshare.vn/file/A/B",
        ] {
            assert!(!is_fshare_url(value), "accepted {value}");
        }
        assert!(is_fshare_url("https://fshare.vn/file/ABC123"));
    }

    #[test]
    fn encode_rejects_non_fshare_url() {
        let nzb = FakeNzb {
            source: NzbSource::Fshare("http://www.fshare.vn/file/ABC".to_owned()),
            tmdb_id: None,
            tvdb_id: None,
            title: None,
            media_type: None,
            season: None,
            episode: None,
            category: None,
            trackers: Vec::new(),
        };
        assert!(nzb.encode().is_none());
    }

    #[test]
    fn literal_xml_entities_survive_a_round_trip() {
        let nzb = FakeNzb {
            source: NzbSource::Fshare("https://fshare.vn/file/ABC".into()),
            tmdb_id: None,
            tvdb_id: None,
            title: Some("&quot; &apos; &lt; &amp;".into()),
            media_type: None,
            season: None,
            episode: None,
            category: None,
            trackers: Vec::new(),
        };
        assert_eq!(FakeNzb::decode(&nzb.encode().unwrap()).unwrap(), nzb);
    }

    #[test]
    fn special_chars_in_title_are_escaped() {
        let nzb = FakeNzb {
            source: NzbSource::Fshare("https://www.fshare.vn/file/ABC".to_owned()),
            tmdb_id: None,
            tvdb_id: None,
            title: Some("Show & <Test>".to_owned()),
            media_type: None,
            season: None,
            episode: None,
            category: None,
            trackers: Vec::new(),
        };
        let encoded = nzb.encode().expect("encode");
        assert!(encoded.contains("Show &amp; &lt;Test&gt;"), "{encoded}");
        let decoded = FakeNzb::decode(&encoded).expect("decode");
        assert_eq!(decoded.title.as_deref(), Some("Show & <Test>"));
    }
}
