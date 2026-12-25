//! Domain types for the Flasharr V3 ↔ Dubarr V2 BFF.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// SecretStore scope holding Dubarr V2 credentials.
pub const DUBBING_SECRET_SCOPE: &str = "dubbing";
/// SecretStore key name holding `DUBBING_API_KEY`.
pub const DUBBING_API_KEY_NAME: &str = "api_key";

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
