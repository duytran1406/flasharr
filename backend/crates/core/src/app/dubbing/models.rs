//! Domain types for the Flasharr V3 ↔ Dubarr V2 BFF.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// SecretStore scope holding Dubarr V2 credentials.
pub const DUBBING_SECRET_SCOPE: &str = "dubbing";
/// SecretStore key name holding `DUBBING_API_KEY`.
pub const DUBBING_API_KEY_NAME: &str = "api_key";

/// Canonical cross-system TMDB `scope_key` shared with Dubarr v7.1.0.
///
/// - TV scopes (`tv`, `series`, `season`, `episode`) -> `tmdb:tv:{tmdb_id}`
/// - Movie scopes (`movie`) -> `tmdb:movie:{tmdb_id}`
/// - Returns `None` when `tmdb_id` is missing/non-positive or `media_type` is unsupported.
pub fn canonical_scope_key(media_type: &str, tmdb_id: Option<i64>) -> Option<String> {
    let id = tmdb_id.filter(|v| *v > 0)?;
    match media_type.trim().to_ascii_lowercase().as_str() {
        "tv" | "series" | "season" | "episode" => Some(format!("tmdb:tv:{id}")),
        "movie" => Some(format!("tmdb:movie:{id}")),
        _ => None,
    }
}

/// Lifecycle status of a Dubarr job (V6.3.0 5-pool phase scheduler + cooperative pause).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DubbingJobStatus {
    // Active running in a worker pool
    Probing,
    Preparing,
    Demucs,
    Transcribing,
    Diarizing,
    Translating,
    Synthesizing,
    QcRetake,
    Mixing,
    Qc,
    Publishing,
    Running,
    // Waiting / queued for a phase pool
    Queued,
    Approved,
    QueuedGpu,
    QueuedCpuDsp,
    QueuedLlm,
    QueuedTts,
    QueuedMix,
    QueuedPublish,
    // Cooperative non-destructive paused state (distinct from awaiting_approval / needs_*)
    Held,
    // Human action / safe-fail gates
    AwaitingApproval,
    NeedsMediaRecheck,
    NeedsAutoRecheck,
    NeedsGpu,
    NeedsTtsReconciliation,
    NeedsPublishRecheck,
    // Terminal states
    Completed,
    Published,
    Partial,
    Failed,
    Cancelled,
    Skipped,
    #[serde(other)]
    Unknown,
}

impl DubbingJobStatus {
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "probing" => Self::Probing,
            "preparing" => Self::Preparing,
            "demucs" => Self::Demucs,
            "transcribing" => Self::Transcribing,
            "diarizing" => Self::Diarizing,
            "translating" => Self::Translating,
            "synthesizing" => Self::Synthesizing,
            "qc_retake" => Self::QcRetake,
            "mixing" => Self::Mixing,
            "qc" => Self::Qc,
            "publishing" => Self::Publishing,
            "running" => Self::Running,
            "queued" => Self::Queued,
            "approved" => Self::Approved,
            "queued_gpu" => Self::QueuedGpu,
            "queued_cpu_dsp" => Self::QueuedCpuDsp,
            "queued_llm" => Self::QueuedLlm,
            "queued_tts" => Self::QueuedTts,
            "queued_mix" => Self::QueuedMix,
            "queued_publish" => Self::QueuedPublish,
            "held" => Self::Held,
            "awaiting_approval" => Self::AwaitingApproval,
            "needs_media_recheck" => Self::NeedsMediaRecheck,
            "needs_auto_recheck" => Self::NeedsAutoRecheck,
            "needs_gpu" => Self::NeedsGpu,
            "needs_tts_reconciliation" => Self::NeedsTtsReconciliation,
            "needs_publish_recheck" => Self::NeedsPublishRecheck,
            "completed" => Self::Completed,
            "published" => Self::Published,
            "partial" => Self::Partial,
            "failed" => Self::Failed,
            "cancelled" | "canceled" => Self::Cancelled,
            "skipped" => Self::Skipped,
            _ => Self::Unknown,
        }
    }

    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::Probing
                | Self::Preparing
                | Self::Demucs
                | Self::Transcribing
                | Self::Diarizing
                | Self::Translating
                | Self::Synthesizing
                | Self::QcRetake
                | Self::Mixing
                | Self::Qc
                | Self::Publishing
                | Self::Running
        )
    }

    pub fn is_waiting(self) -> bool {
        matches!(
            self,
            Self::Queued
                | Self::Approved
                | Self::QueuedGpu
                | Self::QueuedCpuDsp
                | Self::QueuedLlm
                | Self::QueuedTts
                | Self::QueuedMix
                | Self::QueuedPublish
        )
    }

    pub fn is_held(self) -> bool {
        self == Self::Held
    }

    pub fn is_action_needed(self) -> bool {
        matches!(
            self,
            Self::AwaitingApproval
                | Self::NeedsMediaRecheck
                | Self::NeedsAutoRecheck
                | Self::NeedsGpu
                | Self::NeedsTtsReconciliation
                | Self::NeedsPublishRecheck
        )
    }

    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Completed
                | Self::Published
                | Self::Partial
                | Self::Failed
                | Self::Cancelled
                | Self::Skipped
        )
    }

    pub fn is_pausable(self) -> bool {
        self.is_active() || self.is_waiting()
    }

    pub fn is_resumable(self) -> bool {
        self.is_held()
    }

    pub fn pool_hint(self) -> Option<&'static str> {
        match self {
            Self::Probing | Self::Preparing => Some("probe_nfs"),
            Self::Demucs | Self::QueuedGpu | Self::NeedsGpu => Some("gpu_vram"),
            Self::Transcribing | Self::Diarizing | Self::QueuedCpuDsp => Some("cpu_dsp"),
            Self::Translating | Self::QueuedLlm => Some("llm_net"),
            Self::Synthesizing | Self::QcRetake | Self::QueuedTts => Some("tts_synth"),
            Self::Mixing | Self::Qc | Self::QueuedMix => Some("cpu_dsp"),
            Self::Publishing | Self::QueuedPublish => Some("publish_io"),
            _ => None,
        }
    }
}

