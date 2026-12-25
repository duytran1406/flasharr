//! `PluginDescriptor` definitions, `ProviderHealth` probes, and unified
//! [`SubtitleAdapter`] extension wiring (`"subtitle_provider"`) for OpenSubtitles,
//! Subdl, zero-API-key Podnapisi, and self-hosted Bazarr.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use async_trait::async_trait;
use flasharr_core::{
    app::plugins::{
        FieldKind, FieldSpec, InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance,
        HEALTH_CHECK_TIMEOUT,
    },
    domain::{CoreError, ErrorClass},
    ports::{ProviderHealth, ProviderStatus},
};

use super::{
    bazarr::{self, BazarrClient},
    models::{SubtitleCandidate, SubtitlePayload, SubtitleQuery, EXTENSION_KEY},
    opensubtitles::{self, OpenSubtitlesClient},
    podnapisi::{self, PodnapisiClient},
    subdl::{self, SubdlClient},
};

/// Unified concrete subtitle provider handle stored in
/// [`PluginInstance::extensions`] under [`EXTENSION_KEY`] (`"subtitle_provider"`).
///
/// Centralizing all built-in subtitle clients behind one concrete enum allows
/// `Arc::downcast::<SubtitleAdapter>` from `PluginInstance::extensions` and lets
/// `flasharr_core::ports::subtitles::SubtitleProvider` be implemented in one block.
#[derive(Clone)]
pub enum SubtitleAdapter {
    OpenSubtitles(OpenSubtitlesClient),
    Subdl(SubdlClient),
    Podnapisi(PodnapisiClient),
    Bazarr(BazarrClient),
}

impl SubtitleAdapter {
    /// Builds the zero-API-key default Podnapisi fallback adapter.
    pub fn podnapisi_default() -> Result<Self, CoreError> {
        PodnapisiClient::default_client().map(Self::Podnapisi)
    }

    /// Stable provider identifier (`"opensubtitles"`, `"subdl"`, `"podnapisi"`, or `"bazarr"`).
    pub fn id(&self) -> &'static str {
        match self {
            Self::OpenSubtitles(client) => client.id(),
            Self::Subdl(client) => client.id(),
            Self::Podnapisi(client) => client.id(),
            Self::Bazarr(client) => client.id(),
        }
    }

    /// Human-facing provider display label.
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::OpenSubtitles(_) => "OpenSubtitles",
            Self::Subdl(_) => "Subdl",
            Self::Podnapisi(_) => "Podnapisi",
            Self::Bazarr(_) => "Bazarr",
        }
    }

    /// Searches matching subtitle candidates (`vi`, `en`, etc.).
    pub async fn search(&self, query: &SubtitleQuery) -> Result<Vec<SubtitleCandidate>, CoreError> {
        match self {
            Self::OpenSubtitles(client) => client.search(query).await,
            Self::Subdl(client) => client.search(query).await,
            Self::Podnapisi(client) => client.search(query).await,
            Self::Bazarr(client) => client.search(query).await,
        }
    }

    /// Downloads and extracts a subtitle payload (`.srt`, `.ass`, or `.vtt`).
    pub async fn download(&self, download_id: &str) -> Result<SubtitlePayload, CoreError> {
        match self {
            Self::OpenSubtitles(client) => client.download(download_id).await,
            Self::Subdl(client) => client.download(download_id).await,
            Self::Podnapisi(client) => client.download(download_id).await,
            Self::Bazarr(client) => client.download(download_id).await,
        }
    }

    /// Runs a lightweight provider health probe.
    pub async fn health_probe(&self) -> Result<(), CoreError> {
        match self {
            Self::OpenSubtitles(client) => client.health_probe().await,
            Self::Subdl(client) => client.health_probe().await,
            Self::Podnapisi(client) => client.health_probe().await,
            Self::Bazarr(client) => client.health_probe().await,
        }
    }
}

/// Extracts the [`SubtitleAdapter`] stored under `"subtitle_provider"` in `instance.extensions`.
pub fn subtitle_adapter_from_instance(instance: &PluginInstance) -> Option<Arc<SubtitleAdapter>> {
    let any_arc = instance.extensions.get(EXTENSION_KEY)?;
    Arc::clone(any_arc).downcast::<SubtitleAdapter>().ok()
}

