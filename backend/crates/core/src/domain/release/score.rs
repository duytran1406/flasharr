//! Match score and the candidate filters that read it.
//!
//! Ported from `utils/unified_scorer.rs` (all of it, with its 4 tests, which
//! are duplicates of the regression tests in `search_scoring_tests.rs`) and
//! the movie/TV filter predicates from `api/smart_search.rs` (rules 46 and 47)
//! as pure functions, so the search service can reuse them. The 14 tests of
//! `utils/search_scoring_tests.rs` live in `score_tests.rs`.

use super::{
    parse::{smart_parse, MediaType},
    title_match::calculate_unified_similarity,
    vietnamese::normalize_vietnamese,
};

/// Unified scoring: title similarity, year and aliases, media-type-aware
/// (rule 45).
///
/// * similarity × 0.70 (movie) or × 0.85 (TV)
/// * movie year +0.20 same, +0.15 ±1, +0.08 ±2; TV +0.05 same year
/// * +0.10 when an alias appears in the name; capped at 1.0
pub fn calculate_match_score(
    search_title: &str,
    filename: &str,
    file_year: Option<u32>,
    target_year: Option<u32>,
    aliases: &[String],
    is_tv_series: bool,
) -> f32 {
    let mut score = 0.0;

    // Phase 1: title similarity (70% weight for movies, 85% for TV)
    let sim_result = calculate_unified_similarity(search_title, filename, aliases);
    let title_weight = if is_tv_series { 0.85 } else { 0.70 };
    score += sim_result.score * title_weight;

    // Phase 2: year match (20% weight for movies, 5% for TV)
    if let (Some(fy), Some(ty)) = (file_year, target_year) {
        if is_tv_series {
            // TV: a small bonus for a match, no penalty for a mismatch
            if fy == ty {
                score += 0.05;
            }
        } else {
            let year_diff = (fy as i32 - ty as i32).abs();
            score += match year_diff {
                0 => 0.20,
                1 => 0.15,
                2 => 0.08,
                _ => 0.0,
            };
        }
    }

    // Phase 3: alias boost (10% weight)
    let filename_lower = filename.to_lowercase();
    let has_alias_match = aliases.iter().any(|alias| {
        let alias_norm = normalize_vietnamese(alias);
        filename_lower.contains(&alias_norm) || filename_lower.contains(&alias.to_lowercase())
    });

    if has_alias_match {
        score += 0.10;
    }

    score.min(1.0)
}

/// Whether a match score is valid: ≥ 0.65 for movies, ≥ 0.55 for TV
/// (rule 45).
pub fn is_valid_match(score: f32, is_tv_series: bool) -> bool {
    let threshold = if is_tv_series { 0.55 } else { 0.65 };
    score >= threshold
}

/// Whether a parsed name carries an explicit episode/season marker
/// (`S<ss>E<ee>`, `S<ss>`, ` season ` or ` episode ` in the name).
///
/// Rule 46, FIX: legacy checked for the hard-coded strings `s01e`, `s02e`,
/// `s03e`, so `Show.S04E01` slipped past the movie filter. This reads the
/// parsed season and episode instead, so every season number is caught.
pub fn looks_like_episode(filename: &str) -> bool {
    let parsed = smart_parse(filename);
    if parsed.season.is_some() {
        return true;
    }
    // The movie keyword `collection`/`part` can coexist with an episode marker;
    // the episode token is what matters.
    parsed.episode.is_some() && parsed.media_type == MediaType::TvShow
}

/// The movie filter (rule 46): similarity valid, match score valid, year within
/// ±1, and an episode-marker name needs a high score (≥ 0.80) to pass.
///
/// The top-100-by-score cut is the caller's concern (it orders rows before
/// filtering); this predicate is pure.
pub fn movie_candidate_valid(
    search_title: &str,
    filename: &str,
    file_year: Option<u32>,
    target_year: Option<u32>,
    aliases: &[String],
) -> bool {
    let sim = calculate_unified_similarity(search_title, filename, aliases);
    if !sim.is_valid {
        return false;
    }
    let score = calculate_match_score(
        search_title,
        filename,
        file_year,
        target_year,
        aliases,
        false,
    );
    if !is_valid_match(score, false) {
        return false;
    }
    // Year within ±1 (a missing year on either side passes, as in legacy).
    if let (Some(fy), Some(ty)) = (file_year, target_year) {
        if (fy as i32 - ty as i32).abs() > 1 {
            return false;
        }
    }
    if looks_like_episode(filename) {
        return score >= 0.80;
    }
    true
}

/// The TV filter (rule 47) for an episode target: the parsed
/// (absolute-mapped) season and episode must equal the request, and a name
/// without both is rejected. Then similarity valid and score ≥ 0.55.
///
/// Season packs without an episode number stay rejected here (rule 47); the
/// season-pack handling of rule 53's FIX is the search service's decision
/// (M3-7), made against the inspection evidence.
pub fn episode_candidate_valid(
    search_title: &str,
    filename: &str,
    season: u32,
    episode: u32,
    aliases: &[String],
) -> bool {
    let parsed = smart_parse(filename);
    if parsed.season != Some(season) || parsed.episode != Some(episode) {
        return false;
    }
    tv_candidate_valid(search_title, filename, aliases)
}

/// The TV filter (rule 47) for a season target: the parsed season must match,
/// archives (`.rar`, `.zip`) and episode 0 are rejected.
pub fn season_candidate_valid(
    search_title: &str,
    filename: &str,
    season: u32,
    aliases: &[String],
) -> bool {
    let parsed = smart_parse(filename);
    if parsed.season != Some(season) {
        return false;
    }
    if is_archive(filename) {
        return false;
    }
    if parsed.episode == Some(0) {
        return false;
    }
    tv_candidate_valid(search_title, filename, aliases)
}

/// Whether the name ends in an archive extension.
///
/// Rule 3.8/FIX (inconsistent archive handling) is settled by the search
/// service, which calls this one predicate for every intent; the domain keeps
/// a single definition so the intents cannot disagree.
pub fn is_archive(filename: &str) -> bool {
    let lower = filename.to_ascii_lowercase();
    lower.ends_with(".rar") || lower.ends_with(".zip") || lower.ends_with(".7z")
}

fn tv_candidate_valid(search_title: &str, filename: &str, aliases: &[String]) -> bool {
    let sim = calculate_unified_similarity(search_title, filename, aliases);
    if !sim.is_valid {
        return false;
    }
    let score = calculate_match_score(search_title, filename, None, None, aliases, true);
    is_valid_match(score, true)
}

#[cfg(test)]
#[path = "score_tests.rs"]
mod tests;
