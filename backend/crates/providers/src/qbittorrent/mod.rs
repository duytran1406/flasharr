//! The `qbittorrent` plugin: one instance per qBittorrent Web API server.

pub mod auth;
pub mod cleaner;
pub mod client;
pub mod descriptor;
pub mod download_client;
pub mod health;
pub mod mirror;
pub mod models;
pub mod settings;
pub mod state;
pub mod sync;

pub use descriptor::{descriptor, PLUGIN};

use std::sync::Arc;

use flasharr_core::{app::registry::Registry, domain::ids::ClientId};

use client::QBitClient;
use sync::QBitSync;

/// Every live qBittorrent instance's sync task, for the composition root to
/// run under its supervisor.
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

/// Returns the live [`QBitClient`] matching `client_id` (format `qbittorrent:<instance_id>`).
pub fn client_for(registry: &Registry, client_id: &ClientId) -> Option<Arc<QBitClient>> {
    let instance_id = client_id.as_str().strip_prefix("qbittorrent:")?;
    registry
        .instances()
        .into_iter()
        .find(|live| live.plugin == PLUGIN && live.id == instance_id)
        .and_then(|live| {
            live.instance
                .extensions
                .get("qbit_client")
                .and_then(|any| any.downcast_ref::<Arc<QBitClient>>().cloned())
        })
}
