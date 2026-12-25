//! The `torbox` plugin: one instance per TorBox account (`adr/0007`).

use std::sync::Arc;

use flasharr_core::{
    app::plugins::{
        FieldKind, FieldSpec, InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance,
        PortKind,
    },
    domain::{
        ids::{ProviderId, SourceId},
        CoreError,
    },
};

use super::{
    cache::TorBoxCache, client::TorBoxClient, health::TorBoxHealth, resolver::TorBoxResolver,
    source::TorBoxSearchSource,
};

/// The plugin identifier.
pub const PLUGIN: &str = "torbox";

/// The descriptor registered in the server's wiring.
///
/// The API base is not a setting: TorBox has one public API, and one default
/// used by every call (B-TOR-11).
pub fn descriptor() -> PluginDescriptor {
    PluginDescriptor {
        plugin: PLUGIN,
        name: "TorBox",
        ports: vec![
            PortKind::CacheChecker,
            PortKind::LinkResolver,
            PortKind::SearchSource,
        ],
        fields: vec![FieldSpec {
            name: "api_key",
            label: "API key",
            kind: FieldKind::Text,
            required: true,
            secret: true,
            help: Some("From TorBox's account settings. Stored encrypted."),
        }],
        factory: Arc::new(TorBoxFactory),
    }
}

/// Builds a TorBox instance from its configuration.
pub struct TorBoxFactory;

impl PluginFactory for TorBoxFactory {
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let api_key = config.secret("api_key")?.clone();
        // A key with an empty value is `Auth` from `Secret`; a bad key is found
        // by the health check, not here.
        if api_key.expose().trim().is_empty() {
            return Err(CoreError::auth("The TorBox API key is empty."));
        }
        let client = Arc::new(TorBoxClient::new(api_key)?);
        let id = ProviderId::new(config.id.clone())?;
        let source_id = SourceId::new(config.id.clone())?;
        let cache = Arc::new(TorBoxCache::new(id.clone(), Arc::clone(&client)));
        let resolver = Arc::new(TorBoxResolver::new(id.clone(), Arc::clone(&client)));
        let search = Arc::new(TorBoxSearchSource::new(
            source_id,
            id,
            config.name.clone(),
            Arc::clone(&client),
        ));
        let health = Arc::new(TorBoxHealth::new(client));
        let mut instance = PluginInstance::health_only(health);
        instance.cache = Some(cache);
        instance.resolver = Some(resolver);
        instance.search = Some(search);
        Ok(instance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flasharr_core::domain::ErrorClass;

    fn config(key: &str) -> InstanceConfig {
        let mut secrets = std::collections::HashMap::new();
        secrets.insert("api_key".to_owned(), flasharr_core::ports::Secret::new(key));
        InstanceConfig {
            id: "torbox-1".to_owned(),
            name: "TorBox".to_owned(),
            settings: serde_json::Map::new(),
            secrets,
        }
    }

    #[test]
    fn a_missing_key_is_auth() {
        let mut missing = config("KEYTEST");
        missing.secrets.clear();
        let error = match TorBoxFactory.build(&missing) {
            Err(error) => error,
            Ok(_) => panic!("a missing key must be an error"),
        };
        assert_eq!(error.class(), &ErrorClass::Auth);
    }

    #[test]
    fn an_empty_key_is_auth() {
        let error = match TorBoxFactory.build(&config("   ")) {
            Err(error) => error,
            Ok(_) => panic!("an empty key must be an error"),
        };
        assert_eq!(error.class(), &ErrorClass::Auth);
    }

    #[test]
    fn a_valid_config_provides_cache_resolver_and_search() {
        let instance = TorBoxFactory.build(&config("KEYTEST")).unwrap();
        assert!(instance.cache.is_some(), "cache checker must be provided");
        assert!(
            instance.resolver.is_some(),
            "link resolver must be provided"
        );
        assert!(instance.search.is_some(), "search source must be provided");
        assert!(instance.client.is_none());
    }

    #[test]
    fn the_descriptor_names_the_right_ports() {
        let descriptor = descriptor();
        assert_eq!(descriptor.plugin, "torbox");
        assert!(descriptor.ports.contains(&PortKind::CacheChecker));
        assert!(descriptor.ports.contains(&PortKind::LinkResolver));
        assert!(descriptor.ports.contains(&PortKind::SearchSource));
        let key = descriptor.field("api_key").unwrap();
        assert!(key.secret, "the api key must be marked secret");
        assert!(key.required);
    }
}
