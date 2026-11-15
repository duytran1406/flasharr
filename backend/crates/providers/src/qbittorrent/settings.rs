//! Validated settings for one qBittorrent instance (`specs/torrent-debrid.md`
//! Q2 FIX, Q3 FIX).
//!
//! - Q2 FIX: the base URL is an instance setting, not a workspace global.
//! - Q3 FIX: the password is a secret field — never stored in plain-text
//!   settings; shown as "set"/"not set" by the API.

use flasharr_core::{
    app::plugins::{FieldKind, FieldSpec, InstanceConfig},
    domain::CoreError,
    ports::Secret,
};

/// The resolved settings for one instance.
#[derive(Debug, Clone)]
pub struct QBitSettings {
    pub base_url: String,
    pub username: String,
    pub password: Secret,
    pub category: Option<String>,
    pub save_path: Option<String>,
    /// Seconds between full syncs when no active torrent is tracked.
    pub poll_interval_secs: u64,
}

impl QBitSettings {
    /// Builds from an `InstanceConfig`, returning `Invalid` for bad input.
    pub fn from_config(config: &InstanceConfig) -> Result<Self, CoreError> {
        let base_url = config
            .text("url")
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| CoreError::invalid("qBittorrent: the url setting is required"))?
            .to_owned();
        if !base_url.starts_with("http://") && !base_url.starts_with("https://") {
            return Err(CoreError::invalid(
                "qBittorrent: the url must start with http:// or https://",
            ));
        }
        let username = config
            .text("username")
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("admin")
            .to_owned();
        let password = config.secret("password")?.clone();
        let category = config
            .text("category")
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned);
        let save_path = config
            .text("save_path")
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned);
        let poll_interval_secs = config
            .number("poll_interval_secs")
            .map(|n| n as u64)
            .unwrap_or(10)
            .max(5);
        Ok(QBitSettings {
            base_url,
            username,
            password,
            category,
            save_path,
            poll_interval_secs,
        })
    }
}

/// The field specs declared in the descriptor.
pub fn field_specs() -> Vec<FieldSpec> {
    vec![
        FieldSpec {
            name: "url",
            label: "Web UI URL",
            kind: FieldKind::Url,
            required: true,
            secret: false,
            help: Some("The base URL of the qBittorrent Web UI, e.g. http://localhost:8080."),
        },
        FieldSpec {
            name: "username",
            label: "Username",
            kind: FieldKind::Text,
            required: false,
            secret: false,
            help: Some("The login username. Defaults to admin."),
        },
        FieldSpec {
            name: "password",
            label: "Password",
            kind: FieldKind::Text,
            required: true,
            secret: true,
            help: Some("The login password. Stored encrypted."),
        },
        FieldSpec {
            name: "category",
            label: "Category",
            kind: FieldKind::Text,
            required: false,
            secret: false,
            help: Some("qBittorrent category applied to every torrent Flasharr adds."),
        },
        FieldSpec {
            name: "save_path",
            label: "Save path",
            kind: FieldKind::Text,
            required: false,
            secret: false,
            help: Some("Optional download directory on the qBittorrent host."),
        },
        FieldSpec {
            name: "poll_interval_secs",
            label: "Poll interval (s)",
            kind: FieldKind::Number,
            required: false,
            secret: false,
            help: Some("Seconds between sync polls when idle. Minimum 5. Default 10."),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use flasharr_core::ports::Secret;

    fn config(url: &str, password: &str) -> InstanceConfig {
        let mut settings = serde_json::Map::new();
        settings.insert("url".into(), url.into());
        let mut secrets = std::collections::HashMap::new();
        secrets.insert("password".into(), Secret::new(password));
        InstanceConfig {
            id: "qbit-1".into(),
            name: "qBit".into(),
            settings,
            secrets,
        }
    }

    #[test]
    fn valid_config_round_trips() {
        let s = QBitSettings::from_config(&config("http://localhost:8080", "pass")).unwrap();
        assert_eq!(s.base_url, "http://localhost:8080");
        assert_eq!(s.poll_interval_secs, 10);
    }

    #[test]
    fn missing_url_is_invalid() {
        let c = config("", "pass");
        assert!(QBitSettings::from_config(&c).is_err());
    }

    #[test]
    fn non_http_url_is_invalid() {
        let c = config("ftp://host", "pass");
        assert!(QBitSettings::from_config(&c).is_err());
    }

    #[test]
    fn poll_interval_is_clamped_to_minimum_five() {
        let mut c = config("http://localhost", "pw");
        c.settings
            .insert("poll_interval_secs".into(), 1.0_f64.into());
        let s = QBitSettings::from_config(&c).unwrap();
        assert_eq!(s.poll_interval_secs, 5);
    }
}
