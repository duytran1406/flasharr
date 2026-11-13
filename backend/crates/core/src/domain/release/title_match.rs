//! Title similarity: core-title extraction, keyword overlap, franchises and
//! Vietnamese diacritic folding.
//!
//! Ported from `utils/title_matcher.rs:1-349` and `:446-483`. The legacy
//! `SmartSearchResult`, `QualityGroup`, `group_by_quality` and
//! `StreamBehaviorHints` types in that file are not parser logic: the row type
//! is [`crate::domain::release::ReleaseCandidate`], grouping and ordering belong
//! to the search service (M3-7), and Stremio's behaviour hints belong to the
//! Stremio source (M3-6) — they are not ported here.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::OnceLock;

use super::parse::smart_parse;

static FRANCHISE_CONFLICTS: OnceLock<Vec<(&'static str, Vec<&'static str>)>> = OnceLock::new();

/// Titles that share a franchise but are different entries.
pub fn franchise_conflicts() -> &'static [(&'static str, Vec<&'static str>)] {
    FRANCHISE_CONFLICTS.get_or_init(|| {
        vec![
            (
                "predator",
                vec![
                    "killer of killers",
                    "prey",
                    "dark ages",
                    "alien vs",
                    "requiem",
                ],
            ),
            (
                "alien",
                vec![
                    "romulus",
                    "resurrection",
                    "covenant",
                    "prometheus",
                    "vs predator",
                ],
            ),
            (
                "terminator",
                vec!["genisys", "dark fate", "salvation", "rise of the machines"],
            ),
            ("matrix", vec!["resurrections", "reloaded", "revolutions"]),
            (
                "star wars",
                vec!["rogue one", "solo", "mandalorian", "andor", "clone wars"],
            ),
            ("jurassic", vec!["world", "dominion", "fallen kingdom"]),
            ("fast", vec!["furious", "hobbs", "shaw"]),
            (
                "mission impossible",
                vec![
                    "dead reckoning",
                    "fallout",
                    "rogue nation",
                    "ghost protocol",
                ],
            ),
            (
                "john wick",
                vec!["chapter 2", "chapter 3", "chapter 4", "parabellum"],
            ),
            (
                "spider-man",
                vec![
                    "homecoming",
                    "far from home",
                    "no way home",
                    "into the verse",
                ],
            ),
            ("avengers", vec!["ultron", "infinity war", "endgame"]),
            (
                "batman",
                vec!["begins", "dark knight", "rises", "forever", "robin"],
            ),
            (
                "transformers",
                vec![
                    "revenge",
                    "dark of the moon",
                    "age of extinction",
                    "last knight",
                ],
            ),
            (
                "dragon ball",
                vec![
                    "dragon ball z",
                    "dragon ball gt",
                    "dragon ball super",
                    "dragonball z",
                    "dragonball gt",
                    "dragonball super",
                    "bảy viên ngọc rồng siêu cấp",
                    "bay vien ngoc rong sieu cap",
                ],
            ),
            (
                "pirates",
                vec!["dead man", "world's end", "stranger tides", "dead men"],
            ),
            (
                "harry potter",
                vec![
                    "chamber", "prisoner", "goblet", "phoenix", "prince", "hallows",
                ],
            ),
            (
                "lord of the rings",
                vec!["two towers", "return of the king", "fellowship"],
            ),
            ("hobbit", vec!["unexpected", "desolation", "five armies"]),
            (
                "hunger games",
                vec!["catching fire", "mockingjay", "ballad"],
            ),
            ("twilight", vec!["new moon", "eclipse", "breaking dawn"]),
            ("scarlet heart", vec!["ryeo", "thailand"]),
        ]
    })
}

static CORE_EXT_RE: OnceLock<Regex> = OnceLock::new();
static CORE_SEP_RE: OnceLock<Regex> = OnceLock::new();
static CORE_POSS_RE: OnceLock<Regex> = OnceLock::new();
static CORE_PUNC_RE: OnceLock<Regex> = OnceLock::new();
static CORE_TV_NUM_RE: OnceLock<Regex> = OnceLock::new();
static CORE_DUAL_TITLE_RE: OnceLock<Regex> = OnceLock::new();
static QUALITY_RE: OnceLock<Regex> = OnceLock::new();
static YEAR_RE: OnceLock<Regex> = OnceLock::new();

