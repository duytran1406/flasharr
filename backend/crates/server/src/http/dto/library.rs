//! Library DTOs (task M5-5, ADR 0010).

use serde::Serialize;
use ts_rs::TS;

use flasharr_core::{
    app::library::{LibraryRow, ListKind},
    ports::{LibraryEntry, LibraryEpisode, LibraryKind},
};

/// One movie or series in the library, plus what Flasharr is fetching.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct LibraryItemDto {
    pub library_id: i64,
    /// `sonarr` or `radarr`.
    pub library: String,
    pub title: String,
    pub year: Option<u16>,
    pub monitored: bool,
    pub has_file: bool,
    pub path: Option<String>,
    /// Series only.
    pub season_count: Option<u32>,
    /// Series only.
    pub episode_file_count: Option<u32>,
    /// Series only: total episodes (for a "missing" count).
    pub total_episode_count: Option<u32>,
    /// Movies only.
    pub runtime_minutes: Option<u32>,
    /// The next airing or the release date, in milliseconds since the epoch.
    pub air_date: Option<i64>,
    /// Quality profile name, when the manager exposes it.
    pub quality_profile: Option<String>,
    /// Delay profile name, when the manager exposes it.
    pub delay_profile: Option<String>,
    /// Tags the manager has on this title.
    pub tags: Vec<String>,
    /// Root folder path of this title.
    pub root_folder_path: Option<String>,
    /// Bytes on disk, when the manager reports it.
    #[ts(type = "number | null")]
    pub size_on_disk: Option<i64>,
    /// Series status (`continuing`/`ended`/`upcoming`) or movie release status.
    pub status: Option<String>,
    /// Genre labels.
    pub genres: Vec<String>,
    /// Community rating.
    pub rating: Option<f32>,
    /// Poster image path, served through the image proxy.
    pub poster: Option<String>,
    /// TMDB id, when known.
    pub tmdb_id: Option<u32>,
    /// TVDB id, when known.
    pub tvdb_id: Option<u32>,
    /// Radarr collection membership.
    pub collection: Option<CollectionRefDto>,
    /// The acquisition in flight for this title, if any.
    pub acquisition: Option<LibraryAcquisitionDto>,
    // Regular episodes that have aired, have no known air date, or already have a file.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub coverage_episode_count: Option<u32>,
    // Regular episodes with a file, including early releases.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub coverage_file_count: Option<u32>,
}

/// A Radarr collection a movie belongs to.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct CollectionRefDto {
    pub tmdb_id: u32,
    pub name: String,
}

/// The acquisition shown next to a library item.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct LibraryAcquisitionDto {
    pub id: String,
    /// The acquisition state, as `GET /api/acquisitions` spells it.
    pub state: String,
}

/// Body of `GET /api/library/movies` and `/api/library/series`.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct LibraryListDto {
    pub items: Vec<LibraryItemDto>,
    pub total: u32,
}

/// One on-disk video file tracked by the embedded library catalog.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct LibraryFileDto {
    #[ts(type = "number")]
    pub id: i64,
    pub relative_path: String,
    pub absolute_path: String,
    pub expected_relative_path: Option<String>,
    pub needs_rename: bool,
    #[ts(type = "number")]
    pub size_bytes: i64,
    pub quality_name: String,
    pub quality_score: i32,
    pub custom_format_score: i32,
    pub resolution: Option<String>,
    pub source: Option<String>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub hdr_flags: Vec<String>,
    pub languages: Vec<String>,
    pub release_group: Option<String>,
    pub original_release: Option<String>,
    pub placed_kind: String,
    #[ts(type = "number")]
    pub imported_at: i64,
    pub season: Option<u32>,
    pub episodes: Vec<u32>,
}

/// Per-season monitoring and completion rollup on a series detail response.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SeasonSummaryDto {
    pub season_number: u32,
    pub monitored: bool,
    pub episode_count: u32,
    pub episode_file_count: u32,
    #[ts(type = "number")]
    pub size_on_disk: i64,
}

/// Per-title release grab, import, upgrade, failure, or file-delete event.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct TitleHistoryItemDto {
    #[ts(type = "number")]
    pub id: i64,
    pub event_type: String,
    pub release_title: String,
    pub quality_name: Option<String>,
    pub score: Option<i32>,
    pub season_number: Option<u32>,
    pub episode_number: Option<u32>,
    pub file_path: Option<String>,
    pub message: Option<String>,
    pub failed: bool,
    #[ts(type = "number")]
    pub created_at: i64,
}

/// Per-title blocked release entry.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct TitleBlocklistItemDto {
    #[ts(type = "number")]
    pub id: i64,
    pub release_title: String,
    pub quality_name: Option<String>,
    pub reason: String,
    #[ts(type = "number")]
    pub created_at: i64,
}

