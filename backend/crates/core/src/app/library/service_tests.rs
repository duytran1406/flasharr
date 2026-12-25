//! Tests for [`LibraryService`].

use std::sync::Arc;

use crate::{
    app::library::{
        LibraryParts, LibraryService, ListKind, ListQuery, ListSort, SortDir, StatusFilter,
    },
    domain::{
        acquisition::{Acquisition, AcquisitionState, Origin},
        ids::{AcquisitionId, ClientId, ProviderId},
        locator::{Locator, SensitiveUrl},
        media::{ExternalIds, MediaKind, MediaRef, Target},
        plan::{Executor, Plan, Transport},
        time::Timestamp,
    },
    ports::{AcquisitionRepo, LibraryEntry, LibraryEpisode, LibraryKind},
    testing::{FakeClock, FakeLibraryManager, InMemoryAcquisitionRepo},
};

fn at(ms: i64) -> Timestamp {
    Timestamp(ms)
}

fn movie() -> MediaRef {
    MediaRef {
        kind: MediaKind::Movie,
        ids: ExternalIds {
            tmdb: Some(999),
            tvdb: None,
            imdb: None,
        },
        title: "Film".into(),
        year: Some(2020),
    }
}

fn entry(library_id: i64, kind: LibraryKind, title: &str) -> LibraryEntry {
    LibraryEntry {
        library_id,
        kind,
        title: title.to_owned(),
        year: Some(2020),
        monitored: true,
        has_file: false,
        path: Some(format!("/media/{title}")),
        season_count: None,
        episode_file_count: None,
        total_episode_count: None,
        coverage_episode_count: None,
        coverage_file_count: None,
        runtime_minutes: None,
        air_date: None,
        quality_profile: None,
        delay_profile: None,
        tags: Vec::new(),
        root_folder_path: None,
        size_on_disk: None,
        status: None,
        genres: Vec::new(),
        rating: None,
        poster: None,
        tmdb_id: None,
        tvdb_id: None,
        collection: None,
    }
}

fn service(
    manager: Arc<FakeLibraryManager>,
    repo: Arc<InMemoryAcquisitionRepo>,
    now: i64,
) -> LibraryService {
    LibraryService::new(LibraryParts {
        libraries: vec![manager],
        acquisitions: repo,
        clock: Arc::new(FakeClock::new(at(now))),
    })
}

#[tokio::test]
async fn movies_list_shows_the_acquisition_in_flight() {
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let manager = Arc::new(FakeLibraryManager::new(LibraryKind::Radarr));
    manager
        .entries
        .push(Ok(vec![entry(42, LibraryKind::Radarr, "Film")]));
    let acq = Acquisition {
        id: AcquisitionId::new("acq-1").unwrap(),
        origin: Origin::Radarr,
        title: "Film".into(),
        media: Some(movie()),
        target: Some(Target::Movie),
        locator: Locator::HostedFile {
            url: SensitiveUrl::new("https://fshare.vn/file/123"),
        },
        state: AcquisitionState::Downloading,
        progress: None,
        files: Vec::new(),
        plan: Plan::new(vec![Executor::Engine {
            client: ClientId::new("engine").unwrap(),
            resolver: ProviderId::new("fshare").unwrap(),
            transport: Transport::Http,
        }])
        .unwrap(),
        error: None,
        created_at: at(1000),
        updated_at: at(1000),
        batch_id: None,
        batch_name: None,
    };
    repo.insert(&acq).await.unwrap();
    let items = service(manager, repo, 2000)
        .list(ListKind::Movies, None)
        .await
        .unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].entry.title, "Film");
    assert_eq!(items[0].acquisition.as_ref().unwrap().id, "acq-1");
    assert_eq!(
        items[0].acquisition.as_ref().unwrap().state,
        AcquisitionState::Downloading
    );
}