/// The quality/source keyword pattern from `utils/parser.rs:274-391`.
///
/// Still used here to strip noise before titles are compared (rule 43). The
/// legacy second parser built this same pattern; there is now one copy.
pub fn quality_pattern() -> &'static Regex {
    QUALITY_RE.get_or_init(|| {
        let keywords = [
            // Resolutions
            "2160p",
            "4k",
            "uhd",
            "8k",
            "4320p",
            "1080p",
            "1080i",
            "720p",
            "576p",
            "480p",
            "360p",
            // Sources
            "bluray",
            "blu-ray",
            "bdrip",
            "brrip",
            "bd25",
            "bd50",
            "web-dl",
            "webdl",
            "web-rip",
            "webrip",
            "hdtv",
            "pdtv",
            "tvrip",
            "dvdrip",
            "dvd",
            "dvd5",
            "dvd9",
            "remux",
            "cam",
            "ts",
            "tc",
            // Codecs
            "x265",
            "x264",
            "hevc",
            "avc",
            "h\\.265",
            "h\\.264",
            "h265",
            "h264",
            "mpeg2",
            "xvid",
            "divx",
            "vp9",
            "av1",
            // Audio
            "aac",
            "ac3",
            "dts",
            "dts-hd",
            "dtshd",
            "dts-x",
            "truehd",
            "atmos",
            "d[\\s.]*d[p\\s.]*[0-9]\\.[0-9]",
            "d[\\s.]*d[p\\s.]*[0-9][0-9]",
            "ddp",
            "dd\\+",
            "eac3",
            "flac",
            "mp3",
            "5\\.1",
            "7\\.1",
            "2\\.0",
            "2\\.1",
            // HDR/Bit Depth
            "hdr",
            "hdr10",
            "hdr10\\+",
            "dv",
            "dolby vision",
            "sdr",
            "10bit",
            "10-bit",
            "12bit",
            // Language/Dub Tags
            "vie",
            "eng",
            "vietsub",
            "thuyet minh",
            "long tieng",
            "phim long tieng",
            "phim thuyet minh",
            "tmph",
            "tvp",
            "tmpd",
            "sub viet",
            "phu de",
            "dub",
            "non-dub",
            "vietdub",
            // Group/Release Tags
            "jadvie",
            "proper",
            "repack",
            "real",
            "rerip",
            "hybrid",
            "dual-audio",
            "dual",
            "audio",
            "multi",
            "internal",
            "amzn",
            "nf",
            "hulu",
            "dsnp",
        ];
        let pattern = format!(r"(?i)\b({})\b", keywords.join("|"));
        build_regex(&pattern)
    })
}

/// The year pattern from `utils/parser.rs:270-272` (4-digit 19xx/20xx).
pub fn year_pattern() -> &'static Regex {
    YEAR_RE.get_or_init(|| build_regex(r"\b(19|20)\d{2}\b"))
}

/// Compiles a constant pattern. Every caller's pattern is a literal assembled
/// once, and the test suite parses through them; a failure here is a
/// programming error, so the empty pattern is returned as the safe fallback.
fn build_regex(pattern: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(regex) => regex,
        // The patterns are compile-time constants covered by the tests; this
        // arm is unreachable in a correct build and matches nothing.
        Err(_) => Regex::new("").ok().unwrap(),
    }
}