/// Returns all built-in subtitle provider descriptors (`opensubtitles`, `subdl`, `podnapisi`, `bazarr`).
pub fn descriptors() -> Vec<PluginDescriptor> {
    vec![
        opensubtitles_descriptor(),
        subdl_descriptor(),
        podnapisi_descriptor(),
        bazarr_descriptor(),
    ]
}

/// Descriptor for OpenSubtitles.com REST API v1 (`PLUGIN = "opensubtitles"`).
pub fn opensubtitles_descriptor() -> PluginDescriptor {
    PluginDescriptor {
        plugin: opensubtitles::PLUGIN,
        name: "OpenSubtitles",
        ports: Vec::new(),
        fields: vec![
            FieldSpec {
                name: "api_key",
                label: "API key",
                kind: FieldKind::Text,
                required: true,
                secret: true,
                help: Some("OpenSubtitles.com REST API v1 key."),
            },
            FieldSpec {
                name: "url",
                label: "Base URL",
                kind: FieldKind::Url,
                required: false,
                secret: false,
                help: Some(
                    "Optional API base URL override (defaults to https://api.opensubtitles.com).",
                ),
            },
        ],
        factory: Arc::new(OpenSubtitlesFactory),
    }
}

/// Descriptor for Subdl v1 JSON API (`PLUGIN = "subdl"`).
pub fn subdl_descriptor() -> PluginDescriptor {
    PluginDescriptor {
        plugin: subdl::PLUGIN,
        name: "Subdl",
        ports: Vec::new(),
        fields: vec![
            FieldSpec {
                name: "api_key",
                label: "API key",
                kind: FieldKind::Text,
                required: true,
                secret: true,
                help: Some("Subdl API key (strong Vietnamese & English catalog)."),
            },
            FieldSpec {
                name: "url",
                label: "API Base URL",
                kind: FieldKind::Url,
                required: false,
                secret: false,
                help: Some("Optional API base URL override (defaults to https://api.subdl.com)."),
            },
            FieldSpec {
                name: "download_url",
                label: "Download Base URL",
                kind: FieldKind::Url,
                required: false,
                secret: false,
                help: Some(
                    "Optional ZIP archive host override (defaults to https://dl.subdl.com).",
                ),
            },
        ],
        factory: Arc::new(SubdlFactory),
    }
}

/// Descriptor for zero-API-key Podnapisi (`PLUGIN = "podnapisi"`).
pub fn podnapisi_descriptor() -> PluginDescriptor {
    PluginDescriptor {
        plugin: podnapisi::PLUGIN,
        name: "Podnapisi",
        ports: Vec::new(),
        fields: vec![FieldSpec {
            name: "url",
            label: "Base URL",
            kind: FieldKind::Url,
            required: false,
            secret: false,
            help: Some(
                "Optional Podnapisi base URL override (defaults to https://www.podnapisi.net). Zero API key required.",
            ),
        }],
        factory: Arc::new(PodnapisiFactory),
    }
}

/// Descriptor for self-hosted Bazarr REST API (`PLUGIN = "bazarr"`).
pub fn bazarr_descriptor() -> PluginDescriptor {
    PluginDescriptor {
        plugin: bazarr::PLUGIN,
        name: "Bazarr",
        ports: Vec::new(),
        fields: vec![
            FieldSpec {
                name: "url",
                label: "Server URL",
                kind: FieldKind::Url,
                required: true,
                secret: false,
                help: Some(
                    "Bazarr server URL (for example http://192.168.1.10:6767 or 192.168.1.10:6767).",
                ),
            },
            FieldSpec {
                name: "api_key",
                label: "API key",
                kind: FieldKind::Text,
                required: true,
                secret: true,
                help: Some("Bazarr API key from Settings -> General -> Security."),
            },
        ],
        factory: Arc::new(BazarrFactory),
    }
}

struct OpenSubtitlesFactory;

impl PluginFactory for OpenSubtitlesFactory {
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let api_key = config.secret("api_key")?.clone();
        let url = config.text("url").unwrap_or("");
        let client = OpenSubtitlesClient::new(url, api_key)?;
        Ok(build_subtitle_instance(SubtitleAdapter::OpenSubtitles(
            client,
        )))
    }
}

struct SubdlFactory;

impl PluginFactory for SubdlFactory {
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let api_key = config.secret("api_key")?.clone();
        let api_url = config.text("url").unwrap_or("");
        let dl_url = config.text("download_url").unwrap_or("");
        let client = SubdlClient::new(api_url, dl_url, api_key)?;
        Ok(build_subtitle_instance(SubtitleAdapter::Subdl(client)))
    }
}

