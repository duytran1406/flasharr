//! The `qbittorrent` plugin descriptor (`adr/0007`, decision D1: several
//! instances per type).
//!
//! M4-2 registers the descriptor with its health check only; the
//! `DownloadClient` port arrives in M4-3 so the planner has a client to fall
//! back to.

use std::sync::Arc;

use flasharr_core::{
    app::plugins::{InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance},
    domain::CoreError,
};

use super::{client::QBitClient, health::QBitHealth, settings::QBitSettings};

/// The plugin identifier.
pub const PLUGIN: &str = "qbittorrent";

/// The descriptor registered in the server's wiring.
pub fn descriptor() -> PluginDescriptor {
    PluginDescriptor {
        plugin: PLUGIN,
        name: "qBittorrent",
        // `DownloadClient` is added in M4-3 alongside the client itself.
        ports: vec![],
        fields: super::settings::field_specs(),
        factory: Arc::new(QBitFactory),
    }
}

/// Builds a qBittorrent instance from its configuration.
pub struct QBitFactory;

impl PluginFactory for QBitFactory {
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let settings = QBitSettings::from_config(config)?;
        // An empty password is `Auth`, like an empty TorBox key: it is a
        // credential that cannot work, and the message says so.
        if settings.password.expose().is_empty() {
            return Err(CoreError::auth("The qBittorrent password is empty."));
        }
        let client = Arc::new(QBitClient::new(
            &settings.base_url,
            &settings.username,
            settings.password.clone(),
        )?);
        let health = Arc::new(QBitHealth::new(client));
        Ok(PluginInstance::health_only(health))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flasharr_core::{domain::ErrorClass, ports::Secret};
    use std::collections::HashMap;

    fn config(url: &str, password: &str) -> InstanceConfig {
        let mut settings = serde_json::Map::new();
        settings.insert("url".into(), url.into());
        let mut secrets = HashMap::new();
        secrets.insert("password".into(), Secret::new(password));
        InstanceConfig {
            id: "qbit-1".into(),
            name: "qBittorrent".into(),
            settings,
            secrets,
        }
    }

    #[test]
    fn a_missing_password_is_auth() {
        let mut missing = config("http://localhost:8080", "pw");
        missing.secrets.clear();
        let error = match QBitFactory.build(&missing) {
            Err(error) => error,
            Ok(_) => panic!("a missing password must be an error"),
        };
        assert_eq!(error.class(), &ErrorClass::Auth);
    }

    #[test]
    fn an_empty_password_is_auth() {
        let error = match QBitFactory.build(&config("http://localhost:8080", "")) {
            Err(error) => error,
            Ok(_) => panic!("an empty password must be an error"),
        };
        assert_eq!(error.class(), &ErrorClass::Auth);
    }

    #[test]
    fn a_bad_url_is_invalid() {
        let error = match QBitFactory.build(&config("not-a-url", "pw")) {
            Err(error) => error,
            Ok(_) => panic!("a bad url must be an error"),
        };
        assert_eq!(error.class(), &ErrorClass::Invalid);
    }

    #[test]
    fn a_valid_config_builds_a_health_check() {
        let instance = QBitFactory
            .build(&config("http://localhost:8080", "pw"))
            .unwrap();
        assert!(instance.search.is_none());
        assert!(instance.cache.is_none());
        assert!(instance.resolver.is_none());
        // The client port arrives in M4-3.
        assert!(instance.client.is_none());
    }

    #[test]
    fn the_descriptor_declares_its_fields_and_marks_the_password_secret() {
        let descriptor = descriptor();
        assert_eq!(descriptor.plugin, "qbittorrent");
        let url = descriptor.field("url").unwrap();
        assert!(url.required);
        assert!(!url.secret);
        let password = descriptor.field("password").unwrap();
        assert!(password.secret, "the password must be a secret field");
        assert!(password.required);
        assert!(
            descriptor.field("save_path").is_some(),
            "save_path is a setting"
        );
        assert!(descriptor.field("poll_interval_secs").is_some());
    }
}
