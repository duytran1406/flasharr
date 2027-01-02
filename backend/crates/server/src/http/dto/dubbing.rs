//! Wire DTOs for `/api/dubbing/*` BFF routes (`adr/0004`).

use flasharr_core::app::dubbing::{
    DubbingConfigView, DubbingScope, ExpandedDubbingItem, ExpandedDubbingScope, ProbedTrackSummary,
    SyncRosterRequest, UpdateDubbingConfig,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

fn default_auto_approve() -> bool {
    flasharr_core::app::settings::DubbingSettings::default().auto_dub_auto_approve
}

/// Non-secret Dubarr V2 configuration returned by `GET` and `PUT /api/dubbing/settings`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DubbingConfigDto {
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

impl From<DubbingConfigView> for DubbingConfigDto {
    fn from(v: DubbingConfigView) -> Self {
        Self {
            enabled: v.enabled,
            url: v.url,
            default_model: v.default_model,
            default_target_language: v.default_target_language,
            default_mix_mode: v.default_mix_mode,
            default_output_mode: v.default_output_mode,
            auto_dub_enabled: v.auto_dub_enabled,
            dubarr_auto_subtitle_fallback: v.dubarr_auto_subtitle_fallback,
            auto_dub_auto_approve: v.auto_dub_auto_approve,
            auto_dub_max_unknown_bps: v.auto_dub_max_unknown_bps,
            auto_dub_budget_cap_cents: v.auto_dub_budget_cap_cents,
            api_key_set: v.api_key_set,
        }
    }
}

/// Request body for `PUT /api/dubbing/settings`.
///
/// Omit `api_key` to keep the existing secret; send `""` to remove it.
/// Legacy pipeline fields are optional and ignored by outbound webhooks (Single Source of Truth = Dubarr).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct UpdateDubbingConfigRequest {
    pub enabled: bool,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub default_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub default_target_language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub default_mix_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub default_output_mode: Option<String>,
    #[serde(default)]
    pub auto_dub_enabled: bool,
    #[serde(default)]
    pub dubarr_auto_subtitle_fallback: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub auto_dub_auto_approve: Option<bool>,
    #[serde(default)]
    #[ts(optional)]
    pub auto_dub_max_unknown_bps: Option<u16>,
    #[serde(default)]
    #[ts(optional)]
    pub auto_dub_budget_cap_cents: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub api_key: Option<String>,
}

impl From<UpdateDubbingConfigRequest> for UpdateDubbingConfig {
    fn from(r: UpdateDubbingConfigRequest) -> Self {
        let defaults = flasharr_core::app::settings::DubbingSettings::default();
        Self {
            enabled: r.enabled,
            url: r.url,
            default_model: r.default_model.unwrap_or(defaults.default_model),
            default_target_language: r
                .default_target_language
                .unwrap_or(defaults.default_target_language),
            default_mix_mode: r.default_mix_mode.unwrap_or(defaults.default_mix_mode),
            default_output_mode: r.default_output_mode.unwrap_or(defaults.default_output_mode),
            auto_dub_enabled: r.auto_dub_enabled,
            dubarr_auto_subtitle_fallback: r.dubarr_auto_subtitle_fallback,
            auto_dub_auto_approve: r
                .auto_dub_auto_approve
                .unwrap_or(defaults.auto_dub_auto_approve),
            auto_dub_max_unknown_bps: r.auto_dub_max_unknown_bps,
            auto_dub_budget_cap_cents: r.auto_dub_budget_cap_cents,
            api_key: r.api_key,
        }
    }
}

/// The 5 supported handover scopes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DubbingScopeDto {
    Movie,
    Episode,
    Season,
    Series,
    Collection,
}

impl From<DubbingScopeDto> for DubbingScope {
    fn from(s: DubbingScopeDto) -> Self {
        match s {
            DubbingScopeDto::Movie => Self::Movie,
            DubbingScopeDto::Episode => Self::Episode,
            DubbingScopeDto::Season => Self::Season,
            DubbingScopeDto::Series => Self::Series,
            DubbingScopeDto::Collection => Self::Collection,
        }
    }
}

