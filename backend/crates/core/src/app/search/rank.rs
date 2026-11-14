//! Group ranking.
//!
//! One score per group, from the attributes the row already shows — quality,
//! seeders, cache state — so the order is explained by what is on screen
//! (`ACCEPTANCE.md` A-M3-3). The domain scorer supplies the quality total;
//! this module composes it into the display rank. Equal ranks keep their
//! arrival order (B-SRCH-09), which the stable sort and the fixed
//! insertion-order iteration of [`super::group::GroupSet`] guarantee.

use super::group::CandidateGroup;
use crate::domain::release::CacheState;

/// How much each signal weighs in the rank.
///
/// Quality carries the most weight and the other two are bonuses small
/// enough to never outrank a quality step: a 1080p release outranks a 720p
/// one whatever the seeders say (B-SRCH-17).
const QUALITY_WEIGHT: f32 = 1.0;
const SEEDERS_WEIGHT: f32 = 0.1;
/// The bonus for a release already cached on a debrid service (B-SRCH-17:
/// cache state is a ranking input).
const CACHED_BONUS: f32 = 0.05;
/// The seeders count that counts as fully seeded: ln(10,001).
const MAX_SEEDERS: f32 = 10_000.0;

/// The rank of one group. Higher ranks sort first.
///
/// Quality (normalized to 0..=1 over the domain scorer's 300-point scale) is
/// the primary signal, seeders (log-scaled, capped) secondary, and a cached
/// release gets a small bonus because it can start at once.
pub fn rank_group(group: &CandidateGroup) -> f32 {
    let quality_norm = (group.quality as f32 / 300.0).clamp(0.0, 1.0);
    let seeders_norm = group
        .seeders
        .map(seeder_scale)
        .unwrap_or(0.0)
        .clamp(0.0, 1.0);
    let cached = if group
        .candidates
        .iter()
        .any(|candidate| matches!(candidate.cache, CacheState::Cached { .. }))
    {
        1.0
    } else {
        0.0
    };
    quality_norm * QUALITY_WEIGHT + seeders_norm * SEEDERS_WEIGHT + cached * CACHED_BONUS
}

/// Seeders on a log scale: 0 seeders is 0, fully seeded is 1.
fn seeder_scale(seeders: u32) -> f32 {
    ((seeders as f32 + 1.0).ln() / (MAX_SEEDERS + 1.0).ln()).clamp(0.0, 1.0)
}

/// Groups sorted by rank, best first.
///
/// A stable sort, so groups with equal rank keep their relative order: the
/// caller's insertion order (B-SRCH-09, no hash-map order).
pub fn rank_groups(mut groups: Vec<CandidateGroup>) -> Vec<CandidateGroup> {
    groups.sort_by(|a, b| rank_group(b).total_cmp(&rank_group(a)));
    groups
}

#[cfg(test)]
#[path = "rank_tests.rs"]
mod tests;
