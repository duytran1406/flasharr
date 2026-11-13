//! What placement needs to know, and where it reads it from.

use std::path::PathBuf;

use async_trait::async_trait;

use crate::{app::settings::LibrarySettings, domain::CoreError};

/// The settings one placement run works with.
///
/// The download root belongs to the engine's `downloads` section, which core
/// cannot name, so the server reads both sections and hands them over here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacementConfig {
    /// The folder that holds every acquisition's download folder.
    pub download_root: PathBuf,
    /// Where files go, and how.
    pub library: LibrarySettings,
}

/// Where [`super::Placement`] reads its settings, once per run, so a change in
/// settings applies to the next run without a restart.
#[async_trait]
pub trait PlacementConfigSource: Send + Sync {
    async fn current(&self) -> Result<PlacementConfig, CoreError>;
}

/// A source that always answers with the same settings. For tests.
#[derive(Debug, Clone)]
pub struct FixedConfig(pub PlacementConfig);

#[async_trait]
impl PlacementConfigSource for FixedConfig {
    async fn current(&self) -> Result<PlacementConfig, CoreError> {
        Ok(self.0.clone())
    }
}
