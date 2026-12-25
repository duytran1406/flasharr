//! Tests for [`DiscoveryService`].

use std::sync::Arc;

use crate::{
    app::discovery::{DiscoveryParts, DiscoveryService},
    domain::{
        acquisition::{Acquisition, AcquisitionState, Origin},
        ids::{AcquisitionId, ClientId, ProviderId},
        locator::{Locator, SensitiveUrl},
        media::{ExternalIds, MediaKind, MediaRef, Target},
        plan::{Executor, Plan, Transport},
        time::Timestamp,
    },
    ports::{
        AcquisitionRepo, DiscoverQuery, EpisodeInfo, LibraryEntry, LibraryItem, LibraryKind,
        MediaDetails, MediaSummary, Page, SeasonDetails, SeasonInfo,
    },
    testing::{FakeLibraryManager, FakeMetadataProvider, InMemoryAcquisitionRepo},
};

fn at(ms: i64) -> Timestamp {
    Timestamp(ms)
}

fn movie_ref() -> MediaRef {
    MediaRef {
        kind: MediaKind::Movie,
        ids: ExternalIds {
            tmdb: Some(27205),
            tvdb: None,
            imdb: None,
        },
        title: "Inception".into(),
        year: Some(2010),
    }
}

fn series_ref() -> MediaRef {
    MediaRef {
        kind: MediaKind::Series,
        ids: ExternalIds {
            tmdb: Some(1396),
            tvdb: Some(81189),
            imdb: None,
        },
        title: "Breaking Bad".into(),
        year: Some(2008),
    }
}

fn summary(media: MediaRef) -> MediaSummary {
    MediaSummary {
        media,
        original_title: None,
        overview: Some("An overview.".into()),
        poster: Some("/poster.jpg".into()),
        backdrop: Some("/backdrop.jpg".into()),
        release_date: Some("2010-07-16".into()),
        rating: Some(8.5),
        genre_ids: vec![28, 878],
    }
}

fn service(
    metadata: Arc<FakeMetadataProvider>,
    libraries: Vec<Arc<FakeLibraryManager>>,
    repo: Arc<InMemoryAcquisitionRepo>,
) -> DiscoveryService {
    DiscoveryService::new(DiscoveryParts {
        metadata: vec![metadata],
        libraries: libraries
            .into_iter()
            .map(|l| l as Arc<dyn crate::ports::LibraryManager>)
            .collect(),
        acquisitions: repo,
    })
}

#[tokio::test]
async fn trending_returns_enriched_items() {
    let metadata = Arc::new(FakeMetadataProvider::new());
    metadata.pages.push(Ok(Page {
        items: vec![summary(movie_ref())],
        page: 1,
        total_pages: 5,
        header: None,
    }));
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let svc = service(metadata, Vec::new(), repo);
    let page = svc.trending(MediaKind::Movie, 1).await.unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.total_pages, 5);
    assert!(page.items[0].library.is_none());
    assert!(page.items[0].acquisition_state.is_none());
}

#[tokio::test]
async fn popular_returns_items_from_provider() {
    let metadata = Arc::new(FakeMetadataProvider::new());
    metadata.pages.push(Ok(Page {
        items: vec![summary(series_ref())],
        page: 1,
        total_pages: 1,
        header: None,
    }));
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let svc = service(metadata, Vec::new(), repo);
    let page = svc.popular(MediaKind::Series, 1).await.unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].summary.media.title, "Breaking Bad");
}

#[tokio::test]
async fn discover_with_filter_passes_query_to_provider() {
    let metadata = Arc::new(FakeMetadataProvider::new());
    metadata.pages.push(Ok(Page {
        items: vec![],
        page: 1,
        total_pages: 0,
        header: None,
    }));
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let svc = service(metadata.clone(), Vec::new(), repo);
    let query = DiscoverQuery {
        kind: MediaKind::Movie,
        list: "popular".into(),
        genre_ids: vec![28],
        year: Some(2020),
        page: 1,
        ..DiscoverQuery::default()
    };
    let _ = svc.discover(&query).await.unwrap();
    let recorded = metadata.discover_calls.last().unwrap();
    assert_eq!(recorded.genre_ids, vec![28]);
    assert_eq!(recorded.year, Some(2020));
}

