//! Query variants for the Fshare catalog search, ported from
//! Query variants for the catalog (specs/fshare.md rule 50, KEEP).
//!
//! The FIX on rule 50's last two variants (`Episode N`, `E02` drop the season)
//! is the caller's responsibility: the caller filters by season (M3-7 does), so
//! the variants are kept for recall and never widen the season.

use std::collections::HashSet;

/// Adds a whitespace-normalized variant once.
fn push_variant(value: String, variants: &mut Vec<String>, seen: &mut HashSet<String>) {
    let normalized = value.split_whitespace().collect::<Vec<_>>().join(" ");
    let key = normalized.to_lowercase();
    if !normalized.is_empty() && seen.insert(key) {
        variants.push(normalized);
    }
}

/// Expands one query into the variants the index is asked with.
///
/// - The query itself, whitespace-normalized.
/// - For an `SxxEyy` query: the spaced and unspelled forms of the episode
///   marker, as the legacy code produced them.
pub fn expand_query_variants(query: &str) -> Vec<String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let mut variants = Vec::new();
    let mut seen = HashSet::new();
    push_variant(trimmed.to_owned(), &mut variants, &mut seen);

    if let Some((season, episode, matched)) = episode_marker(trimmed) {
        let replacements = [
            format!("S{season:02}E{episode:02}"),
            format!("S{season}E{episode}"),
            format!("S{season:02} E{episode:02}"),
            format!("S{season} E{episode}"),
            format!("Season {season} Episode {episode}"),
            format!("Episode {episode}"),
            format!("E{episode:02}"),
        ];
        for replacement in replacements {
            push_variant(
                trimmed.replace(matched, &replacement),
                &mut variants,
                &mut seen,
            );
        }
    }

    variants
}

/// The `SxxEyy` marker in `text`, as (season, episode, matched text).
///
/// A small scanner instead of a regex: this crate has no regex dependency and
/// the pattern is fixed.
fn episode_marker(text: &str) -> Option<(u32, u32, &str)> {
    for (index, _) in text.char_indices() {
        if !text[index..].starts_with(['s', 'S']) {
            continue;
        }
        let Some((season_digits, after_season)) = digits(&text[index + 1..]) else {
            continue;
        };
        let after_space = after_season.trim_start_matches(' ');
        if !after_space.starts_with(['e', 'E']) {
            continue;
        }
        let Some((episode_digits, after_episode)) = digits(&after_space[1..]) else {
            continue;
        };
        let (season, episode): (u32, u32) =
            (season_digits.parse().ok()?, episode_digits.parse().ok()?);
        if season == 0 || episode == 0 {
            continue;
        }
        let matched = &text[index..text.len() - after_episode.len()];
        return Some((season, episode, matched));
    }
    None
}

/// Up to two digits at the start of `text`, and the rest after them.
fn digits(text: &str) -> Option<(&str, &str)> {
    let taken: usize = text.chars().take_while(char::is_ascii_digit).count();
    if taken == 0 || taken > 2 {
        return None;
    }
    let boundary = text
        .char_indices()
        .nth(taken)
        .map_or(text.len(), |(offset, _)| offset);
    Some((&text[..boundary], &text[boundary..]))
}

#[cfg(test)]
#[path = "query_tests.rs"]
mod tests;
