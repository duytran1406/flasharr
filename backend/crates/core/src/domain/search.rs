//! The search result as the browser sees it.
//!
//! A row is one release, with the sources that offer it. The browser holds
//! candidate ids and never a download URL (A-M3-5, spec rule 4.6): the
//! locator stays in the session and is resolved when the user grabs.

use serde::{Deserialize, Serialize};

use super::{
    ids::CandidateId,
    release::{CacheState, Coverage},
};

/// One release in the result list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchRow {
    /// The candidate id of the row's first offer; a grab may name any offer.
    pub id: CandidateId,
    /// The release name as the source gave it.
    pub name: String,
    /// What the release covers: a movie, episodes of a season, or a season.
    pub coverage: Coverage,
    /// The quality total, for the badges.
    pub quality: i32,
    /// The size in bytes, when the source knew it.
    pub size_bytes: Option<u64>,
    /// The most seeds any offer reports.
    pub seeders: Option<u32>,
    /// Whether a debrid service already holds it.
    pub cache: CacheState,
    /// The candidate ids of every offer of this release.
    pub candidates: Vec<CandidateId>,
    /// The source ids that offer this release.
    pub sources: Vec<String>,
}
