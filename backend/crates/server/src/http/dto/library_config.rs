//! Library configuration DTOs (M7-12, ADR 0013).
//!
//! Root folders, quality/delay profiles, tags and Radarr collections.
//! Every `save_*` request uses a single struct: when the id is zero or
//! missing the backend POSTs a new resource; otherwise it PUTs the existing
//! one. That matches ADR 0013's rule so the UI does not branch.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A root folder (Sonarr or Radarr).
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RootFolderDto {
    #[ts(type = "number")]
    pub id: i64,
    pub path: String,
    #[ts(type = "number | null")]
    pub free_space: Option<i64>,
}

/// `POST /api/arr/config/root-folders`.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct AddRootFolderRequest {
    pub path: String,
}

/// A quality profile.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct QualityProfileDto {
    #[ts(type = "number")]
    pub id: i64,
    pub name: String,
    /// The qualities the profile allows, in the app's order.
    pub items: Vec<String>,
}

/// A delay profile.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DelayProfileDto {
    #[ts(type = "number")]
    pub id: i64,
    pub name: String,
    #[ts(type = "number")]
    pub delay_seconds: u64,
    pub preferred_protocol: String,
}

/// A tag.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TagDto {
    #[ts(type = "number")]
    pub id: i64,
    pub label: String,
}

/// `POST /api/arr/config/tags`, `PUT /api/arr/config/tags/:id`.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct SaveTagRequest {
    pub label: String,
}

/// A Radarr collection.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CollectionDto {
    #[ts(type = "number")]
    pub id: i64,
    pub title: String,
    pub tmdb_id: Option<u32>,
    /// The movies in the collection.
    #[ts(type = "number[]")]
    pub movie_ids: Vec<i64>,
}

/// `PUT /api/arr/config/collections` — bulk update.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct BulkCollectionRequest {
    #[ts(type = "number[]")]
    pub ids: Vec<i64>,
}
