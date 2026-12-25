//! Tests of the start of the process: what happens to an acquisition in each
//! unfinished state when the process restarts.

use std::sync::Arc;

use async_trait::async_trait;

use super::{
    test_support::{reference, secs, Harness},
    RecoveryReport,
};
use crate::{
    domain::{
        acquisition::{Acquisition, AcquisitionState as S},
        event::Progress,
        ids::AcquisitionId,
        plan::StepStatus,
        time::Timestamp,
        CoreError,
    },
    ports::{
        AcquisitionFilter, AcquisitionRepo, ClientCommand, ClientItemState, Clock, PageRequest,
        SaveOutcome,
    },
    testing::InMemoryAcquisitionRepo,
};

/// Makes the current step of a stored acquisition wait until `until`.
async fn make_wait(harness: &Harness, id: &str, until: Timestamp) {
    let id = AcquisitionId::new(id).unwrap();
    let mut stored = harness.get(&id).await;
    stored.plan.current_mut().unwrap().status = StepStatus::Waiting {
        until,
        reason: "slow down".into(),
    };
    harness
        .repo
        .save_if_state(&stored, S::Waiting)
        .await
        .unwrap();
}

fn running(harness: &Harness, id: &str) -> crate::ports::ClientItem {
    harness.item(
        &AcquisitionId::new(id).unwrap(),
        ClientItemState::Downloading,
        300,
    )
}

/// One acquisition in each unfinished state, as a previous run left them, and
/// what the clients still hold.
async fn seed_every_unfinished_state(harness: &Harness) {
    let now = harness.clock.now();
    for (id, state, job) in [
        ("queued", S::Queued, None),
        ("resolving-no-job", S::Resolving, None),
        ("resolving-job", S::Resolving, None),
        (
            "downloading-running",
            S::Downloading,
            Some("downloading-running"),
        ),
        (
            "downloading-finished",
            S::Downloading,
            Some("downloading-finished"),
        ),
        ("downloading-lost", S::Downloading, Some("downloading-lost")),
        ("placing", S::Placing, Some("placing")),
        ("importing", S::Importing, Some("importing")),
        ("paused-no-job", S::Paused, None),
        ("paused-running", S::Paused, Some("paused-running")),
        ("waiting-later", S::Waiting, Some("waiting-later")),
        ("waiting-over", S::Waiting, Some("waiting-over")),
    ] {
        harness.insert(id, state, job).await;
    }
    make_wait(harness, "waiting-later", Timestamp(now.millis() + 60_000)).await;
    make_wait(harness, "waiting-over", Timestamp(now.millis() - 5_000)).await;
    harness.client.snapshots.push(Ok(vec![
        running(harness, "resolving-job"),
        running(harness, "downloading-running"),
        harness.item(
            &AcquisitionId::new("downloading-finished").unwrap(),
            ClientItemState::Finished,
            1_000,
        ),
        running(harness, "paused-running"),
    ]));
}

/// The media a stored import is for; its kind picks the library manager.
fn movie() -> crate::domain::media::MediaRef {
    crate::domain::media::MediaRef {
        kind: crate::domain::media::MediaKind::Movie,
        ids: crate::domain::media::ExternalIds {
            tmdb: Some(550),
            ..Default::default()
        },
        title: "Fight Club".into(),
        year: Some(1999),
    }
}

async fn state_of(harness: &Harness, id: &str) -> S {
    harness.state(&AcquisitionId::new(id).unwrap()).await
}

