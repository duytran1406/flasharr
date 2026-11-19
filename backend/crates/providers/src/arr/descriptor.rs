//! Plugin descriptors for Sonarr and Radarr.

use std::sync::Arc;

use flasharr_core::{
    app::plugins::{InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance, PortKind},
    domain::CoreError,
    ports::{LibraryAdmin, LibraryManager},
};

use super::{
    health::ArrHealth, http::ArrClient, metadata::RadarrMetadata, metadata::SonarrMetadata,
    radarr::RadarrManager, settings::ArrSettings, sonarr::SonarrManager,
};

/// The Sonarr plugin descriptor.
pub fn sonarr() -> PluginDescriptor {
    PluginDescriptor {
        plugin: "sonarr",
        name: "Sonarr",
        ports: vec![PortKind::LibraryManager, PortKind::MetadataProvider],
        fields: super::settings::sonarr_fields(),
        factory: Arc::new(ArrFactory { sonarr: true }),
    }
}

/// The Radarr plugin descriptor.
pub fn radarr() -> PluginDescriptor {
    PluginDescriptor {
        plugin: "radarr",
        name: "Radarr",
        ports: vec![PortKind::LibraryManager, PortKind::MetadataProvider],
        fields: super::settings::radarr_fields(),
        factory: Arc::new(ArrFactory { sonarr: false }),
    }
}

struct ArrFactory {
    sonarr: bool,
}

impl PluginFactory for ArrFactory {
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let settings = ArrSettings::from_config(config)?;
        if settings.api_key.expose().is_empty() {
            return Err(CoreError::auth("The Sonarr/Radarr API key is empty."));
        }
        let client = Arc::new(ArrClient::new(&settings.base_url, settings.api_key)?);
        let name = if self.sonarr { "Sonarr" } else { "Radarr" };
        let mut instance =
            PluginInstance::health_only(Arc::new(ArrHealth::new(Arc::clone(&client), name)));
        if self.sonarr {
            let manager = Arc::new(SonarrManager::new(Arc::clone(&client)));
            instance.library = Some(manager.clone() as Arc<dyn LibraryManager>);
            instance.library_admin = Some(manager as Arc<dyn LibraryAdmin>);
            instance.metadata = Some(Arc::new(SonarrMetadata::new(client)));
        } else {
            let manager = Arc::new(RadarrManager::new(Arc::clone(&client)));
            instance.library = Some(manager.clone() as Arc<dyn LibraryManager>);
            instance.library_admin = Some(manager as Arc<dyn LibraryAdmin>);
            instance.metadata = Some(Arc::new(RadarrMetadata::new(client)));
        }
        Ok(instance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flasharr_core::ports::{LibraryKind, Secret};
    use std::collections::HashMap;

    fn config(key: &str) -> InstanceConfig {
        let mut settings = serde_json::Map::new();
        settings.insert("url".into(), "http://arr.example:8989".into());
        let mut secrets = HashMap::new();
        secrets.insert("api_key".into(), Secret::new(key));
        InstanceConfig {
            id: "test".into(),
            name: "Test".into(),
            settings,
            secrets,
        }
    }

    #[test]
    fn descriptors_build_the_declared_library_managers() {
        for (descriptor, kind) in [
            (sonarr(), LibraryKind::Sonarr),
            (radarr(), LibraryKind::Radarr),
        ] {
            assert!(descriptor.field("api_key").unwrap().secret);
            assert_eq!(
                descriptor.ports,
                vec![PortKind::LibraryManager, PortKind::MetadataProvider]
            );
            let instance = descriptor.factory.build(&config("test-key")).unwrap();
            assert_eq!(instance.library.unwrap().kind(), kind);
            assert!(instance.metadata.is_some());
            assert!(descriptor.factory.build(&config("")).is_err());
        }
    }
}
