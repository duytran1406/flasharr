//! Contract tests run against both the SQLite store and the in-memory fake, so
//! app services tested against the fake see the same rules in production; then
//! tests of what only the SQLite store has (migrations, indexes, stored rows).

use flasharr_core::{
    domain::{
        acquisition::{Acquisition, AcquisitionFile, AcquisitionState, Origin},
        event::Progress,
        ids::{AcquisitionId, ClientId, ProviderId},
        locator::{Locator, SensitiveUrl},
        media::{ExternalIds, MediaKind, MediaRef, Target},
        plan::{Executor, Plan, Transport},
        time::Timestamp,
        CoreError, ErrorClass, FieldError,
    },
    ports::{AcquisitionFilter, AcquisitionRepo, PageRequest, SaveOutcome},
    testing::InMemoryAcquisitionRepo,
};
use rusqlite::OptionalExtension;

use super::SqliteAcquisitionRepo;
use crate::{repos::test_store, Store, MIGRATIONS};

const SECRET_URL: &str = "https://host.example/file/ABC?token=SECRET123";

fn sample(id: &str, title: &str, created: i64, state: AcquisitionState) -> Acquisition {
    let engine = Executor::Engine {
        client: ClientId::new("engine").unwrap(),
        resolver: ProviderId::new("fshare-1").unwrap(),
        transport: Transport::Http,
    };
    Acquisition {
        id: AcquisitionId::new(id).unwrap(),
        origin: Origin::Ui,
        title: title.into(),
        media: None,
        target: None,
        locator: Locator::HostedFile {
            url: SensitiveUrl::new(format!("{SECRET_URL}&n={title}")),
        },
        state,
        progress: None,
        files: Vec::new(),
        plan: Plan::new(vec![engine]).unwrap(),
        error: None,
        created_at: Timestamp(created),
        updated_at: Timestamp(created),
        batch_id: None,
        batch_name: None,
    }
}

fn rich(id: &str) -> Acquisition {
    let external = Executor::External {
        client: ClientId::new("external-client").unwrap(),
    };
    let mut acquisition = sample(id, "Breaking Bad S01E01", 5, AcquisitionState::Waiting);
    acquisition.origin = Origin::Sonarr;
    acquisition.media = Some(MediaRef {
        kind: MediaKind::Series,
        ids: ExternalIds {
            tmdb: Some(1396),
            tvdb: None,
            imdb: Some("tt0903747".into()),
        },
        title: "Breaking Bad".into(),
        year: Some(2008),
    });
    acquisition.target = Some(Target::Episode {
        season: 1,
        episode: 1,
    });
    acquisition.error = Some(CoreError::invalid_fields(
        "bad",
        vec![FieldError {
            field: "x".into(),
            message: "y".into(),
        }],
    ));
    let mut steps = vec![external];
    steps.extend(acquisition.plan.steps().iter().map(|s| s.executor.clone()));
    acquisition.plan = Plan::new(steps).unwrap();
    acquisition.progress = Some(Progress {
        done_bytes: 1_000,
        total_bytes: Some(5_000_000_000),
        bytes_per_sec: 250,
    });
    acquisition.files = vec![
        AcquisitionFile {
            name: "Breaking Bad/S01E01.mkv".into(),
            size_bytes: Some(5_000_000_000),
            placed_path: Some("/media/TV/Breaking Bad (2008)/Season 1/S01E01.mkv".into()),
            tracking: None,
        },
        AcquisitionFile {
            name: "Breaking Bad/S01E01.srt".into(),
            size_bytes: None,
            placed_path: None,
            tracking: None,
        },
    ];
    acquisition
}

fn file(name: &str, size: Option<u64>, placed: Option<&str>) -> AcquisitionFile {
    AcquisitionFile {
        name: name.into(),
        size_bytes: size,
        placed_path: placed.map(Into::into),
        tracking: None,
    }
}

fn page(limit: u32, cursor: Option<String>) -> PageRequest {
    PageRequest { limit, cursor }
}

fn ids(items: &[Acquisition]) -> Vec<&str> {
    items.iter().map(|a| a.id.as_str()).collect()
}