#[tokio::test]
async fn search_uses_search_list_name() {
    let metadata = Arc::new(FakeMetadataProvider::new());
    metadata.pages.push(Ok(Page {
        items: vec![summary(movie_ref())],
        page: 1,
        total_pages: 1,
        header: None,
    }));
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let svc = service(metadata.clone(), Vec::new(), repo);
    let page = svc.search(MediaKind::Movie, "inception", 1).await.unwrap();
    assert_eq!(page.items.len(), 1);
    let recorded = metadata.discover_calls.last().unwrap();
    assert_eq!(recorded.list, "search");
    assert_eq!(recorded.query.as_deref(), Some("inception"));
}

#[tokio::test]
async fn movie_details_carries_library_and_acquisition_state() {
    let metadata = Arc::new(FakeMetadataProvider::new());
    metadata.details.push(Ok(MediaDetails {
        media: movie_ref(),
        original_title: None,
        aliases: Vec::new(),
        overview: Some("A thief who steals corporate secrets.".into()),
        poster: Some("/inception.jpg".into()),
        backdrop: None,
        release_date: Some("2010-07-16".into()),
        vote_average: Some(8.8),
        genre_ids: vec![28, 878],
        seasons: Vec::new(),
        ..Default::default()
    }));
    let library = Arc::new(FakeLibraryManager::new(LibraryKind::Radarr));
    library.lookups.push(Ok(Some(LibraryItem {
        library_id: 42,
        monitored: true,
        has_file: false,
        path: Some("/movies/Inception".into()),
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
    })));
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let acq = Acquisition {
        id: AcquisitionId::new("acq-1").unwrap(),
        origin: Origin::Ui,
        title: "Inception".into(),
        media: Some(movie_ref()),
        target: Some(Target::Movie),
        locator: Locator::HostedFile {
            url: SensitiveUrl::new("https://example.com/f"),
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
    let svc = service(metadata, vec![library], repo);
    let (details, lib, acq_state) = svc.movie_details(&movie_ref()).await.unwrap();
    assert_eq!(details.media.title, "Inception");
    let lib = lib.unwrap();
    assert_eq!(lib.library_id, 42);
    assert!(lib.monitored);
    assert!(!lib.has_file);
    assert_eq!(acq_state, Some(AcquisitionState::Downloading));
}

#[tokio::test]
async fn series_details_works_same_as_movie_details() {
    let metadata = Arc::new(FakeMetadataProvider::new());
    metadata.details.push(Ok(MediaDetails {
        media: series_ref(),
        original_title: None,
        aliases: Vec::new(),
        overview: None,
        poster: None,
        backdrop: None,
        release_date: None,
        vote_average: None,
        genre_ids: Vec::new(),
        seasons: vec![SeasonInfo {
            number: 1,
            episode_count: 7,
            ..Default::default()
        }],
        ..Default::default()
    }));
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let svc = service(metadata, Vec::new(), repo);
    let (details, lib, acq) = svc.series_details(&series_ref()).await.unwrap();
    assert_eq!(details.seasons.len(), 1);
    assert!(lib.is_none());
    assert!(acq.is_none());
}

#[tokio::test]
async fn calendar_merges_both_managers() {
    let metadata = Arc::new(FakeMetadataProvider::new());
    let sonarr = Arc::new(FakeLibraryManager::new(LibraryKind::Sonarr));
    sonarr.calendar_items.push(Ok(vec![LibraryEntry {
        library_id: 1,
        kind: LibraryKind::Sonarr,
        title: "Show A".into(),
        year: Some(2024),
        monitored: true,
        has_file: false,
        path: None,
        season_count: Some(1),
        episode_file_count: Some(0),
        total_episode_count: Some(10),
        coverage_episode_count: None,
        coverage_file_count: None,
        runtime_minutes: None,
        air_date: Some(at(1000)),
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
    }]));
    let radarr = Arc::new(FakeLibraryManager::new(LibraryKind::Radarr));
    radarr.calendar_items.push(Ok(vec![LibraryEntry {
        library_id: 2,
        kind: LibraryKind::Radarr,
        title: "Movie B".into(),
        year: Some(2024),
        monitored: true,
        has_file: false,
        path: None,
        season_count: None,
        episode_file_count: None,
        total_episode_count: None,
        coverage_episode_count: None,
        coverage_file_count: None,
        runtime_minutes: Some(120),
        air_date: Some(at(2000)),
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
    }]));
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let svc = service(metadata, vec![sonarr, radarr], repo);
    let items = svc.calendar(at(0), at(3000)).await.unwrap();
    assert_eq!(items.len(), 2);
    let titles: Vec<&str> = items
        .iter()
        .map(|i| i.summary.media.title.as_str())
        .collect();
    assert!(titles.contains(&"Show A"));
    assert!(titles.contains(&"Movie B"));
}

#[tokio::test]
async fn a_discovery_item_carries_both_library_and_acquisition_state() {
    let metadata = Arc::new(FakeMetadataProvider::new());
    metadata.pages.push(Ok(Page {
        items: vec![summary(movie_ref())],
        page: 1,
        total_pages: 1,
        header: None,
    }));
    let library = Arc::new(FakeLibraryManager::new(LibraryKind::Radarr));
    library.lookups.push(Ok(Some(LibraryItem {
        library_id: 99,
        monitored: false,
        has_file: true,
        path: Some("/movies/Inception".into()),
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
    })));
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let acq = Acquisition {
        id: AcquisitionId::new("acq-2").unwrap(),
        origin: Origin::Radarr,
        title: "Inception".into(),
        media: Some(movie_ref()),
        target: Some(Target::Movie),
        locator: Locator::HostedFile {
            url: SensitiveUrl::new("https://example.com/f"),
        },
        state: AcquisitionState::Queued,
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
    let svc = service(metadata, vec![library], repo);
    let page = svc.trending(MediaKind::Movie, 1).await.unwrap();
    let item = &page.items[0];
    assert!(item.library.is_some());
    assert_eq!(item.library.as_ref().unwrap().library_id, 99);
    assert_eq!(item.acquisition_state, Some(AcquisitionState::Queued));
}

#[tokio::test]
async fn no_metadata_provider_is_unavailable() {
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let svc = DiscoveryService::new(DiscoveryParts {
        metadata: Vec::new(),
        libraries: Vec::new(),
        acquisitions: repo,
    });
    let error = svc.trending(MediaKind::Movie, 1).await.unwrap_err();
    assert_eq!(error.class(), &crate::domain::ErrorClass::Unavailable);
}

#[tokio::test]
async fn season_returns_first_provider_answer() {
    let metadata = Arc::new(FakeMetadataProvider::new());
    metadata.seasons.push(Ok(SeasonDetails {
        season: SeasonInfo {
            number: 1,
            episode_count: 2,
            name: Some("Season 1".into()),
            overview: None,
            poster: None,
            air_date: None,
        },
        episodes: vec![
            EpisodeInfo {
                id: Some(100),
                name: "Episode 1".into(),
                episode_number: 1,
                season_number: 1,
                ..Default::default()
            },
            EpisodeInfo {
                id: Some(101),
                name: "Episode 2".into(),
                episode_number: 2,
                season_number: 1,
                ..Default::default()
            },
        ],
    }));
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let svc = service(metadata, Vec::new(), repo);
    let details = svc.season(&series_ref(), 1).await.unwrap();
    assert_eq!(details.season.number, 1);
    assert_eq!(details.episodes.len(), 2);
    assert_eq!(details.episodes[0].name, "Episode 1");
}

#[tokio::test]
async fn season_falls_through_on_error() {
    let metadata1 = Arc::new(FakeMetadataProvider::new());
    metadata1
        .seasons
        .push(Err(crate::domain::CoreError::unavailable("not configured")));
    let metadata2 = Arc::new(FakeMetadataProvider::new());
    metadata2.seasons.push(Ok(SeasonDetails {
        season: SeasonInfo {
            number: 2,
            episode_count: 1,
            ..Default::default()
        },
        episodes: vec![EpisodeInfo {
            id: Some(200),
            name: "Episode 1".into(),
            episode_number: 1,
            season_number: 2,
            ..Default::default()
        }],
    }));
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let svc = DiscoveryService::new(DiscoveryParts {
        metadata: vec![
            metadata1 as Arc<dyn crate::ports::MetadataProvider>,
            metadata2 as Arc<dyn crate::ports::MetadataProvider>,
        ],
        libraries: Vec::new(),
        acquisitions: repo,
    });
    let details = svc.season(&series_ref(), 2).await.unwrap();
    assert_eq!(details.season.number, 2);
}

#[tokio::test]
async fn resolve_tv_tvdb_id_maps_to_tmdb() {
    let metadata = Arc::new(FakeMetadataProvider::new());
    metadata.resolved.push(Ok(ExternalIds {
        tmdb: Some(1399),
        tvdb: Some(121361),
        imdb: None,
    }));
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let svc = service(metadata, Vec::new(), repo);
    let resolution = svc.resolve_tv(121361).await.unwrap();
    assert_eq!(resolution.canonical_tvdb_id, 121361);
    assert_eq!(resolution.legacy_tmdb_id, 1399);
    assert!(resolution.is_canonical_tv_route);
}

#[tokio::test]
async fn resolve_tv_tmdb_id_falls_back_to_details() {
    let metadata = Arc::new(FakeMetadataProvider::new());
    metadata.resolved.push(Ok(ExternalIds {
        tmdb: None,
        tvdb: Some(999),
        imdb: None,
    }));
    metadata.details.push(Ok(MediaDetails {
        media: MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                tmdb: Some(1399),
                tvdb: Some(121361),
                imdb: None,
            },
            title: "Game of Thrones".into(),
            year: Some(2011),
        },
        ..Default::default()
    }));
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let svc = service(metadata, Vec::new(), repo);
    let resolution = svc.resolve_tv(1399).await.unwrap();
    assert_eq!(resolution.canonical_tvdb_id, 121361);
    assert_eq!(resolution.legacy_tmdb_id, 1399);
    assert!(!resolution.is_canonical_tv_route);
}

#[tokio::test]
async fn resolve_tv_not_found_when_neither_maps() {
    let metadata = Arc::new(FakeMetadataProvider::new());
    metadata.resolved.push(Ok(ExternalIds {
        tmdb: None,
        tvdb: Some(999),
        imdb: None,
    }));
    metadata
        .details
        .push(Err(crate::domain::CoreError::not_found("no such series")));
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let svc = service(metadata, Vec::new(), repo);
    let error = svc.resolve_tv(999999).await.unwrap_err();
    assert_eq!(error.class(), &crate::domain::ErrorClass::NotFound);
}

#[tokio::test]
async fn resolve_tv_uses_library_mapping_by_tvdb_without_external_provider() {
    let metadata = Arc::new(FakeMetadataProvider::new());
    let sonarr = Arc::new(FakeLibraryManager::new(LibraryKind::Sonarr));
    sonarr.lookups.push(Ok(Some(LibraryItem {
        library_id: 2,
        monitored: true,
        has_file: true,
        path: Some("/data/tv/Stranger Things (2016)".into()),
        quality_profile: None,
        delay_profile: None,
        tags: Vec::new(),
        root_folder_path: Some("/data/tv".into()),
        size_on_disk: Some(1024),
        status: Some("continuing".into()),
        genres: Vec::new(),
        rating: None,
        poster: None,
        tmdb_id: Some(66732),
        tvdb_id: Some(305288),
        collection: None,
    })));
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let svc = service(Arc::clone(&metadata), vec![Arc::clone(&sonarr)], repo);

    let resolution = svc.resolve_tv(305288).await.unwrap();
    assert_eq!(resolution.canonical_tvdb_id, 305288);
    assert_eq!(resolution.legacy_tmdb_id, 66732);
    assert!(resolution.is_canonical_tv_route);
    assert_eq!(metadata.resolve_calls.count(), 0);
    assert_eq!(metadata.details_calls.count(), 0);
}

#[tokio::test]
async fn resolve_tv_uses_library_mapping_by_tmdb_without_external_provider() {
    let metadata = Arc::new(FakeMetadataProvider::new());
    let sonarr = Arc::new(FakeLibraryManager::new(LibraryKind::Sonarr));
    // First lookup is by tvdb=66732 -> None; second lookup is by tmdb=66732 -> hit.
    sonarr.lookups.push(Ok(None));
    sonarr.lookups.push(Ok(Some(LibraryItem {
        library_id: 2,
        monitored: true,
        has_file: true,
        path: Some("/data/tv/Stranger Things (2016)".into()),
        quality_profile: None,
        delay_profile: None,
        tags: Vec::new(),
        root_folder_path: Some("/data/tv".into()),
        size_on_disk: Some(1024),
        status: Some("continuing".into()),
        genres: Vec::new(),
        rating: None,
        poster: None,
        tmdb_id: Some(66732),
        tvdb_id: Some(305288),
        collection: None,
    })));
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let svc = service(Arc::clone(&metadata), vec![Arc::clone(&sonarr)], repo);

    let resolution = svc.resolve_tv(66732).await.unwrap();
    assert_eq!(resolution.canonical_tvdb_id, 305288);
    assert_eq!(resolution.legacy_tmdb_id, 66732);
    assert!(!resolution.is_canonical_tv_route);
    assert_eq!(metadata.details_calls.count(), 0);
}

#[tokio::test]
async fn series_details_bridges_tvdb_route_id_via_library_when_initial_tmdb_lookup_misses() {
    let metadata = Arc::new(FakeMetadataProvider::new());
    // First attempt (`tmdb = Some(305288)`) fails with NotFound; second attempt
    // (`tmdb = Some(66732), tvdb = Some(305288)`) succeeds.
    metadata
        .details
        .push(Err(crate::domain::CoreError::not_found("TMDB 404")));
    metadata.details.push(Ok(MediaDetails {
        media: MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                tmdb: Some(66732),
                tvdb: Some(305288),
                imdb: None,
            },
            title: "Stranger Things".into(),
            year: Some(2016),
        },
        ..Default::default()
    }));
    let sonarr = Arc::new(FakeLibraryManager::new(LibraryKind::Sonarr));
    // Fallback lookup by tmdb=305288 misses, lookup by tvdb=305288 hits.
    sonarr.lookups.push(Ok(None));
    sonarr.lookups.push(Ok(Some(LibraryItem {
        library_id: 2,
        monitored: true,
        has_file: true,
        path: Some("/data/tv/Stranger Things (2016)".into()),
        quality_profile: None,
        delay_profile: None,
        tags: Vec::new(),
        root_folder_path: Some("/data/tv".into()),
        size_on_disk: Some(1024),
        status: Some("continuing".into()),
        genres: Vec::new(),
        rating: None,
        poster: None,
        tmdb_id: Some(66732),
        tvdb_id: Some(305288),
        collection: None,
    })));

    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let svc = service(Arc::clone(&metadata), vec![Arc::clone(&sonarr)], repo);
    let query_ref = MediaRef {
        kind: MediaKind::Series,
        ids: ExternalIds {
            tmdb: Some(305288),
            tvdb: None,
            imdb: None,
        },
        title: String::new(),
        year: None,
    };
    let (details, lib, _) = svc.series_details(&query_ref).await.unwrap();
    assert_eq!(details.media.title, "Stranger Things");
    assert_eq!(details.media.ids.tmdb, Some(66732));
    assert_eq!(lib.expect("library state").library_id, 2);
}

