//! Placement's settings, read from the stored sections on every run.

use std::{path::PathBuf, sync::Arc};

use async_trait::async_trait;
use flasharr_core::{
    app::{
        embedded_arr::{
            importer::{find_catalog_movie, find_catalog_series},
            EmbeddedCatalogStore,
        },
        import::{ExistingTitleTarget, PlacementConfig, PlacementConfigSource},
        settings::{LibrarySettings, SettingsService},
    },
    domain::{
        media::{MediaKind, MediaRef},
        CoreError,
    },
    ports::LibraryKind,
};
use flasharr_engine::DownloadSettings;

/// Reads the download root from the engine's `downloads` section and everything
/// else from the `library` section, so a change applies to the next placement
/// without a restart. When wired with the embedded catalog store, also resolves
/// existing tracked `folder_path` directories so placement never creates duplicates.
pub struct SettingsPlacementConfig {
    settings: Arc<SettingsService>,
    catalog: Option<Arc<dyn EmbeddedCatalogStore>>,
}

impl SettingsPlacementConfig {
    pub fn new(settings: Arc<SettingsService>) -> Self {
        Self {
            settings,
            catalog: None,
        }
    }

    pub fn with_catalog(mut self, catalog: Arc<dyn EmbeddedCatalogStore>) -> Self {
        self.catalog = Some(catalog);
        self
    }
}

