//! Embedded Lite *arr SQLite repository over the 15 `STRICT` tables of
//! `0006_embedded_arr.sql` (`adr/0019`).
//!
//! Every query and transaction executes off the async runtime through
//! [`crate::Store::run`] or [`crate::Store::tx`] (`adr/0002`).

mod automation;
mod bridge;
mod bridge_map;
mod files;
mod helpers;
pub mod models;
mod movies;
mod profiles;
mod rss_bridge;
mod series;
mod subtitle_bridge;
mod wanted;

pub use models::*;

use crate::Store;

/// Off-runtime SQLite repository backing Flasharr's Embedded Radarr-lite,
/// Sonarr-lite, and Bazarr-lite catalog, scheduler, history, blocklist, and
/// subtitle tables.
#[derive(Clone, Debug)]
pub struct SqliteEmbeddedLibraryRepo {
    pub(crate) store: Store,
}

impl SqliteEmbeddedLibraryRepo {
    /// Creates a new repository backed by `store`.
    pub fn new(store: Store) -> Self {
        Self { store }
    }

    /// Returns a reference to the underlying [`Store`].
    pub fn store(&self) -> &Store {
        &self.store
    }
}

#[cfg(test)]
#[path = "embedded_library/tests.rs"]
mod tests;