#[tokio::test]
async fn season_preserves_not_found_over_secondary_provider_unavailable() {
    let tmdb = Arc::new(FakeMetadataProvider::new());
    tmdb.seasons.push(Err(crate::domain::CoreError::not_found(
        "TMDB has no season 2",
    )));
    let tvdb = Arc::new(FakeMetadataProvider::new());
    tvdb.seasons.push(Err(crate::domain::CoreError::unavailable(
        "This metadata provider has no season details.",
    )));
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let svc = DiscoveryService::new(DiscoveryParts {
        metadata: vec![
            tmdb as Arc<dyn crate::ports::MetadataProvider>,
            tvdb as Arc<dyn crate::ports::MetadataProvider>,
        ],
        libraries: Vec::new(),
        acquisitions: repo,
    });

    let err = svc.season(&series_ref(), 2).await.unwrap_err();
    assert_eq!(err.class(), &crate::domain::ErrorClass::NotFound);
}

#[tokio::test]
async fn movie_details_preserves_not_found_over_secondary_provider_unavailable() {
    let tmdb = Arc::new(FakeMetadataProvider::new());
    tmdb.details
        .push(Err(crate::domain::CoreError::not_found("TMDB 404")));
    let tvdb = Arc::new(FakeMetadataProvider::new());
    tvdb.details.push(Err(crate::domain::CoreError::unavailable(
        "tvdb has no movies",
    )));
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let svc = DiscoveryService::new(DiscoveryParts {
        metadata: vec![
            tmdb as Arc<dyn crate::ports::MetadataProvider>,
            tvdb as Arc<dyn crate::ports::MetadataProvider>,
        ],
        libraries: Vec::new(),
        acquisitions: repo,
    });

    let err = svc.movie_details(&movie_ref()).await.unwrap_err();
    assert_eq!(err.class(), &crate::domain::ErrorClass::NotFound);
}

