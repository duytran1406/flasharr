//! Validated settings for one qBittorrent instance.

use flasharr_core::{
    app::plugins::{FieldKind, FieldSpec, InstanceConfig},
    domain::CoreError,
    ports::Secret,
};

/// Translates qBittorrent's reported paths (e.g. `/downloads/...`) into paths
/// visible inside Flasharr (e.g. `/mnt/qbit-downloads/...`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathMap {
    pub remote_prefix: String,
    pub local_prefix: String,
}

impl PathMap {
    pub fn from_options(remote: Option<&str>, local: Option<&str>) -> Option<Self> {
        let remote_prefix = normalize_prefix(remote?)?;
        let local_prefix = normalize_prefix(local?)?;
        Some(Self {
            remote_prefix,
            local_prefix,
        })
    }

    pub fn translate(&self, path: &str) -> String {
        let trimmed = path.trim();
        if trimmed == self.remote_prefix {
            return self.local_prefix.clone();
        }
        if let Some(rest) = trimmed.strip_prefix(&self.remote_prefix) {
            if rest.starts_with('/') {
                return format!("{}{}", self.local_prefix, rest);
            }
        }
        trimmed.to_owned()
    }
}

fn normalize_prefix(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

/// The resolved settings for one instance.
#[derive(Debug, Clone)]
pub struct QBitSettings {
    pub base_url: String,
    pub username: String,
    /// Password for cookie auth. `None` when using an API key or `LocalHostAuth=false`.
    pub password: Option<Secret>,
    /// Bearer token for stateless API-key auth. Takes precedence over the
    /// password when both are set.
    pub api_key: Option<Secret>,
    pub category: Option<String>,
    pub save_path: Option<String>,
    pub path_map: Option<PathMap>,
    /// Seconds between sync polls when active.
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
        let api_key = config
            .secret("api_key")
            .ok()
            .map(|value| value.expose().trim().to_owned())
            .filter(|value| !value.is_empty())
            .map(Secret::new);
        let password = config
            .secret("password")
            .ok()
            .map(|value| value.expose().trim().to_owned())
            .filter(|value| !value.is_empty())
            .map(Secret::new);
        let category = config
            .text("category")
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned)
            .or_else(|| Some("flasharr".to_owned()));
        let save_path = config
            .text("save_path")
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned);
        let path_map = PathMap::from_options(
            config.text("remote_path_prefix"),
            config.text("local_path_prefix"),
        );
        let poll_interval_secs = config
            .number("poll_interval_secs")
            .map(|n| n as u64)
            .unwrap_or(3)
            .max(2);
        Ok(QBitSettings {
            base_url,
            username,
            password,
            api_key,
            category,
            save_path,
            path_map,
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
            help: Some("Base URL of the qBittorrent Web UI, e.g. http://127.0.0.1:8080."),
        },
        FieldSpec {
            name: "username",
            label: "Username",
            kind: FieldKind::Text,
            required: false,
            secret: false,
            help: Some("Optional login username. Leave empty if LocalHostAuth bypass is enabled."),
        },
        FieldSpec {
            name: "password",
            label: "Password",
            kind: FieldKind::Text,
            required: false,
            secret: true,
            help: Some("Optional login password. Leave empty when using API key or localhost bypass."),
        },
        FieldSpec {
            name: "api_key",
            label: "API key",
            kind: FieldKind::Text,
            required: false,
            secret: true,
            help: Some("Optional Bearer API key. Takes precedence over username/password when set."),
        },
        FieldSpec {
            name: "category",
            label: "Category",
            kind: FieldKind::Text,
            required: false,
            secret: false,
            help: Some("Category applied to torrents added by Flasharr. Defaults to flasharr."),
        },
        FieldSpec {
            name: "save_path",
            label: "Save path",
            kind: FieldKind::Text,
            required: false,
            secret: false,
            help: Some("Optional save directory override on the qBittorrent host."),
        },
        FieldSpec {
            name: "remote_path_prefix",
            label: "Remote path prefix",
            kind: FieldKind::Text,
            required: false,
            secret: false,
            help: Some("Prefix qBittorrent reports, e.g. /downloads."),
        },
        FieldSpec {
            name: "local_path_prefix",
            label: "Local path prefix",
            kind: FieldKind::Text,
            required: false,
            secret: false,
            help: Some("Matching path mounted inside Flasharr, e.g. /downloads."),
        },
        FieldSpec {
            name: "poll_interval_secs",
            label: "Poll interval (s)",
            kind: FieldKind::Number,
            required: false,
            secret: false,
            help: Some("Seconds between active sync polls. Minimum 2. Default 3."),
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
        assert_eq!(s.poll_interval_secs, 3);
        assert_eq!(s.category.as_deref(), Some("flasharr"));
        assert!(s.api_key.is_none());
        assert!(s.password.is_some());
    }

    #[test]
    fn no_auth_config_is_allowed_for_localhost_bypass() {
        let mut settings = serde_json::Map::new();
        settings.insert("url".into(), "http://127.0.0.1:8080".into());
        let c = InstanceConfig {
            id: "qbit-1".into(),
            name: "qBit".into(),
            settings,
            secrets: std::collections::HashMap::new(),
        };
        let s = QBitSettings::from_config(&c).unwrap();
        assert!(s.api_key.is_none());
        assert!(s.password.is_none());
    }

    #[test]
    fn missing_or_non_http_url_is_invalid() {
        assert!(QBitSettings::from_config(&config("", "pass")).is_err());
        assert!(QBitSettings::from_config(&config("ftp://host", "pass")).is_err());
    }

    #[test]
    fn poll_interval_is_clamped_to_minimum_two() {
        let mut c = config("http://localhost", "pw");
        c.settings
            .insert("poll_interval_secs".into(), 1.0_f64.into());
        let s = QBitSettings::from_config(&c).unwrap();
        assert_eq!(s.poll_interval_secs, 2);
    }

    #[test]
    fn path_map_translates_prefixed_paths_only() {
        let map = PathMap::from_options(Some("/downloads/"), Some("/mnt/qbit/")).unwrap();
        assert_eq!(map.translate("/downloads/Show"), "/mnt/qbit/Show");
        assert_eq!(map.translate("/downloads"), "/mnt/qbit");
        assert_eq!(map.translate("/downloads-other/Show"), "/downloads-other/Show");
    }
}
