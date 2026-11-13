//! Adapters for the core's infrastructure ports that need no external service:
//! the real filesystem and the settings that placement reads.

mod fileops;
mod fs_sync;
mod placement_config;

pub use fileops::RealFileOps;
pub use placement_config::SettingsPlacementConfig;
