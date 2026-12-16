//! Wire types for `GET /api/system/logs` and `GET /api/system/storage`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::bootstrap::log_buffer::LogEntry;

/// Query parameters for `GET /api/system/logs`.
#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize, TS)]
#[ts(export)]
pub struct SystemLogsQuery {
    /// Minimum severity filter: `ERROR`, `WARN`, `INFO`, or `DEBUG` (case-insensitive).
    pub level: Option<String>,
    /// Maximum number of recent matching entries to return (`1..=1000`, default `200`).
    pub limit: Option<u32>,
    /// Case-insensitive substring filter over tracing target and message.
    pub search: Option<String>,
}

/// One server log entry from the in-memory ring buffer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LogEntryDto {
    /// Epoch milliseconds in UTC when the event was recorded.
    #[ts(type = "number")]
    pub timestamp_ms: i64,
    /// Severity level (`ERROR`, `WARN`, `INFO`, or `DEBUG`).
    pub level: String,
    /// Rust tracing target (module path).
    pub target: String,
    /// Redacted formatted event message and structured fields.
    pub message: String,
}

impl From<LogEntry> for LogEntryDto {
    fn from(entry: LogEntry) -> Self {
        Self {
            timestamp_ms: entry.timestamp_ms,
            level: entry.level.as_str().to_owned(),
            target: entry.target,
            message: entry.message,
        }
    }
}

/// Filesystem capacity readout for one configured root directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct StoragePathDto {
    /// Setting key: `download_root`, `movies_root`, or `series_root`.
    pub key: String,
    /// Display label (`Downloads`, `Movies`, `Series`).
    pub label: String,
    /// Configured path from settings (empty when unconfigured).
    pub path: String,
    /// Existing path or nearest existing ancestor inspected on disk.
    pub resolved_path: String,
    /// True when a non-empty path is configured in settings.
    pub configured: bool,
    /// True when the configured path itself currently exists on disk.
    pub exists: bool,
    /// Total filesystem capacity in bytes.
    #[ts(type = "number")]
    pub total_bytes: u64,
    /// Total free filesystem blocks in bytes.
    #[ts(type = "number")]
    pub free_bytes: u64,
    /// Unprivileged available space in bytes.
    #[ts(type = "number")]
    pub available_bytes: u64,
}
