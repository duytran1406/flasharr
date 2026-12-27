//! Settings sections on the wire.
//!
//! `GET` and `PUT /api/settings/{section}` carry each section as a JSON object.
//! The types below describe each section's shape for TypeScript; a test checks
//! that they match what the core service reads and writes.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Section `general`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct GeneralSettingsDto {
    /// Shown in the browser title and the sidebar. 1 to 64 characters.
    pub instance_name: String,
    /// The address Sonarr and Radarr use to reach Flasharr. Absolute http or
    /// https URL without credentials, or null.
    pub public_url: Option<String>,
}

fn default_auto_approve() -> bool {
    flasharr_core::app::settings::DubbingSettings::default().auto_dub_auto_approve
}

/// Section `dubbing` (non-secret Dubarr V2 defaults; API key lives in SecretStore).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct DubbingSettingsDto {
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
}

#[cfg(test)]
mod tests {
    use flasharr_core::app::settings::GeneralSettings;

    use super::*;

    #[test]
    fn the_exported_shape_matches_the_core_section() {
        let core = GeneralSettings {
            instance_name: "Home".into(),
            public_url: Some("http://flasharr:8484".into()),
        };
        let json = serde_json::to_value(&core).unwrap();
        let dto: GeneralSettingsDto = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(serde_json::to_value(&dto).unwrap(), json);
    }

    #[test]
    fn the_dubbing_shape_matches_the_core_section() {
        let core = flasharr_core::app::settings::DubbingSettings::default();
        let json = serde_json::to_value(&core).unwrap();
        let dto: DubbingSettingsDto = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(serde_json::to_value(&dto).unwrap(), json);
    }
}