#[tokio::test]
async fn series_details_matches_active_acquisition_using_resolved_details_title() {
    let metadata = Arc::new(FakeMetadataProvider::new());
    metadata.details.push(Ok(MediaDetails {
        media: MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                tmdb: Some(66732),
                tvdb: Some(305288),
                imdb: None,
            },
            title: "Stranger Things".into(),
            year: Some(2016),
        },
        ..Default::default()
    }));
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let acq = Acquisition {
        id: AcquisitionId::new("acq-st").unwrap(),
        origin: Origin::Ui,
        title: "Stranger.Things.S01".into(),
        media: Some(MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                tmdb: Some(66732),
                tvdb: Some(305288),
                imdb: None,
            },
            title: "Stranger Things".into(),
            year: Some(2016),
        }),
        target: Some(Target::Season { season: 1 }),
        locator: Locator::HostedFile {
            url: SensitiveUrl::new("https://example.com/st"),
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
    let svc = service(metadata, Vec::new(), repo);

    // HTTP route `/api/discovery/series/:id` passes `title: ""`.
    let route_query = MediaRef {
        kind: MediaKind::Series,
        ids: ExternalIds {
            tmdb: Some(66732),
            tvdb: None,
            imdb: None,
        },
        title: String::new(),
        year: None,
    };
    let (_, _, acq_state) = svc.series_details(&route_query).await.unwrap();
    assert_eq!(acq_state, Some(AcquisitionState::Downloading));
}

