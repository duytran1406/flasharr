//! The `qbittorrent` plugin descriptor.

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
        let http = Arc::new(match (&settings.api_key, &settings.password) {
            (Some(api_key), _) => QBitClient::with_api_key(&settings.base_url, api_key.clone())?,
            (None, Some(password)) => {
                QBitClient::with_password(&settings.base_url, &settings.username, password.clone())?
            }
            (None, None) => QBitClient::without_auth(&settings.base_url)?,
        });
        let mirror = Arc::new(tokio::sync::Mutex::new(Mirror::with_path_map(
            client_id.clone(),
            settings.path_map,
        )));
        let intervals = Intervals::new(
            Duration::from_secs(settings.poll_interval_secs),
            Duration::from_secs(settings.poll_interval_secs.saturating_mul(3)),
        );
        let sync = Arc::new(
            QBitSync::new(Arc::clone(&http), Arc::clone(&mirror), intervals)
                .with_cleanup_policy(settings.cleanup_policy),
        );
        let download_client = Arc::new(QBitDownloadClient::new(
            client_id,
            Arc::clone(&http),
            Arc::clone(&sync),
            settings.category,
            settings.save_path,
        ));
        let health = Arc::new(QBitHealth::new(Arc::clone(&http)));
        let mut instance = PluginInstance::health_only(health);
        instance.client = Some(download_client);
        instance.extensions.insert(
            "qbit_sync".into(),
            Arc::new(sync) as Arc<dyn std::any::Any + Send + Sync>,
        );
        instance.extensions.insert(
            "qbit_client".into(),
            Arc::new(http) as Arc<dyn std::any::Any + Send + Sync>,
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
        if !password.is_empty() {
            secrets.insert("password".into(), Secret::new(password));
        }
        InstanceConfig {
            id: "qbit-1".into(),
            name: "qBittorrent".into(),
            settings,
            secrets,
        }
    }

    #[test]
    fn no_auth_config_builds_a_download_client() {
        let instance = QBitFactory.build(&config("http://127.0.0.1:8080", "")).unwrap();
        assert!(instance.client.is_some());
        assert!(instance.extensions.contains_key("qbit_sync"));
        assert!(instance.extensions.contains_key("qbit_client"));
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
        assert!(password.secret);
        assert!(!password.required);
        assert!(descriptor.field("remote_path_prefix").is_some());
        assert!(descriptor.field("local_path_prefix").is_some());
        assert!(descriptor.field("poll_interval_secs").is_some());
    }

    #[test]
    fn api_key_field_is_declared_as_optional_secret() {
        let descriptor = descriptor();
        let api_key = descriptor.field("api_key").unwrap();
        assert!(api_key.secret);
        assert!(!api_key.required);
    }

    #[test]
    fn api_key_takes_precedence_over_password_in_factory() {
        let mut cfg = config("http://127.0.0.1:8080", "pw");
        let pw_inst = QBitFactory.build(&cfg).unwrap();
        let pw_client = pw_inst
            .extensions
            .get("qbit_client")
            .unwrap()
            .downcast_ref::<Arc<QBitClient>>()
            .unwrap();
        assert!(!pw_client.uses_api_key());

        cfg.secrets
            .insert("api_key".into(), Secret::new("qbt_test_key"));
        let key_inst = QBitFactory.build(&cfg).unwrap();
        let key_client = key_inst
            .extensions
            .get("qbit_client")
            .unwrap()
            .downcast_ref::<Arc<QBitClient>>()
            .unwrap();
        assert!(key_client.uses_api_key());
    }
}