/// Per-title wanted / upgrade / delay-hold automation entry.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct TitleWantedItemDto {
    #[ts(type = "number")]
    pub id: i64,
    pub target_key: String,
    pub season_number: Option<u32>,
    pub episode_number: Option<u32>,
    pub reason: String,
    pub state: String,
    #[ts(type = "number | null")]
    pub last_searched_at: Option<i64>,
    #[ts(type = "number | null")]
    pub hold_until_ms: Option<i64>,
    pub last_error: Option<String>,
}

/// Body of `GET /api/library/movies/:id`: full Radarr-style movie detail, files, and activity.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct MovieDetailDto {
    pub movie: LibraryItemDto,
    #[ts(type = "number | null")]
    pub quality_profile_id: Option<i64>,
    #[ts(type = "number | null")]
    pub root_folder_id: Option<i64>,
    pub cutoff_met: bool,
    pub minimum_availability: String,
    pub overview: Option<String>,
    pub imdb_id: Option<String>,
    pub files: Vec<LibraryFileDto>,
    pub history: Vec<TitleHistoryItemDto>,
    pub blocklist: Vec<TitleBlocklistItemDto>,
    pub wanted: Vec<TitleWantedItemDto>,
}

/// One episode of a series.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct EpisodeDto {
    pub season: u32,
    pub episode: u32,
    pub title: String,
    pub air_date: Option<i64>,
    pub has_file: bool,
    /// The manager's id for the episode's file, when it has one.
    pub file_id: Option<i64>,
    /// The file path, when it has one.
    pub file_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub monitored: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cutoff_met: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub overview: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub quality_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub size_bytes: Option<i64>,
}

/// Body of `GET /api/library/series/:id`: the series, its episodes, files, and activity.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SeriesDetailDto {
    pub series: LibraryItemDto,
    pub episodes: Vec<EpisodeDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub quality_profile_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub root_folder_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub season_folder: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub series_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub network: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub overview: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub imdb_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub seasons: Option<Vec<SeasonSummaryDto>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub files: Option<Vec<LibraryFileDto>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub history: Option<Vec<TitleHistoryItemDto>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub blocklist: Option<Vec<TitleBlocklistItemDto>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub wanted: Option<Vec<TitleWantedItemDto>>,
}

/// Body of `GET /api/library/calendar`.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct CalendarDto {
    pub items: Vec<LibraryItemDto>,
}

impl From<LibraryRow> for LibraryItemDto {
    fn from(row: LibraryRow) -> Self {
        let LibraryEntry {
            library_id,
            kind,
            title,
            year,
            monitored,
            has_file,
            path,
            season_count,
            episode_file_count,
            total_episode_count,
            coverage_episode_count,
            coverage_file_count,
            runtime_minutes,
            air_date,
            quality_profile,
            delay_profile,
            tags,
            root_folder_path,
            size_on_disk,
            status,
            genres,
            rating,
            poster,
            tmdb_id,
            tvdb_id,
            collection,
        } = row.entry;
        Self {
            library_id,
            library: kind_name(kind).to_owned(),
            title,
            year,
            monitored,
            has_file,
            path,
            season_count,
            episode_file_count,
            total_episode_count,
            runtime_minutes,
            air_date: air_date.map(|at| at.millis()),
            quality_profile,
            delay_profile,
            tags,
            root_folder_path,
            size_on_disk,
            status,
            genres,
            rating,
            poster,
            tmdb_id,
            tvdb_id,
            collection: collection.map(CollectionRefDto::from),
            acquisition: row.acquisition.map(|acq| LibraryAcquisitionDto {
                id: acq.id,
                state: state_name(acq.state),
            }),
            coverage_episode_count,
            coverage_file_count,
        }
    }
}

impl From<flasharr_core::ports::CollectionRef> for CollectionRefDto {
    fn from(collection: flasharr_core::ports::CollectionRef) -> Self {
        Self {
            tmdb_id: collection.tmdb_id,
            name: collection.name,
        }
    }
}

impl From<LibraryEpisode> for EpisodeDto {
    fn from(episode: LibraryEpisode) -> Self {
        Self {
            season: episode.season,
            episode: episode.episode,
            title: episode.title,
            air_date: episode.air_date.map(|at| at.millis()),
            has_file: episode.has_file,
            file_id: episode.file_id,
            file_path: episode.file_path,
            monitored: Some(episode.monitored),
            cutoff_met: Some(episode.cutoff_met),
            overview: episode.overview,
            quality_name: None,
            size_bytes: None,
        }
    }
}

/// The `library` field of a DTO.
pub fn kind_name(kind: LibraryKind) -> &'static str {
    match kind {
        LibraryKind::Sonarr => "sonarr",
        LibraryKind::Radarr => "radarr",
    }
}

/// The list kind a path names.
pub fn list_kind(kind: ListKind) -> &'static str {
    match kind {
        ListKind::Movies => "movies",
        ListKind::Series => "series",
    }
}

/// The acquisition state as the API spells it (snake_case, like the events).
pub fn state_name(state: flasharr_core::domain::acquisition::AcquisitionState) -> String {
    use flasharr_core::domain::acquisition::AcquisitionState::*;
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
