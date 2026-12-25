//! Adapters for the core's infrastructure ports that need no external service:
//! the real filesystem and the settings that placement reads.

mod fileops;
mod fs_sync;
mod placement_config;
pub mod unpack;

pub use fileops::{LocalFileOps, RealFileOps};
pub(crate) use fs_sync::same_filesystem;
pub use placement_config::SettingsPlacementConfig;
pub use unpack::{
    detect_archive_heads, unpack_archives_in_dir, unpack_archives_in_dir_with_config, ArchiveHead,
    ArchiveKind, UnpackConfig, UnpackError, UnpackReport,
};
