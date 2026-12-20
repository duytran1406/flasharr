//! Library write DTOs (M7-10, ADR 0013).
//!
//! Every route here requires a session, and every destructive operation is
//! two-step in the UI: the caller must send the delete flag or the confirmation
//! explicitly.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The `kind` path segment: `series` for Sonarr, `movies` for Radarr.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
#[allow(unused_attributes)]
pub enum LibraryKindDto {
    Series,
    Movies,
}

impl LibraryKindDto {
    pub fn port(self) -> flasharr_core::ports::LibraryKind {
        match self {
            Self::Series => flasharr_core::ports::LibraryKind::Sonarr,
            Self::Movies => flasharr_core::ports::LibraryKind::Radarr,
        }
    }
}

/// `POST /api/library/{kind}`: add a title.
#[derive(Debug, Clone, Default, Deserialize, TS)]
#[ts(export)]
pub struct AddTitleRequest {
    pub tmdb_id: Option<u32>,
    pub tvdb_id: Option<u32>,
    pub root_folder_id: Option<i64>,
    pub quality_profile_id: Option<i64>,
    pub monitored: Option<bool>,
    pub tags: Vec<String>,
    pub season_folder: Option<bool>,
    pub search_on_add: Option<bool>,
}

/// `PATCH /api/library/{kind}/:id`: edit a title.
#[derive(Debug, Clone, Default, Deserialize, TS)]
#[ts(export)]
pub struct EditTitleRequest {
    pub monitored: Option<bool>,
    pub quality_profile_id: Option<i64>,
    pub tags: Option<Vec<String>>,
    pub root_folder_id: Option<i64>,
    pub move_files: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub season_folder: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub minimum_availability: Option<String>,
}

/// `DELETE /api/library/{kind}/:id` and the bulk editor.
#[derive(Debug, Clone, Default, Deserialize, TS)]
#[ts(export)]
pub struct DeleteTitleQuery {
    #[serde(default)]
    pub delete_files: bool,
    #[serde(default)]
    pub add_import_list_exclusion: bool,
}

/// `POST|DELETE /api/library/{kind}/editor`.
#[derive(Debug, Clone, Default, Deserialize, TS)]
#[ts(export)]
pub struct BulkEditRequest {
    pub ids: Vec<i64>,
    #[serde(flatten)]
    pub patch: EditTitleRequest,
}

/// `PUT /api/library/series/:id/monitor`.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct MonitorRequest {
    /// `series`, `season` or `episode`.
    pub scope: String,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub monitored: bool,
}

/// `POST /api/library/{kind}/import`.
#[derive(Debug, Clone, Default, Deserialize, TS)]
#[ts(export)]
pub struct ManualImportRequest {
    pub folder: Option<String>,
    pub files: Vec<String>,
    #[serde(default)]
    pub upgrade: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub library_id: Option<i64>,
}

/// `DELETE /api/library/{kind}/editor`.
#[derive(Debug, Clone, Default, Deserialize, TS)]
#[ts(export)]
pub struct BulkDeleteRequest {
    pub ids: Vec<i64>,
    #[serde(default)]
    pub delete_files: bool,
    #[serde(default)]
    pub add_import_list_exclusion: bool,
}

/// `POST /api/library/{kind}/:id/search`.
#[derive(Debug, Clone, Default, Deserialize, TS)]
#[ts(export)]
pub struct SearchRequest {
    /// `title`, `season` or `episode`.
    pub target: Option<String>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
}

/// A file a manual import linked.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ImportedFileDto {
    pub path: String,
    pub quality: Option<String>,
}

/// A command the app started; the UI can poll it if it needs to.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct CommandTicketDto {
    pub id: String,
}

/// The response to a delete.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DeleteResultDto {
    pub files_removed: u32,
}

/// The response to a bulk operation.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct BulkResultDto {
    pub changed: usize,
}
