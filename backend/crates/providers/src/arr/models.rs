//! Typed models for Sonarr and Radarr `/api/v3/` responses and requests.
//!
//! All fields are what the API returns; unknown fields are dropped by serde.
//! No `serde_json::Value`: every field that matters has a named Rust type.

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Series (Sonarr)
// ---------------------------------------------------------------------------

/// One series entry from `GET /api/v3/series/{id}` or `GET /api/v3/series?tvdbId=…`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrSeries {
    pub id: i64,
    pub monitored: bool,
    pub statistics: Option<SeriesStatistics>,
    pub path: Option<String>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub year: u16,
    /// When the next episode airs, as Sonarr writes it.
    ///
    /// Sonarr reports this as a bare RFC 3339 **string**
    /// (`"2026-11-22T03:20:00Z"`), not as an object. Declaring it as a struct
    /// failed the whole series list with "unexpected response for the series
    /// list" (503) as soon as any series had a future airing.
    #[serde(default)]
    pub next_airing: Option<String>,
    /// The quality profile id Sonarr has on this series.
    #[serde(default)]
    pub quality_profile_id: Option<i64>,
    /// The tag ids Sonarr has on this series.
    #[serde(default)]
    pub tags: Vec<i64>,
    /// The root folder path, when Sonarr reports it.
    #[serde(default)]
    pub root_folder_path: Option<String>,
    /// `continuing`, `ended`, `upcoming`, `deleted`.
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub ratings: Option<Ratings>,
    #[serde(default)]
    pub images: Vec<MediaCover>,
    #[serde(default)]
    pub remote_poster: Option<String>,
    #[serde(default)]
    pub tvdb_id: Option<u32>,
}

/// The `statistics` sub-object inside a series entry.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesStatistics {
    pub episode_file_count: u32,
    #[serde(default)]
    pub season_count: u32,
    #[serde(default)]
    pub episode_count: u32,
    #[serde(default)]
    pub total_episode_count: u32,
    #[serde(default)]
    pub size_on_disk: Option<i64>,
}

/// One episode from `GET /api/v3/episode?seriesId={id}`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrEpisode {
    /// The episode's own id. Older fixtures omit it, so it is optional here;
    /// the import-confirmation code paths do not read it.
    #[serde(default)]
    pub id: Option<i64>,
    pub season_number: u32,
    pub episode_number: u32,
    pub has_file: bool,
    /// The id of the imported file; `None` when the episode has none.
    pub episode_file_id: Option<i64>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub air_date_utc: Option<String>,
    #[serde(default)]
    pub monitored: bool,
}

/// One file from `GET /api/v3/episodefile?seriesId={id}`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrEpisodeFile {
    pub id: i64,
    /// Absolute path inside Sonarr's container; may be absent on newer versions.
    pub path: Option<String>,
    pub relative_path: Option<String>,
}

/// Body sent to `POST /api/v3/series` to add a series.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddSeriesRequest {
    pub tvdb_id: u32,
    pub title: String,
    pub quality_profile_id: i64,
    pub root_folder_path: String,
    pub monitored: bool,
    pub tags: Vec<i64>,
    pub season_folder: bool,
    pub search_for_missing_episodes: bool,
}

/// Body sent to `PUT /api/v3/series/{id}` to edit a series. The fields that
/// change are read from the existing series, so `PUT` replaces the resource.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSeriesRequest {
    pub id: i64,
    pub monitored: bool,
    pub quality_profile_id: i64,
    pub root_folder_path: String,
    pub tags: Vec<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub move_files: Option<bool>,
}

/// Body sent to `PUT /api/v3/series/editor` for a bulk edit.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesEditorRequest {
    pub series_ids: Vec<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monitored: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality_profile_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root_folder_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<i64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub move_files: Option<bool>,
}

/// Body sent to `DELETE /api/v3/series/editor` for a bulk delete.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesBulkDeleteRequest {
    pub series_ids: Vec<i64>,
    pub delete_files: bool,
    pub add_import_list_exclusion: bool,
}

/// Body sent to `PUT /api/v3/episode/monitor`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorEpisodesRequest {
    pub episode_ids: Vec<i64>,
    pub monitored: bool,
}

/// Body sent to `PUT /api/v3/movie/monitor`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorMoviesRequest {
    pub movie_ids: Vec<i64>,
    pub monitored: bool,
}

