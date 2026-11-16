//! Typed models for Sonarr and Radarr `/api/v3/` responses.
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
    /// The most recent episode that aired, for the calendar.
    #[serde(default)]
    pub next_airing: Option<ArrAiring>,
}

/// The `statistics` sub-object inside a series entry.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesStatistics {
    pub episode_file_count: u32,
    #[serde(default)]
    pub season_count: u32,
}

/// An airing date, as a series or episode reports it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrAiring {
    /// ISO 8601, UTC, as Sonarr writes it.
    #[serde(default)]
    pub air_date: Option<String>,
}

/// One episode from `GET /api/v3/episode?seriesId={id}`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrEpisode {
    pub season_number: u32,
    pub episode_number: u32,
    pub has_file: bool,
    /// The id of the imported file; `None` when the episode has none.
    pub episode_file_id: Option<i64>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub air_date_utc: Option<String>,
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
}

/// The `movieFile` sub-object inside a movie entry.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MovieFile {
    pub id: i64,
}

// ---------------------------------------------------------------------------
// Command (import request and status polling)
// ---------------------------------------------------------------------------

/// Body sent to `POST /api/v3/command` to request a rescan/import.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandRequest {
    pub name: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub movie_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
}

impl CommandRequest {
    /// A `RescanSeries` command for one series.
    pub fn rescan_series(series_id: i64) -> Self {
        Self {
            name: "RescanSeries",
            series_id: Some(series_id),
            movie_id: None,
            path: None,
            files: Vec::new(),
        }
    }

    /// A `RescanMovie` command for one movie.
    pub fn rescan_movie(movie_id: i64) -> Self {
        Self {
            name: "RescanMovie",
            series_id: None,
            movie_id: Some(movie_id),
            path: None,
            files: Vec::new(),
        }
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
// System status (health check)
// ---------------------------------------------------------------------------

/// Response from `GET /api/v3/system/status`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemStatus {
    pub app_name: String,
    pub version: String,
}

// ---------------------------------------------------------------------------
// History (import confirmation)
// ---------------------------------------------------------------------------

/// Response from `GET /api/v3/history?...` (paginated).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPage {
    pub records: Vec<HistoryRecord>,
}

/// One history entry. Only the fields import confirmation reads are here.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRecord {
    pub event_type: Option<String>,
    /// The download client's id for the grab; ours is the acquisition id.
    pub download_id: Option<String>,
}