struct PodnapisiFactory;

impl PluginFactory for PodnapisiFactory {
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let url = config.text("url").unwrap_or("");
        let client = PodnapisiClient::new(url)?;
        Ok(build_subtitle_instance(SubtitleAdapter::Podnapisi(client)))
    }
}

struct BazarrFactory;

impl PluginFactory for BazarrFactory {
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let url = config.text("url").unwrap_or("");
        let api_key = config.secret("api_key")?.clone();
        let client = BazarrClient::new(url, api_key)?;
        Ok(build_subtitle_instance(SubtitleAdapter::Bazarr(client)))
    }
}

fn build_subtitle_instance(adapter: SubtitleAdapter) -> PluginInstance {
    let shared = Arc::new(adapter);
    let health = Arc::new(SubtitleHealth {
        adapter: Arc::clone(&shared),
    });
    let mut instance = PluginInstance::health_only(health);
    instance.extensions.insert(EXTENSION_KEY.to_owned(), shared);
    instance
}

struct SubtitleHealth {
    adapter: Arc<SubtitleAdapter>,
}

impl SubtitleHealth {
    async fn run_probe(&self) -> ProviderStatus {
        let started = Instant::now();
        let latency = || u64::try_from(started.elapsed().as_millis()).ok();
        let label = self.adapter.display_name();
        match self.adapter.health_probe().await {
            Ok(()) => ProviderStatus {
                healthy: true,
                message: format!("{label} subtitle provider is healthy."),
                latency_ms: latency(),
            },
            Err(err) if err.class() == &ErrorClass::Auth => ProviderStatus {
                healthy: false,
                message: format!("{label} rejected the API key."),
                latency_ms: latency(),
            },
            Err(err) => ProviderStatus {
                healthy: false,
                message: err.message().to_owned(),
                latency_ms: latency(),
            },
        }
    }
}

