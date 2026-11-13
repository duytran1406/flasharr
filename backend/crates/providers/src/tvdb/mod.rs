//! The `tvdb` plugin: one instance per TVDB key (`adr/0007`).
//!
//! | File | Holds |
//! |---|---|
//! | `descriptor.rs` | the `tvdb` plugin, its key source and factory |
//! | `client.rs` | login, the bearer token, one method per TVDB endpoint, the cache |
//! | `models.rs` | response shapes of the endpoints called |
//! | `mapper.rs` | TVDB JSON to the port's domain types |
//! | `health.rs` | `ProviderHealth` |
//! | `provider.rs` | `MetadataProvider` |
//!
//! TVDB is primary for series (`specs/search.md` rule 14) and has no movies;
//! `details` of a movie answers `Unavailable`, not an empty record.

pub mod client;
pub mod descriptor;
pub mod health;
pub mod mapper;
pub mod models;
pub mod provider;

pub use descriptor::{descriptor, TvdbFactory, PLUGIN};

/// Prefix of every TVDB error message.
pub const PROVIDER: &str = "TVDB";

/// A cache used only when the server hands the factory none.
pub(super) mod no_cache {
    use std::sync::Arc;

    use async_trait::async_trait;
    use flasharr_core::{
        domain::{time::Timestamp, CoreError},
        ports::MetadataCache,
    };

    /// [`MetadataCache`] that keeps nothing.
    pub struct NoCache;

    #[async_trait]
    impl MetadataCache for NoCache {
        async fn get(&self, _key: &str) -> Result<Option<String>, CoreError> {
            Ok(None)
        }

        async fn put(
            &self,
            _key: &str,
            _value: &str,
            _expires_at: Timestamp,
        ) -> Result<(), CoreError> {
            Ok(())
        }

        async fn remove_expired(&self, _now: Timestamp) -> Result<u64, CoreError> {
            Ok(0)
        }
    }

    /// The shared empty cache.
    pub fn shared() -> Arc<dyn MetadataCache> {
        Arc::new(NoCache)
    }
}
