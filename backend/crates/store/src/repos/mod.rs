//! Implementations of the storage ports in `flasharr_core::ports`, one file per
//! aggregate. Rows are mapped to core types here; SQL does not leave the crate.

mod acquisition_files;
mod acquisition_rows;
mod acquisitions;
mod catalog;
mod dubbing_webhook_outbox;
pub mod embedded_library;
mod metadata_cache;
mod plugin_instances;
mod secrets;
mod sessions;
mod settings;
mod users;

pub use acquisitions::SqliteAcquisitionRepo;
pub use catalog::{CatalogSource, SqliteCatalogIndex, SqliteCatalogSourceRepo};
pub use dubbing_webhook_outbox::SqliteDubbingWebhookOutboxRepo;
pub use embedded_library::SqliteEmbeddedLibraryRepo;
pub use metadata_cache::SqliteMetadataCache;
pub use plugin_instances::SqlitePluginInstanceRepo;
pub use secrets::SqliteSecretStore;
pub use sessions::SqliteSessionRepo;
pub use settings::SqliteSettingsRepo;
pub use users::SqliteUserRepo;

#[cfg(test)]
pub(crate) async fn test_store() -> (tempfile::TempDir, crate::Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = crate::Store::open(dir.path()).await.unwrap();
    (dir, store)
}