#[tokio::test]
async fn a_finished_download_is_not_in_flight() {
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let manager = Arc::new(FakeLibraryManager::new(LibraryKind::Radarr));
    manager
        .entries
        .push(Ok(vec![entry(42, LibraryKind::Radarr, "Film")]));
    let mut acq = Acquisition {
        id: AcquisitionId::new("acq-1").unwrap(),
        origin: Origin::Radarr,
        title: "Film".into(),
        media: Some(movie()),
        target: Some(Target::Movie),
        locator: Locator::HostedFile {
            url: SensitiveUrl::new("https://fshare.vn/file/123"),
        },
        state: AcquisitionState::Completed,
        progress: None,
        files: Vec::new(),
        plan: Plan::new(vec![Executor::Engine {
            client: ClientId::new("engine").unwrap(),
            resolver: ProviderId::new("fshare").unwrap(),
            transport: Transport::Http,
        }])
        .unwrap(),
        error: None,
        created_at: at(1000),
        updated_at: at(1000),
        batch_id: None,
        batch_name: None,
    };
    acq.state = AcquisitionState::Completed;
    repo.insert(&acq).await.unwrap();
    let items = service(manager, repo, 2000)
        .list(ListKind::Movies, None)
        .await
        .unwrap();
    assert!(items[0].acquisition.is_none());
}

#[tokio::test]
async fn one_series_returns_its_episodes() {
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let manager = Arc::new(FakeLibraryManager::new(LibraryKind::Sonarr));
    manager
        .entries
        .push(Ok(vec![entry(9, LibraryKind::Sonarr, "Show")]));
    manager.episode_list.push(Ok(vec![LibraryEpisode {
        season: 2,
        episode: 5,
        title: "Episode".into(),
        air_date: None,
        monitored: true,
        has_file: true,
        cutoff_met: true,
        overview: None,
        file_id: None,
        file_path: None,
    }]));
    let (item, episodes) = service(manager, repo, 4000).series(9).await.unwrap();
    assert_eq!(item.entry.title, "Show");
    assert_eq!(episodes.len(), 1);
    assert_eq!(episodes[0].season, 2);
    assert!(episodes[0].has_file);
}

#[tokio::test]
async fn an_unknown_series_is_not_found() {
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let manager = Arc::new(FakeLibraryManager::new(LibraryKind::Sonarr));
    manager
        .entries
        .push(Ok(vec![entry(9, LibraryKind::Sonarr, "Show")]));
    let error = service(manager, repo, 4000).series(10).await.unwrap_err();
    assert_eq!(error.class(), &crate::domain::ErrorClass::NotFound);
}

#[tokio::test]
async fn calendar_is_ordered_by_air_date() {
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let manager = Arc::new(FakeLibraryManager::new(LibraryKind::Radarr));
    let mut late = entry(51, LibraryKind::Radarr, "Movie B");
    late.air_date = Some(at(20_000));
    let mut early = entry(50, LibraryKind::Radarr, "Movie A");
    early.air_date = Some(at(10_000));
    manager.calendar_items.push(Ok(vec![late, early]));
    let items = service(manager, repo, 5000)
        .calendar(at(0), at(30_000))
        .await
        .unwrap();
    let titles: Vec<_> = items.iter().map(|row| row.entry.title.as_str()).collect();
    assert_eq!(titles, vec!["Movie A", "Movie B"]);
}

#[tokio::test]
async fn a_backwards_calendar_range_is_refused() {
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let manager = Arc::new(FakeLibraryManager::new(LibraryKind::Radarr));
    let error = service(manager, repo, 5000)
        .calendar(at(9_000), at(1_000))
        .await
        .unwrap_err();
    assert_eq!(error.class(), &crate::domain::ErrorClass::Invalid);
}

#[tokio::test]
async fn a_missing_manager_is_unavailable_not_empty() {
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let manager = Arc::new(FakeLibraryManager::new(LibraryKind::Sonarr));
    let error = service(manager, repo, 1000)
        .list(ListKind::Movies, None)
        .await
        .unwrap_err();
    assert_eq!(
        error.class(),
        &crate::domain::ErrorClass::Unavailable,
        "no Radarr means the movie list cannot be read, not that it is empty"
    );
}

