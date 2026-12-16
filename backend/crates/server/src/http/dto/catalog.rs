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

/// Request to bulk-import Fshare folder sources from text or the bundled list.
#[derive(Debug, Clone, Default, Deserialize, TS)]
#[ts(export)]
pub struct ImportFolderSourcesRequest {
    /// Newline- or whitespace-separated Fshare folder URLs (`#` comments ignored).
    #[serde(default)]
    #[ts(optional)]
    pub content: Option<String>,
    /// When true, reads the repo/container `fshare_folder_list.txt` if available.
    #[serde(default)]
    #[ts(optional)]
    pub use_bundled_default: Option<bool>,
}

/// Summary of a bulk folder-source import.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ImportFolderSourcesResponse {
    /// Newly inserted folder sources.
    #[ts(type = "number")]
    pub added: usize,
    /// Valid folder URLs skipped because their code was already present.
    #[ts(type = "number")]
    pub skipped: usize,
    /// Non-comment tokens that were not valid Fshare folder URLs.
    #[ts(type = "number")]
    pub invalid: usize,
    /// Total configured catalog sources after the import.
    #[ts(type = "number")]
    pub total: usize,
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
