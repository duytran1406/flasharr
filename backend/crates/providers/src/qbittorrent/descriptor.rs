//! The `qbittorrent` plugin descriptor (`adr/0007`, decision D1: several
//! instances per type).
//!
//! M4-3 adds the sync task, mirror and `DownloadClient` port.

use std::{sync::Arc, time::Duration};

use flasharr_core::{
    app::plugins::{InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance, PortKind},
    domain::{ids::ClientId, CoreError},
};

use super::{
    client::QBitClient,
    download_client::QBitDownloadClient,
    health::QBitHealth,
    mirror::Mirror,
    settings::QBitSettings,
    sync::{Intervals, QBitSync},
};

/// The plugin identifier.
pub const PLUGIN: &str = "qbittorrent";

/// The descriptor registered in the server's wiring.
pub fn descriptor() -> PluginDescriptor {
    PluginDescriptor {
        plugin: PLUGIN,
        name: "qBittorrent",
        ports: vec![PortKind::DownloadClient],
        fields: super::settings::field_specs(),
        factory: Arc::new(QBitFactory),
    }
}

/// Builds a qBittorrent instance from its configuration.
pub struct QBitFactory;

impl PluginFactory for QBitFactory {
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let settings = QBitSettings::from_config(config)?;
        let client_id = ClientId::new(format!("qbittorrent:{}", config.id))?;
        let http = Arc::new(match &settings.api_key {
            Some(api_key) => QBitClient::with_api_key(&settings.base_url, api_key.clone())?,
            None => {
                let password = settings
                    .password
                    .clone()
                    .ok_or_else(|| CoreError::auth("The qBittorrent password is empty."))?;
                if password.expose().is_empty() {
                    return Err(CoreError::auth("The qBittorrent password is empty."));
                }
                QBitClient::with_password(&settings.base_url, &settings.username, password)?
            }
        });
        let mirror = Arc::new(tokio::sync::Mutex::new(Mirror::new(client_id.clone())));
        let intervals = Intervals::new(
            Duration::from_secs(settings.poll_interval_secs),
            Duration::from_secs(settings.poll_interval_secs.saturating_mul(3)),
        );
        let sync = Arc::new(QBitSync::new(
            Arc::clone(&http),
            Arc::clone(&mirror),
            intervals,
        ));
        let download_client = Arc::new(QBitDownloadClient::new(
            client_id,
            Arc::clone(&http),
            Arc::clone(&sync),
            settings.category,
            settings.save_path,
        ));
        let health = Arc::new(QBitHealth::new(http));
        let mut instance = PluginInstance::health_only(health);
        instance.client = Some(download_client);
        // The sync task is not a port; hand it to the composition root.
        instance.extensions.insert(
            "qbit_sync".into(),
            Arc::new(sync) as Arc<dyn std::any::Any + Send + Sync>,
        );
        Ok(instance)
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
    fn a_valid_config_builds_a_download_client() {
        let instance = QBitFactory
            .build(&config("http://localhost:8080", "pw"))
            .unwrap();
        assert!(instance.search.is_none());
        assert!(instance.cache.is_none());
        assert!(instance.resolver.is_none());
        // M4-3: the instance is a download client, nothing else.
        assert!(instance.client.is_some());
    }

    #[test]
    fn the_descriptor_declares_its_fields_and_marks_secrets() {
        let descriptor = descriptor();
        assert_eq!(descriptor.plugin, "qbittorrent");
        let url = descriptor.field("url").unwrap();
        assert!(url.required);
        assert!(!url.secret);
        let password = descriptor.field("password").unwrap();
        assert!(password.secret, "the password must be a secret field");
        // Password is no longer required on its own: an API key may be used
        // instead, and `QBitSettings::from_config` rejects configs that have
        // neither.
        assert!(
            !password.required,
            "password is optional when an api_key is set"
        );
        let api_key = descriptor
            .field("api_key")
            .expect("api_key is a declared field");
        assert!(api_key.secret, "the api_key must be a secret field");
        assert!(!api_key.required);
        assert!(
            descriptor.field("save_path").is_some(),
            "save_path is a setting"
        );
        assert!(descriptor.field("poll_interval_secs").is_some());
    }
}
