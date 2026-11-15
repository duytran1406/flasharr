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
pub mod mirror;
pub mod models;
pub mod settings;
pub mod state;
pub mod sync;

pub use descriptor::{descriptor, PLUGIN};
