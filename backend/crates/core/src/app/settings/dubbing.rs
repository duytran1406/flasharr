//! The `dubbing` settings section: Dubarr V2 integration defaults.
//!
//! Secrets (`DUBBING_API_KEY`) never live in this section: they are stored
//! exclusively in [`crate::ports::SecretStore`] under scope `"dubbing"` and
//! name `"api_key"`.

use serde::{Deserialize, Serialize};

use super::sections::{check_http_url, SettingsSection};
use crate::domain::FieldError;

pub const DEFAULT_DUBBING_URL: &str = "http://192.168.1.200:8787";
pub const DEFAULT_DUBBING_MODEL: &str = "eleven_v4";
pub const DEFAULT_DUBBING_LANGUAGE: &str = "vi";
pub const DEFAULT_DUBBING_MIX_MODE: &str = "broadcast_v5";
pub const DEFAULT_DUBBING_OUTPUT_MODE: &str = "new_file";
pub const DEFAULT_DUBBING_AUTO_DUB_ENABLED: bool = false;
pub const DEFAULT_DUBBING_AUTO_APPROVE: bool = true;
pub const DEFAULT_DUBBING_AUTO_APPROVE_MAX_UNKNOWN_BPS: Option<u16> = None;

const ALLOWED_MIX_MODES: &[&str] = &["broadcast_v5", "demucs", "ducking"];
const ALLOWED_OUTPUT_MODES: &[&str] = &["new_file", "replace_existing"];

/// Non-secret configuration for the Dubarr V2 service.
///
/// Flasharr only owns connection coordinates (`enabled`, `url`, `DUBBING_API_KEY`)
/// and the auto-dub webhook trigger (`auto_dub_enabled`). All pipeline defaults,
/// model selection, mix mode, unknown-speaker policy, and budgets live in Dubarr
/// (Single Source of Truth = Dubarr V5.0.1 runtime settings). Legacy fields below
/// are kept solely for backward-compatible SQLite JSON deserialization and are
/// deprecated / ignored on outbound webhooks and manual batch plans.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DubbingSettings {
    /// Whether the Dubarr V2 integration is enabled.
    pub enabled: bool,
    /// Base URL of the Dubarr V2 service (e.g. `http://192.168.1.200:8787`).
    pub url: String,
    /// Deprecated / ignored (Single Source of Truth = Dubarr V5.0.1 runtime settings).
    /// Retained for backward-compatible DB deserialization.
    pub default_model: String,
    /// Deprecated / ignored (Single Source of Truth = Dubarr V5.0.1 runtime settings).
    /// Retained for backward-compatible DB deserialization.
    pub default_target_language: String,
    /// Deprecated / ignored (Single Source of Truth = Dubarr V5.0.1 runtime settings).
    /// Retained for backward-compatible DB deserialization.
    pub default_mix_mode: String,
    /// Deprecated / ignored (Single Source of Truth = Dubarr V5.0.1 runtime settings).
    /// Retained for backward-compatible DB deserialization.
    pub default_output_mode: String,
    /// Whether newly imported media automatically notifies Dubarr for auto-dubbing.
    pub auto_dub_enabled: bool,
    /// Whether post-import subtitle lookup may automatically fall back to Dubarr (`Whisper + OCR`).
    #[serde(default)]
    pub dubarr_auto_subtitle_fallback: bool,
    /// Deprecated / ignored (Single Source of Truth = Dubarr V5.0.1 runtime settings).
    /// Retained for backward-compatible DB deserialization.
    pub auto_dub_auto_approve: bool,
    /// Deprecated / ignored (Single Source of Truth = Dubarr V5.0.1 runtime settings).
    /// Retained for backward-compatible DB deserialization.
    pub auto_dub_max_unknown_bps: Option<u16>,
    /// Deprecated / ignored (Single Source of Truth = Dubarr V5.0.1 runtime settings).
    /// Retained for backward-compatible DB deserialization.
    pub auto_dub_budget_cap_cents: Option<u32>,
}

impl Default for DubbingSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            url: DEFAULT_DUBBING_URL.to_owned(),
            default_model: DEFAULT_DUBBING_MODEL.to_owned(),
            default_target_language: DEFAULT_DUBBING_LANGUAGE.to_owned(),
            default_mix_mode: DEFAULT_DUBBING_MIX_MODE.to_owned(),
            default_output_mode: DEFAULT_DUBBING_OUTPUT_MODE.to_owned(),
            auto_dub_enabled: DEFAULT_DUBBING_AUTO_DUB_ENABLED,
            dubarr_auto_subtitle_fallback: false,
            auto_dub_auto_approve: DEFAULT_DUBBING_AUTO_APPROVE,
            auto_dub_max_unknown_bps: DEFAULT_DUBBING_AUTO_APPROVE_MAX_UNKNOWN_BPS,
            auto_dub_budget_cap_cents: None,
        }
    }
}

