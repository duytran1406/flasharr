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
        plan::{Executor, Plan},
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
        }])
        .unwrap(),
        error: None,
        created_at: at(1000),
        updated_at: at(1000),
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
        }])
        .unwrap(),
        error: None,
        created_at: at(1000),
        updated_at: at(1000),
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
        has_file: true,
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
fn row(
    title: &str,
    year: Option<u16>,
    has_file: bool,
    total_episodes: Option<u32>,
    episodes_have: Option<u32>,
    size: Option<i64>,
    rating: Option<f32>,
    genres: &[&str],
) -> crate::app::library::LibraryRow {
    use crate::ports::{LibraryEntry, LibraryKind};
    crate::app::library::LibraryRow {
        entry: LibraryEntry {
            library_id: title.len() as i64,
            kind: LibraryKind::Radarr,
            title: title.to_owned(),
            year,
            monitored: true,
            has_file,
            path: None,
            season_count: None,
            episode_file_count: episodes_have,
            total_episode_count: total_episodes,
            runtime_minutes: None,
            air_date: None,
            quality_profile: None,
            delay_profile: None,
            tags: Vec::new(),
            root_folder_path: None,
            size_on_disk: size,
            status: None,
            genres: genres.iter().map(|g| (*g).to_owned()).collect(),
            rating,
            poster: None,
            tmdb_id: None,
            tvdb_id: None,
            collection: None,
        },
        acquisition: None,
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
        row(
            "Zeta",
            Some(2020),
            true,
            None,
            None,
            Some(10),
            Some(5.0),
            &[],
        ),
        row(
            "Alpha",
            Some(2021),
            false,
            None,
            None,
            Some(5),
            Some(7.0),
            &[],
        ),
    ];
    let kept = query.apply(rows);
    assert_eq!(title_of(&kept), ["Alpha", "Zeta"]);
}

#[test]
fn a_query_keeps_only_titles_the_text_matches() {
    let mut query = ListQuery::default();
    query.text = Some("incep".into());
    assert!(query.non_empty());
    let rows = vec![
        row(
            "Inception",
            Some(2010),
            true,
            None,
            None,
            Some(1),
            None,
            &[],
        ),
        row(
            "Interstellar",
            Some(2014),
            true,
            None,
            None,
            Some(2),
            None,
            &[],
        ),
    ];
    let kept = query.apply(rows);
    assert_eq!(title_of(&kept), ["Inception"]);
}

#[test]
fn size_sort_orders_largest_first_when_descending() {
    let mut query = ListQuery::default();
    query.sort = ListSort::Size;
    query.dir = SortDir::Desc;
    let rows = vec![
        row("Small", Some(2020), true, None, None, Some(100), None, &[]),
        row("Large", Some(2020), true, None, None, Some(900), None, &[]),
        row("Medium", Some(2020), true, None, None, Some(500), None, &[]),
    ];
    let kept = query.apply(rows);
    assert_eq!(title_of(&kept), ["Large", "Medium", "Small"]);
}

#[test]
fn missing_sort_puts_the_incomplete_title_first() {
    let mut query = ListQuery::default();
    query.sort = ListSort::Missing;
    query.dir = SortDir::Desc;
    let rows = vec![
        row(
            "Complete",
            Some(2020),
            true,
            Some(10),
            Some(10),
            None,
            None,
            &[],
        ),
        row(
            "Partial",
            Some(2020),
            false,
            Some(10),
            Some(4),
            None,
            None,
            &[],
        ),
    ];
    let kept = query.apply(rows);
    assert_eq!(title_of(&kept), ["Partial", "Complete"]);
}

#[test]
fn status_missing_keeps_only_titles_without_a_file() {
    let mut query = ListQuery::default();
    query.status = StatusFilter::Missing;
    let rows = vec![
        row("HasIt", Some(2020), true, None, None, None, None, &[]),
        row("WantsIt", Some(2020), false, None, None, None, None, &[]),
    ];
    let kept = query.apply(rows);
    assert_eq!(title_of(&kept), ["WantsIt"]);
}

#[test]
fn year_and_rating_bounds_are_inclusive() {
    let mut query = ListQuery::default();
    query.year_from = Some(2010);
    query.year_to = Some(2015);
    query.rating_min = Some(7.0);
    query.rating_max = Some(9.0);
    let rows = vec![
        row("TooOld", Some(2005), true, None, None, None, Some(8.0), &[]),
        row("InBand", Some(2012), true, None, None, None, Some(8.0), &[]),
        row("TooLow", Some(2012), true, None, None, None, Some(5.0), &[]),
    ];
    let kept = query.apply(rows);
    assert_eq!(title_of(&kept), ["InBand"]);
}

#[test]
fn genre_filter_matches_every_requested_genre() {
    let mut query = ListQuery::default();
    query.genres = vec!["sci-fi".into()];
    let rows = vec![
        row(
            "Match",
            Some(2020),
            true,
            None,
            None,
            None,
            None,
            &["Sci-Fi", "Action"],
        ),
        row(
            "NoMatch",
            Some(2020),
            true,
            None,
            None,
            None,
            None,
            &["Drama"],
        ),
    ];
    let kept = query.apply(rows);
    assert_eq!(title_of(&kept), ["Match"]);
}
