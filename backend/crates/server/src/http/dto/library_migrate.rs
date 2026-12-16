//! Request and response DTOs for 1-click external Sonarr/Radarr migration
//! (`POST /api/library/migrate/arr/preview`, `POST /api/library/migrate/arr`)
//! and existing-disk library folder adoption (`POST /api/library/scan`).

use flasharr_providers::arr_migrate::ArrSourceKind;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// External `*arr` application kind (`"radarr"` or `"sonarr"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ArrMigrateKind {
    Radarr,
    Sonarr,
}

impl From<ArrMigrateKind> for ArrSourceKind {
    fn from(kind: ArrMigrateKind) -> Self {
        match kind {
            ArrMigrateKind::Radarr => Self::Radarr,
            ArrMigrateKind::Sonarr => Self::Sonarr,
        }
    }
}

/// `POST /api/library/migrate/arr/preview` request payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ArrMigratePreviewRequest {
    pub kind: ArrMigrateKind,
    pub url: String,
    pub api_key: String,
}

/// Dry-run summary returned by `POST /api/library/migrate/arr/preview`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ArrMigratePreviewResponse {
    pub app_name: String,
    pub version: String,
    pub root_folders: Vec<String>,
    #[ts(type = "number")]
    pub quality_profiles: usize,
    #[ts(type = "number")]
    pub tags: usize,
    #[ts(type = "number")]
    pub titles_count: usize,
    #[ts(type = "number")]
    pub monitored_count: usize,
    #[ts(type = "number")]
    pub episodes_count: usize,
    #[ts(type = "number")]
    pub files_count: usize,
}

/// Container/host prefix rewrite (`from -> to`) applied when importing paths
/// from an external Radarr or Sonarr server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PathMappingDto {
    pub from: String,
    pub to: String,
}

/// `POST /api/library/migrate/arr` execution request payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ArrMigrateExecuteRequest {
    pub kind: ArrMigrateKind,
    pub url: String,
    pub api_key: String,
    #[serde(default)]
    pub path_mappings: Vec<PathMappingDto>,
    #[serde(default)]
    #[ts(optional)]
    pub monitored_only: Option<bool>,
}

/// Execution summary returned by `POST /api/library/migrate/arr`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ArrMigrateExecuteResponse {
    #[ts(type = "number")]
    pub root_folders_imported: usize,
    #[ts(type = "number")]
    pub profiles_imported: usize,
    #[ts(type = "number")]
    pub movies_imported: usize,
    #[ts(type = "number")]
    pub series_imported: usize,
    #[ts(type = "number")]
    pub episodes_imported: usize,
    #[ts(type = "number")]
    pub files_linked: usize,
    #[ts(type = "number")]
    pub wanted_queued: usize,
}

/// `POST /api/library/scan` request payload.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LibraryDiskScanRequest {
    /// `"movie"`, `"series"`, or `"all"` (defaults to `"all"` when omitted).
    #[serde(default)]
    #[ts(optional)]
    pub kind: Option<String>,
    /// Optional single root/folder path override to scan.
    #[serde(default)]
    #[ts(optional)]
    pub path: Option<String>,
}

/// One candidate video file on disk that could not be adopted automatically.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UnmatchedDiskFileDto {
    pub path: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub parsed_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub parsed_year: Option<u16>,
    pub reason: String,
}

/// Execution summary returned by `POST /api/library/scan`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LibraryDiskScanResponse {
    #[ts(type = "number")]
    pub movies_adopted: usize,
    #[ts(type = "number")]
    pub series_adopted: usize,
    #[ts(type = "number")]
    pub episodes_linked: usize,
    #[ts(type = "number")]
    pub files_adopted: usize,
    #[ts(type = "number")]
    pub subtitles_linked: usize,
    #[ts(type = "number")]
    pub skipped_existing: usize,
    pub unmatched_files: Vec<UnmatchedDiskFileDto>,
}