/// Body sent to `POST /api/v3/seasonpass`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeasonPassRequest {
    pub series: Vec<SeasonPassSeries>,
}

/// One series entry in a season pass body.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeasonPassSeries {
    pub id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monitored: Option<bool>,
    pub seasons: Vec<SeasonPassSeason>,
}

/// One season in a season pass entry.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeasonPassSeason {
    pub season_number: u32,
    pub monitored: bool,
}

// ---------------------------------------------------------------------------
// Movie (Radarr)
// ---------------------------------------------------------------------------

/// One movie entry from `GET /api/v3/movie/{id}` or `GET /api/v3/movie?tmdbId=…`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrMovie {
    pub id: i64,
    pub monitored: bool,
    pub has_file: bool,
    pub path: Option<String>,
    /// The movie's file, when it has one. Its id is what proves an import.
    #[serde(default)]
    pub movie_file: Option<MovieFile>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub year: u16,
    #[serde(default)]
    pub runtime: u32,
    /// ISO 8601 release date, when the movie has one.
    #[serde(default)]
    pub in_cinemas: Option<String>,
    #[serde(default)]
    pub digital_release: Option<String>,
    /// The quality profile id Radarr has on this movie.
    #[serde(default)]
    pub quality_profile_id: Option<i64>,
    /// The tag ids Radarr has on this movie.
    #[serde(default)]
    pub tags: Vec<i64>,
    /// The root folder path, when Radarr reports it.
    #[serde(default)]
    pub root_folder_path: Option<String>,
    /// `announced`, `inCinemas`, `released`, `deleted`, `tba`.
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub ratings: Option<Ratings>,
    #[serde(default)]
    pub images: Vec<MediaCover>,
    #[serde(default)]
    pub remote_poster: Option<String>,
    #[serde(default)]
    pub tmdb_id: Option<u32>,
    #[serde(default)]
    pub collection: Option<MovieCollection>,
    #[serde(default)]
    pub size_on_disk: Option<i64>,
}

/// The `movieFile` sub-object inside a movie entry.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MovieFile {
    pub id: i64,
}

/// The `collection` sub-object inside a Radarr movie.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MovieCollection {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub tmdb_id: Option<u32>,
}

/// Body sent to `POST /api/v3/movie` to add a movie.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddMovieRequest {
    pub tmdb_id: u32,
    pub title: String,
    pub quality_profile_id: i64,
    pub root_folder_path: String,
    pub monitored: bool,
    pub tags: Vec<i64>,
    pub search_for_movie: bool,
}

/// Body sent to `PUT /api/v3/movie/{id}` to edit a movie.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateMovieRequest {
    pub id: i64,
    pub monitored: bool,
    pub quality_profile_id: i64,
    pub root_folder_path: String,
    pub tags: Vec<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub move_files: Option<bool>,
}

/// Body sent to `PUT /api/v3/movie/editor` for a bulk edit.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MovieEditorRequest {
    pub movie_ids: Vec<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monitored: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality_profile_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root_folder_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<i64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub move_files: Option<bool>,
}

/// Body sent to `DELETE /api/v3/movie/editor` for a bulk delete.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MovieBulkDeleteRequest {
    pub movie_ids: Vec<i64>,
    pub delete_files: bool,
    pub add_import_exclusion: bool,
}

// ---------------------------------------------------------------------------
// Command (import request, status polling, and triggers)
// ---------------------------------------------------------------------------

/// Body sent to `POST /api/v3/command`.
///
/// The v3 spec declares `name` as a free string and the endpoint echoes
/// `CommandResource`, so the name is owned here — `run_task` posts whatever
/// `taskName` the app reports.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandRequest {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub movie_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season_number: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub episode_ids: Vec<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

