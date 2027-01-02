//! DTOs for `GET /api/system/doctor` and `GET /api/system/telemetry` (ADR 0020 / ADR 0021).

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

/// Rolling circuit-breaker and latency snapshot for one provider (ADR-0021).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProviderTelemetryDto {
    pub provider: String,
    #[ts(type = "number")]
    pub requests: u64,
    #[ts(type = "number")]
    pub hits: u64,
    #[ts(type = "number")]
    pub misses: u64,
    pub hit_rate: f64,
    #[ts(type = "number")]
    pub p50_ms: u64,
    #[ts(type = "number")]
    pub p95_ms: u64,
    #[ts(type = "number")]
    pub http403: u64,
    #[ts(type = "number")]
    pub http502: u64,
    #[ts(type = "number")]
    pub timeouts: u64,
    #[ts(type = "number")]
    pub other_errors: u64,
    pub cooling: bool,
    #[ts(type = "number")]
    pub cooldown_remaining_secs: u64,
}

/// Circuit-breaker snapshot for one upstream host (ADR-0021).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct HostTelemetryDto {
    pub host: String,
    #[ts(type = "number")]
    pub requests: u64,
    #[ts(type = "number")]
    pub http403: u64,
    #[ts(type = "number")]
    pub http502: u64,
    #[ts(type = "number")]
    pub other_errors: u64,
    pub cooling: bool,
    #[ts(type = "number")]
    pub cooldown_remaining_secs: u64,
}

/// Response body of `GET /api/system/telemetry` (ADR-0021).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SystemTelemetryDto {
    pub providers: Vec<ProviderTelemetryDto>,
    pub hosts: Vec<HostTelemetryDto>,
    pub vpn_proxy_configured: bool,
    pub egress_tag: String,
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
    #[serde(default)]
    pub telemetry: Vec<ProviderTelemetryDto>,
}
