//! Settings for one Sonarr or Radarr instance.
//!
//! Both managers share the same field names; only the labels differ.

use flasharr_core::{
    app::plugins::{FieldKind, FieldSpec, InstanceConfig},
    domain::CoreError,
    ports::Secret,
};

/// The resolved settings for one Sonarr or Radarr instance.
#[derive(Debug, Clone)]
pub struct ArrSettings {
    pub base_url: String,
    pub api_key: Secret,
}

impl ArrSettings {
    /// Builds from an `InstanceConfig`.
    pub fn from_config(config: &InstanceConfig) -> Result<Self, CoreError> {
        let base_url = config
            .text("url")
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| CoreError::invalid("Sonarr/Radarr: the url setting is required"))?
            .to_owned();
        if !base_url.starts_with("http://") && !base_url.starts_with("https://") {
            return Err(CoreError::invalid(
                "Sonarr/Radarr: the url must start with http:// or https://",
            ));
        }
        let api_key = config.secret("api_key")?.clone();
        Ok(ArrSettings { base_url, api_key })
    }
}

/// Field specs for Sonarr.
pub fn sonarr_fields() -> Vec<FieldSpec> {
    vec![
        FieldSpec {
            name: "url",
            label: "Sonarr URL",
            kind: FieldKind::Url,
            required: true,
            secret: false,
            help: Some("The base URL of Sonarr, e.g. https://sonarr.example.com."),
        },
        FieldSpec {
            name: "api_key",
            label: "API Key",
            kind: FieldKind::Text,
            required: true,
            secret: true,
            help: Some("Found in Settings → General → API Key."),
        },
    ]
}

/// Field specs for Radarr.
pub fn radarr_fields() -> Vec<FieldSpec> {
    vec![
        FieldSpec {
            name: "url",
            label: "Radarr URL",
            kind: FieldKind::Url,
            required: true,
            secret: false,
            help: Some("The base URL of Radarr, e.g. https://radarr.example.com."),
        },
        FieldSpec {
            name: "api_key",
            label: "API Key",
            kind: FieldKind::Text,
            required: true,
            secret: true,
            help: Some("Found in Settings → General → API Key."),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Map;
    use std::collections::HashMap;

    fn config(url: &str, key: &str) -> InstanceConfig {
        let mut settings = Map::new();
        settings.insert("url".into(), url.into());
        let mut secrets = HashMap::new();
        secrets.insert("api_key".into(), Secret::new(key));
        InstanceConfig {
            id: "test-1".into(),
            name: "Test".into(),
            settings,
            secrets,
        }
    }

    #[test]
    fn valid_config_parses() {
        let settings = ArrSettings::from_config(&config("http://sonarr:8989", "abc")).unwrap();
        assert_eq!(settings.base_url, "http://sonarr:8989");
        assert_eq!(settings.api_key.expose(), "abc");
    }

    #[test]
    fn missing_url_is_invalid() {
        let settings = Map::new();
        let mut secrets = HashMap::new();
        secrets.insert("api_key".into(), Secret::new("abc"));
        let result = ArrSettings::from_config(&InstanceConfig {
            id: "t".into(),
            name: "T".into(),
            settings,
            secrets,
        });
        assert!(result.is_err());
    }

    #[test]
    fn non_http_url_is_invalid() {
        let result = ArrSettings::from_config(&config("ftp://host", "abc"));
        assert!(result.is_err());
    }
}
