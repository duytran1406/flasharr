//! The `stremio` plugin descriptor and factory (`adr/0007`).
//!
//! One plugin instance per installed add-on. The install URL is a secret
//! (spec rule 20); it carries any token the add-on needs. The factory builds
//! a `StremioSource` that implements `SearchSource` for that one add-on.
//!
//! The factory does no network I/O (ARCHITECTURE section 5). The manifest is
//! read from the instance settings, written when the add-on was installed;
//! `AddonHealth::check` probes the live manifest endpoint on demand and
//! measures round-trip latency without exposing the secret URL.

use std::{sync::Arc, time::Instant};

use async_trait::async_trait;
use flasharr_core::{
    app::plugins::{
        FieldKind, FieldSpec, InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance,
        PortKind,
    },
    domain::{ids::SourceId, CoreError},
    ports::{ProviderHealth, ProviderStatus, SearchSource, Secret},
};
use tokio::sync::Semaphore;

use super::{
    client::StremioClient,
    library::{EpisodeLibrary, NoEpisodeLibrary},
    manifest::{parse_install_url, validate_manifest, Manifest},
    settings::{
        addon_config_from_settings, AddonLimiter, BACKGROUND_SETTING, CATALOG_COUNT_SETTING,
        CONFIGURABLE_SETTING, CONFIGURATION_REQUIRED_SETTING, CONFIGURE_URL_SETTING,
        DESCRIPTION_SETTING, HAS_CUSTOM_CONFIG_SETTING, ID_PREFIXES_SETTING, INSTALL_URL_SECRET,
        LOGO_SETTING, MANIFEST_ID_SETTING, NAME_SETTING, PLUGIN, PRIORITY_SETTING,
        RESOURCES_SETTING, TRANSPORT_HOST_SETTING, TYPES_SETTING, VERSION_SETTING,
    },
    source::StremioSource,
};

fn text_field(
    name: &'static str,
    label: &'static str,
    required: bool,
    help: Option<&'static str>,
) -> FieldSpec {
    FieldSpec {
        name,
        label,
        kind: FieldKind::Text,
        required,
        secret: false,
        help,
    }
}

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
            text_field(
                MANIFEST_ID_SETTING,
                "Add-on id",
                true,
                Some("The manifest id of the add-on."),
            ),
            text_field(NAME_SETTING, "Name", true, None),
            text_field(VERSION_SETTING, "Version", false, None),
            text_field(DESCRIPTION_SETTING, "Description", false, None),
            text_field(LOGO_SETTING, "Logo URL", false, None),
            text_field(BACKGROUND_SETTING, "Background URL", false, None),
            text_field(
                TYPES_SETTING,
                "Stream types",
                false,
                Some("JSON array of declared media types (movie, series, anime)."),
            ),
            text_field(
                RESOURCES_SETTING,
                "Resources",
                false,
                Some(
                    "JSON array of declared Stremio resources (stream, catalog, subtitles, meta).",
                ),
            ),
            text_field(
                ID_PREFIXES_SETTING,
                "Id prefixes",
                false,
                Some("JSON array of id prefixes the add-on declares."),
            ),
            FieldSpec {
                name: CATALOG_COUNT_SETTING,
                label: "Catalog count",
                kind: FieldKind::Number,
                required: false,
                secret: false,
                help: None,
            },
            FieldSpec {
                name: CONFIGURABLE_SETTING,
                label: "Configurable",
                kind: FieldKind::Bool,
                required: false,
                secret: false,
                help: None,
            },
            FieldSpec {
                name: CONFIGURATION_REQUIRED_SETTING,
                label: "Configuration required",
                kind: FieldKind::Bool,
                required: false,
                secret: false,
                help: None,
            },
            FieldSpec {
                name: HAS_CUSTOM_CONFIG_SETTING,
                label: "Has custom config",
                kind: FieldKind::Bool,
                required: false,
                secret: false,
                help: None,
            },
            text_field(TRANSPORT_HOST_SETTING, "Transport host", false, None),
            text_field(CONFIGURE_URL_SETTING, "Configure URL", false, None),
            FieldSpec {
                name: PRIORITY_SETTING,
                label: "Resolution priority",
                kind: FieldKind::Number,
                required: false,
                secret: false,
                help: None,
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
            resources: vec![serde_json::json!("stream")],
            types: addon.types.clone(),
            id_prefixes: addon.id_prefixes.clone(),
            ..Manifest::default()
        };

        let source_id = SourceId::new(config.id.clone())?;
        let semaphore = self.limiter.semaphore(&addon.manifest_id);

        let source = Arc::new(StremioSource::new(
            source_id,
            addon.manifest_id.clone(),
            addon.name.clone(),
            install_url.clone(),
            manifest,
            Arc::clone(&semaphore),
            Arc::clone(&self.library),
        ));

        let mut instance = PluginInstance::health_only(Arc::new(AddonHealth {
            addon_id: addon.manifest_id,
            install_url,
            semaphore,
        }));
        instance.search = Some(source as Arc<dyn SearchSource>);
        Ok(instance)
    }
}

