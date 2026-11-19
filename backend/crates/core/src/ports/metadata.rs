//! Metadata providers: TMDB, TVDB.

use async_trait::async_trait;

use crate::domain::{
    media::{ExternalIds, MediaKind, MediaRef},
    CoreError,
};

/// One season of a series.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeasonInfo {
    pub number: u32,
    pub episode_count: u32,
}

/// Details of one title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaDetails {
    pub media: MediaRef,
    pub original_title: Option<String>,
    /// Other titles, for searching.
    pub aliases: Vec<String>,
    pub overview: Option<String>,
    /// Path or key of the poster image, served through the server's image proxy.
    pub poster: Option<String>,
    /// Empty for movies.
    pub seasons: Vec<SeasonInfo>,
}

/// A title in a list.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaSummary {
    pub media: MediaRef,
    pub poster: Option<String>,
    pub rating: Option<f32>,
}

/// What to list on a discover page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoverQuery {
    pub kind: MediaKind,
    /// `trending`, `popular`, `search`, or a provider-specific list name.
    pub list: String,
    pub genre_ids: Vec<u32>,
    pub year: Option<u16>,
    /// Free-text search query, used when `list` is `search`.
    pub query: Option<String>,
    pub page: u32,
}

/// One page of a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub page: u32,
    pub total_pages: u32,
}

/// One configured metadata provider.
#[async_trait]
pub trait MetadataProvider: Send + Sync {
    /// Details of a title. `NotFound` when the provider has no such title.
    async fn details(&self, media: &MediaRef) -> Result<MediaDetails, CoreError>;

    /// A page of a list. Read-only.
    async fn discover(&self, query: &DiscoverQuery) -> Result<Page<MediaSummary>, CoreError>;

    /// Fills in the ids the provider can map from the ones given.
    async fn resolve_ids(
        &self,
        kind: MediaKind,
        ids: &ExternalIds,
    ) -> Result<ExternalIds, CoreError>;
}
