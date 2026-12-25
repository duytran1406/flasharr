//! Discovery DTOs (task M7-1).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use flasharr_core::{
    app::discovery::{DiscoveryItem, LibraryState},
    domain::acquisition::AcquisitionState,
    ports::MediaSummary,
};

/// One genre.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct GenreDto {
    pub id: u32,
    pub name: Option<String>,
}

/// One keyword tag.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct KeywordDto {
    pub id: u32,
    pub name: String,
}

/// A reference to a collection a movie belongs to.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct MediaCollectionRefDto {
    pub id: u32,
    pub name: Option<String>,
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
}

/// One dated release of a movie in a country.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ReleaseDateDto {
    pub country: String,
    pub date: String,
    pub kind: Option<u32>,
    pub certification: Option<String>,
}

/// The TV rating of one country.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ContentRatingDto {
    pub country: String,
    pub rating: String,
}

/// One discovery item: TMDB data plus library and acquisition state.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DiscoveryItemDto {
    /// TMDB id when known.
    pub tmdb_id: Option<u32>,
    pub title: String,
    pub original_title: Option<String>,
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
    pub overview: Option<String>,
    /// Release date or first air date as YYYY-MM-DD, when known.
    pub release_date: Option<String>,
    pub vote_average: Option<f32>,
    pub genre_ids: Vec<u32>,
    /// `movie` or `series`.
    pub media_type: String,
    /// Library state from Sonarr or Radarr, `None` when not in the library.
    pub library: Option<LibraryStateDto>,
    /// Typed acquisition state, `None` when no download is in flight.
    pub acquisition_state: Option<String>,
}

/// Library state embedded in a discovery item.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct LibraryStateDto {
    #[ts(type = "number")]
    pub library_id: i64,
    pub monitored: bool,
    pub has_file: bool,
    pub path: Option<String>,
    /// Quality profile name, when the manager exposes it.
    pub quality_profile: Option<String>,
    /// Delay profile name, when the manager exposes it.
    pub delay_profile: Option<String>,
    /// Tags the manager has on this title.
    pub tags: Vec<String>,
    /// Root folder path of this title.
    pub root_folder_path: Option<String>,
}

/// The heading of a collection page.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct CollectionHeaderDto {
    pub name: Option<String>,
    pub overview: Option<String>,
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
}

/// A page of discovery items.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DiscoveryPageDto {
    pub items: Vec<DiscoveryItemDto>,
    pub page: u32,
    pub total_pages: u32,
    /// Present only for a collection.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub header: Option<CollectionHeaderDto>,
}

/// Body of `GET /api/discovery/calendar`.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DiscoveryCalendarDto {
    pub items: Vec<DiscoveryItemDto>,
}

/// One season of a series detail.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SeasonDto {
    pub number: u32,
    pub episode_count: u32,
    pub name: Option<String>,
    pub overview: Option<String>,
    pub poster_path: Option<String>,
    pub air_date: Option<String>,
}

/// One episode of a season (ADR 0016 §2/§7). Distinct from
/// `library::EpisodeDto` because ts-rs exports by basename.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DiscoveryEpisodeDto {
    pub id: Option<u32>,
    pub name: String,
    pub overview: Option<String>,
    pub still_path: Option<String>,
    pub air_date: Option<String>,
    pub episode_number: u32,
    pub season_number: u32,
    pub vote_average: Option<f32>,
}

/// Body of `GET /api/discovery/series/:id/season/:season` (ADR 0016 §5).
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DiscoverySeasonDetailDto {
    pub season_number: u32,
    pub name: Option<String>,
    pub overview: Option<String>,
    pub poster_path: Option<String>,
    pub episodes: Vec<DiscoveryEpisodeDto>,
}

/// Body of `GET /api/discovery/tv/resolve/:id` (ADR 0016 §4).
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct TvResolutionDto {
    pub canonical_tvdb_id: u32,
    pub legacy_tmdb_id: u32,
    pub is_canonical_tv_route: bool,
}

/// Body of `GET /api/discovery/movie/:id` and `/api/discovery/series/:id`.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DiscoveryDetailDto {
    /// The same shape a list item carries.
    pub item: DiscoveryItemDto,
    /// Alternative titles, for a search box or a rename.
    pub aliases: Vec<String>,
    /// Series only; empty for a movie.
    pub seasons: Vec<SeasonDto>,
    // --- ADR 0016 §5 flat fields from MediaDetails ---
    pub tagline: Option<String>,
    pub runtime: Option<u32>,
    pub status: Option<String>,
    #[ts(type = "number | null")]
    pub revenue: Option<u64>,
    #[ts(type = "number | null")]
    pub budget: Option<u64>,
    pub original_language: Option<String>,
    pub genres: Vec<GenreDto>,
    pub keywords: Vec<KeywordDto>,
    pub belongs_to_collection: Option<MediaCollectionRefDto>,
    pub release_dates: Vec<ReleaseDateDto>,
    pub content_ratings: Vec<ContentRatingDto>,
    pub number_of_seasons: Option<u32>,
    pub number_of_episodes: Option<u32>,
    pub episode_run_time: Vec<u32>,
    pub imdb_id: Option<String>,
    pub tvdb_id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub trailer_youtube_key: Option<String>,
    #[serde(default)]
    pub origin_countries: Vec<String>,
    #[serde(default)]
    pub watch_provider_ids: Vec<u32>,
}