/// A row with the fields the filter tests care about.
struct RowSpec<'a> {
    title: &'a str,
    year: Option<u16>,
    has_file: bool,
    total_episodes: Option<u32>,
    episodes_have: Option<u32>,
    size: Option<i64>,
    rating: Option<f32>,
    genres: &'a [&'a str],
}

impl RowSpec<'_> {
    fn row(&self) -> crate::app::library::LibraryRow {
        use crate::ports::{LibraryEntry, LibraryKind};
        crate::app::library::LibraryRow {
            entry: LibraryEntry {
                library_id: self.title.len() as i64,
                kind: LibraryKind::Radarr,
                title: self.title.to_owned(),
                year: self.year,
                monitored: true,
                has_file: self.has_file,
                path: None,
                season_count: None,
                episode_file_count: self.episodes_have,
                total_episode_count: self.total_episodes,
                coverage_episode_count: None,
                coverage_file_count: None,
                runtime_minutes: None,
                air_date: None,
                quality_profile: None,
                delay_profile: None,
                tags: Vec::new(),
                root_folder_path: None,
                size_on_disk: self.size,
                status: None,
                genres: self.genres.iter().map(|g| (*g).to_owned()).collect(),
                rating: self.rating,
                poster: None,
                tmdb_id: None,
                tvdb_id: None,
                collection: None,
            },
            acquisition: None,
        }
    }
}

fn title_of(rows: &[crate::app::library::LibraryRow]) -> Vec<&str> {
    rows.iter().map(|r| r.entry.title.as_str()).collect()
}

#[test]
fn an_empty_query_keeps_everything_in_title_order() {
    let query = ListQuery::default();
    assert!(!query.non_empty(), "no filter set is not a query");
    let rows = vec![
        RowSpec {
            title: "Zeta",
            year: Some(2020),
            has_file: true,
            total_episodes: None,
            episodes_have: None,
            size: Some(10),
            rating: Some(5.0),
            genres: &[],
        }
        .row(),
        RowSpec {
            title: "Alpha",
            year: Some(2021),
            has_file: false,
            total_episodes: None,
            episodes_have: None,
            size: Some(5),
            rating: Some(7.0),
            genres: &[],
        }
        .row(),
    ];
    let kept = query.apply(rows);
    assert_eq!(title_of(&kept), ["Alpha", "Zeta"]);
}

#[test]
fn a_query_keeps_only_titles_the_text_matches() {
    let query = ListQuery {
        text: Some("incep".into()),
        ..Default::default()
    };
    assert!(query.non_empty());
    let rows = vec![
        RowSpec {
            title: "Inception",
            year: Some(2010),
            has_file: true,
            total_episodes: None,
            episodes_have: None,
            size: Some(1),
            rating: None,
            genres: &[],
        }
        .row(),
        RowSpec {
            title: "Interstellar",
            year: Some(2014),
            has_file: true,
            total_episodes: None,
            episodes_have: None,
            size: Some(2),
            rating: None,
            genres: &[],
        }
        .row(),
    ];
    let kept = query.apply(rows);
    assert_eq!(title_of(&kept), ["Inception"]);
}

#[test]
fn size_sort_orders_largest_first_when_descending() {
    let query = ListQuery {
        sort: ListSort::Size,
        dir: SortDir::Desc,
        ..Default::default()
    };
    let rows = vec![
        RowSpec {
            title: "Small",
            year: Some(2020),
            has_file: true,
            total_episodes: None,
            episodes_have: None,
            size: Some(100),
            rating: None,
            genres: &[],
        }
        .row(),
        RowSpec {
            title: "Large",
            year: Some(2020),
            has_file: true,
            total_episodes: None,
            episodes_have: None,
            size: Some(900),
            rating: None,
            genres: &[],
        }
        .row(),
        RowSpec {
            title: "Medium",
            year: Some(2020),
            has_file: true,
            total_episodes: None,
            episodes_have: None,
            size: Some(500),
            rating: None,
            genres: &[],
        }
        .row(),
    ];
    let kept = query.apply(rows);
    assert_eq!(title_of(&kept), ["Large", "Medium", "Small"]);
}

