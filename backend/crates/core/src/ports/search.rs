//! Search sources: Fshare, Prowlarr, Stremio add-ons, and later others.

use async_trait::async_trait;

use crate::domain::{
    ids::SourceId,
    info_hash::InfoHash,
    locator::Locator,
    media::{MediaRef, Target},
    release::CacheState,
    CoreError,
};

/// What is being searched for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchQuery {
    pub media: MediaRef,
    pub target: Target,
    /// Other titles of the same media (translations, original title), best first.
    pub aliases: Vec<String>,
}

/// What a source can search for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SearchCaps {
    pub movies: bool,
    pub episodes: bool,
    pub season_packs: bool,
    /// The source needs an external id (IMDb, TMDB) and cannot search by title alone.
    pub needs_external_ids: bool,
}

/// A result as the source gave it, before parsing and scoring.
///
/// Parsing the name into a [`crate::domain::release::Release`] happens once, in the
/// core, so every source is judged by the same rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawCandidate {
    /// The release or file name.
    pub name: String,
    /// A file name, when the source knows it separately from the release name.
    pub file_name: Option<String>,
    pub size_bytes: Option<u64>,
    pub locator: Locator,
    pub info_hash: Option<InfoHash>,
    pub seeders: Option<u32>,
    /// Where inside the source it came from, for display: an indexer or add-on name.
    pub origin_label: Option<String>,
    /// Pre-known Debrid cache state reported directly by the source (for example,
    /// an instant-cached stream from a Debrid-configured Stremio add-on).
    pub cache_hint: Option<CacheState>,
    /// Verified primary media files inside this candidate's pack/batch (for example,
    /// from TorBox `torrents/mylist`). Empty when the source did not provide a manifest.
    pub files: Vec<crate::domain::search::PackFileInfo>,
}

/// One configured search source.
#[async_trait]
pub trait SearchSource: Send + Sync {
    /// The configured instance this source belongs to.
    fn id(&self) -> SourceId;

    /// Human-readable display label for live search progress badges.
    fn label(&self) -> String {
        self.id().to_string()
    }

    /// What this source can search for. The search service does not call
    /// [`SearchSource::search`] for a query the source cannot answer.
    fn capabilities(&self) -> SearchCaps;

    /// Finds candidates for the query.
    ///
    /// The caller applies the deadline and may drop the future at any time.
    /// Returns an empty list when nothing matches; an error only when the search
    /// itself failed (`Unavailable` when the source is unreachable or disabled,
    /// `Auth` for bad credentials, `RateLimited` when asked to slow down).
    async fn search(&self, query: &SearchQuery) -> Result<Vec<RawCandidate>, CoreError>;
}