async fn lookup_root_path(
    catalog: &dyn EmbeddedCatalogStore,
    expected_kind: LibraryKind,
    root_folder_id: i64,
) -> Result<Option<PathBuf>, CoreError> {
    if root_folder_id <= 0 {
        return Ok(None);
    }
    let Some(rf) = catalog.get_root_folder(root_folder_id).await? else {
        return Ok(None);
    };
    if rf.kind != expected_kind {
        return Ok(None);
    }
    let trimmed = rf.path.trim();
    Ok((!trimmed.is_empty()).then(|| PathBuf::from(trimmed)))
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

    async fn existing_title_folder(
        &self,
        media: &MediaRef,
    ) -> Result<Option<ExistingTitleTarget>, CoreError> {
        let Some(catalog) = self.catalog.as_deref() else {
            return Ok(None);
        };
        match media.kind {
            MediaKind::Movie => {
                let Some(movie) = find_catalog_movie(catalog, media).await? else {
                    return Ok(None);
                };
                let folder = movie.folder_path.trim();
                if folder.is_empty() {
                    return Ok(None);
                }
                let root =
                    lookup_root_path(catalog, LibraryKind::Radarr, movie.root_folder_id).await?;
                Ok(Some(ExistingTitleTarget {
                    folder: PathBuf::from(folder),
                    root,
                    season_folder: None,
                }))
            }
            MediaKind::Series => {
                let Some(series) = find_catalog_series(catalog, media).await? else {
                    return Ok(None);
                };
                let folder = series.folder_path.trim();
                if folder.is_empty() {
                    return Ok(None);
                }
                let root =
                    lookup_root_path(catalog, LibraryKind::Sonarr, series.root_folder_id).await?;
                Ok(Some(ExistingTitleTarget {
                    folder: PathBuf::from(folder),
                    root,
                    season_folder: Some(series.season_folder),
                }))
            }
        }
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

    #[tokio::test]
    async fn existing_title_folder_resolves_series_movies_multi_root_and_remakes() {
        use flasharr_core::{
            app::embedded_arr::{
                importer::fold_title, CatalogMovie, CatalogSeries, FakeEmbeddedCatalogStore,
            },
            domain::media::ExternalIds,
        };

        let catalog = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
        let tv_root = catalog
            .add_root_folder(LibraryKind::Sonarr, "/data/media/tv", 100)
            .await
            .unwrap();
        let anime_root = catalog
            .add_root_folder(LibraryKind::Sonarr, "/data/media/anime", 100)
            .await
            .unwrap();
        let movie_root = catalog
            .add_root_folder(LibraryKind::Radarr, "/data/media/movies", 100)
            .await
            .unwrap();

        catalog
            .insert_series(
                &CatalogSeries {
                    tvdb_id: 317_758,
                    tmdb_id: Some(67_904),
                    title: "Chi's Sweet Adventure".into(),
                    title_folded: fold_title("Chi's Sweet Adventure"),
                    year: Some(2016),
                    root_folder_id: tv_root.id,
                    folder_path: "/data/media/tv/Chi's Sweet Adventure".into(),
                    season_folder: true,
                    quality_profile_id: 1,
                    ..CatalogSeries::default()
                },
                &[],
                &[],
                100,
            )
            .await
            .unwrap();

        catalog
            .insert_series(
                &CatalogSeries {
                    tvdb_id: 389_597,
                    tmdb_id: Some(127_532),
                    title: "Solo Leveling".into(),
                    title_folded: fold_title("Solo Leveling"),
                    year: Some(2024),
                    root_folder_id: anime_root.id,
                    folder_path: "/data/media/anime/Solo Leveling".into(),
                    season_folder: false,
                    quality_profile_id: 1,
                    ..CatalogSeries::default()
                },
                &[],
                &[],
                100,
            )
            .await
            .unwrap();

        catalog
            .save_movie(
                &CatalogMovie {
                    tmdb_id: 841,
                    imdb_id: Some("tt0087182".into()),
                    title: "Dune".into(),
                    title_folded: fold_title("Dune"),
                    year: Some(1984),
                    root_folder_id: movie_root.id,
                    folder_path: "/data/media/movies/Dune (1984)".into(),
                    quality_profile_id: 1,
                    ..CatalogMovie::default()
                },
                100,
            )
            .await
            .unwrap();

        catalog
            .save_movie(
                &CatalogMovie {
                    tmdb_id: 438_631,
                    imdb_id: Some("tt1160419".into()),
                    title: "Dune".into(),
                    title_folded: fold_title("Dune"),
                    year: Some(2021),
                    root_folder_id: movie_root.id,
                    folder_path: "/data/media/movies/Dune (2021)".into(),
                    quality_profile_id: 1,
                    ..CatalogMovie::default()
                },
                100,
            )
            .await
            .unwrap();

        let (_settings, base) = source();
        let config = base.with_catalog(catalog);

        // Series lookup by TVDB returns Sonarr folder + root + season_folder.
        let chis = config
            .existing_title_folder(&MediaRef {
                kind: MediaKind::Series,
                ids: ExternalIds {
                    tvdb: Some(317_758),
                    tmdb: None,
                    imdb: None,
                },
                title: "Chi's Sweet Adventure".into(),
                year: Some(2016),
            })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(chis.folder, PathBuf::from("/data/media/tv/Chi's Sweet Adventure"));
        assert_eq!(chis.root, Some(PathBuf::from("/data/media/tv")));
        assert_eq!(chis.season_folder, Some(true));

        // Multi-root series returns its secondary root folder & season_folder=false.
        let solo = config
            .existing_title_folder(&MediaRef {
                kind: MediaKind::Series,
                ids: ExternalIds {
                    tvdb: None,
                    tmdb: Some(127_532),
                    imdb: None,
                },
                title: "Solo Leveling".into(),
                year: Some(2024),
            })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(solo.folder, PathBuf::from("/data/media/anime/Solo Leveling"));
        assert_eq!(solo.root, Some(PathBuf::from("/data/media/anime")));
        assert_eq!(solo.season_folder, Some(false));

        // Remake title fallback disambiguates by year; ambiguous without year returns None.
        let dune_2021 = config
            .existing_title_folder(&MediaRef {
                kind: MediaKind::Movie,
                ids: ExternalIds::default(),
                title: "Dune".into(),
                year: Some(2021),
            })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(dune_2021.folder, PathBuf::from("/data/media/movies/Dune (2021)"));
        assert_eq!(dune_2021.root, Some(PathBuf::from("/data/media/movies")));

        assert!(config
            .existing_title_folder(&MediaRef {
                kind: MediaKind::Movie,
                ids: ExternalIds::default(),
                title: "Dune".into(),
                year: None,
            })
            .await
            .unwrap()
            .is_none());

        // Conflicting real TMDB id never matches a same-title remake.
        assert!(config
            .existing_title_folder(&MediaRef {
                kind: MediaKind::Movie,
                ids: ExternalIds {
                    tmdb: Some(999_999),
                    tvdb: None,
                    imdb: None,
                },
                title: "Dune".into(),
                year: Some(2021),
            })
            .await
            .unwrap()
            .is_none());
    }
}