#[test]
fn missing_sort_puts_the_incomplete_title_first() {
    let query = ListQuery {
        sort: ListSort::Missing,
        dir: SortDir::Desc,
        ..Default::default()
    };
    let rows = vec![
        RowSpec {
            title: "Complete",
            year: Some(2020),
            has_file: true,
            total_episodes: Some(10),
            episodes_have: Some(10),
            size: None,
            rating: None,
            genres: &[],
        }
        .row(),
        RowSpec {
            title: "Partial",
            year: Some(2020),
            has_file: false,
            total_episodes: Some(10),
            episodes_have: Some(4),
            size: None,
            rating: None,
            genres: &[],
        }
        .row(),
    ];
    let kept = query.apply(rows);
    assert_eq!(title_of(&kept), ["Partial", "Complete"]);
}

#[test]
fn status_missing_keeps_only_titles_without_a_file() {
    let query = ListQuery {
        status: StatusFilter::Missing,
        ..Default::default()
    };
    let rows = vec![
        RowSpec {
            title: "HasIt",
            year: Some(2020),
            has_file: true,
            total_episodes: None,
            episodes_have: None,
            size: None,
            rating: None,
            genres: &[],
        }
        .row(),
        RowSpec {
            title: "WantsIt",
            year: Some(2020),
            has_file: false,
            total_episodes: None,
            episodes_have: None,
            size: None,
            rating: None,
            genres: &[],
        }
        .row(),
    ];
    let kept = query.apply(rows);
    assert_eq!(title_of(&kept), ["WantsIt"]);
}

#[test]
fn year_and_rating_bounds_are_inclusive() {
    let query = ListQuery {
        year_from: Some(2010),
        year_to: Some(2015),
        rating_min: Some(7.0),
        rating_max: Some(9.0),
        ..Default::default()
    };
    let rows = vec![
        RowSpec {
            title: "TooOld",
            year: Some(2005),
            has_file: true,
            total_episodes: None,
            episodes_have: None,
            size: None,
            rating: Some(8.0),
            genres: &[],
        }
        .row(),
        RowSpec {
            title: "InBand",
            year: Some(2012),
            has_file: true,
            total_episodes: None,
            episodes_have: None,
            size: None,
            rating: Some(8.0),
            genres: &[],
        }
        .row(),
        RowSpec {
            title: "TooLow",
            year: Some(2012),
            has_file: true,
            total_episodes: None,
            episodes_have: None,
            size: None,
            rating: Some(5.0),
            genres: &[],
        }
        .row(),
    ];
    let kept = query.apply(rows);
    assert_eq!(title_of(&kept), ["InBand"]);
}

#[test]
fn genre_filter_matches_every_requested_genre() {
    let query = ListQuery {
        genres: vec!["sci-fi".into()],
        ..Default::default()
    };
    let rows = vec![
        RowSpec {
            title: "Match",
            year: Some(2020),
            has_file: true,
            total_episodes: None,
            episodes_have: None,
            size: None,
            rating: None,
            genres: &["Sci-Fi", "Action"],
        }
        .row(),
        RowSpec {
            title: "NoMatch",
            year: Some(2020),
            has_file: true,
            total_episodes: None,
            episodes_have: None,
            size: None,
            rating: None,
            genres: &["Drama"],
        }
        .row(),
    ];
    let kept = query.apply(rows);
    assert_eq!(title_of(&kept), ["Match"]);
}

// --- registry-sourced managers (regression: keys saved after boot) ---------