/// Both implementations, each with its name for assertion messages.
async fn repos() -> (
    tempfile::TempDir,
    Vec<(&'static str, Box<dyn AcquisitionRepo>)>,
) {
    let (dir, store) = test_store().await;
    let both: Vec<(&'static str, Box<dyn AcquisitionRepo>)> = vec![
        ("sqlite", Box::new(SqliteAcquisitionRepo::new(store))),
        ("memory", Box::new(InMemoryAcquisitionRepo::new())),
    ];
    (dir, both)
}

macro_rules! contract {
    ($name:ident, $body:ident) => {
        #[tokio::test]
        async fn $name() {
            let (_dir, repos) = repos().await;
            for (kind, repo) in &repos {
                $body(kind, repo.as_ref()).await;
            }
        }
    };
}

async fn compare_and_set(kind: &str, repo: &dyn AcquisitionRepo) {
    let queued = sample("a1", "Film", 1, AcquisitionState::Queued);
    repo.insert(&queued).await.unwrap();
    let duplicate = repo.insert(&queued).await.unwrap_err();
    assert_eq!(duplicate.class(), &ErrorClass::Invalid, "{kind}");
    let paused = Acquisition {
        state: AcquisitionState::Paused,
        ..queued.clone()
    };
    let user = repo.save_if_state(&paused, AcquisitionState::Queued).await;
    assert_eq!(user.unwrap(), SaveOutcome::Saved, "{kind}");
    let worker = Acquisition {
        state: AcquisitionState::Resolving,
        ..queued.clone()
    };
    let lost = repo.save_if_state(&worker, AcquisitionState::Queued).await;
    let expected = SaveOutcome::StateChanged {
        actual: AcquisitionState::Paused,
    };
    assert_eq!(lost.unwrap(), expected, "{kind}");
    let stored = repo.get(&queued.id).await.unwrap().unwrap();
    assert_eq!(
        stored.state,
        AcquisitionState::Paused,
        "{kind}: the stale writer changed nothing"
    );
    let missing = sample("zz", "x", 1, AcquisitionState::Queued);
    let error = repo.save_if_state(&missing, AcquisitionState::Queued).await;
    assert_eq!(error.unwrap_err().class(), &ErrorClass::NotFound, "{kind}");
}
contract!(save_if_state_is_a_compare_and_set, compare_and_set);

async fn round_trip(kind: &str, repo: &dyn AcquisitionRepo) {
    let full = rich("r1");
    repo.insert(&full).await.unwrap();
    assert_eq!(
        repo.get(&full.id).await.unwrap().as_ref(),
        Some(&full),
        "{kind}"
    );
    let mut changed = full.clone();
    changed.title = "Renamed".into();
    changed.error = None;
    changed.progress = None;
    changed.updated_at = Timestamp(9);
    let outcome = repo
        .save_if_state(&changed, AcquisitionState::Waiting)
        .await;
    assert_eq!(outcome.unwrap(), SaveOutcome::Saved, "{kind}");
    assert_eq!(repo.get(&full.id).await.unwrap(), Some(changed), "{kind}");
    let unknown = AcquisitionId::new("nope").unwrap();
    assert_eq!(repo.get(&unknown).await.unwrap(), None, "{kind}");
}
contract!(every_field_round_trips, round_trip);

async fn list_rules(kind: &str, repo: &dyn AcquisitionRepo) {
    for (id, title, created, state) in [
        ("a1", "Alpha", 10, AcquisitionState::Completed),
        ("a2", "Beta", 20, AcquisitionState::Downloading),
        ("a3", "Gamma alpha", 30, AcquisitionState::Downloading),
        ("a4", "Đường Về Nhà", 30, AcquisitionState::Failed),
    ] {
        repo.insert(&sample(id, title, created, state))
            .await
            .unwrap();
    }
    let all = AcquisitionFilter::default();
    let (first, next) = repo.list(&all, &page(3, None)).await.unwrap();
    assert_eq!(
        ids(&first),
        ["a4", "a3", "a2"],
        "{kind}: newest first, later insert first on ties"
    );
    let (rest, end) = repo.list(&all, &page(3, next)).await.unwrap();
    assert_eq!((ids(&rest), end), (vec!["a1"], None), "{kind}");
    let filter = AcquisitionFilter {
        states: vec![AcquisitionState::Downloading],
        origin: Some(Origin::Ui),
        text: Some("ALPHA".into()),
        batch: None,
    };
    let (found, _) = repo.list(&filter, &page(10, None)).await.unwrap();
    assert_eq!(ids(&found), ["a3"], "{kind}");
    let vietnamese = AcquisitionFilter {
        text: Some("đƯỜNG".into()),
        ..AcquisitionFilter::default()
    };
    let (found, _) = repo.list(&vietnamese, &page(10, None)).await.unwrap();
    assert_eq!(ids(&found), ["a4"], "{kind}: case folding is Unicode-aware");
    let sonarr = AcquisitionFilter {
        origin: Some(Origin::Sonarr),
        ..AcquisitionFilter::default()
    };
    let (found, next) = repo.list(&sonarr, &page(10, None)).await.unwrap();
    assert_eq!((found.len(), next), (0, None), "{kind}");
}
contract!(list_filters_and_orders_newest_first, list_rules);

async fn batch_rules(kind: &str, repo: &dyn AcquisitionRepo) {
    let mut in_batch = sample("b1", "Episode 1", 1, AcquisitionState::Queued);
    in_batch.batch_id = Some("batch-x".into());
    in_batch.batch_name = Some("Breaking Bad S01".into());
    let mut also_in_batch = sample("b2", "Episode 2", 2, AcquisitionState::Queued);
    also_in_batch.batch_id = Some("batch-x".into());
    also_in_batch.batch_name = Some("Breaking Bad S01".into());
    let other = sample("b3", "Single", 3, AcquisitionState::Queued);
    for item in [&in_batch, &also_in_batch, &other] {
        repo.insert(item).await.unwrap();
    }

    // Both fields read back verbatim; rows written without them stay None.
    let stored = repo.get(&in_batch.id).await.unwrap().unwrap();
    assert_eq!(stored.batch_id.as_deref(), Some("batch-x"), "{kind}");
    assert_eq!(
        stored.batch_name.as_deref(),
        Some("Breaking Bad S01"),
        "{kind}"
    );
    let stored_other = repo.get(&other.id).await.unwrap().unwrap();
    assert_eq!(stored_other.batch_id, None, "{kind}");
    assert_eq!(stored_other.batch_name, None, "{kind}");

    // A batch filter narrows; absent means all rows.
    let filter = AcquisitionFilter {
        batch: Some("batch-x".into()),
        ..AcquisitionFilter::default()
    };
    let (found, next) = repo.list(&filter, &page(10, None)).await.unwrap();
    assert_eq!(ids(&found), ["b2", "b1"], "{kind}");
    assert_eq!(next, None, "{kind}");
    let (all, _) = repo
        .list(&AcquisitionFilter::default(), &page(10, None))
        .await
        .unwrap();
    assert_eq!(ids(&all), ["b3", "b2", "b1"], "{kind}");

    // The batch identity survives a compare-and-set save.
    let mut paused = in_batch.clone();
    paused.state = AcquisitionState::Paused;
    repo.save_if_state(&paused, AcquisitionState::Queued)
        .await
        .unwrap();
    let stored = repo.get(&in_batch.id).await.unwrap().unwrap();
    assert_eq!(stored.batch_id.as_deref(), Some("batch-x"), "{kind}");
    assert_eq!(
        stored.batch_name.as_deref(),
        Some("Breaking Bad S01"),
        "{kind}"
    );
}
contract!(
    batch_id_and_name_round_trip_and_narrow_the_list,
    batch_rules
);

async fn stable_cursor(kind: &str, repo: &dyn AcquisitionRepo) {
    for created in 1..=5 {
        let id = format!("a{created}");
        repo.insert(&sample(&id, "x", created, AcquisitionState::Queued))
            .await
            .unwrap();
    }
    let all = AcquisitionFilter::default();
    let (first, next) = repo.list(&all, &page(2, None)).await.unwrap();
    repo.insert(&sample("new", "x", 99, AcquisitionState::Queued))
        .await
        .unwrap();
    repo.insert(&sample("tie", "x", 4, AcquisitionState::Queued))
        .await
        .unwrap();
    let (second, next) = repo.list(&all, &page(2, next)).await.unwrap();
    let (third, end) = repo.list(&all, &page(2, next)).await.unwrap();
    let seen: Vec<&str> = first
        .iter()
        .chain(&second)
        .chain(&third)
        .map(|a| a.id.as_str())
        .collect();
    assert_eq!(
        seen,
        ["a5", "a4", "a3", "a2", "a1"],
        "{kind}: no repeats, no skips"
    );
    assert_eq!(end, None, "{kind}");
}
contract!(the_cursor_is_stable_under_inserts, stable_cursor);

async fn bad_requests(kind: &str, repo: &dyn AcquisitionRepo) {
    let all = AcquisitionFilter::default();
    for cursor in ["garbage", "offset:3", "v1.x.1", "v1.1"] {
        let error = repo
            .list(&all, &page(3, Some(cursor.into())))
            .await
            .unwrap_err();
        assert_eq!(error.class(), &ErrorClass::Invalid, "{kind}: {cursor}");
    }
    let zero = repo.list(&all, &page(0, None)).await.unwrap_err();
    assert_eq!(zero.class(), &ErrorClass::Invalid, "{kind}");
}
contract!(bad_cursors_and_zero_limits_are_invalid, bad_requests);

async fn duplicates(kind: &str, repo: &dyn AcquisitionRepo) {
    let active = sample("a1", "Film", 1, AcquisitionState::Downloading);
    let done = Acquisition {
        id: AcquisitionId::new("a2").unwrap(),
        state: AcquisitionState::Completed,
        ..active.clone()
    };
    let other = sample("a3", "Other", 1, AcquisitionState::Queued);
    for acquisition in [&active, &done, &other] {
        repo.insert(acquisition).await.unwrap();
    }
    let key = active.locator.dedupe_key();
    assert!(!key.contains("SECRET123"), "{kind}: the key holds no URL");
    let found = repo.find_active_by_locator(&key).await.unwrap();
    assert_eq!(
        ids(&found),
        ["a1"],
        "{kind}: unfinished only, same key only"
    );
}
contract!(duplicates_are_found_among_unfinished_only, duplicates);

async fn progress_and_delete(kind: &str, repo: &dyn AcquisitionRepo) {
    let item = sample("a1", "Film", 1, AcquisitionState::Downloading);
    repo.insert(&item).await.unwrap();
    let progress = Progress {
        done_bytes: 5,
        total_bytes: Some(10),
        bytes_per_sec: 2,
    };
    repo.record_progress(&item.id, progress).await.unwrap();
    let stored = repo.get(&item.id).await.unwrap().unwrap();
    assert_eq!(stored.progress, Some(progress), "{kind}");
    assert_eq!(
        stored.state, item.state,
        "{kind}: progress changes nothing else"
    );
    repo.delete(&item.id).await.unwrap();
    repo.delete(&item.id).await.unwrap();
    assert_eq!(repo.get(&item.id).await.unwrap(), None, "{kind}");
    let gone = repo.record_progress(&item.id, progress).await.unwrap_err();
    assert_eq!(gone.class(), &ErrorClass::NotFound, "{kind}");
}
contract!(
    progress_is_recorded_and_delete_is_idempotent,
    progress_and_delete
);

async fn files_follow_the_acquisition(kind: &str, repo: &dyn AcquisitionRepo) {
    let mut first = sample("f1", "Pack", 1, AcquisitionState::Placing);
    first.files = vec![
        file("e1.mkv", Some(10), None),
        file("e2.mkv", Some(20), None),
        file("e3.mkv", None, None),
    ];
    let other = sample("f2", "Other", 2, AcquisitionState::Placing);
    repo.insert(&first).await.unwrap();
    repo.insert(&other).await.unwrap();
    let stored = repo.get(&first.id).await.unwrap().unwrap();
    assert_eq!(stored.files, first.files, "{kind}: order is kept");

    // Placement records where each file went, with the state change.
    let mut placed = stored.clone();
    placed.files[0].placed_path = Some("/lib/e1.mkv".into());
    placed.files[1].placed_path = Some("/lib/e2.mkv".into());
    placed.state = AcquisitionState::Importing;
    let outcome = repo.save_if_state(&placed, AcquisitionState::Placing).await;
    assert_eq!(outcome.unwrap(), SaveOutcome::Saved, "{kind}");
    assert_eq!(
        repo.get(&first.id).await.unwrap(),
        Some(placed.clone()),
        "{kind}"
    );

    // A lost compare-and-set writes no files either.
    let mut stale = placed.clone();
    stale.files.truncate(1);
    let lost = repo.save_if_state(&stale, AcquisitionState::Placing).await;
    assert_eq!(
        lost.unwrap(),
        SaveOutcome::StateChanged {
            actual: AcquisitionState::Importing
        },
        "{kind}"
    );
    assert_eq!(
        repo.get(&first.id).await.unwrap().unwrap().files.len(),
        3,
        "{kind}"
    );

    // Lists and the duplicate lookup carry the files too, each with its own.
    let (items, _) = repo
        .list(&AcquisitionFilter::default(), &page(10, None))
        .await
        .unwrap();
    let by_id = |id: &str| items.iter().find(|a| a.id.as_str() == id).unwrap();
    assert_eq!(by_id("f1").files, placed.files, "{kind}");
    assert!(by_id("f2").files.is_empty(), "{kind}");
    let active = repo
        .find_active_by_locator(&first.locator.dedupe_key())
        .await
        .unwrap();
    assert_eq!(
        active.iter().find(|a| a.id == first.id).unwrap().files,
        placed.files,
        "{kind}"
    );

    // Saving fewer files leaves exactly those.
    let mut fewer = placed.clone();
    fewer.files.truncate(2);
    repo.save_if_state(&fewer, AcquisitionState::Importing)
        .await
        .unwrap();
    assert_eq!(
        repo.get(&first.id).await.unwrap().unwrap().files,
        fewer.files,
        "{kind}"
    );
}
contract!(
    files_are_stored_loaded_and_saved_with_the_acquisition,
    files_follow_the_acquisition
);

async fn sqlite_repo() -> (tempfile::TempDir, Store, SqliteAcquisitionRepo) {
    let (dir, store) = test_store().await;
    let repo = SqliteAcquisitionRepo::new(store.clone());
    (dir, store, repo)
}

#[tokio::test]
async fn an_unknown_state_is_an_error_naming_the_row_never_queued() {
    let (_dir, store, repo) = sqlite_repo().await;
    repo.insert(&sample("bad-row", "x", 1, AcquisitionState::Queued))
        .await
        .unwrap();
    repo.insert(&sample("good", "y", 2, AcquisitionState::Queued))
        .await
        .unwrap();
    store
        .run(|conn| {
            conn.execute(
                "UPDATE acquisitions SET state = 'EXTRACTING' WHERE id = 'bad-row'",
                [],
            )?;
            Ok(())
        })
        .await
        .unwrap();
    let id = AcquisitionId::new("bad-row").unwrap();
    let error = repo.get(&id).await.unwrap_err();
    assert_eq!(error.class(), &ErrorClass::Permanent);
    assert!(error.message().contains("bad-row"), "{}", error.message());
    let all = repo
        .list(&AcquisitionFilter::default(), &page(10, None))
        .await;
    assert!(all.unwrap_err().message().contains("bad-row"));
    let queued = AcquisitionFilter {
        states: vec![AcquisitionState::Queued],
        ..AcquisitionFilter::default()
    };
    let (found, _) = repo.list(&queued, &page(10, None)).await.unwrap();
    assert_eq!(ids(&found), ["good"], "the bad row is not read as queued");
}

#[tokio::test]
async fn migration_0002_applies_to_a_database_made_by_0001() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("flasharr.db");
    let old = Store::open_with(path.clone(), &MIGRATIONS[..1])
        .await
        .unwrap();
    let before: Option<String> = old
        .run(|conn| {
            Ok(conn
                .query_row(
                    "SELECT name FROM sqlite_master WHERE name = 'acquisitions'",
                    [],
                    |r| r.get(0),
                )
                .optional()?)
        })
        .await
        .unwrap();
    assert_eq!(before, None);
    drop(old);
    let store = Store::open(dir.path()).await.unwrap();
    let versions: i64 = store
        .run(|conn| Ok(conn.query_row("SELECT count(*) FROM schema_migrations", [], |r| r.get(0))?))
        .await
        .unwrap();
    // 0001, 0002, the catalog of M3-4 part B (0003), the metadata cache
    // of M3-1 (0004), the batch columns of ADR 0017 (0005), the
    // embedded *arr catalog of ADR 0019 (0006), file lifecycle (0007),
    // and user roles (0008).
    assert_eq!(versions, MIGRATIONS.len() as i64);
    let repo = SqliteAcquisitionRepo::new(store);
    let item = rich("after-upgrade");
    repo.insert(&item).await.unwrap();
    assert_eq!(repo.get(&item.id).await.unwrap(), Some(item));
}

