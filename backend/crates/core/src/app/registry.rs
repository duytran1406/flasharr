//! The live plugin instances behind each port (`adr/0007`).
//!
//! Application services ask the registry for ports, never for a plugin by name.
//! When an instance changes, only that instance is rebuilt; work in flight keeps
//! the `Arc` it already holds.

use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, PoisonError, RwLock},
};

use async_trait::async_trait;
use serde_json::{Map, Value};

use crate::{
    app::plugins::{InstanceConfig, PluginDescriptor, PluginInstance},
    domain::CoreError,
    ports::{
        CacheChecker, DownloadClient, LibraryAdmin, LibraryManager, LinkResolver, MetadataProvider,
        PluginInstanceRecord, PluginInstanceRepo, ProviderHealth, ProviderStatus, SearchSource,
        Secret, SecretStore,
    },
};

/// One live instance and where it came from.
#[derive(Clone)]
pub struct LiveInstance {
    pub id: String,
    pub plugin: String,
    pub name: String,
    pub instance: PluginInstance,
}

/// Plugin descriptors and the instances built from them.
pub struct Registry {
    descriptors: BTreeMap<&'static str, PluginDescriptor>,
    live: RwLock<BTreeMap<String, LiveInstance>>,
    repo: Arc<dyn PluginInstanceRepo>,
    secrets: Arc<dyn SecretStore>,
}

impl Registry {
    /// A registry for the given plugin types, with no instance built yet.
    pub fn new(
        descriptors: Vec<PluginDescriptor>,
        repo: Arc<dyn PluginInstanceRepo>,
        secrets: Arc<dyn SecretStore>,
    ) -> Self {
        let descriptors = descriptors
            .into_iter()
            .map(|descriptor| (descriptor.plugin, descriptor))
            .collect();
        Self {
            descriptors,
            live: RwLock::new(BTreeMap::new()),
            repo,
            secrets,
        }
    }

    /// Every plugin type, ordered by identifier.
    pub fn descriptors(&self) -> impl Iterator<Item = &PluginDescriptor> {
        self.descriptors.values()
    }

    /// One plugin type. `NotFound` when this build has no such plugin.
    pub fn descriptor(&self, plugin: &str) -> Result<&PluginDescriptor, CoreError> {
        self.descriptors
            .get(plugin)
            .ok_or_else(|| CoreError::not_found(format!("There is no plugin \"{plugin}\".")))
    }

    /// Builds every enabled instance. Returns how many were built.
    pub async fn load_all(&self) -> Result<usize, CoreError> {
        let records = self.repo.list().await?;
        let mut built = 0;
        for record in records.iter().filter(|record| record.enabled) {
            self.rebuild_record(record).await?;
            built += 1;
        }
        Ok(built)
    }

    /// Rebuilds one instance from the store: built when it exists and is
    /// enabled, removed otherwise. Other instances are untouched.
    pub async fn rebuild(&self, id: &str) -> Result<(), CoreError> {
        match self.repo.get(id).await? {
            Some(record) if record.enabled => self.rebuild_record(&record).await,
            _ => {
                self.remove(id);
                Ok(())
            }
        }
    }

    /// Drops an instance.
    pub fn remove(&self, id: &str) {
        self.write().remove(id);
    }

    /// The configuration of a stored instance, with its secrets.
    pub async fn config_for(
        &self,
        record: &PluginInstanceRecord,
    ) -> Result<InstanceConfig, CoreError> {
        let descriptor = self.descriptor(&record.plugin)?;
        let settings = parse_settings(&record.settings_json)?;
        let mut secrets = HashMap::new();
        for field in descriptor.fields.iter().filter(|field| field.secret) {
            if let Some(value) = self.secrets.get(&record.id, field.name).await? {
                secrets.insert(field.name.to_owned(), value);
            }
        }
        Ok(InstanceConfig {
            id: record.id.clone(),
            name: record.name.clone(),
            settings,
            secrets,
        })
    }

    /// Builds an instance that is not stored, for testing settings before saving.
    pub fn build_unsaved(
        &self,
        plugin: &str,
        settings: Map<String, Value>,
        secrets: HashMap<String, Secret>,
    ) -> Result<PluginInstance, CoreError> {
        let descriptor = self.descriptor(plugin)?;
        let config = InstanceConfig {
            id: "unsaved".into(),
            name: "unsaved".into(),
            settings,
            secrets,
        };
        descriptor.factory.build(&config)
    }