/// A plugin that provides a `LibraryManager`, built from the registry.
fn manager_descriptor(manager: Arc<FakeLibraryManager>) -> crate::app::plugins::PluginDescriptor {
    use crate::app::plugins::{InstanceConfig, PluginFactory, PluginInstance};
    use crate::domain::CoreError;

    struct Factory(Arc<FakeLibraryManager>);
    impl PluginFactory for Factory {
        fn build(&self, _: &InstanceConfig) -> Result<PluginInstance, CoreError> {
            let mut instance = PluginInstance::health_only(Arc::new(
                crate::app::plugins::test_plugin::FlagHealth(true),
            ));
            instance.library = Some(self.0.clone());
            Ok(instance)
        }
    }

    let mut descriptor = crate::app::plugins::test_plugin::descriptor();
    descriptor.fields.clear();
    descriptor.factory = Arc::new(Factory(manager));
    descriptor
}

async fn registry_with_manager(
    manager: Arc<FakeLibraryManager>,
) -> (
    Arc<crate::app::registry::Registry>,
    Arc<crate::testing::InMemoryPluginInstanceRepo>,
) {
    use crate::testing::{InMemoryPluginInstanceRepo, InMemorySecretStore};

    let repo = Arc::new(InMemoryPluginInstanceRepo::new());
    let registry = Arc::new(crate::app::registry::Registry::new(
        vec![manager_descriptor(manager)],
        repo.clone(),
        Arc::new(InMemorySecretStore::new()),
    ));
    (registry, repo)
}

/// A manager configured after the service was built is picked up.
#[tokio::test]
async fn a_manager_added_after_boot_is_visible() {
    use crate::ports::{PluginInstanceRecord, PluginInstanceRepo};

    let manager = Arc::new(FakeLibraryManager::new(LibraryKind::Radarr));
    manager
        .entries
        .push(Ok(vec![entry(42, LibraryKind::Radarr, "Film")]));
    let (registry, repo) = registry_with_manager(Arc::clone(&manager)).await;
    let svc = LibraryService::new(LibraryParts {
        libraries: Vec::new(),
        acquisitions: Arc::new(InMemoryAcquisitionRepo::new()),
        clock: Arc::new(FakeClock::new(at(1))),
    })
    .with_registry(Arc::clone(&registry));

    // Before the instance exists there is no manager.
    assert!(svc.list(ListKind::Movies, None).await.is_err());

    repo.upsert(&PluginInstanceRecord {
        id: "radarr".into(),
        plugin: "test".into(),
        name: "Radarr".into(),
        enabled: true,
        settings_json: "{}".into(),
        created_at: at(0),
        updated_at: at(0),
    })
    .await
    .unwrap();
    registry.rebuild("radarr").await.unwrap();

    let rows = svc.list(ListKind::Movies, None).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].entry.title, "Film");
    assert_eq!(svc.available(), vec![LibraryKind::Radarr]);
}

/// A manager removed from the registry stops answering.
#[tokio::test]
async fn a_manager_removed_after_boot_disappears() {
    use crate::ports::{PluginInstanceRecord, PluginInstanceRepo};

    let manager = Arc::new(FakeLibraryManager::new(LibraryKind::Sonarr));
    manager
        .entries
        .push(Ok(vec![entry(7, LibraryKind::Sonarr, "Show")]));
    let (registry, repo) = registry_with_manager(Arc::clone(&manager)).await;
    repo.upsert(&PluginInstanceRecord {
        id: "sonarr".into(),
        plugin: "test".into(),
        name: "Sonarr".into(),
        enabled: true,
        settings_json: "{}".into(),
        created_at: at(0),
        updated_at: at(0),
    })
    .await
    .unwrap();
    registry.rebuild("sonarr").await.unwrap();
    let svc = LibraryService::new(LibraryParts {
        libraries: Vec::new(),
        acquisitions: Arc::new(InMemoryAcquisitionRepo::new()),
        clock: Arc::new(FakeClock::new(at(1))),
    })
    .with_registry(Arc::clone(&registry));
    assert_eq!(svc.list(ListKind::Series, None).await.unwrap().len(), 1);

    registry.remove("sonarr");
    assert!(svc.list(ListKind::Series, None).await.is_err());
    assert!(svc.available().is_empty());
}
