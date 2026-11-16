//! The Newznab capabilities document, byte-compatible with the legacy output
//! (spec `emulation.md` section 4).

/// The capabilities XML exactly as Sonarr and Radarr expect it.
pub const CAPS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<caps>
  <server title="Fshare Indexer" version="1.0" />
  <limits max="100" default="100" />
  <searching>
    <search available="yes" supportedParams="q" />
    <tv-search available="yes" supportedParams="q,season,ep,tvdbid" />
    <movie-search available="yes" supportedParams="q,tmdbid,imdbid" />
  </searching>
  <categories>
    <category id="2000" name="Movies">
      <subcat id="2040" name="Movies/HD" />
      <subcat id="2045" name="Movies/UHD" />
    </category>
    <category id="5000" name="TV">
      <subcat id="5040" name="TV/HD" />
      <subcat id="5045" name="TV/UHD" />
    </category>
  </categories>
</caps>"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caps_document_is_the_documented_bytes() {
        assert!(CAPS_XML.starts_with(r#"<?xml version="1.0" encoding="UTF-8"?>"#));
        assert!(CAPS_XML.contains(r#"<server title="Fshare Indexer" version="1.0" />"#));
        assert!(CAPS_XML.contains(r#"<limits max="100" default="100" />"#));
        assert!(CAPS_XML.contains(r#"<search available="yes" supportedParams="q" />"#));
        assert!(CAPS_XML
            .contains(r#"<tv-search available="yes" supportedParams="q,season,ep,tvdbid" />"#));
        assert!(CAPS_XML
            .contains(r#"<movie-search available="yes" supportedParams="q,tmdbid,imdbid" />"#));
        assert!(CAPS_XML.contains(r#"<subcat id="2040" name="Movies/HD" />"#));
        assert!(CAPS_XML.contains(r#"<subcat id="2045" name="Movies/UHD" />"#));
        assert!(CAPS_XML.contains(r#"<subcat id="5040" name="TV/HD" />"#));
        assert!(CAPS_XML.contains(r#"<subcat id="5045" name="TV/UHD" />"#));
        assert!(CAPS_XML.ends_with("</caps>"));
        assert_eq!(CAPS_XML.lines().count(), 20);
    }
}
