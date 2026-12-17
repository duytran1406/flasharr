//! DTOs for `GET /api/system/doctor` (ADR 0020 P0.4 & P0.1).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Severity status of one System Doctor diagnostic check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "UPPERCASE")]
#[ts(export)]
pub enum DoctorStatusDto {
    Ok,
    Warn,
    Fail,
}

/// Aggregate pass/warn/fail counter block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DoctorSummaryDto {
    pub ok: u32,
    pub warn: u32,
    pub fail: u32,
}

/// One actionable diagnostic finding returned by System Doctor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DoctorCheckDto {
    pub id: String,
    pub section: String,
    pub title: String,
    pub status: DoctorStatusDto,
    pub message: String,
    pub fix: Option<String>,
    pub detail: Option<String>,
}

/// Active post-completion BitTorrent seeder reported by `Engine::seeding_snapshot` (P0.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SeedingTorrentDto {
    pub acquisition_id: String,
    #[ts(type = "number")]
    pub uploaded_bytes: u64,
    #[ts(type = "number")]
    pub total_bytes: u64,
    pub ratio: f64,
    #[ts(type = "number")]
    pub elapsed_secs: u64,
    pub ratio_goal: f64,
    pub time_goal_minutes: u32,
}

/// Full response body of `GET /api/system/doctor`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SystemDoctorReportDto {
    pub overall_status: DoctorStatusDto,
    #[ts(type = "number")]
    pub checked_at_ms: i64,
    pub summary: DoctorSummaryDto,
    pub seeding: Vec<SeedingTorrentDto>,
    pub checks: Vec<DoctorCheckDto>,
}