/// Live manifest reachability probe for a Stremio add-on.
struct AddonHealth {
    addon_id: String,
    install_url: Secret,
    semaphore: Arc<Semaphore>,
}

#[async_trait]
impl ProviderHealth for AddonHealth {
    async fn check(&self) -> ProviderStatus {
        let url = match parse_install_url(self.install_url.expose()) {
            Ok(url) => url,
            Err(err) => {
                return ProviderStatus {
                    healthy: false,
                    message: err.message().to_owned(),
                    latency_ms: None,
                };
            }
        };
        let client = match StremioClient::new() {
            Ok(client) => client,
            Err(err) => {
                return ProviderStatus {
                    healthy: false,
                    message: err.message().to_owned(),
                    latency_ms: None,
                };
            }
        };

        let _permit = self.semaphore.acquire().await;
        let started = Instant::now();
        match client.manifest(&url).await {
            Ok(manifest) => {
                let elapsed = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                if let Err(err) = validate_manifest(&manifest) {
                    return ProviderStatus {
                        healthy: false,
                        message: err.message().to_owned(),
                        latency_ms: Some(elapsed),
                    };
                }
                let summary = match manifest.clean_version() {
                    Some(ver) => format!("{} v{ver}", manifest.name.trim()),
                    None => manifest.name.trim().to_owned(),
                };
                ProviderStatus {
                    healthy: true,
                    message: if summary.is_empty() {
                        self.addon_id.clone()
                    } else {
                        summary
                    },
                    latency_ms: Some(elapsed),
                }
            }
            Err(err) => ProviderStatus {
                healthy: false,
                message: err.message().to_owned(),
                latency_ms: Some(u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stremio::settings::StremioSettings;

    #[test]
    fn descriptor_accepts_all_rich_stremio_settings_fields() {
        let desc = descriptor();
        let manifest = Manifest {
            id: "com.stremio.torrentio.addon".into(),
            name: "Torrentio".into(),
            version: "0.0.15".into(),
            description: "Torrent streams".into(),
            logo: Some("https://torrentio.strem.fun/images/logo_v1.png".into()),
            resources: vec![serde_json::json!("stream")],
            types: vec!["movie".into(), "series".into()],
            ..Manifest::default()
        };
        let url = parse_install_url("https://torrentio.strem.fun/manifest.json").unwrap();
        let mut settings =
            StremioSettings::from_manifest_and_url(&manifest, &url).to_settings_map();
        settings.insert(PRIORITY_SETTING.into(), serde_json::json!(1));
        let problems = desc.validate(&settings, &|secret| secret == INSTALL_URL_SECRET);
        assert!(problems.is_empty(), "unexpected field errors: {problems:?}");
    }
}
