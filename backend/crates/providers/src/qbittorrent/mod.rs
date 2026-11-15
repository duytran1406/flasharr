//! The `qbittorrent` plugin: one instance per qBittorrent Web API server
//! (`adr/0007`, decision D1: several instances).
//!
//! M4-2 adds the HTTP client, the state mapper and the plugin descriptor.
//! Polling (`sync.rs`, `mirror.rs`) and `DownloadClient` arrive in M4-3.

pub mod auth;
pub mod client;
pub mod descriptor;
pub mod health;
pub mod models;
pub mod settings;
pub mod state;

pub use descriptor::{descriptor, PLUGIN};
