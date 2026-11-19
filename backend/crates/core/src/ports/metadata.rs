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
#[derive(Debug, Clone, PartialEq)]
pub struct MediaDetails {
    pub media: MediaRef,
    pub original_title: Option<String>,
    /// Other titles, for searching.
    pub aliases: Vec<String>,
    pub overview: Option<String>,
    /// Path or key of the poster image, served through the server's image proxy.
    pub poster: Option<String>,
    /// Path or key of the backdrop image.
    pub backdrop: Option<String>,
    /// Release date or first air date, as `YYYY-MM-DD`.
    pub release_date: Option<String>,
    pub vote_average: Option<f32>,
    pub genre_ids: Vec<u32>,
    /// Empty for movies.
    pub seasons: Vec<SeasonInfo>,
}

/// A title in a list.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaSummary {
    pub media: MediaRef,
    pub original_title: Option<String>,
    pub overview: Option<String>,
    pub poster: Option<String>,
    pub backdrop: Option<String>,
    /// Release date or first air date, as `YYYY-MM-DD`.
    pub release_date: Option<String>,
    pub rating: Option<f32>,
    pub genre_ids: Vec<u32>,
}

/// What to list on a discover page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoverQuery {
    pub kind: MediaKind,
    /// `trending`, `popular`, `search`, `similar`, `collection`, or a
    /// provider-specific list name.
    pub list: String,
    pub genre_ids: Vec<u32>,
    pub year: Option<u16>,
    /// Free-text search query, used when `list` is `search`.
    pub query: Option<String>,
    /// The TMDB id a `similar` or `collection` list belongs to.
    pub source_id: Option<u32>,
    pub page: u32,
}

/// The heading of a page that is not one flat list, such as a collection.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageHeader {
    pub name: Option<String>,
    pub overview: Option<String>,
    pub poster: Option<String>,
    pub backdrop: Option<String>,
}

/// One page of a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub page: u32,
    pub total_pages: u32,
    /// Only a collection fills this in.
    pub header: Option<PageHeader>,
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
