//! Vietnamese diacritic folding and badge detection.
//!
//! `normalize_vietnamese` and `is_vietnamese_title` are ported from
//! `utils/title_matcher.rs:446-483`; `detect_badges` is the rule 2.7/42 FIX
//! that reads the parsed name instead of substring-matching the filename.

use super::parse::smart_parse;

/// Whether the text contains Vietnamese-specific characters.
pub fn is_vietnamese_title(text: &str) -> bool {
    // Unicode literals to avoid editor/tooling character corruption
    let vietnamese_specific = "\u{0103}\u{00E2}\u{0111}\u{00EA}\u{00F4}\u{01A1}\u{01B0}\u{1EB3}\u{1EB5}\u{1EB7}\u{1EA9}\u{1EAB}\u{1EAD}\u{1EC3}\u{1EC5}\u{1EC7}\u{1EC9}\u{1ECB}\u{1EED}\u{1EF1}\u{1ECC}\u{1ED5}\u{1ED7}\u{1ED9}\u{1EDF}\u{1EE1}\u{1EE3}\u{1EE7}\u{1EE9}\u{1EE5}\u{1EED}\u{1EEF}\u{1EF1}";
    text.to_lowercase()
        .chars()
        .any(|c| vietnamese_specific.contains(c))
}

/// Fold Vietnamese diacritics to their base letters (rule 43).
pub fn normalize_vietnamese(text: &str) -> String {
    let mut result = text.to_lowercase();
    let mappings = [
        (
            "\u{00E0}\u{00E1}\u{1EA3}\u{00E3}\u{1EA1}\u{0103}\u{1EB1}\u{1EB3}\u{1EB5}\u{1EB7}\u{00E2}\u{1EA7}\u{1EA5}\u{1EA9}\u{1EAB}\u{1EAD}",
            'a',
        ),
        (
            "\u{00E8}\u{00E9}\u{1EBB}\u{1EBD}\u{1EB9}\u{00EA}\u{1EC1}\u{1EBF}\u{1EC3}\u{1EC5}\u{1EC7}",
            'e',
        ),
        ("\u{00EC}\u{00ED}\u{1EC9}\u{0129}\u{1ECB}", 'i'),
        (
            "\u{00F2}\u{00F3}\u{1ECF}\u{00F5}\u{1ECD}\u{00F4}\u{1ED3}\u{1ED5}\u{1ED7}\u{1ED9}\u{01A1}\u{1EDD}\u{1EDB}\u{1EDF}\u{1EE1}\u{1EE3}",
            'o',
        ),
        (
            "\u{00F9}\u{00FA}\u{1EE7}\u{0169}\u{1EE5}\u{01B0}\u{1EEB}\u{1EED}\u{1EEF}\u{1EF1}",
            'u',
        ),
        ("\u{1EF3}\u{00FD}\u{1EF7}\u{1EF9}\u{1EF1}", 'y'),
        ("\u{0111}", 'd'),
    ];
    for (chars, replacement) in mappings {
        for c in chars.chars() {
            result = result.replace(c, &replacement.to_string());
        }
    }
    result
}

/// Badges for display: `(vietdub, vietsub, hdr, dolby_vision)`.
///
/// Spec rule 2.7/42, **FIX**: legacy matched `contains("dv")` (so `DVDRip`
/// counted) and `contains("hdr")` against the whole filename, and could
/// disagree with the parser's own flags. The badges now come from the parsed
/// name: dolby vision and HDR from the parser's token classification, and the
/// Vietnamese flags from the same parse.
pub fn detect_badges(filename: &str) -> (bool, bool, bool, bool) {
    let parsed = smart_parse(filename);
    (
        parsed.viet_dub,
        parsed.viet_sub,
        parsed.hdr,
        parsed.dolby_vision,
    )
}

#[cfg(test)]
#[path = "vietnamese_tests.rs"]
mod tests;