#[tokio::test]
async fn resolve_tv_returns_canonical_for_tvdb_only_library_series_without_tmdb_collision() {
    let metadata = Arc::new(FakeMetadataProvider::new());
    metadata.resolved.push(Ok(ExternalIds {
        tmdb: None,
        tvdb: Some(393201),
        imdb: None,
    }));
    // If resolve_tv mistakenly fell through and queried TMDB details for id=393201,
    // it would collide with an unrelated TMDB show.
    metadata.details.push(Ok(MediaDetails {
        media: MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                tmdb: Some(393201),
                tvdb: Some(999999),
                imdb: None,
            },
            title: "Unrelated Collision Show".into(),
            year: Some(2025),
        },
        ..Default::default()
    }));
    let sonarr = Arc::new(FakeLibraryManager::new(LibraryKind::Sonarr));
    sonarr.lookups.push(Ok(Some(LibraryItem {
        library_id: 38,
        monitored: true,
        has_file: true,
        path: Some("/data/tv/I Am Groot (2022)".into()),
        quality_profile: None,
        delay_profile: None,
        tags: Vec::new(),
        root_folder_path: Some("/data/tv".into()),
        size_on_disk: Some(1024),
        status: Some("ended".into()),
        genres: Vec::new(),
        rating: None,
        poster: None,
        tmdb_id: None,
        tvdb_id: Some(393201),
        collection: None,
    })));
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let svc = service(Arc::clone(&metadata), vec![Arc::clone(&sonarr)], repo);

    let resolution = svc.resolve_tv(393201).await.unwrap();
    assert_eq!(resolution.canonical_tvdb_id, 393201);
    assert_eq!(resolution.legacy_tmdb_id, 0);
    assert!(resolution.is_canonical_tv_route);
    assert_eq!(metadata.details_calls.count(), 0);
}

