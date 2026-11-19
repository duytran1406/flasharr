//! The `tmdb` plugin: one instance per TMDB key (`adr/0007`).
//!
//! | File | Holds |
//! |---|---|
//! | `descriptor.rs` | the `tmdb` plugin, its key source and factory |
//! | `client.rs` | one method per TMDB endpoint, with the response cache |
//! | `models.rs` | response shapes of the endpoints called |
//! | `mapper.rs` | TMDB JSON to the port's domain types |
//! | `health.rs` | `ProviderHealth` |
//! | `provider.rs` | `MetadataProvider` |

pub mod client;
pub mod descriptor;
pub mod health;
pub mod images;
pub mod mapper;
pub mod models;
pub mod provider;

pub use descriptor::{descriptor, TmdbFactory, PLUGIN};

/// Prefix of every TMDB error message.
pub const PROVIDER: &str = "TMDB";

/// A cache used only when the server hands the factory none, so a plugin
/// instance built outside the composition root still works, uncached.
pub(super) mod no_cache {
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
}
