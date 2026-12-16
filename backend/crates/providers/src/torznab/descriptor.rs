//! The `torznab` plugin descriptor, factory, and health check (`adr/0007`).
//!
//! Supports direct Torznab, Newznab, and Plain-RSS/Atom syndication feeds
//! without requiring an external Prowlarr or Jackett daemon. Each built
//! [`PluginInstance`] provides [`PortKind::SearchSource`], [`ProviderHealth`],
//! and an `Arc<TorznabRssReader>` extension under [`EXTENSION_KEY`]
//! (`"torznab_rss"`).

use std::sync::Arc;

use async_trait::async_trait;
use flasharr_core::{
    app::plugins::{
        FieldKind, FieldSpec, InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance,
        PortKind,
    },
    domain::{ids::SourceId, CoreError},
    ports::{ProviderHealth, ProviderStatus},
};
use serde_json::Value;
use tokio::time::Instant;

use super::{
    client::TorznabClient,
    pacing::{DEFAULT_MIN_GAP_MS, MAX_MIN_GAP_MS},
    source::{TorznabRssReader, TorznabSource, EXTENSION_KEY},
    xml::FeedFormat,
};

/// Stable plugin identifier registered in server wiring.
pub const PLUGIN: &str = "torznab";

/// Returns the [`PluginDescriptor`] for built-in Torznab / Newznab / RSS feeds.
pub fn descriptor() -> PluginDescriptor {
    PluginDescriptor {
        plugin: PLUGIN,
        name: "Torznab / RSS Feed",
        ports: vec![PortKind::SearchSource],
        fields: vec![
            FieldSpec {
                name: "url",
                label: "Feed / API URL",
                kind: FieldKind::Url,
                required: true,
                secret: false,
                help: Some(
                    "Full Torznab/Newznab API endpoint (e.g. http://jackett:9117/.../api) or RSS feed URL.",
                ),
            },
            FieldSpec {
                name: "api_key",
                label: "API key",
                kind: FieldKind::Text,
                required: false,
                secret: true,
                help: Some("Optional Torznab/Newznab API key."),
            },
            FieldSpec {
                name: "format",
                label: "Format",
                kind: FieldKind::Text,
                required: false,
                secret: false,
                help: Some("Protocol format: torznab, newznab, or rss (default torznab)."),
            },
            FieldSpec {
                name: "categories",
                label: "Categories",
                kind: FieldKind::Text,
                required: false,
                secret: false,
                help: Some("Optional comma-separated category numbers (e.g. 2000,5000)."),
            },
            FieldSpec {
                name: "min_gap_ms",
                label: "Minimum request gap (ms)",
                kind: FieldKind::Number,
                required: false,
                secret: false,
                help: Some("Polite minimum delay between requests in milliseconds (default 2000)."),
            },
        ],
        factory: Arc::new(TorznabFactory),
    }
}

/// Factory building [`PluginInstance`]s for `torznab` without network I/O.
#[derive(Debug, Default, Clone, Copy)]
pub struct TorznabFactory;

impl PluginFactory for TorznabFactory {
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let url = config
            .text("url")
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .ok_or_else(|| CoreError::invalid("Torznab: configured URL must not be empty"))?;
        let api_key = config.secrets.get("api_key").cloned();
        let format = FeedFormat::parse(config.text("format"))?;
        let categories = config
            .text("categories")
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .map(str::to_owned);
        let min_gap_ms = parse_min_gap_ms(config)?;
        let client = TorznabClient::new(url, api_key, format, categories, min_gap_ms)?;
        let source_id = SourceId::new(config.id.clone())?;
        let label = {
            let trimmed = config.name.trim();
            if trimmed.is_empty() {
                "Torznab".to_owned()
            } else {
                trimmed.to_owned()
            }
        };
        let source = Arc::new(TorznabSource::new(
            source_id.clone(),
            label.clone(),
            client.clone(),
        ));
        let rss_reader = Arc::new(TorznabRssReader::new(source_id, label, client.clone()));
        let health = Arc::new(TorznabHealth::new(client));
        let mut instance = PluginInstance::health_only(health);
        instance.search = Some(source);
        instance
            .extensions
            .insert(EXTENSION_KEY.to_owned(), rss_reader);
        Ok(instance)
    }
}