#[tokio::test]
async fn restart_drives_stored_import_against_manager() {
    use crate::app::{
        acquisition::{PipelineConfig, PipelineParts, Supervisor},
        import::service::{ImportParts, ImportService},
    };
    use crate::ports::{ImportStatus, LibraryKind};
    use crate::testing::FakeLibraryManager;
    let harness = Harness::new();
    let acq = harness
        .insert("resume-import", S::Importing, Some("job"))
        .await;
    let mut stored = acq.clone();
    stored.plan.post_mut().import = StepStatus::Waiting {
        until: Timestamp(0),
        reason: "v1:ticket-123:0:0".into(),
    };
    // Import confirmation picks the manager by media kind, so a stored import
    // always has its media.
    stored.media = Some(movie());
    harness
        .repo
        .save_if_state(&stored, S::Importing)
        .await
        .unwrap();
    let library = Arc::new(FakeLibraryManager::new(LibraryKind::Radarr));
    library.statuses.push(Ok(ImportStatus::Imported));
    let import = Arc::new(ImportService::new(ImportParts {
        repo: harness.repo.clone(),
        libraries: vec![library.clone()],
        clock: harness.clock.clone(),
        bus: harness.bus.clone(),
    }));
    let supervisor = Supervisor::new(
        PipelineParts {
            repo: harness.repo.clone(),
            providers: harness.providers.clone(),
            placement: harness.placement.clone(),
            bus: harness.bus.clone(),
            clock: harness.clock.clone(),
            import: Some(import),
        },
        PipelineConfig::default(),
    );
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let runner = tokio::spawn(supervisor.run(async {
        let _ = stopped.await;
    }));
    tokio::time::timeout(secs(2), async {
        loop {
            if harness.state(&acq.id).await == S::Completed {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let _ = stop.send(());
    runner.await.unwrap();
    assert_eq!(library.import_calls.count(), 0);
    assert_eq!(library.status_calls.count(), 1);
}

#[tokio::test]
async fn shutdown_stops_pending_import_workers() {
    use crate::app::{
        acquisition::{PipelineConfig, PipelineParts, Supervisor},
        import::service::{ImportParts, ImportService},
    };
    use crate::ports::LibraryKind;
    use crate::testing::FakeLibraryManager;
    let harness = Harness::new();
    let acq = harness
        .insert("pending-import", S::Importing, Some("job"))
        .await;
    let mut stored = acq.clone();
    stored.plan.post_mut().import = StepStatus::Waiting {
        until: Timestamp(0),
        reason: "v1:ticket-123:0:1000000".into(),
    };
    stored.media = Some(movie());
    harness
        .repo
        .save_if_state(&stored, S::Importing)
        .await
        .unwrap();
    let library = Arc::new(FakeLibraryManager::new(LibraryKind::Radarr));
    let import = Arc::new(ImportService::new(ImportParts {
        repo: harness.repo.clone(),
        libraries: vec![library.clone()],
        clock: harness.clock.clone(),
        bus: harness.bus.clone(),
    }));
    let supervisor = Supervisor::new(
        PipelineParts {
            repo: harness.repo.clone(),
            providers: harness.providers.clone(),
            placement: harness.placement.clone(),
            bus: harness.bus.clone(),
            clock: harness.clock.clone(),
            import: Some(import),
        },
        PipelineConfig::default(),
    );
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let runner = tokio::spawn(supervisor.clone().run(async {
        let _ = stopped.await;
    }));
    tokio::time::timeout(secs(2), async {
        while library.status_calls.count() == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    stop.send(()).unwrap();
    runner.await.unwrap();
    assert_eq!(supervisor.confirm_pending_imports(), 0);
}

#[tokio::test]
async fn a_restart_continues_an_acquisition_in_every_unfinished_state() {
    let harness = Harness::new();
    seed_every_unfinished_state(&harness).await;

    let report = harness.supervisor.recover().await.unwrap();

    assert_eq!(
        report,
        RecoveryReport {
            examined: 12,
            advanced: 4,
            followed: 4,
            resubmitted: 1,
            waiting: 2,
            skipped: 0,
            unreadable: None,
        }
    );
    // Adopted from what the client holds, without submitting anything again.
    assert_eq!(state_of(&harness, "resolving-job").await, S::Downloading);
    assert_eq!(
        state_of(&harness, "downloading-running").await,
        S::Downloading
    );
    assert_eq!(state_of(&harness, "downloading-finished").await, S::Placing);
    assert_eq!(harness.client.submit_calls.count(), 0);
    // A job that is still running although the user paused the download is stopped.
    assert_eq!(state_of(&harness, "paused-running").await, S::Paused);
    assert_eq!(
        harness.client.control_calls.last().unwrap(),
        (
            reference(&AcquisitionId::new("paused-running").unwrap()),
            ClientCommand::Pause
        )
    );
    // Nothing is failed by a restart (legacy rule 38 failed every waiting task).
    assert_eq!(state_of(&harness, "downloading-lost").await, S::Queued);
    assert_eq!(state_of(&harness, "waiting-over").await, S::Queued);
    assert_eq!(state_of(&harness, "waiting-later").await, S::Waiting);
    assert_eq!(state_of(&harness, "queued").await, S::Queued);
    assert_eq!(state_of(&harness, "placing").await, S::Placing);
    assert_eq!(state_of(&harness, "importing").await, S::Importing);
    assert_eq!(state_of(&harness, "paused-no-job").await, S::Paused);

    // The ones that need work are driven to completion of their next step.
    for id in [
        "queued",
        "resolving-no-job",
        "downloading-lost",
        "waiting-over",
    ] {
        harness.resolves_to(&[("movie.mkv", 1_000)]);
        harness
            .supervisor
            .advance(&AcquisitionId::new(id).unwrap())
            .await
            .unwrap();
        assert_eq!(state_of(&harness, id).await, S::Downloading, "{id}");
    }
    assert_eq!(harness.client.submit_calls.count(), 4);
    harness
        .supervisor
        .advance(&AcquisitionId::new("placing").unwrap())
        .await
        .unwrap();
    harness
        .supervisor
        .advance(&AcquisitionId::new("downloading-finished").unwrap())
        .await
        .unwrap();
    assert_eq!(state_of(&harness, "placing").await, S::Completed);
    assert_eq!(
        state_of(&harness, "downloading-finished").await,
        S::Completed
    );

    // The wait that was not over yet ends later, and the download resumes.
    harness.clock.advance(secs(61));
    harness.supervisor.tick().await.unwrap();
    assert_eq!(state_of(&harness, "waiting-later").await, S::Queued);
}

#[tokio::test]
async fn a_crash_after_the_state_was_written_but_before_the_job_was_submitted_submits_once() {
    let harness = Harness::new();
    harness.insert("crashed", S::Resolving, None).await;
    harness.resolves_to(&[("movie.mkv", 1_000)]);

    let report = harness.supervisor.recover().await.unwrap();
    assert_eq!(report.advanced, 1);
    let id = AcquisitionId::new("crashed").unwrap();
    harness.supervisor.advance(&id).await.unwrap();

    assert_eq!(harness.state(&id).await, S::Downloading);
    assert_eq!(harness.client.submit_calls.count(), 1);
}

#[tokio::test]
async fn a_crash_after_the_job_was_submitted_but_before_the_state_was_updated_submits_nothing_more()
{
    let harness = Harness::new();
    harness.insert("half", S::Resolving, None).await;
    harness
        .client
        .snapshots
        .push(Ok(vec![running(&harness, "half")]));

    harness.supervisor.recover().await.unwrap();
    let id = AcquisitionId::new("half").unwrap();
    harness.supervisor.advance(&id).await.unwrap();

    let adopted = harness.get(&id).await;
    assert_eq!(adopted.state, S::Downloading);
    assert_eq!(
        adopted.plan.current().unwrap().remote_id.as_deref(),
        Some("half")
    );
    assert_eq!(harness.client.submit_calls.count(), 0);
    assert_eq!(harness.resolver.resolve_calls.count(), 0);
}

#[tokio::test]
async fn a_download_the_client_lost_is_submitted_again_without_counting_as_a_failure() {
    let harness = Harness::new();
    harness.insert("lost", S::Downloading, Some("lost")).await;
    harness.resolves_to(&[("movie.mkv", 1_000)]);

    harness.supervisor.recover().await.unwrap();
    let id = AcquisitionId::new("lost").unwrap();
    assert_eq!(harness.state(&id).await, S::Queued);
    harness.supervisor.advance(&id).await.unwrap();

    let again = harness.get(&id).await;
    assert_eq!(again.state, S::Downloading);
    assert_eq!(again.plan.current().unwrap().attempts, 0);
    assert_eq!(harness.client.submit_calls.count(), 1);
}

/// A store that refuses to list without a state filter, as the SQLite store does
/// when a row holds a state this version does not know.
struct CorruptRow {
    inner: Arc<InMemoryAcquisitionRepo>,
}

#[async_trait]
impl AcquisitionRepo for CorruptRow {
    async fn insert(&self, acquisition: &Acquisition) -> Result<(), CoreError> {
        self.inner.insert(acquisition).await
    }

    async fn get(&self, id: &AcquisitionId) -> Result<Option<Acquisition>, CoreError> {
        self.inner.get(id).await
    }

    async fn save_if_state(
        &self,
        acquisition: &Acquisition,
        expected: S,
    ) -> Result<SaveOutcome, CoreError> {
        self.inner.save_if_state(acquisition, expected).await
    }

    async fn record_progress(
        &self,
        id: &AcquisitionId,
        progress: Progress,
    ) -> Result<(), CoreError> {
        self.inner.record_progress(id, progress).await
    }

    async fn list(
        &self,
        filter: &AcquisitionFilter,
        page: &PageRequest,
    ) -> Result<(Vec<Acquisition>, Option<String>), CoreError> {
        if filter.states.is_empty() {
            return Err(CoreError::permanent(
                "acquisition row bad-1 has an unknown state",
            ));
        }
        self.inner.list(filter, page).await
    }

    async fn find_active_by_locator(&self, key: &str) -> Result<Vec<Acquisition>, CoreError> {
        self.inner.find_active_by_locator(key).await
    }

    async fn delete(&self, id: &AcquisitionId) -> Result<(), CoreError> {
        self.inner.delete(id).await
    }
}

#[tokio::test]
async fn a_row_with_an_unknown_state_is_reported_and_the_rest_still_recovers() {
    let inner = Arc::new(InMemoryAcquisitionRepo::new());
    let harness = Harness::build(inner.clone(), Some(Arc::new(CorruptRow { inner })), None);
    harness.insert("fine", S::Queued, None).await;

    let report = harness.supervisor.recover().await.unwrap();

    let message = report.unreadable.expect("the unreadable row is reported");
    assert!(message.contains("bad-1"), "{message}");
    assert_eq!(report.examined, 1);
    assert_eq!(report.advanced, 1);
}

#[tokio::test]
async fn downloads_of_a_client_that_cannot_be_asked_are_left_exactly_as_they_are() {
    let harness = Harness::new();
    harness.insert("a", S::Downloading, Some("a")).await;
    harness.insert("b", S::Resolving, None).await;
    harness
        .client
        .snapshots
        .push(Err(CoreError::unavailable("the client is down")));

    let report = harness.supervisor.recover().await.unwrap();

    assert_eq!(report.skipped, 2);
    assert_eq!(report.advanced + report.followed + report.resubmitted, 0);
    let a = AcquisitionId::new("a").unwrap();
    let b = AcquisitionId::new("b").unwrap();
    assert_eq!(harness.state(&a).await, S::Downloading);
    assert_eq!(harness.state(&b).await, S::Resolving);
}

#[tokio::test]
async fn every_unfinished_row_is_found_however_many_there_are() {
    let harness = Harness::new();
    for index in 0..205 {
        harness
            .insert(&format!("row{index}"), S::Queued, None)
            .await;
    }
    harness.insert("done", S::Completed, None).await;
    let report = harness.supervisor.recover().await.unwrap();
    assert_eq!(report.examined, 205);
    assert_eq!(report.advanced, 205);
}

#[tokio::test]
async fn recovery_resubmit_staggers_unfinished_downloads() {
    let mut config = super::test_support::test_config();
    config.recovery_stagger = std::time::Duration::from_millis(500);
    let harness = Harness::with_config(config);

    let start = harness.clock.now();
    for idx in 0..4 {
        let id = format!("dl-{idx}");
        harness.insert(&id, S::Downloading, Some(&id)).await;
    }
    let report = harness.supervisor.recover().await.unwrap();
    assert_eq!(report.resubmitted, 4);

    let mut offsets = Vec::new();
    for idx in 0..4 {
        let id = AcquisitionId::new(format!("dl-{idx}")).unwrap();
        let acq = harness.get(&id).await;
        match acq.plan.current().unwrap().status {
            StepStatus::Waiting { until, .. } => offsets.push(until.millis() - start.millis()),
            ref other if acq.state == S::Queued => {
                // First item (offset 0) is immediately ticked from Waiting -> Queued.
                let _ = other;
                offsets.push(0);
            }
            ref other => panic!("unexpected state {:?} / status {:?}", acq.state, other),
        }
    }
    offsets.sort_unstable();
    assert_eq!(offsets, vec![0, 500, 1000, 1500]);
}
