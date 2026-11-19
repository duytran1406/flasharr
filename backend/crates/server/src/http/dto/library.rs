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
}

/// Body of `GET /api/library/series/:id`: the series and its episodes.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SeriesDetailDto {
    pub series: LibraryItemDto,
    pub episodes: Vec<EpisodeDto>,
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
