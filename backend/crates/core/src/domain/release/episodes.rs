//! Episode numbers: the absolute mapping and the coverage a parsed name or a
//! torrent's evidence claims.
//!
//! The absolute mapping is rule 2.3/13: TVDB episodes numbered 1..n in
//! (season, episode) order, season 0 ignored. The legacy test
//! `tvdb_absolute_mapping_uses_inferred_flat_season_only` pins how the index is
//! built; it is an app-level test (M3-7's TVDB adapter); the domain holds the
//! pure arithmetic, ported with its own tests.

use super::evidence::TorrentEvidence;

/// The (season, episode) an absolute number refers to, given the season
/// lengths in order (season, episode count), season 0 excluded.
///
/// Returns `None` when the absolute number is 0 or past the end.
pub fn from_absolute(absolute: u32, season_lengths: &[(u32, u32)]) -> Option<(u32, u32)> {
    if absolute == 0 {
        return None;
    }
    let mut remaining = absolute;
    for (season, length) in season_lengths {
        if *length == 0 {
            continue;
        }
        if remaining <= *length {
            return Some((*season, remaining));
        }
        remaining -= *length;
    }
    None
}

/// The absolute number of one (season, episode), given the season lengths.
///
/// This is the mapping the TV path used to compare a name's episode number
/// against an absolute query (rule 47: "the parsed (absolute-mapped) season and
/// episode must equal the request").
pub fn to_absolute(season: u32, episode: u32, season_lengths: &[(u32, u32)]) -> Option<u32> {
    if episode == 0 {
        return None;
    }
    let mut offset = 0u32;
    for (s, length) in season_lengths {
        if *s == season {
            return if episode <= *length {
                Some(offset + episode)
            } else {
                None
            };
        }
        if *s < season {
            offset = offset.saturating_add(*length);
        }
    }
    None
}

/// The seasons a torrent's evidence covers.
///
/// Rule 53's FIX (a verified season pack satisfying an episode search) is a
/// search-service decision made against the evidence: the covered episodes are
/// listed, so the service can check whether the target episode is among them
/// without trusting the release name.
pub fn covered_seasons(evidence: &TorrentEvidence) -> Vec<u32> {
    let mut seasons: Vec<u32> = evidence
        .covered_episodes
        .iter()
        .filter_map(|ep| ep.season)
        .collect();
    seasons.sort_unstable();
    seasons.dedup();
    seasons
}

#[cfg(test)]
#[path = "episodes_tests.rs"]
mod tests;