/// Supported actions for `POST /api/v1/queue/bulk`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DubbingBulkQueueAction {
    Pause,
    Resume,
    ApproveRecommended,
    Retry,
    Cancel,
    Delete,
    CleanCompleted,
}

/// Payload for `POST /api/v1/queue/bulk`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DubbingBulkQueueRequest {
    pub action: DubbingBulkQueueAction,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub job_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub batch_ids: Vec<String>,
}

/// Per-pool unit telemetry reported by Dubarr V6.3.0 `GET /api/v1/health`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DubbingPoolTelemetry {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub base_max_units: u32,
    #[serde(default)]
    pub dynamic_max_units: u32,
    #[serde(default)]
    pub reserved_units: u32,
    #[serde(default)]
    pub vip_waiters: u32,
    #[serde(default)]
    pub active_count: u32,
    #[serde(default)]
    pub active_leases: Vec<Value>,
}

/// Raw resource signals reported by Dubarr V6.3.0 `ResourceGovernor`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DubbingGovernorSignals {
    #[serde(default)]
    pub active_nonreclaimable_mb: Option<f64>,
    #[serde(default)]
    pub file_cache_mb: Option<f64>,
    #[serde(default)]
    pub memory_high_mb: Option<f64>,
    #[serde(default)]
    pub memory_max_mb: Option<f64>,
    #[serde(default)]
    pub cpu_some_avg10: Option<f64>,
    #[serde(default)]
    pub vram_free_mb: Option<f64>,
    #[serde(default)]
    pub ssd_free_gb: Option<f64>,
}

/// `ResourceGovernor` snapshot reported under `lanes.resource_governor`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DubbingResourceGovernor {
    #[serde(default)]
    pub zone: String,
    #[serde(default)]
    pub signals: DubbingGovernorSignals,
}

/// WIP & queued ledger reported under `lanes.wip_ledger`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DubbingWipLedger {
    #[serde(default)]
    pub wip_jobs: u32,
    #[serde(default)]
    pub active_mix_jobs: u32,
    #[serde(default)]
    pub queued_by_status: BTreeMap<String, u32>,
}

/// Optional typed view of Dubarr V6.3.0 `lanes` telemetry on `GET /api/v1/health`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DubbingLanesTelemetry {
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub pools: BTreeMap<String, DubbingPoolTelemetry>,
    #[serde(default)]
    pub resource_governor: Option<DubbingResourceGovernor>,
    #[serde(default)]
    pub wip_ledger: Option<DubbingWipLedger>,
}

/// The 5 supported handover scopes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DubbingScope {
    Movie,
    Episode,
    Season,
    Series,
    Collection,
}

impl DubbingScope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Movie => "movie",
            Self::Episode => "episode",
            Self::Season => "season",
            Self::Series => "series",
            Self::Collection => "collection",
        }
    }
}

