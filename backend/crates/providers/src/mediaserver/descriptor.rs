//! Plugin descriptors, factory, and [`ProviderHealth`] adapter for `"jellyfin"`
//! and `"emby"` media-server notification instances.

use std::{sync::Arc, time::Instant};

use async_trait::async_trait;
use flasharr_core::{
    app::{
        plugins::{
            FieldKind, FieldSpec, InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance,
        },
        registry::Registry,
    },
    domain::CoreError,
    ports::{ProviderHealth, ProviderStatus},
};

use super::{
    client::{JellyfinEmbyClient, MediaServerKind},
    path_map::PathMapper,
};

/// Stable plugin identifier for Jellyfin.
pub const JELLYFIN_PLUGIN: &str = "jellyfin";

/// Stable plugin identifier for Emby.
pub const EMBY_PLUGIN: &str = "emby";

/// Key in [`PluginInstance::extensions`] holding [`Arc<JellyfinEmbyClient>`].
pub const EXTENSION_KEY: &str = "media_server_notifier";

/// Both downstream media-server plugin descriptors (`"jellyfin"` and `"emby"`).
pub fn descriptors() -> Vec<PluginDescriptor> {
    vec![jellyfin(), emby()]
}

/// Plugin descriptor for Jellyfin (10.8–10.10+).
pub fn jellyfin() -> PluginDescriptor {
    descriptor_for(MediaServerKind::Jellyfin)
}

/// Plugin descriptor for Emby (4.x).
pub fn emby() -> PluginDescriptor {
    descriptor_for(MediaServerKind::Emby)
}

/// Extracts the [`Arc<JellyfinEmbyClient>`] attached to a built
/// [`PluginInstance`], if it carries one under [`EXTENSION_KEY`].
pub fn extract_notifier(instance: &PluginInstance) -> Option<Arc<JellyfinEmbyClient>> {
    instance
        .extensions
        .get(EXTENSION_KEY)
        .and_then(|ext| Arc::clone(ext).downcast::<JellyfinEmbyClient>().ok())
}

/// Collects every enabled Jellyfin & Emby notifier currently live in `registry`.
pub fn registered_notifiers(registry: &Registry) -> Vec<Arc<JellyfinEmbyClient>> {
    registry
        .instances()
        .into_iter()
        .filter_map(|live| extract_notifier(&live.instance))
        .collect()
}

fn descriptor_for(kind: MediaServerKind) -> PluginDescriptor {
    PluginDescriptor {
        plugin: kind.plugin_id(),
        name: kind.display_name(),
        ports: Vec::new(),
        fields: media_server_fields(kind),
        factory: Arc::new(MediaServerFactory::new(kind)),
    }
}

fn media_server_fields(kind: MediaServerKind) -> Vec<FieldSpec> {
    let url_help = match kind {
        MediaServerKind::Jellyfin => {
            "For example http://jellyfin:8096 or http://192.168.1.10:8096."
        }
        MediaServerKind::Emby => "For example http://emby:8096 or http://192.168.1.10:8096.",
    };
    vec![
        FieldSpec {
            name: "url",
            label: "Base URL",
            kind: FieldKind::Url,
            required: true,
            secret: false,
            help: Some(url_help),
        },
        FieldSpec {
            name: "api_key",
            label: "API key",
            kind: FieldKind::Text,
            required: true,
            secret: true,
            help: Some("Generated under Dashboard -> API Keys."),
        },
        FieldSpec {
            name: "path_from",
            label: "Flasharr media path prefix",
            kind: FieldKind::Text,
            required: false,
            secret: false,
            help: Some(
                "Optional container path prefix seen by Flasharr (for example /data/movies).",
            ),
        },
        FieldSpec {
            name: "path_to",
            label: "Media server path prefix",
            kind: FieldKind::Text,
            required: false,
            secret: false,
            help: Some(
                "Optional container path prefix seen by the media server (for example /media/movies).",
            ),
        },
    ]
}

/// Builds live [`JellyfinEmbyClient`] instances without performing network I/O.
pub struct MediaServerFactory {
    kind: MediaServerKind,
}

impl MediaServerFactory {
    pub fn new(kind: MediaServerKind) -> Self {
        Self { kind }
    }
}

impl PluginFactory for MediaServerFactory {
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let label = self.kind.display_name();
        let url = config
            .text("url")
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .ok_or_else(|| CoreError::invalid(format!("{label}: the url setting is required")))?;
        let api_key = config.secret("api_key")?.clone();
        if api_key.expose().trim().is_empty() {
            return Err(CoreError::auth(format!("{label}: the API key is empty")));
        }
        let path_map = PathMapper::from_pair(config.text("path_from"), config.text("path_to"))?;
        let client = Arc::new(JellyfinEmbyClient::new(self.kind, url, api_key, path_map)?);
        let health = Arc::new(MediaServerHealth::new(Arc::clone(&client)));
        let mut instance = PluginInstance::health_only(health);
        instance.extensions.insert(EXTENSION_KEY.to_owned(), client);
        Ok(instance)
    }
}

/// [`ProviderHealth`] check probing `GET /System/Info` with the configured token.
pub struct MediaServerHealth {
    client: Arc<JellyfinEmbyClient>,
}

impl MediaServerHealth {
    pub fn new(client: Arc<JellyfinEmbyClient>) -> Self {
        Self { client }
    }
}

#[async_trait]
impl ProviderHealth for MediaServerHealth {
    async fn check(&self) -> ProviderStatus {
        let started = Instant::now();
        let outcome = self.client.system_info().await;
        let latency_ms = u64::try_from(started.elapsed().as_millis()).ok();
        match outcome {
            Ok(info) => ProviderStatus {
                healthy: true,
                message: format!(
                    "Connected to {} ({} v{}).",
                    info.server_name,
                    self.client.kind().display_name(),
                    info.version
                ),
                latency_ms,
            },
            Err(err) => ProviderStatus {
                healthy: false,
                message: err.message().to_owned(),
                latency_ms,
            },
        }
    }
}