#[tokio::test]
async fn files_are_removed_with_their_acquisition() {
    let (_dir, store, repo) = sqlite_repo().await;
    let item = sample("a1", "Film", 1, AcquisitionState::Downloading);
    repo.insert(&item).await.unwrap();
    let count = |store: Store| async move {
        store
            .run(|conn| {
                Ok(
                    conn.query_row("SELECT count(*) FROM acquisition_files", [], |r| {
                        r.get::<_, i64>(0)
                    })?,
                )
            })
            .await
            .unwrap()
    };
    store
        .run(|conn| {
            conn.execute(
                "INSERT INTO acquisition_files (acquisition_id, position, name, size_bytes)
                 VALUES ('a1', 0, 'Film.mkv', 10), ('a1', 1, 'Film.srt', 1)",
                [],
            )?;
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(count(store.clone()).await, 2);
    repo.delete(&item.id).await.unwrap();
    assert_eq!(count(store).await, 0);
}

#[tokio::test]
async fn the_duplicate_lookup_uses_the_dedupe_key_index_and_stores_no_url() {
    let (_dir, store, repo) = sqlite_repo().await;
    repo.insert(&sample("a1", "Film", 1, AcquisitionState::Queued))
        .await
        .unwrap();
    let (plan, key): (Vec<String>, String) = store
        .run(|conn| {
            let mut statement = conn.prepare(
                "EXPLAIN QUERY PLAN SELECT id FROM acquisitions
                 WHERE dedupe_key = ?1 AND state NOT IN ('completed', 'failed', 'cancelled')",
            )?;
            let plan = statement
                .query_map(["k"], |row| row.get::<_, String>(3))?
                .collect::<Result<Vec<_>, _>>()?;
            let key = conn.query_row("SELECT dedupe_key FROM acquisitions", [], |r| r.get(0))?;
            Ok((plan, key))
        })
        .await
        .unwrap();
    assert!(
        plan.iter()
            .any(|step| step.contains("acquisitions_by_dedupe_key")),
        "{plan:?}"
    );
    assert!(
        key.starts_with("file:") && !key.contains("SECRET123"),
        "{key}"
    );
}

#[tokio::test]
async fn a_file_size_the_column_cannot_hold_is_refused_and_nothing_is_stored() {
    let (_dir, _store, repo) = sqlite_repo().await;
    let mut item = sample("a1", "Film", 1, AcquisitionState::Placing);
    item.files = vec![file("huge.mkv", Some(u64::MAX), None)];
    let error = repo.insert(&item).await.unwrap_err();
    assert_eq!(error.class(), &ErrorClass::Invalid);
    assert_eq!(
        repo.get(&item.id).await.unwrap(),
        None,
        "the row was rolled back"
    );
}

#[tokio::test]
async fn a_stored_negative_size_is_an_error_naming_the_row() {
    let (_dir, store, repo) = sqlite_repo().await;
    let item = sample("a1", "Film", 1, AcquisitionState::Placing);
    repo.insert(&item).await.unwrap();
    store
        .run(|conn| {
            conn.execute(
                "INSERT INTO acquisition_files (acquisition_id, position, name, size_bytes)
                 VALUES ('a1', 0, 'x.mkv', -5)",
                [],
            )?;
            Ok(())
        })
        .await
        .unwrap();
    let error = repo.get(&item.id).await.unwrap_err();
    assert!(error.message().contains("a1"), "{}", error.message());
    assert!(!error.message().contains("-5"), "{}", error.message());
}

#[tokio::test]
async fn migration_0007_preserves_legacy_manifests_without_tracking() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("flasharr.db");
    let old = Store::open_with(path.clone(), &MIGRATIONS[..6])
        .await
        .unwrap();
    let mut expected = sample("legacy-files", "Legacy", 1, AcquisitionState::Downloading);
    expected.files = vec![file("Season/01.mkv", Some(100), None)];
    let mut row = expected.clone();
    // The current writer knows migration 0007's tracking column; create only
    // the parent row with it, then insert the manifest using the old schema.
    row.files.clear();
    old.run(move |conn| {
        super::insert_row(conn, &row)?;
        conn.execute("INSERT INTO acquisition_files (acquisition_id, position, name, size_bytes) VALUES ('legacy-files', 0, 'Season/01.mkv', 100)", [])?;
        let columns: Vec<String> = conn.prepare("PRAGMA table_info(acquisition_files)")?.query_map([], |row| row.get(1))?.collect::<Result<_, _>>()?;
        assert!(!columns.iter().any(|name| name == "tracking"));
        Ok(())
    }).await.unwrap();
    drop(old);
    let store = Store::open(dir.path()).await.unwrap();
    let version: i64 = store
        .run(|conn| {
            Ok(
                conn.query_row("SELECT max(version) FROM schema_migrations", [], |row| {
                    row.get(0)
                })?,
            )
        })
        .await
        .unwrap();
    assert_eq!(version, MIGRATIONS.len() as i64);
    let repo = SqliteAcquisitionRepo::new(store);
    assert_eq!(repo.get(&expected.id).await.unwrap(), Some(expected));
}

#[tokio::test]
async fn file_tracking_checkpoints_survive_database_reopen() {
    use flasharr_core::domain::acquisition::{
        AcquisitionFileState as State, AcquisitionFileTracking,
    };
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).await.unwrap();
    let repo = SqliteAcquisitionRepo::new(store.clone());
    let mut expected = sample(
        "file-checkpoint",
        "Season",
        1,
        AcquisitionState::Downloading,
    );
    let states = [
        State::Pending,
        State::Downloading,
        State::Downloaded,
        State::Importing,
        State::Imported,
        State::Failed,
        State::Skipped,
    ];
    expected.files = states
        .into_iter()
        .enumerate()
        .map(|(index, state)| AcquisitionFile {
            name: format!("Season/{index:02}.mkv"),
            size_bytes: Some(100),
            placed_path: (index > 1).then(|| format!("/library/{index:02}.mkv")),
            tracking: Some(AcquisitionFileTracking {
                index: Some(index + 10),
                done_bytes: index as u64 * 13,
                selected: index != 6,
                ready: index > 1,
                state,
                error: (state == State::Failed).then(|| "Import unavailable".to_owned()),
                ticket: (index > 2).then(|| format!("file-ticket-{index}")),
                import_started_at: (index > 2).then_some(1_234_567_890),
            }),
        })
        .collect();
    repo.insert(&expected).await.unwrap();
    expected.files[0].tracking.as_mut().unwrap().done_bytes = 9;
    expected.files[0].tracking.as_mut().unwrap().state = State::Downloading;
    assert_eq!(
        repo.save_if_state(&expected, AcquisitionState::Downloading)
            .await
            .unwrap(),
        SaveOutcome::Saved
    );
    drop(repo);
    drop(store);
    let store = Store::open(dir.path()).await.unwrap();
    let repo = SqliteAcquisitionRepo::new(store);
    assert_eq!(
        repo.get(&expected.id).await.unwrap(),
        Some(expected.clone())
    );
    let (listed, _) = repo
        .list(&AcquisitionFilter::default(), &page(10, None))
        .await
        .unwrap();
    assert_eq!(listed, vec![expected]);
}
