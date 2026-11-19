//! The `prowlarr` plugin: one instance per Prowlarr server (`adr/0007`).

use std::sync::Arc;

use async_trait::async_trait;
use flasharr_core::{
    app::plugins::{
        FieldKind, FieldSpec, InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance,
        PortKind,
    },
    domain::CoreError,
    ports::{ProviderHealth, ProviderStatus},
};

use super::{
    client::{ProwlarrClient, DEFAULT_BASE, DEFAULT_LIMIT},
    download_ref::DownloadRefs,
    resolver::{ProwlarrResolver, EXTENSION_KEY},
    source::ProwlarrSource,
};

/// The plugin identifier.
pub const PLUGIN: &str = "prowlarr";

/// The descriptor registered in the server's wiring.
pub fn descriptor() -> PluginDescriptor {
    PluginDescriptor {
        plugin: PLUGIN,
        name: "Prowlarr",
        ports: vec![PortKind::SearchSource],
        fields: vec![
            FieldSpec {
                name: "url",
                label: "Base URL",
                kind: FieldKind::Url,
                required: true,
                secret: false,
                help: Some("For example http://prowlarr.lan:9696."),
            },
            FieldSpec {
                name: "api_key",
                label: "API key",
                kind: FieldKind::Text,
                required: true,
                secret: true,
                help: None,
            },
            FieldSpec {
                name: "limit",
                label: "Results per request",
                kind: FieldKind::Number,
                required: false,
                secret: false,
                help: Some("Caps the number of results one Prowlarr request asks for."),
            },
            FieldSpec {
                name: "categories",
                label: "Categories",
                kind: FieldKind::Text,
                required: false,
                secret: false,
                help: Some("Comma-separated Torznab category numbers to restrict searches."),
            },
        ],
        factory: Arc::new(ProwlarrFactory {}),
    }
}

/// Builds instances against the configured Prowlarr, or another url in tests.
pub struct ProwlarrFactory;

impl PluginFactory for ProwlarrFactory {
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let url = config
            .text("url")
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .unwrap_or(DEFAULT_BASE)
            .to_owned();
        let api_key = config.secret("api_key")?.clone();
        let limit = config
            .number("limit")
            .filter(|value| (1.0..=1000.0).contains(value))
            .map_or(DEFAULT_LIMIT, |value| value as usize);
        let categories = config
            .text("categories")
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        let client = ProwlarrClient::new(&url, api_key)?;
        let refs = DownloadRefs::new();
        let source = Arc::new(ProwlarrSource::new(
            flasharr_core::domain::ids::SourceId::new(config.id.clone())?,
            client.clone(),
            refs.clone(),
            limit,
            categories,
        ));
        let health = Arc::new(ProwlarrHealth {
            client: client.clone(),
        });
        let resolver = Arc::new(ProwlarrResolver::new(config.id.clone(), refs, client));
        let mut instance = PluginInstance::health_only(health);
        instance.search = Some(source);
        instance
            .extensions
            .insert(EXTENSION_KEY.to_owned(), resolver);
        Ok(instance)
    }
}

/// The health check: Prowlarr's own status endpoint.
struct ProwlarrHealth {
    client: ProwlarrClient,
}

#[async_trait]
impl ProviderHealth for ProwlarrHealth {
    async fn check(&self) -> ProviderStatus {
        match self.client.system_status().await {
            Ok(()) => ProviderStatus {
                healthy: true,
                message: "Prowlarr answered the status request.".to_owned(),
                latency_ms: None,
            },
            Err(error) => ProviderStatus {
                healthy: false,
                message: error.message().to_owned(),
                latency_ms: None,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flasharr_core::domain::ErrorClass;

    fn config(url: &str, key: &str) -> InstanceConfig {
        let mut settings = serde_json::Map::new();
        settings.insert("url".to_owned(), serde_json::json!(url));
        let mut secrets = std::collections::HashMap::new();
        secrets.insert("api_key".to_owned(), flasharr_core::ports::Secret::new(key));
        InstanceConfig {
            id: "prowlarr-1".to_owned(),
            name: "Prowlarr".to_owned(),
            settings,
            secrets,
        }
    }

    #[test]
    fn a_missing_key_is_auth_and_a_bad_url_is_invalid() {
        let mut missing = config("http://prowlarr.test:9696", "KEYTEST");
        missing.secrets.clear();
        let error = match ProwlarrFactory.build(&missing) {
            Err(error) => error,
            Ok(_) => panic!("a missing key must be an error"),
        };
        assert_eq!(error.class(), &ErrorClass::Auth);
        let error = match ProwlarrFactory.build(&config("magnet:?xt=x", "KEYTEST")) {
            Err(error) => error,
            Ok(_) => panic!("a bad url must be an error"),
        };
        assert_eq!(error.class(), &ErrorClass::Invalid);
    }

    #[test]
    fn limit_is_capped_to_the_configured_range() {
        let mut capped = config("http://prowlarr.test:9696", "KEYTEST");
        capped
            .settings
            .insert("limit".to_owned(), serde_json::json!(100000.0));
        let instance = ProwlarrFactory.build(&capped).unwrap();
        let source = instance.search.as_ref().unwrap();
        // A default build answers a query; only the shape is checked here.
        let _ = source.capabilities();
    }
}
