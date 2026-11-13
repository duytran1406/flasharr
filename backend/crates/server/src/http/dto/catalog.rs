//! Catalog folder source and sync DTOs.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A configured folder-based catalog source (Fshare folder).
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct FolderSourceDto {
    pub source_id: String,
    pub url: String,
    pub code: String,
    /// "folder" or "file".
    pub kind: String,
    pub label: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Request to add a folder source.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct AddFolderSourceRequest {
    /// One Fshare folder or file URL.
    pub url: String,
    /// A label; defaults to the link code when empty.
    pub label: Option<String>,
}

/// The current sync status.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SyncStatusDto {
    pub status: String,
    pub total_items: i64,
    pub last_sync: Option<i64>,
    pub last_error: Option<String>,
}

/// Response listing folder sources.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct FolderSourceListDto {
    pub sources: Vec<FolderSourceDto>,
}

impl From<flasharr_store::CatalogSource> for FolderSourceDto {
    fn from(source: flasharr_store::CatalogSource) -> Self {
        Self {
            source_id: source.source_id,
            url: source.url,
            code: source.code,
            kind: source.kind,
            label: source.label,
            created_at: source.created_at,
            updated_at: source.updated_at,
        }
    }
}
