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

/// One matched trait / custom-format point contribution in an explainable verdict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraitScore {
    pub label: String,
    pub points: i32,
}

/// Explainable release verdict ("Why Chosen / Why Rejected" — ADR 0020 P0.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseVerdict {
    pub accepted: bool,
    pub total_score: i32,
    pub quality_rung: Option<String>,
    pub source_tier: String,
    pub matched_traits: Vec<TraitScore>,
    pub rejection_reasons: Vec<String>,
}

/// One verified media file inside a multi-file pack/batch (e.g. from TorBox
/// `mylist` or `checkcached?list_files=true`), analyzed via `analyze_metainfo`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackFileInfo {
    /// Short display filename (basename).
    pub name: String,
    /// Full relative path inside the torrent/batch.
    pub path: String,
    pub size_bytes: u64,
    /// Remote debrid file ID when provided by `mylist` (`None` for `checkcached`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub season: Option<u32>,
    #[serde(default)]
    pub episodes: Vec<u32>,
}

/// How a search result row is delivered when grabbed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryKind {
    Torrent,
    DebridCached,
    HostedFile,
    DirectStream,
    HlsStream,
}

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
    /// Structured explainable verdict breakdown (quality rung, traits, source tier, rejections).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verdict: Option<ReleaseVerdict>,
    /// Verified primary media files inside this batch/pack, when returned by a Debrid manifest.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<PackFileInfo>,
    /// Underlying delivery mechanism of the best offer for this row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery_kind: Option<DeliveryKind>,
}