#[async_trait]
impl ProviderHealth for SubtitleHealth {
    async fn check(&self) -> ProviderStatus {
        let budget = HEALTH_CHECK_TIMEOUT
            .saturating_sub(Duration::from_millis(500))
            .max(Duration::from_millis(1));
        match tokio::time::timeout(budget, self.run_probe()).await {
            Ok(status) => status,
            Err(_) => ProviderStatus {
                healthy: false,
                message: format!("{} did not answer in time.", self.adapter.display_name()),
                latency_ms: u64::try_from(budget.as_millis()).ok(),
            },
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use axum::{http::StatusCode, routing::get, Json, Router};
    use flasharr_core::ports::Secret;
    use serde_json::{json, Map};
    use std::collections::HashMap;

    fn make_config(url: Option<&str>, api_key: Option<&str>) -> InstanceConfig {
        let mut settings = Map::new();
        if let Some(u) = url {
            settings.insert("url".to_owned(), json!(u));
        }
        let mut secrets = HashMap::new();
        if let Some(k) = api_key {
            secrets.insert("api_key".to_owned(), Secret::new(k));
        }
        InstanceConfig {
            id: "sub-instance-1".to_owned(),
            name: "Subtitles".to_owned(),
            settings,
            secrets,
        }
    }

    #[test]
    fn descriptors_register_all_four_providers_and_attach_extension() {
        let list = descriptors();
        let ids: Vec<&str> = list.iter().map(|d| d.plugin).collect();
        assert_eq!(ids, vec!["opensubtitles", "subdl", "podnapisi", "bazarr"]);

        for plugin in ["opensubtitles", "subdl"] {
            let desc = list.iter().find(|d| d.plugin == plugin).unwrap();
            let key_field = desc.field("api_key").unwrap();
            assert!(key_field.secret && key_field.required);

            let missing_err = match desc.factory.build(&make_config(None, None)) {
                Err(err) => err,
                Ok(_) => panic!("{plugin} must reject missing api_key"),
            };
            assert_eq!(missing_err.class(), &ErrorClass::Auth);

            let empty_err = match desc.factory.build(&make_config(None, Some("   "))) {
                Err(err) => err,
                Ok(_) => panic!("{plugin} must reject whitespace api_key"),
            };
            assert_eq!(empty_err.class(), &ErrorClass::Auth);

            let instance = desc
                .factory
                .build(&make_config(None, Some("TEST_KEY")))
                .unwrap();
            let adapter = subtitle_adapter_from_instance(&instance).unwrap();
            assert_eq!(adapter.id(), plugin);
        }

        // Zero-API-key Podnapisi builds with empty settings and empty secrets!
        let pod_desc = list.iter().find(|d| d.plugin == "podnapisi").unwrap();
        assert!(pod_desc.validate(&Map::new(), &|_| false).is_empty());
        let pod_instance = pod_desc.factory.build(&make_config(None, None)).unwrap();
        let pod_adapter = subtitle_adapter_from_instance(&pod_instance).unwrap();
        assert_eq!(pod_adapter.id(), "podnapisi");

        // Bazarr requires both url and secret api_key, and accepts bare IP:port.
        let bazarr_desc = list.iter().find(|d| d.plugin == "bazarr").unwrap();
        assert!(bazarr_desc.field("url").unwrap().required);
        assert!(bazarr_desc.field("api_key").unwrap().secret);
        assert!(bazarr_desc.field("api_key").unwrap().required);
        assert!(matches!(
            bazarr_desc
                .factory
                .build(&make_config(None, Some("TEST_KEY"))),
            Err(err) if err.class() == &ErrorClass::Invalid
        ));
        assert!(matches!(
            bazarr_desc
                .factory
                .build(&make_config(Some("192.168.1.10:6767"), None)),
            Err(err) if err.class() == &ErrorClass::Auth
        ));
        let bazarr_instance = bazarr_desc
            .factory
            .build(&make_config(Some("192.168.1.10:6767"), Some("TEST_KEY")))
            .unwrap();
        let bazarr_adapter = subtitle_adapter_from_instance(&bazarr_instance).unwrap();
        assert_eq!(bazarr_adapter.id(), "bazarr");
    }

    #[tokio::test]
    async fn health_check_reports_healthy_and_auth_failures_via_plugin_instance() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let app = Router::new()
            .route(
                "/api/v1/infos/formats",
                get(|headers: axum::http::HeaderMap| async move {
                    if headers.get("Api-Key").and_then(|v| v.to_str().ok()) == Some("GOOD_KEY") {
                        (StatusCode::OK, Json(json!({"data": {}})))
                    } else {
                        (
                            StatusCode::UNAUTHORIZED,
                            Json(json!({"message": "bad key LEAK_ME_NOT"})),
                        )
                    }
                }),
            )
            .route(
                "/api/system/status",
                get(|headers: axum::http::HeaderMap| async move {
                    if headers.get("x-api-key").and_then(|v| v.to_str().ok()) == Some("GOOD_KEY") {
                        (
                            StatusCode::OK,
                            Json(json!({"data": {"bazarr_version": "1.5.1"}})),
                        )
                    } else {
                        (
                            StatusCode::UNAUTHORIZED,
                            Json(json!({"message": "bad key LEAK_ME_NOT"})),
                        )
                    }
                }),
            )
            .route(
                "/subtitles/search/old",
                get(|| async { (StatusCode::OK, "<?xml version=\"1.0\"?><results></results>") }),
            );
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let os_desc = opensubtitles_descriptor();
        let ok_inst = os_desc
            .factory
            .build(&make_config(Some(&base_url), Some("GOOD_KEY")))
            .unwrap();
        let ok_status = ok_inst.health.check().await;
        assert!(ok_status.healthy);

        let bad_inst = os_desc
            .factory
            .build(&make_config(Some(&base_url), Some("LEAK_ME_NOT")))
            .unwrap();
        let bad_status = bad_inst.health.check().await;
        assert!(!bad_status.healthy);
        assert!(!bad_status.message.contains("LEAK_ME_NOT"));

        let pod_inst = podnapisi_descriptor()
            .factory
            .build(&make_config(Some(&base_url), None))
            .unwrap();
        assert!(pod_inst.health.check().await.healthy);

        let bazarr_desc = bazarr_descriptor();
        let bazarr_ok = bazarr_desc
            .factory
            .build(&make_config(Some(&base_url), Some("GOOD_KEY")))
            .unwrap();
        assert!(bazarr_ok.health.check().await.healthy);

        let bazarr_bad = bazarr_desc
            .factory
            .build(&make_config(Some(&base_url), Some("LEAK_ME_NOT")))
            .unwrap();
        let bazarr_bad_status = bazarr_bad.health.check().await;
        assert!(!bazarr_bad_status.healthy);
        assert!(!bazarr_bad_status.message.contains("LEAK_ME_NOT"));
    }
}
