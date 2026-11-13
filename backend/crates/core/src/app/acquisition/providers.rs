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

/// Providers from the plugin registry, plus clients that are not plugins.
pub struct RegistryProviders {
    registry: Arc<Registry>,
    fixed_clients: Vec<Arc<dyn DownloadClient>>,
}

impl RegistryProviders {
    /// `fixed_clients` are held for the life of the process; the internal engine
    /// goes here, so the pipeline keeps it alive.
    pub fn new(registry: Arc<Registry>, fixed_clients: Vec<Arc<dyn DownloadClient>>) -> Self {
        Self {
            registry,
            fixed_clients,
        }
    }
}

impl Providers for RegistryProviders {
    fn resolvers(&self) -> Vec<Arc<dyn LinkResolver>> {
        self.registry.link_resolvers()
    }

    fn clients(&self) -> Vec<Arc<dyn DownloadClient>> {
        let mut clients = self.fixed_clients.clone();
        clients.extend(self.registry.download_clients());
        clients
    }
}
