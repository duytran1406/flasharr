//! Library admin DTOs (M7-11, ADR 0013).
//!
//! Instance-level operations: queue, history, blocklist, wanted, disk space,
//! health, status, scheduled tasks, and library sync.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Which instance an id-targeted action applies to. Sonarr and Radarr
/// number their queue/history/blocklist rows independently, so an id
/// alone is ambiguous when both apps are configured.
///
/// Named `LibraryInstanceQuery`, not `InstanceQuery`: ts-rs exports by
/// type name and `torrents_admin::InstanceQuery` already owns that file.
#[derive(Debug, Default, Clone, Deserialize, TS)]
#[ts(export)]
pub struct LibraryInstanceQuery {
    /// `sonarr` or `radarr`; omit to try each instance in turn.
    pub library: Option<String>,
}

/// A queue item from Sonarr or Radarr.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct QueueItemDto {
    #[ts(type = "number")]
    pub id: i64,
    pub title: String,
    pub status: String,
    pub progress: f64,
    #[ts(type = "number")]
    pub size: i64,
    #[ts(type = "number")]
    pub size_left: i64,
    #[ts(type = "number")]
    pub eta: i64,
    /// `sonarr` or `radarr`.
    pub library: String,
}

/// Body of `GET /api/arr/queue`.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct QueueListDto {
    pub items: Vec<QueueItemDto>,
}

/// A history event.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct HistoryItemDto {
    #[ts(type = "number")]
    pub id: i64,
    pub title: String,
    pub event_type: String,
    pub quality: Option<String>,
    pub downloaded: Option<String>,
    pub library: String,
    pub failed: bool,
}

/// Body of `GET /api/arr/history`.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct HistoryListDto {
    pub items: Vec<HistoryItemDto>,
}

/// A blocklist entry.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct BlocklistItemDto {
    #[ts(type = "number")]
    pub id: i64,
    pub title: String,
    pub quality: Option<String>,
    pub library: String,
}

/// Body of `GET /api/arr/blocklist`.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct BlocklistDto {
    pub items: Vec<BlocklistItemDto>,
}

/// A wanted (missing or cutoff-unmet) item.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct WantedItemDto {
    #[ts(type = "number")]
    pub id: i64,
    pub title: String,
    pub year: Option<u16>,
    pub library: String,
    pub monitored: bool,
    pub has_file: bool,
}

/// Body of `GET /api/arr/wanted/missing` and `/api/arr/wanted/cutoff`.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct WantedListDto {
    pub items: Vec<WantedItemDto>,
}

/// Disk space for one root folder.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DiskSpaceDto {
    pub path: String,
    #[ts(type = "number")]
    pub free_space: i64,
    #[ts(type = "number")]
    pub total_space: i64,
    /// Stable underlying filesystem/volume identifier (`dev:<st_dev>` on Unix)
    /// so multiple roots on the same pool/RAID are not double-counted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub volume_id: Option<String>,
}

/// Body of `GET /api/arr/disk-space`.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DiskSpaceListDto {
    pub items: Vec<DiskSpaceDto>,
    /// Deduplicated total capacity across distinct mounted volumes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub unique_total_space: Option<i64>,
    /// Deduplicated free space across distinct mounted volumes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub unique_free_space: Option<i64>,
}

/// A health issue.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct HealthItemDto {
    pub source: String,
    pub message: String,
    pub kind: String,
}

/// Body of `GET /api/arr/health`.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct HealthListDto {
    pub items: Vec<HealthItemDto>,
}

/// System status.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct InstanceStatusDto {
    pub version: String,
    pub build_time: Option<String>,
    pub os: Option<String>,
    pub branch: Option<String>,
}

/// A scheduled task.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ScheduledTaskDto {
    pub name: String,
    pub interval: Option<String>,
    /// Milliseconds since epoch.
    #[ts(type = "number")]
    pub last_execution: Option<i64>,
    #[ts(type = "number")]
    pub next_execution: Option<i64>,
}

/// Body of `GET /api/arr/tasks`.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct TaskListDto {
    pub items: Vec<ScheduledTaskDto>,
}

/// Body of `POST /api/arr/tasks/run`.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct RunTaskRequest {
    pub task_name: String,
}

/// Body of `POST /api/arr/wanted/search`.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct WantedSearchRequest {
    /// `true` searches cutoff-unmet; `false` searches missing.
    #[serde(default)]
    pub cutoff: bool,
}

/// A command ticket returned by search/task-run operations.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct AdminCommandDto {
    pub id: String,
}

/// Body of `POST /api/library/sync`.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SyncResultDto {
    /// How many library entries were refreshed.
    pub refreshed: usize,
}

/// The outcome of a queue sweep or blocklist clear.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SweepResultDto {
    pub removed: usize,
}

/// Which library an instance-level action acted on.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct InstanceActionResultDto {
    /// `sonarr` or `radarr`.
    pub library: String,
}

/// Body of `GET /api/arr/status`.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct InstanceStatusListDto {
    pub items: Vec<InstanceStatusDto>,
}