    /// One live instance.
    pub fn instance(&self, id: &str) -> Option<LiveInstance> {
        self.read().get(id).cloned()
    }

    /// Every live instance.
    pub fn instances(&self) -> Vec<LiveInstance> {
        self.read().values().cloned().collect()
    }

    pub fn search_sources(&self) -> Vec<Arc<dyn SearchSource>> {
        self.read()
            .values()
            .filter_map(|live| {
                let inner = live.instance.search.clone()?;
                let label = live.name.trim();
                if label.is_empty() {
                    Some(inner)
                } else {
                    Some(Arc::new(NamedSearchSource {
                        label: label.to_owned(),
                        inner,
                    }) as Arc<dyn SearchSource>)
                }
            })
            .collect()
    }

    pub fn cache_checkers(&self) -> Vec<Arc<dyn CacheChecker>> {
        self.collect(|instance| instance.cache.clone())
    }

    pub fn link_resolvers(&self) -> Vec<Arc<dyn LinkResolver>> {
        self.collect(|instance| instance.resolver.clone())
    }

    pub fn download_clients(&self) -> Vec<Arc<dyn DownloadClient>> {
        self.collect(|instance| instance.client.clone())
    }

    pub fn metadata_providers(&self) -> Vec<Arc<dyn MetadataProvider>> {
        self.collect(|instance| instance.metadata.clone())
    }

    pub fn library_managers(&self) -> Vec<Arc<dyn LibraryManager>> {
        self.collect(|instance| instance.library.clone())
    }

    /// The instance-level library operations (queue, profiles, tags, ...),
    /// handed over by the same registry entries as the managers (ADR 0013).
    pub fn library_admins(&self) -> Vec<Arc<dyn LibraryAdmin>> {
        self.collect(|instance| instance.library_admin.clone())
    }

    async fn rebuild_record(&self, record: &PluginInstanceRecord) -> Result<(), CoreError> {
        let config = self.config_for(record).await?;
        let descriptor = self.descriptor(&record.plugin)?;
        let instance = descriptor.factory.build(&config).unwrap_or_else(|error| {
            tracing::warn!(instance = %record.id, plugin = %record.plugin, %error, "plugin instance could not be built");
            PluginInstance::health_only(Arc::new(BrokenInstance {
                message: error.message().to_owned(),
            }))
        });
        let live = LiveInstance {
            id: record.id.clone(),
            plugin: record.plugin.clone(),
            name: record.name.clone(),
            instance,
        };
        self.write().insert(record.id.clone(), live);
        Ok(())
    }

    fn collect<T>(&self, pick: impl Fn(&PluginInstance) -> Option<T>) -> Vec<T> {
        self.read()
            .values()
            .filter_map(|live| pick(&live.instance))
            .collect()
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, BTreeMap<String, LiveInstance>> {
        self.live.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, BTreeMap<String, LiveInstance>> {
        self.live.write().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Parses stored settings JSON; anything but an object reads as empty.
pub(crate) fn parse_settings(json: &str) -> Result<Map<String, Value>, CoreError> {
    match serde_json::from_str::<Value>(json) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Ok(Map::new()),
        Err(_) => Err(CoreError::permanent(
            "stored plugin settings cannot be read",
        )),
    }
}

/// Decorates a plugin [`SearchSource`] with the user-facing instance name from [`LiveInstance`].
struct NamedSearchSource {
    label: String,
    inner: Arc<dyn SearchSource>,
}

#[async_trait]
impl SearchSource for NamedSearchSource {
    fn id(&self) -> crate::domain::ids::SourceId {
        self.inner.id()
    }

    fn label(&self) -> String {
        self.label.clone()
    }

    fn capabilities(&self) -> crate::ports::SearchCaps {
        self.inner.capabilities()
    }

    async fn search(
        &self,
        query: &crate::ports::SearchQuery,
    ) -> Result<Vec<crate::ports::RawCandidate>, CoreError> {
        self.inner.search(query).await
    }
}

/// Stands in for an instance whose factory failed, so its problem shows in the
/// health list (for example "credentials missing" after the key was lost).
struct BrokenInstance {
    message: String,
}

#[async_trait]
impl ProviderHealth for BrokenInstance {
    async fn check(&self) -> ProviderStatus {
        ProviderStatus {
            healthy: false,
            message: self.message.clone(),
            latency_ms: None,
        }
    }
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
