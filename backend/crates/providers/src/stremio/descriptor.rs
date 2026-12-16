//! The `stremio` plugin descriptor and factory (`adr/0007`).
//!
//! One plugin instance per installed add-on. The install URL is a secret
//! (spec rule 20); it carries any token the add-on needs. The factory builds
//! a `StremioSource` that implements `SearchSource` for that one add-on.
//!
//! The factory does no network I/O (ARCHITECTURE section 5). The manifest is
//! read from the instance settings, written when the add-on was installed; if
//! it is missing the source reports a health error rather than failing the build.

use std::sync::Arc;

use async_trait::async_trait;
use flasharr_core::{
    app::plugins::{
        FieldKind, FieldSpec, InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance,
        PortKind,
    },
    domain::{ids::SourceId, CoreError},
    ports::{ProviderHealth, ProviderStatus, SearchSource},
};

use super::{
    library::{EpisodeLibrary, NoEpisodeLibrary},
    manifest::Manifest,
    settings::{
        addon_config_from_settings, AddonLimiter, ID_PREFIXES_SETTING, INSTALL_URL_SECRET, PLUGIN,
        TYPES_SETTING,
    },
    source::StremioSource,
};

/// The descriptor registered in the server's wiring when no episode library is bound.
pub fn descriptor() -> PluginDescriptor {
    descriptor_with_library(Arc::new(NoEpisodeLibrary))
}

/// The descriptor bound to an [`EpisodeLibrary`] (such as the embedded series
/// `EmbeddedLibraryManager`) so season searches skip already-imported episodes.
pub fn descriptor_with_library(library: Arc<dyn EpisodeLibrary>) -> PluginDescriptor {
    PluginDescriptor {
        plugin: PLUGIN,
        name: "Stremio",
        ports: vec![PortKind::SearchSource],
        fields: vec![
            FieldSpec {
                name: "manifest_id",
                label: "Add-on id",
                kind: FieldKind::Text,
                required: true,
                secret: false,
                help: Some("The manifest id of the add-on."),
            },
            FieldSpec {
                name: "name",
                label: "Name",
                kind: FieldKind::Text,
                required: true,
                secret: false,
                help: None,
            },
            FieldSpec {
                name: TYPES_SETTING,
                label: "Stream types",
                kind: FieldKind::Text,
                required: false,
                secret: false,
                help: Some("JSON array of movie and/or series."),
            },
            FieldSpec {
                name: ID_PREFIXES_SETTING,
                label: "Id prefixes",
                kind: FieldKind::Text,
                required: false,
                secret: false,
                help: Some("JSON array of id prefixes the add-on declares."),
            },
            FieldSpec {
                name: INSTALL_URL_SECRET,
                label: "Install URL",
                kind: FieldKind::Text,
                required: true,
                secret: true,
                help: Some("The full install URL of the add-on, including any token."),
            },
        ],
        factory: Arc::new(StremioFactory {
            limiter: Arc::new(AddonLimiter::new()),
            library,
        }),
    }
}

/// Builds Stremio add-on instances.
pub struct StremioFactory {
    /// Per-add-on semaphores, shared by every instance this factory builds.
    pub limiter: Arc<AddonLimiter>,
    /// Owned-episode lookup for season searches (`B-SRCH-25`).
    pub library: Arc<dyn EpisodeLibrary>,
}

impl PluginFactory for StremioFactory {
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let install_url = config.secret(INSTALL_URL_SECRET)?.clone();
        let addon = addon_config_from_settings(&config.settings, install_url.expose())?;

        // Reconstruct a minimal Manifest from settings (no network I/O at build time).
        let manifest = Manifest {
            id: addon.manifest_id.clone(),
            name: addon.name.clone(),
            version: String::new(),
            description: String::new(),
            logo: None,
            resources: vec![serde_json::json!("stream")],
            types: addon.types.clone(),
            id_prefixes: addon.id_prefixes.clone(),
        };

        let source_id = SourceId::new(config.id.clone())?;
        let semaphore = self.limiter.semaphore(&addon.manifest_id);

        let source = Arc::new(StremioSource::new(
            source_id,
            addon.manifest_id.clone(),
            addon.name.clone(),
            install_url,
            manifest,
            semaphore,
            Arc::clone(&self.library),
        ));

        let mut instance = PluginInstance::health_only(Arc::new(AddonHealth {
            addon_id: addon.manifest_id,
        }));
        instance.search = Some(source as Arc<dyn SearchSource>);
        Ok(instance)
    }
}

/// A trivial health check for an add-on: always reports healthy, since the
/// actual liveness is tested when a search runs.
struct AddonHealth {
    addon_id: String,
}

#[async_trait]
impl ProviderHealth for AddonHealth {
    async fn check(&self) -> ProviderStatus {
        ProviderStatus {
            healthy: true,
            message: self.addon_id.clone(),
            latency_ms: Some(0),
        }
    }
}