impl CommandRequest {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            series_id: None,
            movie_id: None,
            season_number: None,
            episode_ids: Vec::new(),
            path: None,
        }
    }

    /// A `RescanSeries` command for one series.
    pub fn rescan_series(series_id: i64) -> Self {
        Self {
            series_id: Some(series_id),
            ..Self::new("RescanSeries")
        }
    }

    /// A `RescanMovie` command for one movie.
    pub fn rescan_movie(movie_id: i64) -> Self {
        Self {
            movie_id: Some(movie_id),
            ..Self::new("RescanMovie")
        }
    }

    /// A `SeriesSearch` command.
    pub fn series_search(series_id: i64) -> Self {
        Self {
            series_id: Some(series_id),
            ..Self::new("SeriesSearch")
        }
    }

    /// A `SeasonSearch` command.
    pub fn season_search(series_id: i64, season_number: u32) -> Self {
        Self {
            series_id: Some(series_id),
            season_number: Some(season_number),
            ..Self::new("SeasonSearch")
        }
    }

    /// An `EpisodeSearch` command.
    pub fn episode_search(episode_ids: Vec<i64>) -> Self {
        Self {
            episode_ids,
            ..Self::new("EpisodeSearch")
        }
    }

    /// A `MoviesSearch` command.
    pub fn movies_search(movie_id: i64) -> Self {
        Self {
            movie_id: Some(movie_id),
            ..Self::new("MoviesSearch")
        }
    }

    /// A `RefreshSeries` command.
    pub fn refresh_series(series_id: i64) -> Self {
        Self {
            series_id: Some(series_id),
            ..Self::new("RefreshSeries")
        }
    }

    /// A `RefreshMovie` command.
    pub fn refresh_movie(movie_id: i64) -> Self {
        Self {
            movie_id: Some(movie_id),
            ..Self::new("RefreshMovie")
        }
    }

    /// A `RenameSeries` command.
    pub fn rename_series(series_id: i64) -> Self {
        Self {
            series_id: Some(series_id),
            ..Self::new("RenameSeries")
        }
    }

    /// A `RenameMovie` command.
    pub fn rename_movie(movie_id: i64) -> Self {
        Self {
            movie_id: Some(movie_id),
            ..Self::new("RenameMovie")
        }
    }

    /// A `MissingEpisodeSearch` command.
    pub fn missing_episode_search() -> Self {
        Self::new("MissingEpisodeSearch")
    }

    /// A `CutoffUnmetEpisodeSearch` command.
    pub fn cutoff_unmet_episode_search() -> Self {
        Self::new("CutoffUnmetEpisodeSearch")
    }

    /// A `MissingMoviesSearch` command.
    pub fn missing_movies_search() -> Self {
        Self::new("MissingMoviesSearch")
    }

    /// A `CutoffUnmetMoviesSearch` command.
    pub fn cutoff_unmet_movies_search() -> Self {
        Self::new("CutoffUnmetMoviesSearch")
    }

    /// A scheduled task's `taskName`, posted as a command (ADR 0013).
    pub fn task(task_name: &str) -> Self {
        Self::new(task_name)
    }
}

/// Response from `POST /api/v3/command` or `GET /api/v3/command/{id}`.
///
/// The `id` is Sonarr/Radarr's command id — this is the ticket Flasharr
/// stores. Sonarr/Radarr do not accept or echo an external id, so the ticket
/// cannot carry the Flasharr acquisition id; the caller must map it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandResponse {
    pub id: i64,
    pub name: String,
    pub status: CommandStatus,
    pub message: Option<String>,
}

/// The `status` field of a command.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CommandStatus {
    Queued,
    Started,
    Completed,
    Failed,
    Aborted,
    Cancelled,
    // Extra variants Sonarr/Radarr may add in future.
    #[serde(other)]
    Unknown,
}

// ---------------------------------------------------------------------------
// Shared value objects
// ---------------------------------------------------------------------------

/// The `ratings` sub-object on series and movie resources.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ratings {
    #[serde(default)]
    pub value: Option<f32>,
    #[serde(default)]
    pub votes: Option<i64>,
}

/// One image in the `images` array.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaCover {
    #[serde(default)]
    pub cover_type: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub remote_url: Option<String>,
}

// ---------------------------------------------------------------------------
// System status (health check)
// ---------------------------------------------------------------------------

/// Response from `GET /api/v3/system/status`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemStatus {
    #[serde(default)]
    pub app_name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub build_time: Option<String>,
    #[serde(default)]
    pub os_name: Option<String>,
    #[serde(default)]
    pub branch: Option<String>,
}

// ---------------------------------------------------------------------------
// History (import confirmation and admin reads)
// ---------------------------------------------------------------------------

/// Response from `GET /api/v3/history?...` (paginated).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPage {
    #[serde(default)]
    pub records: Vec<HistoryRecord>,
}