fn parse_min_gap_ms(config: &InstanceConfig) -> Result<u64, CoreError> {
    let Some(raw) = config.settings.get("min_gap_ms") else {
        return Ok(DEFAULT_MIN_GAP_MS);
    };
    if matches!(raw, Value::Null) {
        return Ok(DEFAULT_MIN_GAP_MS);
    }
    let Some(num) = raw.as_f64() else {
        return Err(CoreError::invalid(
            "Torznab: min_gap_ms must be a valid number",
        ));
    };
    if !num.is_finite() || !(0.0..=MAX_MIN_GAP_MS as f64).contains(&num) {
        return Err(CoreError::invalid(
            "Torznab: min_gap_ms must be between 0 and 600000",
        ));
    }
    Ok(num.round() as u64)
}

/// [`ProviderHealth`] adapter probing `t=caps` (Torznab/Newznab) or feed XML (RSS).
#[derive(Debug, Clone)]
pub struct TorznabHealth {
    client: TorznabClient,
}

impl TorznabHealth {
    /// Wraps a [`TorznabClient`] as a [`ProviderHealth`] port.
    pub fn new(client: TorznabClient) -> Self {
        Self { client }
    }
}

#[async_trait]
impl ProviderHealth for TorznabHealth {
    async fn check(&self) -> ProviderStatus {
        let started = Instant::now();
        match self.client.health_probe().await {
            Ok(message) => ProviderStatus {
                healthy: true,
                message,
                latency_ms: Some(started.elapsed().as_millis() as u64),
            },
            Err(error) => ProviderStatus {
                healthy: false,
                message: error.message().to_owned(),
                latency_ms: Some(started.elapsed().as_millis() as u64),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, time::Duration};

    use flasharr_core::{domain::ErrorClass, ports::Secret};
    use serde_json::json;

    use super::*;

    fn base_config(url: &str) -> InstanceConfig {
        let mut settings = serde_json::Map::new();
        settings.insert("url".to_owned(), json!(url));
        InstanceConfig {
            id: "torznab-main".to_owned(),
            name: "Main Tracker".to_owned(),
            settings,
            secrets: HashMap::new(),
        }
    }

    #[test]
    fn descriptor_exposes_expected_schema_and_defaults() {
        let desc = descriptor();
        assert_eq!(desc.plugin, "torznab");
        assert_eq!(desc.name, "Torznab / RSS Feed");
        assert_eq!(desc.ports, vec![PortKind::SearchSource]);
        assert!(desc.field("url").unwrap().required);
        assert!(desc.field("api_key").unwrap().secret);
        assert!(!desc.field("api_key").unwrap().required);
        assert!(desc.field("format").is_some());
        assert!(desc.field("categories").is_some());
        assert!(desc.field("min_gap_ms").is_some());

        let cfg = base_config("https://indexer.example/api");
        let problems = desc.validate(&cfg.settings, &|_| false);
        assert!(problems.is_empty(), "{problems:?}");

        let instance = desc.factory.build(&cfg).unwrap();
        assert!(instance.search.is_some());
        let reader = TorznabRssReader::from_instance(&instance).expect("torznab_rss extension");
        assert_eq!(reader.format(), FeedFormat::Torznab);
        assert_eq!(
            reader.client().pacer().min_gap(),
            Duration::from_millis(2_000)
        );
    }

    #[test]
    fn build_rejects_bad_inputs_without_leaking_secrets() {
        let secret_url = "http://admin:TOP_SECRET_PW@indexer.example/api?apikey=MY_API_SECRET";
        let err = TorznabFactory
            .build(&base_config(secret_url))
            .err()
            .unwrap();
        assert_eq!(err.class(), &ErrorClass::Invalid);
        assert!(!err.message().contains("TOP_SECRET_PW"));
        assert!(!err.message().contains("MY_API_SECRET"));

        let mut bad_format = base_config("https://indexer.example/api");
        bad_format
            .settings
            .insert("format".to_owned(), json!("gopher"));
        assert_eq!(
            TorznabFactory.build(&bad_format).err().unwrap().class(),
            &ErrorClass::Invalid
        );

        let mut bad_key = base_config("https://indexer.example/api");
        bad_key.secrets.insert(
            "api_key".to_owned(),
            Secret::new("LEAK_ME_NOT\nINJECTED_HEADER"),
        );
        let key_err = TorznabFactory.build(&bad_key).err().unwrap();
        assert!(!key_err.message().contains("LEAK_ME_NOT"));
    }
}