impl From<DubbingScope> for DubbingScopeDto {
    fn from(s: DubbingScope) -> Self {
        match s {
            DubbingScope::Movie => Self::Movie,
            DubbingScope::Episode => Self::Episode,
            DubbingScope::Season => Self::Season,
            DubbingScope::Series => Self::Series,
            DubbingScope::Collection => Self::Collection,
        }
    }
}

/// Request body for `POST /api/dubbing/scope/expand`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ExpandDubbingScopeRequest {
    pub scope: DubbingScopeDto,
    pub scope_ref: String,
}

/// Summary of one probed audio or subtitle track.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DubbingTrackDto {
    pub index: u32,
    pub codec: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title: Option<String>,
}

impl From<ProbedTrackSummary> for DubbingTrackDto {
    fn from(t: ProbedTrackSummary) -> Self {
        Self {
            index: t.index,
            codec: t.codec,
            language: t.language,
            title: t.title,
        }
    }
}

/// One media file in a handover context, with strictly separated identifiers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DubbingHandoverItemDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub library_movie_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub library_series_id: Option<i64>,
    #[ts(type = "number")]
    pub library_file_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tmdb_id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tvdb_id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub imdb_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub season_number: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub episode_number: Option<u32>,
    pub canonical_path: String,
    pub label: String,
    pub media_type: String,
    pub audio_tracks: Vec<DubbingTrackDto>,
    pub subtitle_tracks: Vec<DubbingTrackDto>,
}

impl From<ExpandedDubbingItem> for DubbingHandoverItemDto {
    fn from(i: ExpandedDubbingItem) -> Self {
        Self {
            library_movie_id: i.library_movie_id,
            library_series_id: i.library_series_id,
            library_file_id: i.library_file_id,
            tmdb_id: i.tmdb_id,
            tvdb_id: i.tvdb_id,
            imdb_id: i.imdb_id,
            season_number: i.season_number,
            episode_number: i.episode_number,
            canonical_path: i.canonical_path,
            label: i.label,
            media_type: i.media_type,
            audio_tracks: i.audio_tracks.into_iter().map(Into::into).collect(),
            subtitle_tracks: i.subtitle_tracks.into_iter().map(Into::into).collect(),
        }
    }
}

/// Expanded handover context returned by `POST /api/dubbing/scope/expand`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DubbingHandoverContextDto {
    pub scope: DubbingScopeDto,
    pub scope_ref: String,
    pub title: String,
    pub items: Vec<DubbingHandoverItemDto>,
}

impl From<ExpandedDubbingScope> for DubbingHandoverContextDto {
    fn from(ctx: ExpandedDubbingScope) -> Self {
        Self {
            scope: ctx.scope.into(),
            scope_ref: ctx.scope_ref,
            title: ctx.title,
            items: ctx.items.into_iter().map(Into::into).collect(),
        }
    }
}

/// Body for `POST /api/dubbing/rosters/:scope_key/sync`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SyncRosterRequestDto {
    pub media_type: String,
    pub tmdb_id: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub season_number: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub episode_number: Option<u32>,
    #[serde(default)]
    pub source_ids: Value,
}

impl SyncRosterRequestDto {
    pub fn into_core(self, scope_key: String) -> SyncRosterRequest {
        SyncRosterRequest {
            scope_key,
            media_type: self.media_type,
            tmdb_id: self.tmdb_id,
            season_number: self.season_number,
            episode_number: self.episode_number,
            source_ids: if self.source_ids.is_null() {
                Value::Object(Default::default())
            } else {
                self.source_ids
            },
        }
    }
}

/// Query parameters for `GET /api/dubbing/voices`.
#[derive(Debug, Default, Deserialize, TS)]
#[ts(export)]
pub struct DubbingVoicesQuery {
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub gender: Option<String>,
    #[serde(default)]
    pub age: Option<String>,
    #[serde(default)]
    pub accent: Option<String>,
    #[serde(default)]
    pub style: Option<String>,
    #[serde(default)]
    pub page: Option<u32>,
    #[serde(default)]
    pub page_size: Option<u32>,
    #[serde(default)]
    pub refresh: Option<bool>,
    #[serde(default)]
    pub dry_run: Option<bool>,
}

