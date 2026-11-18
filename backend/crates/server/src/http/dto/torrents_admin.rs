//! Wire types for the M6 category and tag management routes (spec 15.5).
//!
//! Kept apart from `dto::torrents` so the list/detail/action shapes stay in one
//! place and these management shapes in another.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// One qBittorrent category.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CategoryDto {
    pub name: String,
    pub save_path: String,
}

/// Body of `GET /api/torrents/categories`.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CategoryListResponse {
    pub items: Vec<CategoryDto>,
}

/// Body of `POST /api/torrents/categories`.
#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct CategoryCreateRequest {
    pub name: String,
    /// Where qBittorrent saves this category. Empty means the instance default.
    #[serde(default)]
    pub save_path: String,
}

/// Body of `GET /api/torrents/tags`.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct TagListResponse {
    pub items: Vec<String>,
}

/// Body of `POST /api/torrents/tags`.
#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct TagCreateRequest {
    pub tags: Vec<String>,
}
