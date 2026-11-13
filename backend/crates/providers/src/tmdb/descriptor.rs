//! The `tmdb` plugin: one instance per TMDB key (`adr/0007`), plus the
//! process-configured key (`TMDB_API_KEY`) so a key that already exists as an
//! environment variable keeps working (bug B-SEC-15: one source of truth, and
//! the settings screen reports which one it is).
//!
//! The key is a secret: stored through the secret store, never logged, never
//! returned by the API. An instance with no key is refused when it is built
//! (`Auth`), so the registry shows "credentials missing" instead of building a
//! client that would fail on every call.

use std::sync::Arc;

use flasharr_core::{
    app::plugins::{
        FieldKind, FieldSpec, InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance,
        PortKind,
    },
    domain::CoreError,
    ports::{
        api_key::{key_from_env, KeySource, Keyed, ProcessKeyProvider},
        MetadataCache, Secret,
    },
};
use reqwest::Url;

use super::{
    client::TmdbClient,
    health::TmdbHealth,
    provider::TmdbProvider,
};

/// The plugin identifier.
pub const PLUGIN: &str = "tmdb";

/// Where the process key of this provider comes from.
pub const ENV_KEY: &str = "TMDB_API_KEY";

/// The descriptor registered in the server's wiring.
///
/// The cache is the process's response cache (`metadata_cache`, migration
/// 0004); every instance of the plugin shares it, because a provider's answer
/// does not depend on which instance asked.
pub fn descriptor(cache: Arc<dyn MetadataCache>) -> PluginDescriptor {
    PluginDescriptor {
        plugin: PLUGIN,
        name: "TMDB",
        ports: vec![PortKind::MetadataProvider],
        fields: vec![FieldSpec {
            name: "api_key",
            label: "API key",
            kind: FieldKind::Text,
            required: false,
            secret: true,
            help: Some(
                "A TMDB v3 API key. Leave empty to use the TMDB_API_KEY environment variable.",
            ),
        }],
        factory: Arc::new(TmdbFactory {
            base: None,
            cache: Some(cache),
            process_keys: None,
        }),
    }
}

/// Builds instances against the real TMDB, or against other endpoints and
/// caches in tests.
pub struct TmdbFactory {
    /// The API root; `None` uses the real one.
    pub base: Option<Url>,
    /// The response cache; `None` uses the server's.
    pub cache: Option<Arc<dyn MetadataCache>>,
    /// Where process keys come from; `None` reads the environment directly.
    pub process_keys: Option<Arc<dyn ProcessKeyProvider>>,
}

impl TmdbFactory {
    fn keyed(&self, config: &InstanceConfig) -> Result<Keyed, CoreError> {
        // One source of truth (B-SEC-15): the instance key when set, else the
        // process key. Never a second fallback.
        if let Some(key) = config
            .secrets
            .get("api_key")
            .map(|key| key.expose().trim().to_owned())
            .filter(|key| !key.is_empty())
        {
            return Ok(Keyed {
                key: Secret::new(key),
                source: KeySource::Instance,
            });
        }
        let process = self.process_keys.as_deref();
        let from_env = process
            .map(|keys| keys.key(PLUGIN))
            .transpose()?
            .flatten()
            .or_else(|| key_from_env(PLUGIN));
        from_env.map_or_else(missing, |key| {
            Ok(Keyed {
                key,
                source: KeySource::Process,
            })
        })
    }

    fn base(&self) -> Result<Url, CoreError> {
        match &self.base {
            Some(base) => Ok(base.clone()),
            None => Url::parse(super::client::API_BASE)
                .map_err(|_| CoreError::permanent("invalid built-in TMDB URL")),
        }
    }

    fn cache(&self) -> Arc<dyn MetadataCache> {
        match &self.cache {
            Some(cache) => Arc::clone(cache),
            None => Arc::new(super::no_cache::NoCache),
        }
    }
}

fn missing() -> Result<Keyed, CoreError> {
    Err(CoreError::auth(
        "The TMDB API key is not set: set it in the plugin settings or as TMDB_API_KEY.",
    ))
}

impl PluginFactory for TmdbFactory {
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let keyed = self.keyed(config)?;
        // The provider and the health check each hold a client; one cache is
        // shared so a probe warms nothing the provider cannot read.
        let provider = TmdbProvider::new(TmdbClient::new(
            self.base()?,
            keyed.key.clone(),
            self.cache(),
        )?);
        let health = TmdbHealth::new(
            TmdbClient::new(self.base()?, keyed.key, self.cache())?,
            keyed.source,
        );
        let mut instance = PluginInstance::health_only(Arc::new(health));
        instance.metadata = Some(Arc::new(provider));
        Ok(instance)
    }
}