impl SettingsSection for DubbingSettings {
    const NAME: &'static str = "dubbing";

    fn validate(&self) -> Vec<FieldError> {
        let mut problems = Vec::new();
        let trimmed_url = self.url.trim();
        if self.enabled || !trimmed_url.is_empty() {
            if trimmed_url.is_empty() {
                problems.push(field("url", "Must not be empty when dubbing is enabled."));
            } else if let Err(message) = check_http_url(trimmed_url) {
                problems.push(field("url", message));
            }
        }
        let model_len = self.default_model.trim().chars().count();
        if !(1..=128).contains(&model_len) {
            problems.push(field("default_model", "Must be 1 to 128 characters."));
        }
        let lang_len = self.default_target_language.trim().chars().count();
        if !(2..=16).contains(&lang_len) {
            problems.push(field(
                "default_target_language",
                "Must be 2 to 16 characters.",
            ));
        }
        if !ALLOWED_MIX_MODES.contains(&self.default_mix_mode.trim()) {
            problems.push(field(
                "default_mix_mode",
                "Must be one of: broadcast_v5, demucs, ducking.",
            ));
        }
        if !ALLOWED_OUTPUT_MODES.contains(&self.default_output_mode.trim()) {
            problems.push(field(
                "default_output_mode",
                "Must be one of: new_file, replace_existing.",
            ));
        }
        if let Some(bps) = self.auto_dub_max_unknown_bps {
            if bps > 10_000 {
                problems.push(field(
                    "auto_dub_max_unknown_bps",
                    "Must be between 0 and 10000 basis points (0% to 100%).",
                ));
            }
        }
        if self.auto_dub_budget_cap_cents == Some(0) {
            problems.push(field(
                "auto_dub_budget_cap_cents",
                "Must be greater than 0 cents when set.",
            ));
        }
        problems
    }
}

fn field(name: &str, message: &str) -> FieldError {
    FieldError {
        field: name.to_owned(),
        message: message.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_safe_and_valid() {
        let settings = DubbingSettings::default();
        assert!(!settings.enabled);
        assert_eq!(settings.url, "http://192.168.1.200:8787");
        assert_eq!(settings.default_model, "eleven_v4");
        assert_eq!(settings.default_target_language, "vi");
        assert_eq!(settings.default_mix_mode, "broadcast_v5");
        assert_eq!(settings.default_output_mode, "new_file");
        assert!(!settings.auto_dub_enabled);
        assert!(settings.auto_dub_auto_approve);
        assert_eq!(settings.auto_dub_max_unknown_bps, None);
        assert_eq!(settings.auto_dub_budget_cap_cents, None);
        assert!(settings.validate().is_empty());
    }

    #[test]
    fn rejects_invalid_url_mix_mode_and_output_mode() {
        let bad = DubbingSettings {
            enabled: true,
            url: "ftp://bad.host".to_owned(),
            default_model: "   ".to_owned(),
            default_target_language: "v".to_owned(),
            default_mix_mode: "stereo".to_owned(),
            default_output_mode: "overwrite".to_owned(),
            auto_dub_max_unknown_bps: Some(10_001),
            auto_dub_budget_cap_cents: Some(0),
            ..DubbingSettings::default()
        };
        let fields: Vec<String> = bad.validate().into_iter().map(|e| e.field).collect();
        assert_eq!(
            fields,
            vec![
                "url",
                "default_model",
                "default_target_language",
                "default_mix_mode",
                "default_output_mode",
                "auto_dub_max_unknown_bps",
                "auto_dub_budget_cap_cents",
            ]
        );
    }

    #[test]
    fn deserializes_legacy_json_with_safe_auto_dub_defaults() {
        let legacy = serde_json::json!({
            "enabled": true,
            "url": "http://192.168.1.200:8787",
            "default_model": "eleven_v3",
            "default_target_language": "vi",
            "default_mix_mode": "demucs",
            "default_output_mode": "new_file"
        });
        let parsed: DubbingSettings = serde_json::from_value(legacy).unwrap();
        assert!(!parsed.auto_dub_enabled);
        assert!(parsed.auto_dub_auto_approve);
        assert_eq!(parsed.auto_dub_max_unknown_bps, None);
        assert_eq!(parsed.auto_dub_budget_cap_cents, None);
        assert!(parsed.validate().is_empty());
    }

    #[test]
    fn json_shape_never_contains_api_key() {
        let json = serde_json::to_value(DubbingSettings::default()).unwrap();
        assert!(json.get("api_key").is_none());
        assert_eq!(json["default_output_mode"], "new_file");
    }
}