/// Query parameters for `GET /api/dubbing/titles`.
#[derive(Debug, Default, Deserialize)]
pub struct DubbingTitlesQuery {
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub media_type: Option<String>,
}

/// Query parameters for `GET /api/dubbing/titles/:scope_key/subtitles`.
#[derive(Debug, Default, Deserialize)]
pub struct DubbingTitleSubtitlesQuery {
    #[serde(default)]
    pub lang: Option<String>,
    #[serde(default)]
    pub origin: Option<String>,
}

/// Query parameters for `GET /api/dubbing/voices/:voice_id/sample.mp3`.
#[derive(Debug, Default, Deserialize)]
pub struct DubbingVoiceSampleQuery {
    #[serde(default)]
    pub provider: Option<String>,
}

/// Query parameters for `GET /api/dubbing/voice-mappings/:scope_key/resolve`.
#[derive(Debug, Default, Deserialize, TS)]
#[ts(export)]
pub struct DubbingResolveMappingQuery {
    #[serde(default)]
    pub season_key: Option<String>,
    #[serde(default)]
    pub episode_key: Option<String>,
}

/// Query parameters for `GET /api/dubbing/batches`.
#[derive(Debug, Default, Deserialize, TS)]
#[ts(export)]
pub struct DubbingBatchesQuery {
    #[serde(default)]
    pub limit: Option<u32>,
}

/// Query parameters for `GET /api/dubbing/jobs/:job_id/export.{vtt,srt}`.
#[derive(Debug, Default, Deserialize, TS)]
#[ts(export)]
pub struct DubbingExportQuery {
    #[serde(default)]
    pub use_translated: Option<bool>,
}

/// Query parameters for `GET /api/dubbing/jobs/:job_id/voice-recommendations` (Dubarr v2.2).
#[derive(Debug, Default, Deserialize, TS)]
#[ts(export)]
pub struct DubbingVoiceRecommendationsQuery {
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub top_k: Option<u32>,
    #[serde(default)]
    pub exclude_voice_id: Option<String>,
}

/// Query parameters for `GET /api/dubbing/jobs`.
#[derive(Debug, Default, Deserialize)]
pub struct DubbingJobsQuery {
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub batch_id: Option<String>,
    #[serde(default)]
    pub job_type: Option<String>,
    #[serde(default)]
    pub limit: Option<u32>,
}

/// Query parameters for `POST /api/dubbing/jobs/:job_id/retry`.
#[derive(Debug, Default, Deserialize)]
pub struct DubbingRetryJobQuery {
    #[serde(default)]
    pub phase: Option<String>,
    #[serde(default)]
    pub from_step: Option<String>,
    #[serde(default)]
    pub enable_asr: Option<bool>,
}

/// Query parameters for provider model discovery endpoints supporting `?refresh=`.
#[derive(Debug, Default, Deserialize)]
pub struct DubbingRefreshQuery {
    #[serde(default)]
    pub refresh: Option<bool>,
}

/// Supported bulk queue action verbs for `POST /api/dubbing/queue/bulk` (Dubarr V6.3.0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DubbingBulkQueueActionDto {
    Pause,
    Resume,
    ApproveRecommended,
    Retry,
    Cancel,
    Delete,
    CleanCompleted,
}

/// Request body for `POST /api/dubbing/queue/bulk` (Dubarr V6.3.0).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct DubbingBulkQueueRequestDto {
    pub action: DubbingBulkQueueActionDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub job_ids: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub batch_ids: Option<Vec<String>>,
}

impl DubbingBulkQueueRequestDto {
    pub fn to_upstream_json(&self) -> Value {
        let mut obj = serde_json::Map::new();
        obj.insert(
            "action".to_owned(),
            serde_json::to_value(self.action).unwrap_or(Value::Null),
        );
        if let Some(job_ids) = &self.job_ids {
            obj.insert("job_ids".to_owned(), serde_json::json!(job_ids));
        }
        if let Some(batch_ids) = &self.batch_ids {
            obj.insert("batch_ids".to_owned(), serde_json::json!(batch_ids));
        }
        Value::Object(obj)
    }
}