// --- registry-sourced providers (regression: keys saved after boot) --------

/// A plugin that provides a `MetadataProvider`, built from the registry.
fn metadata_descriptor(
    provider: Arc<FakeMetadataProvider>,
) -> crate::app::plugins::PluginDescriptor {
    use crate::app::plugins::{InstanceConfig, PluginFactory, PluginInstance};
    use crate::domain::CoreError;

    struct Factory(Arc<FakeMetadataProvider>);
    impl PluginFactory for Factory {
        fn build(&self, _: &InstanceConfig) -> Result<PluginInstance, CoreError> {
            let mut instance = PluginInstance::health_only(Arc::new(
                crate::app::plugins::test_plugin::FlagHealth(true),
            ));
            instance.metadata = Some(self.0.clone());
            Ok(instance)
        }
    }

    let mut descriptor = crate::app::plugins::test_plugin::descriptor();
    descriptor.fields.clear();
    descriptor.factory = Arc::new(Factory(provider));
    descriptor
}

#[tokio::test]
async fn a_metadata_provider_added_after_boot_is_used() {
    use crate::{
        ports::{PluginInstanceRecord, PluginInstanceRepo},
        testing::{InMemoryPluginInstanceRepo, InMemorySecretStore},
    };

    let provider = Arc::new(FakeMetadataProvider::new());
    provider.pages.push(Ok(Page {
        items: vec![summary(movie_ref())],
        page: 1,
        total_pages: 1,
        header: None,
    }));
    let repo = Arc::new(InMemoryPluginInstanceRepo::new());
    let registry = Arc::new(crate::app::registry::Registry::new(
        vec![metadata_descriptor(Arc::clone(&provider))],
        repo.clone(),
        Arc::new(InMemorySecretStore::new()),
    ));
    let svc = DiscoveryService::new(DiscoveryParts {
        metadata: Vec::new(),
        libraries: Vec::new(),
        acquisitions: Arc::new(InMemoryAcquisitionRepo::new()),
    })
    .with_registry(Arc::clone(&registry));

    // No instance yet: Unavailable, not a panic.
    let error = svc.trending(MediaKind::Movie, 1).await.unwrap_err();
    assert_eq!(error.class(), &crate::domain::ErrorClass::Unavailable);

    repo.upsert(&PluginInstanceRecord {
        id: "tmdb".into(),
        plugin: "test".into(),
        name: "TMDB".into(),
        enabled: true,
        settings_json: "{}".into(),
        created_at: at(0),
        updated_at: at(0),
    })
    .await
    .unwrap();
    registry.rebuild("tmdb").await.unwrap();

    let page = svc.trending(MediaKind::Movie, 1).await.unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].summary.media.title, "Inception");
}
