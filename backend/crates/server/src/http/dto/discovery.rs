//! Discovery DTOs (task M7-1).

use serde::Serialize;
use ts_rs::TS;

use flasharr_core::{
    app::discovery::{DiscoveryItem, LibraryState},
    domain::acquisition::AcquisitionState,
    ports::MediaSummary,
};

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
        Self {
            tmdb_id: media.ids.tmdb,
            title: media.title,
            original_title,
            poster_path: poster,
            backdrop_path: backdrop,
            overview,
            release_date,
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