/// Summary of a probed audio or subtitle track attached to a library file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProbedTrackSummary {
    pub index: u32,
    pub codec: String,
    pub language: Option<String>,
    pub title: Option<String>,
}

/// One media file expanded for handover to Dubarr V2.
///
/// Identifiers are strictly separated; never conflate `library_*_id`, `tmdb_id`,
/// `tvdb_id`, `season_number`, and `episode_number`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpandedDubbingItem {
    pub library_movie_id: Option<i64>,
    pub library_series_id: Option<i64>,
    pub library_file_id: i64,
    pub tmdb_id: Option<u32>,
    pub tvdb_id: Option<u32>,
    pub imdb_id: Option<String>,
    pub season_number: Option<u32>,
    pub episode_number: Option<u32>,
    pub canonical_path: String,
    pub label: String,
    pub media_type: String,
    pub audio_tracks: Vec<ProbedTrackSummary>,
    pub subtitle_tracks: Vec<ProbedTrackSummary>,
}

/// Result of expanding a 5-scope handover target from the embedded catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpandedDubbingScope {
    pub scope: DubbingScope,
    pub scope_ref: String,
    pub title: String,
    pub items: Vec<ExpandedDubbingItem>,
}

fn default_auto_approve() -> bool {
    crate::app::settings::DubbingSettings::default().auto_dub_auto_approve
}

/// Non-secret Dubarr configuration returned to the browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DubbingConfigView {
    pub enabled: bool,
    pub url: String,
    pub default_model: String,
    pub default_target_language: String,
    pub default_mix_mode: String,
    pub default_output_mode: String,
    #[serde(default)]
    pub auto_dub_enabled: bool,
    #[serde(default)]
    pub dubarr_auto_subtitle_fallback: bool,
    #[serde(default = "default_auto_approve")]
    pub auto_dub_auto_approve: bool,
    #[serde(default)]
    pub auto_dub_max_unknown_bps: Option<u16>,
    #[serde(default)]
    pub auto_dub_budget_cap_cents: Option<u32>,
    pub api_key_set: bool,
}

/// Update payload for Dubarr settings and optional secret key mutation.
///
/// - `api_key: None` leaves the stored key unchanged.
/// - `api_key: Some("")` deletes the stored key.
/// - `api_key: Some(value)` replaces the stored key in `SecretStore`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateDubbingConfig {
    pub enabled: bool,
    pub url: String,
    pub default_model: String,
    pub default_target_language: String,
    pub default_mix_mode: String,
    pub default_output_mode: String,
    pub auto_dub_enabled: bool,
    pub dubarr_auto_subtitle_fallback: bool,
    pub auto_dub_auto_approve: bool,
    pub auto_dub_max_unknown_bps: Option<u16>,
    pub auto_dub_budget_cap_cents: Option<u32>,
    pub api_key: Option<String>,
}

impl Default for UpdateDubbingConfig {
    fn default() -> Self {
        let defaults = crate::app::settings::DubbingSettings::default();
        Self {
            enabled: defaults.enabled,
            url: defaults.url,
            default_model: defaults.default_model,
            default_target_language: defaults.default_target_language,
            default_mix_mode: defaults.default_mix_mode,
            default_output_mode: defaults.default_output_mode,
            auto_dub_enabled: defaults.auto_dub_enabled,
            dubarr_auto_subtitle_fallback: defaults.dubarr_auto_subtitle_fallback,
            auto_dub_auto_approve: defaults.auto_dub_auto_approve,
            auto_dub_max_unknown_bps: defaults.auto_dub_max_unknown_bps,
            auto_dub_budget_cap_cents: defaults.auto_dub_budget_cap_cents,
            api_key: None,
        }
    }
}

/// Input for syncing TMDB casting credits into Dubarr's character roster.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncRosterRequest {
    pub scope_key: String,
    /// `"movie"` or `"series"`.
    pub media_type: String,
    pub tmdb_id: u32,
    pub season_number: Option<u32>,
    pub episode_number: Option<u32>,
    pub source_ids: Value,
}

/// HTTP verbs forwarded to Dubarr V2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DubbingMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

/// JSON response returned by Dubarr V2, preserving upstream status code.
#[derive(Debug, Clone, PartialEq)]
pub struct DubbingJsonResponse {
    pub status: u16,
    pub body: Value,
}

/// Binary response (MP3/VTT/SRT) returned by Dubarr V2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DubbingBinaryResponse {
    pub status: u16,
    pub content_type: String,
    pub bytes: Vec<u8>,
}
