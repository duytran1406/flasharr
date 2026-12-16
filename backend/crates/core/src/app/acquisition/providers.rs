//! Where the acquisition pipeline finds resolvers and download clients.
//!
//! The pipeline never names a provider: it asks this lookup for "a resolver that
//! handles this locator" and "a client that accepts this payload". Wiring builds
//! one from the plugin registry plus the clients that are not plugins (the
//! internal engine).

use std::sync::Arc;

use crate::{
    app::registry::Registry,
    domain::ids::{ClientId, ProviderId},
    ports::{DownloadClient, LinkResolver},
};

/// The resolvers and download clients that exist right now. A plugin instance
/// that is created, changed or deleted shows up in the next call.
pub trait Providers: Send + Sync {
    /// Every link resolver, in a stable order.
    fn resolvers(&self) -> Vec<Arc<dyn LinkResolver>>;

    /// Every download client, in a stable order.
    fn clients(&self) -> Vec<Arc<dyn DownloadClient>>;

    /// The resolver with this id, if it still exists.
    fn resolver(&self, id: &ProviderId) -> Option<Arc<dyn LinkResolver>> {
        self.resolvers()
            .into_iter()
            .find(|resolver| &resolver.id() == id)
    }

    /// The client with this id, if it still exists.
    fn client(&self, id: &ClientId) -> Option<Arc<dyn DownloadClient>> {
        self.clients().into_iter().find(|client| &client.id() == id)
    }
}

/// Providers from the plugin registry, plus built-in fallback resolvers and
/// clients that are not plugins.
pub struct RegistryProviders {
    registry: Arc<Registry>,
    fixed_clients: Vec<Arc<dyn DownloadClient>>,
    fallback_resolvers: Vec<Arc<dyn LinkResolver>>,
}

impl RegistryProviders {
    /// `fixed_clients` are held for the life of the process; the internal engine
    /// goes here, so the pipeline keeps it alive.
    pub fn new(registry: Arc<Registry>, fixed_clients: Vec<Arc<dyn DownloadClient>>) -> Self {
        Self {
            registry,
            fixed_clients,
            fallback_resolvers: Vec::new(),
        }
    }

    /// Appends built-in zero-config link resolvers after configured registry
    /// resolvers so user-configured host/debrid instances always win first.
    #[must_use]
    pub fn with_fallback_resolvers(mut self, resolvers: Vec<Arc<dyn LinkResolver>>) -> Self {
        self.fallback_resolvers = resolvers;
        self
    }
}

impl Providers for RegistryProviders {
    fn resolvers(&self) -> Vec<Arc<dyn LinkResolver>> {
        let mut resolvers = self.registry.link_resolvers();
        resolvers.extend(self.fallback_resolvers.iter().cloned());
        resolvers
    }

    fn clients(&self) -> Vec<Arc<dyn DownloadClient>> {
        let mut clients = self.fixed_clients.clone();
        clients.extend(self.registry.download_clients());
        clients
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeLinkResolver, InMemoryPluginInstanceRepo, InMemorySecretStore};

    #[test]
    fn fallback_resolvers_follow_registry_resolvers() {
        let registry = Arc::new(Registry::new(
            Vec::new(),
            Arc::new(InMemoryPluginInstanceRepo::new()),
            Arc::new(InMemorySecretStore::new()),
        ));
        let fallback_id = crate::domain::ids::ProviderId::new("http_host").unwrap();
        let fallback = Arc::new(FakeLinkResolver::new(fallback_id.clone()));
        let providers = RegistryProviders::new(registry, Vec::new())
            .with_fallback_resolvers(vec![fallback as Arc<dyn LinkResolver>]);
        assert_eq!(providers.resolvers().len(), 1);
        assert!(providers.resolver(&fallback_id).is_some());
    }
}
