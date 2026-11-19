//! Tests for [`DiscoveryService`].

use std::sync::Arc;

use crate::{
    app::discovery::{DiscoveryParts, DiscoveryService},
    domain::{
        acquisition::{Acquisition, AcquisitionState, Origin},
        ids::{AcquisitionId, ClientId, ProviderId},
        locator::{Locator, SensitiveUrl},
        media::{ExternalIds, MediaKind, MediaRef, Target},
        plan::{Executor, Plan},
        time::Timestamp,
    },
    ports::{
        AcquisitionRepo, DiscoverQuery, LibraryEntry, LibraryItem, LibraryKind, MediaDetails,
        MediaSummary, Page, SeasonInfo,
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
        query: None,
        source_id: None,
        page: 1,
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