/// Response of `GET /api/discovery/trailer/:kind/:id` (ADR 0020 P0.6).
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct TrailerDto {
    pub youtube_key: Option<String>,
    pub name: Option<String>,
    pub official: bool,
}

/// Response of `GET /api/discovery/calendar/feed-token` (ADR 0020 P0.5).
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct CalendarFeedTokenDto {
    pub token: String,
    pub ics_path: String,
}

/// One partially-owned collection surfaced on `/discover` ("Finish the Collection" — ADR 0020 P0.6).
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct IncompleteCollectionDto {
    pub tmdb_collection_id: u32,
    pub name: String,
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
    pub owned_count: u32,
    pub total_parts: u32,
    pub missing_parts: Vec<DiscoveryItemDto>,
}

impl From<DiscoveryItem> for DiscoveryItemDto {
    fn from(item: DiscoveryItem) -> Self {
        let MediaSummary {
            media,
            original_title,
            overview,
            poster,
            backdrop,
            release_date,
            rating,
            genre_ids,
        } = item.summary;
        let resolved_date = release_date.or_else(|| {
            item.air_date
                .map(|ts| crate::http::routes::discovery::format_iso_date_from_ms(ts.millis()))
        });
        Self {
            tmdb_id: media.ids.tmdb,
            title: media.title,
            original_title,
            poster_path: poster,
            backdrop_path: backdrop,
            overview,
            release_date: resolved_date,
            vote_average: rating,
            genre_ids,
            media_type: match media.kind {
                flasharr_core::domain::media::MediaKind::Movie => "movie".into(),
                flasharr_core::domain::media::MediaKind::Series => "series".into(),
            },
            library: item.library.map(LibraryStateDto::from),
            acquisition_state: item.acquisition_state.map(state_name),
        }
    }
}

impl From<LibraryState> for LibraryStateDto {
    fn from(state: LibraryState) -> Self {
        Self {
            library_id: state.library_id,
            monitored: state.monitored,
            has_file: state.has_file,
            path: state.path,
            quality_profile: state.quality_profile,
            delay_profile: state.delay_profile,
            tags: state.tags,
            root_folder_path: state.root_folder_path,
        }
    }
}

/// One credited character role in an aggregate cast roster.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CreditRoleDto {
    pub character: String,
    pub episode_count: Option<u32>,
}

/// One cast or guest-star credit entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CreditEntryDto {
    pub person_id: u32,
    pub name: String,
    pub character: Option<String>,
    pub roles: Vec<CreditRoleDto>,
    pub order: Option<u32>,
    pub episode_count: Option<u32>,
    pub known_for_department: Option<String>,
    pub credit_group: String,
    pub source: String,
    pub profile_path: Option<String>,
    pub character_image: Option<String>,
    pub gender: Option<u8>,
}

/// Casting credits response for a movie, season aggregate, or episode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MediaCreditsDto {
    pub tmdb_id: Option<u32>,
    pub season_number: Option<u32>,
    pub episode_number: Option<u32>,
    pub source: String,
    pub cast: Vec<CreditEntryDto>,
    pub guest_stars: Vec<CreditEntryDto>,
    pub season_aggregate_cast: Vec<CreditEntryDto>,
}

impl From<flasharr_core::ports::CreditEntry> for CreditEntryDto {
    fn from(entry: flasharr_core::ports::CreditEntry) -> Self {
        Self {
            person_id: entry.person_id,
            name: entry.name,
            character: entry.character,
            roles: entry
                .roles
                .into_iter()
                .map(|r| CreditRoleDto {
                    character: r.character,
                    episode_count: r.episode_count,
                })
                .collect(),
            order: entry.order,
            episode_count: entry.episode_count,
            known_for_department: entry.known_for_department,
            credit_group: entry.credit_group,
            source: entry.source,
            profile_path: entry.profile_path,
            character_image: entry.character_image,
            gender: entry.gender,
        }
    }
}

impl From<flasharr_core::ports::MediaCredits> for MediaCreditsDto {
    fn from(credits: flasharr_core::ports::MediaCredits) -> Self {
        Self {
            tmdb_id: credits.media.ids.tmdb,
            season_number: credits.season_number,
            episode_number: credits.episode_number,
            source: credits.source,
            cast: credits.cast.into_iter().map(CreditEntryDto::from).collect(),
            guest_stars: credits
                .guest_stars
                .into_iter()
                .map(CreditEntryDto::from)
                .collect(),
            season_aggregate_cast: credits
                .season_aggregate_cast
                .into_iter()
                .map(CreditEntryDto::from)
                .collect(),
        }
    }
}

fn state_name(state: AcquisitionState) -> String {
    use AcquisitionState::*;
    match state {
        Queued => "queued",
        Resolving => "resolving",
        Downloading => "downloading",
        Placing => "placing",
        Importing => "importing",
        Completed => "completed",
        Paused => "paused",
        Waiting => "waiting",
        Failed => "failed",
        Cancelled => "cancelled",
    }
    .to_owned()
}