/// Reduce a name to its comparable core: lowercase, quality and year noise
/// removed, punctuation and separators turned into spaces.
pub fn extract_core_title(text: &str) -> String {
    let mut name = text.to_lowercase();

    // 1. Remove obvious quality/source/year noise first to isolate the titles
    name = quality_pattern().replace_all(&name, " ").to_string();
    name = year_pattern().replace_all(&name, " ").to_string();
    name = CORE_EXT_RE
        .get_or_init(|| build_regex(r"(?i)\.(mkv|mp4|avi|m4v|wmv|flv|webm|ts|m2ts)$"))
        .replace_all(&name, "")
        .to_string();

    // 2. Handle dual titles ("Doraemon và Đảo Kho Báu - Doraemon the Movie 2018")
    // Keep both halves as words, separated by spaces.
    let dual_re = CORE_DUAL_TITLE_RE.get_or_init(|| build_regex(r"\s+[-|]\s+"));
    if dual_re.is_match(&name) {
        name = dual_re.replace_all(&name, " ").to_string();
    }

    // 3. Normalized possessives (Nobita's -> Nobitas): drop the quote, keep the s
    name = CORE_POSS_RE
        .get_or_init(|| build_regex(r"(?i)['’]s\b"))
        .replace_all(&name, "s ")
        .to_string();

    // 4. Punctuation
    name = CORE_PUNC_RE
        .get_or_init(|| build_regex(r#"[:'\"!?,;]"#))
        .replace_all(&name, " ")
        .to_string();

    // 5. Separators (dots, underscores, dashes)
    name = CORE_SEP_RE
        .get_or_init(|| build_regex(r"[._-]+"))
        .replace_all(&name, " ")
        .to_string();

    // 6. Remove leading episode/chapter numbers
    name = CORE_TV_NUM_RE
        .get_or_init(|| build_regex(r"(?i)^(?:tap|ep|episode|chapter)?\s?\d{1,3}[._\s-]"))
        .replace(&name, " ")
        .to_string();

    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The significant words of a title: core title minus stop words and
/// single-character words.
pub fn title_keywords(title: &str) -> HashSet<String> {
    let core = extract_core_title(title);

    let stop_words: HashSet<&str> = [
        "the", "a", "an", "and", "or", "but", "in", "on", "at", "to", "for", "of", "with", "by",
        "from", "as", "is", "was", "are", "were", "be", "been", "being", "have", "has", "had", "i",
        "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "va", // Vietnamese "and"
    ]
    .iter()
    .cloned()
    .collect();

    core.split_whitespace()
        .filter(|w| !stop_words.contains(w) && w.len() > 1)
        .map(|w| w.to_string())
        .collect()
}

/// Whether the filename names a different entry of the same franchise.
pub fn is_different_franchise_entry(search_title: &str, filename: &str) -> bool {
    let search_lower = search_title.to_lowercase();
    let file_lower = filename.to_lowercase();

    for (franchise, conflicts) in franchise_conflicts() {
        if search_lower.contains(franchise) {
            for conflict in conflicts {
                if file_lower.contains(conflict) && !search_lower.contains(conflict) {
                    return true;
                }
            }
        }
    }
    false
}

/// How a title matched: score, validity and the match type the ordering uses.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct SimilarityResult {
    pub score: f32,
    pub is_valid: bool,
    pub match_type: String,
}

/// Title similarity against the search title, then every alias (rule 43).
///
/// A valid alias match scores 1.0 with match type `alias`.
pub fn calculate_unified_similarity(
    search_title: &str,
    filename: &str,
    aliases: &[String],
) -> SimilarityResult {
    let result = match_against_title(search_title, filename);
    if result.is_valid || result.match_type == "franchise_conflict" {
        return result;
    }

    for alias in aliases {
        let mut alias_result = match_against_title(alias, filename);
        if alias_result.is_valid {
            alias_result.match_type = "alias".to_string();
            alias_result.score = 1.0;
            return alias_result;
        }
    }
    result
}

fn similarity(score: f32, is_valid: bool, match_type: &str) -> SimilarityResult {
    SimilarityResult {
        score,
        is_valid,
        match_type: match_type.to_string(),
    }
}

fn match_against_title(search_title: &str, filename: &str) -> SimilarityResult {
    if is_different_franchise_entry(search_title, filename) {
        return similarity(0.0, false, "franchise_conflict");
    }

    let search_core = extract_core_title(search_title);
    let file_core = extract_core_title(filename);
    let file_words = title_keywords(filename);

    let n_search_core = normalize_vietnamese(&search_core);
    let n_file_core = normalize_vietnamese(&file_core);

    if n_search_core == n_file_core && !n_search_core.is_empty() {
        return similarity(1.0, true, "exact");
    }

    let search_words = title_keywords(search_title);
    if search_words.is_empty() {
        return similarity(0.1, false, "no_keywords");
    }

    let n_file_words: HashSet<String> =
        file_words.iter().map(|w| normalize_vietnamese(w)).collect();

    let mut missing_words = Vec::new();
    let mut common_count = 0;

    for sw in &search_words {
        let n_sw = normalize_vietnamese(sw);
        // Primary check
        if n_file_words.contains(&n_sw) || n_file_core.contains(&n_sw) {
            common_count += 1;
        } else {
            // Possessive smart check: "nobita" matches "nobitas" and the reverse.
            let sw_s = format!("{n_sw}s");
            let mut found_possessive = false;

            if n_file_words.contains(&sw_s) || n_file_core.contains(&sw_s) {
                found_possessive = true;
            } else if n_sw.len() > 3 && n_sw.ends_with('s') {
                let sw_singular = &n_sw[..n_sw.len() - 1];
                if n_file_words.contains(sw_singular) || n_file_core.contains(sw_singular) {
                    found_possessive = true;
                }
            }

            if found_possessive {
                common_count += 1;
            } else {
                missing_words.push(sw);
            }
        }
    }

    let match_ratio = common_count as f32 / search_words.len() as f32;

    // Dual-title handling: a file much longer than the query (Vietnamese -
    // English dual name) is a partial match when the core terms are present.
    if !missing_words.is_empty() {
        if match_ratio >= 0.7 && common_count >= 2 {
            return similarity(match_ratio * 0.85, true, "keyword_overlap");
        }
        return similarity(match_ratio * 0.5, false, "missing_keywords");
    }

    let extra_words = file_words.len().saturating_sub(common_count);

    // All search keywords present: score high even with extra words, with a
    // gentle decay and a floor.
    let score = if extra_words == 0 {
        0.95
    } else {
        (0.95 - (extra_words as f32 * 0.02)).max(0.75)
    };

    similarity(score, true, "all_keywords")
}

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
#[path = "title_match_tests.rs"]
mod tests;