/// One history entry.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRecord {
    pub id: Option<i64>,
    pub event_type: Option<String>,
    /// The download client's id for the grab; ours is the acquisition id.
    pub download_id: Option<String>,
    #[serde(default)]
    pub source_title: Option<String>,
    #[serde(default)]
    pub quality: Option<QualityWrapper>,
}

// ---------------------------------------------------------------------------
// Queue, blocklist, wanted (admin reads)
// ---------------------------------------------------------------------------

/// Generic paging wrapper from `GET /api/v3/queue`, `/blocklist`, `/wanted/*`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PagingResource<T> {
    pub records: Vec<T>,
}

/// One queue record from `GET /api/v3/queue`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueRecord {
    pub id: i64,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub size: Option<f64>,
    #[serde(default)]
    pub sizeleft: Option<f64>,
}

/// One blocklist record from `GET /api/v3/blocklist`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlocklistRecord {
    pub id: i64,
    #[serde(default)]
    pub source_title: Option<String>,
    #[serde(default)]
    pub quality: Option<QualityWrapper>,
}

/// One wanted record from `GET /api/v3/wanted/missing` or `/wanted/cutoff`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WantedRecord {
    pub id: i64,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub year: Option<u16>,
    #[serde(default)]
    pub monitored: bool,
    #[serde(default)]
    pub has_file: bool,
}

/// The `quality` sub-object used by history, blocklist and queue.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QualityWrapper {
    #[serde(default)]
    pub quality: Option<QualityItem>,
}

/// One named quality.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QualityItem {
    #[serde(default)]
    pub name: Option<String>,
}

// ---------------------------------------------------------------------------
// Configuration resources (root folders, profiles, tags, collections)
// ---------------------------------------------------------------------------

/// One root folder from `GET /api/v3/rootfolder`.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RootFolderRecord {
    #[serde(default)]
    pub id: i64,
    pub path: String,
    #[serde(default)]
    pub free_space: Option<i64>,
}

/// One quality profile from `GET /api/v3/qualityprofile`.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QualityProfileRecord {
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub items: Vec<QualityProfileItem>,
}

/// One item inside a quality profile.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QualityProfileItem {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub quality: Option<QualityItem>,
}

/// One delay profile from `GET /api/v3/delayprofile`.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DelayProfileRecord {
    pub id: i64,
    #[serde(default)]
    pub preferred_protocol: Option<String>,
    #[serde(default)]
    pub usenet_delay: Option<i64>,
    #[serde(default)]
    pub torrent_delay: Option<i64>,
}

/// One tag from `GET /api/v3/tag`.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagRecord {
    pub id: i64,
    pub label: String,
}

/// Body sent to `POST /api/v3/tag` and `PUT /api/v3/tag/{id}`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddTagRequest {
    pub label: String,
}

/// One Radarr collection from `GET /api/v3/collection`.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionRecord {
    pub id: i64,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub tmdb_id: Option<u32>,
    #[serde(default)]
    pub movies: Vec<CollectionMovieRecord>,
}

/// One movie reference inside a collection.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionMovieRecord {
    #[serde(default)]
    pub id: Option<i64>,
}

/// Body sent to `PUT /api/v3/collection` for a bulk update.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionUpdateAllRequest {
    pub collection_ids: Vec<i64>,
}

// ---------------------------------------------------------------------------
// Instance reads (disk space, health, tasks)
// ---------------------------------------------------------------------------

/// One disk space record from `GET /api/v3/diskspace`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskSpaceRecord {
    pub path: String,
    pub free_space: i64,
    pub total_space: i64,
}

/// One health record from `GET /api/v3/health`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthRecord {
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default, rename = "type")]
    pub kind: Option<String>,
}

/// One scheduled task from `GET /api/v3/system/task`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemTaskRecord {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub task_name: Option<String>,
    #[serde(default)]
    pub interval: Option<i64>,
    #[serde(default)]
    pub last_execution: Option<String>,
    #[serde(default)]
    pub next_execution: Option<String>,
}

// ---------------------------------------------------------------------------
// Manual import
// ---------------------------------------------------------------------------

/// One manual import candidate from `GET /api/v3/manualimport?...`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualImportItem {
    pub id: i64,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub quality: Option<QualityWrapper>,
}

