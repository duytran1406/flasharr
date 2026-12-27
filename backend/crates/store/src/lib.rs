//! SQLite persistence: connection pool, numbered migrations and repositories.
//!
//! Depends on `flasharr-core` only. Every database call runs on a blocking
//! thread through [`Store::run`] or [`Store::tx`] (`adr/0002`).

mod crypto;
mod error;
mod migrate;
mod pool;
mod repos;

pub use crypto::SecretKey;
pub use error::DbError;
pub use migrate::{Migration, MIGRATIONS};
pub use pool::Store;
pub use repos::{
    embedded_library, CatalogSource, SqliteAcquisitionRepo, SqliteCatalogIndex,
    SqliteCatalogSourceRepo, SqliteDubbingWebhookOutboxRepo, SqliteEmbeddedLibraryRepo,
    SqliteMetadataCache, SqlitePluginInstanceRepo, SqliteSecretStore, SqliteSessionRepo,
    SqliteSettingsRepo, SqliteUserRepo,
};
