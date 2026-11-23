//! The `qbittorrent` plugin: one instance per qBittorrent Web API server
//! (`adr/0007`, decision D1: several instances).
//!
//! M4-2 adds the HTTP client, the state mapper and the plugin descriptor.
//! M4-3 adds sync, mirror and the DownloadClient port.

pub mod auth;
pub mod client;
pub mod descriptor;
pub mod download_client;
pub mod health;
pub mod migration;
pub mod mirror;
pub mod models;
pub mod settings;
pub mod state;
pub mod sync;

pub use descriptor::{descriptor, PLUGIN};

use std::sync::Arc;

use flasharr_core::app::registry::Registry;

use sync::QBitSync;

/// Every live qBittorrent instance's sync task, for the composition root to
/// run under its supervisor (M4-3).
pub fn sync_tasks(registry: &Registry) -> Vec<Arc<QBitSync>> {
    registry
        .instances()
        .into_iter()
        .filter(|live| live.plugin == PLUGIN)
        .filter_map(|live| {
            live.instance
                .extensions
                .get("qbit_sync")
                .and_then(|any| any.downcast_ref::<Arc<QBitSync>>().cloned())
        })
        .collect()
}
