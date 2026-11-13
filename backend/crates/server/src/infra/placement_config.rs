//! Placement's settings, read from the stored sections on every run.

use std::{path::PathBuf, sync::Arc};

use async_trait::async_trait;
use flasharr_core::{
    app::{
        import::{PlacementConfig, PlacementConfigSource},
        settings::{LibrarySettings, SettingsService},
    },
    domain::CoreError,
};
use flasharr_engine::DownloadSettings;

/// Reads the download root from the engine's `downloads` section and everything
/// else from the `library` section, so a change applies to the next placement
/// without a restart.
pub struct SettingsPlacementConfig {
    settings: Arc<SettingsService>,
}

impl SettingsPlacementConfig {
    pub fn new(settings: Arc<SettingsService>) -> Self {
        Self { settings }
    }
}

#[async_trait]
impl PlacementConfigSource for SettingsPlacementConfig {
    async fn current(&self) -> Result<PlacementConfig, CoreError> {
        let downloads = self.settings.get::<DownloadSettings>().await?;
        let library = self.settings.get::<LibrarySettings>().await?;
        Ok(PlacementConfig {
            download_root: PathBuf::from(downloads.download_root.trim()),
            library,
        })
    }
}

#[cfg(test)]
mod tests {
    use flasharr_core::{app::events::EventBus, ports::LinkKind, testing::InMemorySettingsRepo};

    use super::*;

    fn source() -> (Arc<SettingsService>, SettingsPlacementConfig) {
        let bus = Arc::new(EventBus::new(8, 8));
        let settings = Arc::new(
            SettingsService::new(Arc::new(InMemorySettingsRepo::new()), bus)
                .with_section::<DownloadSettings>()
                .with_section::<LibrarySettings>(),
        );
        (
            Arc::clone(&settings),
            SettingsPlacementConfig::new(settings),
        )
    }

    #[tokio::test]
    async fn defaults_place_nothing_until_a_library_root_is_set() {
        let (_settings, config) = source();
        let current = config.current().await.unwrap();
        assert_eq!(current.download_root, PathBuf::from("/appData/downloads"));
        assert!(current.library.movies_root.is_empty());
        assert_eq!(current.library.link_kind, LinkKind::Move);
    }

    #[tokio::test]
    async fn a_change_in_either_section_shows_up_in_the_next_read() {
        let (settings, config) = source();
        settings
            .set(DownloadSettings {
                download_root: " /mnt/fast/incoming ".into(),
                ..DownloadSettings::default()
            })
            .await
            .unwrap();
        settings
            .set(LibrarySettings {
                movies_root: "/srv/films".into(),
                link_kind: LinkKind::Hardlink,
                ..LibrarySettings::default()
            })
            .await
            .unwrap();
        let current = config.current().await.unwrap();
        assert_eq!(current.download_root, PathBuf::from("/mnt/fast/incoming"));
        assert_eq!(current.library.movies_root, "/srv/films");
        assert_eq!(current.library.link_kind, LinkKind::Hardlink);
    }
}