/// One entry of a `POST /api/v3/manualimport` body.
///
/// The v3 shape is `ManualImportReprocessResource[]`: the id of the candidate
/// from the `GET`, its path, and the target title's id. `episodeIds` is
/// optional on Sonarr; the target is already bound to the title id.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualImportReprocess {
    pub id: i64,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub movie_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season_number: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episode_ids: Option<Vec<i64>>,
}

/// Body sent to `POST /api/v3/rootfolder`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddRootFolderRequest {
    pub path: String,
}

/// Body sent to `PUT /api/v3/collection` for a bulk update.
///
/// Radarr's bulk collection endpoint takes only the ids; the single-collection
/// `PUT /api/v3/collection/{id}` takes the collection resource itself.
pub type CollectionUpdateResource = CollectionUpdateAllRequest;

/// Body sent to `POST /api/v3/manualimport`: the reprocess resources to apply.
pub type ManualImportRequest = Vec<ManualImportReprocess>;

/// Body sent to `DELETE /api/v3/blocklist/bulk`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlocklistBulkDelete {
    pub ids: Vec<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sonarr reports `nextAiring` as a bare RFC 3339 string. Declaring it a
    /// struct made the whole series list fail to deserialize, so
    /// `GET /api/library/series` answered 503 instead of listing anything.
    #[test]
    fn a_series_with_a_string_next_airing_deserializes() {
        let raw = r#"[{
            "id": 109,
            "title": "Dead-End Job",
            "year": 2026,
            "monitored": true,
            "path": "/tv/dead-end-job",
            "nextAiring": "2026-11-22T03:20:00Z",
            "statistics": {"seasonCount": 1, "episodeFileCount": 8}
        }]"#;
        let series: Vec<ArrSeries> = serde_json::from_str(raw).unwrap();
        assert_eq!(series.len(), 1);
        assert_eq!(series[0].title, "Dead-End Job");
        assert_eq!(
            series[0].next_airing.as_deref(),
            Some("2026-11-22T03:20:00Z")
        );
    }

    /// A series that has not announced its next airing keeps `nextAiring: null`,
    /// which is what most of a library looks like.
    #[test]
    fn a_series_without_next_airing_deserializes() {
        let raw = r#"[{
            "id": 62,
            "title": "Tales of Herding Gods",
            "year": 2025,
            "monitored": true,
            "nextAiring": null
        }]"#;
        let series: Vec<ArrSeries> = serde_json::from_str(raw).unwrap();
        assert!(series[0].next_airing.is_none());
        assert!(series[0].statistics.is_none());
    }

    /// Sonarr also sends an object form on some endpoints; only the string form
    /// is accepted, and an object is a hard failure rather than a silent drop,
    /// so the mismatch surfaces instead of quietly losing the date.
    #[test]
    fn an_object_next_airing_is_rejected() {
        let raw = r#"[{
            "id": 1,
            "title": "X",
            "monitored": true,
            "nextAiring": {"airDate": "2026-11-22T03:20:00Z"}
        }]"#;
        let parsed: Result<Vec<ArrSeries>, _> = serde_json::from_str(raw);
        assert!(parsed.is_err(), "an object must not parse as a string");
    }

    /// The write-side and parity fields on a series deserialize from a v3 list.
    #[test]
    fn a_series_with_write_side_fields_deserializes() {
        let raw = r#"[{
            "id": 109,
            "title": "Dead-End Job",
            "year": 2026,
            "monitored": true,
            "qualityProfileId": 3,
            "tags": [1, 2],
            "rootFolderPath": "/tv/",
            "status": "continuing",
            "genres": ["Drama"],
            "ratings": {"value": 8.5},
            "tvdbId": 12345,
            "statistics": {"seasonCount": 1, "episodeFileCount": 8, "episodeCount": 10,
                           "totalEpisodeCount": 10, "sizeOnDisk": 999},
            "images": [{"coverType": "poster", "remoteUrl": "https://img/1.jpg"}]
        }]"#;
        let series: Vec<ArrSeries> = serde_json::from_str(raw).unwrap();
        let series = &series[0];
        assert_eq!(series.quality_profile_id, Some(3));
        assert_eq!(series.tags, vec![1, 2]);
        assert_eq!(series.root_folder_path.as_deref(), Some("/tv/"));
        assert_eq!(series.status.as_deref(), Some("continuing"));
        assert_eq!(series.genres, vec!["Drama"]);
        assert_eq!(series.ratings.as_ref().and_then(|r| r.value), Some(8.5));
        assert_eq!(series.tvdb_id, Some(12345));
        let stats = series.statistics.as_ref().unwrap();
        assert_eq!(stats.total_episode_count, 10);
        assert_eq!(stats.size_on_disk, Some(999));
        assert_eq!(series.images.len(), 1);
        assert_eq!(series.remote_poster, None);
    }

    /// A movie with the write-side and parity fields.
    #[test]
    fn a_movie_with_write_side_fields_deserializes() {
        let raw = r#"{
            "id": 77,
            "monitored": true,
            "hasFile": false,
            "path": "/movies/Example",
            "qualityProfileId": 1,
            "tags": [],
            "rootFolderPath": "/movies/",
            "status": "released",
            "tmdbId": 550,
            "sizeOnDisk": 1234567890,
            "collection": {"title": "The Matrix", "tmdbId": 123}
        }"#;
        let movie: ArrMovie = serde_json::from_str(raw).unwrap();
        assert_eq!(movie.quality_profile_id, Some(1));
        assert!(movie.tags.is_empty());
        assert_eq!(movie.status.as_deref(), Some("released"));
        assert_eq!(movie.tmdb_id, Some(550));
        assert_eq!(movie.size_on_disk, Some(1234567890));
        assert_eq!(
            movie.collection.as_ref().and_then(|c| c.title.as_deref()),
            Some("The Matrix")
        );
        assert_eq!(movie.collection.as_ref().and_then(|c| c.tmdb_id), Some(123));
    }

    /// Command bodies serialize to the v3 shapes, including `run_task`.
    #[test]
    fn command_requests_serialize_to_v3_shapes() {
        let search = CommandRequest::season_search(42, 2);
        let json = serde_json::to_value(&search).unwrap();
        assert_eq!(json["name"], "SeasonSearch");
        assert_eq!(json["seriesId"], 42);
        assert_eq!(json["seasonNumber"], 2);

        let bare = CommandRequest::missing_movies_search();
        let json = serde_json::to_value(&bare).unwrap();
        assert_eq!(json["name"], "MissingMoviesSearch");
        assert!(json.get("seriesId").is_none());
        assert!(json.get("episodeIds").is_none());

        let episode = CommandRequest::episode_search(vec![1, 2]);
        let json = serde_json::to_value(&episode).unwrap();
        assert_eq!(json["name"], "EpisodeSearch");
        assert_eq!(json["episodeIds"], serde_json::json!([1, 2]));

        // A scheduled task's own taskName, which is not a command this crate
        // can name at compile time.
        let task = CommandRequest::task("RefreshSeries");
        let json = serde_json::to_value(&task).unwrap();
        assert_eq!(json["name"], "RefreshSeries");
    }

    /// The paging wrappers carry `records` and drop the other paging fields.
    #[test]
    fn paging_records_deserialize() {
        let raw = r#"{"page":1,"pageSize":100,"sortKey":"date","sortDirection":"descending",
                     "totalRecords":1,"records":[{"id":5,"title":"Grabbed"}]}"#;
        let page: PagingResource<QueueRecord> = serde_json::from_str(raw).unwrap();
        assert_eq!(page.records.len(), 1);
        assert_eq!(page.records[0].id, 5);
        assert_eq!(page.records[0].title.as_deref(), Some("Grabbed"));
    }

    /// A history record keeps only the fields import confirmation reads.
    #[test]
    fn history_record_deserializes_the_fields_we_read() {
        let raw = r#"{"id":9,"eventType":"downloadFolderImported","downloadId":"ACQ-1",
                     "sourceTitle":"Example","quality":{"quality":{"name":"WEBDL-1080p"}}}"#;
        let record: HistoryRecord = serde_json::from_str(raw).unwrap();
        assert_eq!(record.id, Some(9));
        assert_eq!(record.event_type.as_deref(), Some("downloadFolderImported"));
        assert_eq!(record.download_id.as_deref(), Some("ACQ-1"));
        assert_eq!(
            record
                .quality
                .as_ref()
                .and_then(|q| q.quality.as_ref())
                .and_then(|q| q.name.as_deref()),
            Some("WEBDL-1080p")
        );
    }
}
