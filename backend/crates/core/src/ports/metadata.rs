//! Metadata providers: TMDB, TVDB.

use async_trait::async_trait;

use crate::domain::{
    media::{ExternalIds, MediaKind, MediaRef},
    CoreError,
};

/// One genre a title belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Genre {
    pub id: u32,
    pub name: Option<String>,
}

/// One keyword tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keyword {
    pub id: u32,
    pub name: String,
}

/// A reference to a collection a movie belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionRef {
    pub id: u32,
    pub name: Option<String>,
    pub poster: Option<String>,
    pub backdrop: Option<String>,
}

/// One dated release of a movie in a country.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseDate {
    pub country: String,
    pub date: String,
    pub kind: Option<u32>,
    pub certification: Option<String>,
}

/// The TV rating of one country.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentRating {
    pub country: String,
    pub rating: String,
}

/// One season of a series.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeasonInfo {
    pub number: u32,
    pub episode_count: u32,
    pub name: Option<String>,
    pub overview: Option<String>,
    pub poster: Option<String>,
    pub air_date: Option<String>,
}

/// One episode of a season.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EpisodeInfo {
    pub id: Option<u32>,
    pub name: String,
    pub overview: Option<String>,
    pub still_path: Option<String>,
    pub air_date: Option<String>,
    pub episode_number: u32,
    pub season_number: u32,
    pub vote_average: Option<f32>,
}

/// One season with its episodes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SeasonDetails {
    pub season: SeasonInfo,
    pub episodes: Vec<EpisodeInfo>,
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
    pub tagline: Option<String>,
    pub runtime: Option<u32>,
    pub status: Option<String>,
    pub revenue: Option<u64>,
    pub budget: Option<u64>,
    pub original_language: Option<String>,
    pub genres: Vec<Genre>,
    pub keywords: Vec<Keyword>,
    pub belongs_to_collection: Option<CollectionRef>,
    pub release_dates: Vec<ReleaseDate>,
    pub content_ratings: Vec<ContentRating>,
    pub number_of_seasons: Option<u32>,
    pub number_of_episodes: Option<u32>,
    pub episode_run_time: Vec<u32>,
}

impl Default for MediaDetails {
    fn default() -> Self {
        Self {
            media: MediaRef {
                kind: MediaKind::Movie,
                ids: ExternalIds::default(),
                title: String::new(),
                year: None,
            },
            original_title: None,
            aliases: Vec::new(),
            overview: None,
            poster: None,
            backdrop: None,
            release_date: None,
            vote_average: None,
            genre_ids: Vec::new(),
            seasons: Vec::new(),
            tagline: None,
            runtime: None,
            status: None,
            revenue: None,
            budget: None,
            original_language: None,
            genres: Vec::new(),
            keywords: Vec::new(),
            belongs_to_collection: None,
            release_dates: Vec::new(),
            content_ratings: Vec::new(),
            number_of_seasons: None,
            number_of_episodes: None,
            episode_run_time: Vec::new(),
        }
    }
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

/// A trailer or teaser video resolved from a metadata provider (ADR 0020).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrailerVideo {
    pub youtube_key: String,
    pub name: String,
    pub official: bool,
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
    /// Optional TMDB watch-provider IDs (`8` Netflix, `350` Apple TV+, `337` Disney+, etc.).
    pub watch_providers: Vec<u32>,
    /// Watch-provider region (`ISO-3166-1` alpha-2, e.g. `"US"`, `"VN"`).
    pub watch_region: Option<String>,
    /// Origin country filter (`ISO-3166-1` alpha-2, e.g. `"KR"`, `"JP"`, `"VN"`, `"US"`).
    pub origin_country: Option<String>,
    /// Optional inclusive start release/air year.
    pub year_from: Option<u16>,
    /// Optional inclusive end release/air year.
    pub year_to: Option<u16>,
    /// Optional minimum score in tenths (`70` = `7.0`).
    pub min_rating_tenths: Option<u8>,
}

impl Default for DiscoverQuery {
    fn default() -> Self {
        Self {
            kind: MediaKind::Movie,
            list: "popular".to_owned(),
            genre_ids: Vec::new(),
            year: None,
            query: None,
            source_id: None,
            page: 1,
            watch_providers: Vec::new(),
            watch_region: None,
            origin_country: None,
            year_from: None,
            year_to: None,
            min_rating_tenths: None,
        }
    }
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

    /// Details of one season of a series, with its episodes.
    ///
    /// Providers without a season endpoint answer `Unavailable`; the discovery
    /// service falls through to the next provider (ADR 0016 §2/§7).
    async fn season_details(
        &self,
        _media: &MediaRef,
        _season: u32,
    ) -> Result<SeasonDetails, CoreError> {
        Err(CoreError::unavailable(
            "This metadata provider has no season details.",
        ))
    }

    /// Best official YouTube trailer/teaser key for `media`, when available (ADR 0020).
    async fn trailer(&self, _media: &MediaRef) -> Result<Option<TrailerVideo>, CoreError> {
        Ok(None)
    }

    /// Streaming watch-provider IDs and ISO-3166-1 origin country codes for `media` (ADR 0020).
    async fn distribution_meta(
        &self,
        _media: &MediaRef,
    ) -> Result<(Vec<u32>, Vec<String>), CoreError> {
        Ok((Vec::new(), Vec::new()))
    }
}
