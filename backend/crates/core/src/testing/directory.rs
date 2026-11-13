//! A fixed list of resolvers and clients for tests of the acquisition pipeline.

use std::sync::{Arc, Mutex};

use crate::{
    app::acquisition::Providers,
    ports::{DownloadClient, LinkResolver},
};

use super::script::lock;

/// Providers that can be replaced while a test runs, like plugin instances that
/// are created or deleted.
pub struct FixedProviders {
    resolvers: Mutex<Vec<Arc<dyn LinkResolver>>>,
    clients: Mutex<Vec<Arc<dyn DownloadClient>>>,
}

impl FixedProviders {
    pub fn new(
        resolvers: Vec<Arc<dyn LinkResolver>>,
        clients: Vec<Arc<dyn DownloadClient>>,
    ) -> Self {
        Self {
            resolvers: Mutex::new(resolvers),
            clients: Mutex::new(clients),
        }
    }

    /// Replaces the clients, as when a client instance is added.
    pub fn set_clients(&self, clients: Vec<Arc<dyn DownloadClient>>) {
        *lock(&self.clients) = clients;
    }

    /// Replaces the resolvers, as when an account is deleted.
    pub fn set_resolvers(&self, resolvers: Vec<Arc<dyn LinkResolver>>) {
        *lock(&self.resolvers) = resolvers;
    }
}

impl Providers for FixedProviders {
    fn resolvers(&self) -> Vec<Arc<dyn LinkResolver>> {
        lock(&self.resolvers).clone()
    }

    fn clients(&self) -> Vec<Arc<dyn DownloadClient>> {
        lock(&self.clients).clone()
    }
}
