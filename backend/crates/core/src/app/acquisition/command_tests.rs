//! Tests of what users ask for: cancel, remove, retry, retry placement, and the
//! races between a user and a worker.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use async_trait::async_trait;

use super::{
    NewAcquisition,
    test_support::{ENGINE, Harness, SpyClient, drain, reference, secs},
};
use crate::{
    domain::{
        CoreError, ErrorClass,
        acquisition::{Acquisition, AcquisitionState as S},
        event::{DomainEvent, Progress},
        ids::{AcquisitionId, ClientId},
        plan::StepStatus,
    },
    ports::{
        AcquisitionFilter, AcquisitionRepo, ClientCommand, ClientEvent, ClientItemState,
        DownloadClient, PageRequest, SaveOutcome,
    },
    testing::{FakeDownloadClient, InMemoryAcquisitionRepo},
};

const UNFINISHED: [S; 7] = [
    S::Queued,
    S::Resolving,
    S::Downloading,
    S::Placing,
    S::Importing,
    S::Paused,
    S::Waiting,
];

#[tokio::test]
async fn cancel_works_in_every_unfinished_state_and_cleans_up() {
    for state in UNFINISHED {
        let harness = Harness::new();
        let acquisition = harness.insert("c1", state, Some("c1")).await;
        let cancelled = harness.service.cancel(&acquisition.id).await.unwrap();
        assert_eq!(cancelled.state, S::Cancelled, "{state:?}");
        assert_eq!(
            harness.client.control_calls.calls(),
            vec![(
                reference(&acquisition.id),
                ClientCommand::Remove { delete_files: true }
            )],
            "{state:?}"
        );
        assert_eq!(harness.resolver.release_calls.count(), 1, "{state:?}");
    }
}

#[tokio::test]
async fn what_the_state_does_not_allow_is_refused_with_a_message_that_names_the_state() {
    let harness = Harness::new();
    for (state, id) in [
        (S::Completed, "done"),
        (S::Failed, "bad"),
        (S::Cancelled, "off"),
    ] {
        let acquisition = harness.insert(id, state, None).await;
        let error = harness.service.cancel(&acquisition.id).await.unwrap_err();
        assert_eq!(error.class(), &ErrorClass::Invalid);
        let word = format!("{state:?}").to_lowercase();
        assert_eq!(
            error.message(),
            format!("A download that is {word} cannot be cancelled.")
        );
        let error = harness.service.pause(&acquisition.id).await.unwrap_err();
        assert_eq!(
            error.message(),
            format!("A download that is {word} cannot be paused.")
        );
    }
    let queued = harness.insert("q", S::Queued, None).await;
    let error = harness.service.resume(&queued.id).await.unwrap_err();
    assert_eq!(
        error.message(),
        "A download that is queued cannot be resumed."
    );
    let error = harness.service.retry(&queued.id).await.unwrap_err();
    assert_eq!(
        error.message(),
        "A download that is queued cannot be retried."
    );
    let missing = AcquisitionId::new("nope").unwrap();
    assert_eq!(
        harness.service.pause(&missing).await.unwrap_err().class(),
        &ErrorClass::NotFound
    );
}

#[tokio::test]
async fn removing_a_running_download_stops_the_transfer_before_anything_is_deleted() {
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let inner = Arc::new(FakeDownloadClient::new(ClientId::new(ENGINE).unwrap()));
    let spy = SpyClient::new(inner.clone(), repo.clone());
    let harness = Harness::build(repo, None, Some(spy.clone() as Arc<dyn DownloadClient>));
    let id = harness.downloading().await.id;
    let mut events = harness.listen();

    harness.service.remove(&id).await.unwrap();

    // When the client was told to remove the job, the download was already
    // cancelled (nothing else would move it) but its row still existed.
    assert_eq!(
        *spy.state_at_remove.lock().unwrap(),
        vec![Some(S::Cancelled)]
    );
    assert_eq!(
        inner.control_calls.last().unwrap(),
        (reference(&id), ClientCommand::Remove { delete_files: true })
    );
    assert!(harness.repo.get(&id).await.unwrap().is_none());
    assert_eq!(harness.resolver.release_calls.count(), 1);
    let announced = drain(&mut events);
    assert_eq!(
        announced.last(),
        Some(&DomainEvent::AcquisitionRemoved { id: id.clone() })
    );
}

#[tokio::test]
async fn removing_a_completed_external_download_leaves_its_files_alone() {
    use crate::domain::plan::{Executor, Plan};

    let harness = Harness::new();
    let mut done = harness
        .insert("done-ext", S::Completed, Some("done-ext"))
        .await;
    done.plan = Plan::new(vec![Executor::External {
        client: ClientId::new(ENGINE).unwrap(),
    }])
    .unwrap();
    done.plan.current_mut().unwrap().remote_id = Some("done-ext".to_owned());
    harness
        .repo
        .save_if_state(&done, S::Completed)
        .await
        .unwrap();

    harness.service.remove(&done.id).await.unwrap();
    assert_eq!(harness.client.control_calls.count(), 0);
    assert!(harness.repo.get(&done.id).await.unwrap().is_none());
}

#[tokio::test]
async fn removing_a_completed_engine_download_cleans_staging_storage() {
    let harness = Harness::new();
    let done = harness
        .insert("done-eng", S::Completed, Some("done-eng"))
        .await;
    harness.service.remove(&done.id).await.unwrap();
    assert_eq!(
        harness.client.control_calls.last().unwrap(),
        (
            reference(&done.id),
            ClientCommand::Remove { delete_files: true }
        )
    );
    assert!(harness.repo.get(&done.id).await.unwrap().is_none());
}

#[tokio::test]
async fn removing_a_failed_download_without_remote_id_still_cleans_engine_staging() {
    let harness = Harness::new();
    let failed = harness.insert("bad-no-rid", S::Failed, None).await;
    harness.service.remove(&failed.id).await.unwrap();
    assert_eq!(
        harness.client.control_calls.last().unwrap(),
        (
            crate::ports::ClientRef {
                client: ClientId::new(ENGINE).unwrap(),
                remote_id: failed.id.as_str().to_owned(),
            },
            ClientCommand::Remove { delete_files: true }
        )
    );
}

#[tokio::test]
async fn removing_an_external_download_without_remote_id_falls_back_to_info_hash() {
    use crate::domain::{
        info_hash::InfoHash,
        locator::{Locator, SensitiveUrl, TorrentSource},
        plan::{Executor, Plan},
    };

    let hash = "52dac0bbaf24e54c167a07fde4b894e7e7bd5406";
    let harness = Harness::new();
    let mut resolving = harness.insert("ext-no-rid", S::Resolving, None).await;
    resolving.locator = Locator::Torrent {
        info_hash: Some(InfoHash::parse(hash).unwrap()),
        source: TorrentSource::Magnet {
            uri: SensitiveUrl::new(format!("magnet:?xt=urn:btih:{hash}")),
        },
    };
    resolving.plan = Plan::new(vec![Executor::External {
        client: ClientId::new(ENGINE).unwrap(),
    }])
    .unwrap();
    harness
        .repo
        .save_if_state(&resolving, S::Resolving)
        .await
        .unwrap();

    harness.service.remove(&resolving.id).await.unwrap();
    assert_eq!(
        harness.client.control_calls.last().unwrap(),
        (
            crate::ports::ClientRef {
                client: ClientId::new(ENGINE).unwrap(),
                remote_id: hash.to_owned(),
            },
            ClientCommand::Remove { delete_files: true }
        )
    );
}

#[tokio::test]
async fn removing_a_failed_download_removes_its_partial_files() {
    let harness = Harness::new();
    let failed = harness.insert("bad", S::Failed, Some("bad")).await;
    harness.service.remove(&failed.id).await.unwrap();
    assert_eq!(
        harness.client.control_calls.last().unwrap(),
        (
            reference(&failed.id),
            ClientCommand::Remove { delete_files: true }
        )
    );
}

#[tokio::test]
async fn a_failed_download_can_be_retried_long_afterwards() {
    let harness = Harness::new();
    let id = harness.downloading().await.id;
    harness
        .report(harness.item(
            &id,
            ClientItemState::Errored {
                message: "refused".into(),
                class: ErrorClass::Permanent,
            },
            300,
        ))
        .await;
    assert_eq!(harness.state(&id).await, S::Failed);

    // Ten minutes later (legacy: "task not found or cannot be retried").
    harness.clock.advance(secs(600));
    let retried = harness.service.retry(&id).await.unwrap();
    assert_eq!(retried.state, S::Queued);
    assert!(retried.error.is_none());
    let step = retried.plan.current().unwrap();
    assert_eq!(step.status, StepStatus::Pending);
    assert_eq!(step.attempts, 0);
    // Bytes already on disk are kept, so the job is found again by its id.
    assert_eq!(step.remote_id.as_deref(), Some(id.as_str()));

    harness.resolves_to(&[("movie.mkv", 1_000)]);
    harness.supervisor.advance(&id).await.unwrap();
    assert_eq!(harness.state(&id).await, S::Downloading);
}

#[tokio::test]
async fn a_cancelled_download_can_be_retried_too() {
    let harness = Harness::new();
    let id = harness.downloading().await.id;
    harness.service.cancel(&id).await.unwrap();
    let retried = harness.service.retry(&id).await.unwrap();
    assert_eq!(retried.state, S::Queued);
}

#[tokio::test]
async fn normal_retry_reuses_a_finished_transfer_after_placement_failed() {
    let harness = Harness::new();
    let id = harness.downloading().await.id;
    harness
        .placement
        .results
        .push(Err(CoreError::permanent("cross-device link")));
    harness
        .report(harness.item(&id, ClientItemState::Finished, 1_000))
        .await;
    harness.supervisor.advance(&id).await.unwrap();
    assert_eq!(harness.service.retry(&id).await.unwrap().state, S::Placing);
    harness.supervisor.advance(&id).await.unwrap();
    assert_eq!(harness.state(&id).await, S::Completed);
    assert_eq!(harness.client.submit_calls.count(), 1);
}

#[tokio::test]
async fn a_failed_placement_is_shown_as_the_failed_step_and_can_be_retried_alone() {
    let harness = Harness::new();
    let id = harness.downloading().await.id;
    harness.placement.results.push(Err(CoreError::permanent(
        "The library folder is not writable.",
    )));
    harness
        .report(harness.item(&id, ClientItemState::Finished, 1_000))
        .await;
    harness.supervisor.advance(&id).await.unwrap();

    let failed = harness.get(&id).await;
    assert_eq!(failed.state, S::Failed);
    assert_eq!(
        failed.plan.post().placement,
        StepStatus::Failed {
            reason: "The library folder is not writable.".into()
        }
    );
    assert_eq!(
        failed.error.as_ref().unwrap().message(),
        "The library folder is not writable."
    );
    // The download itself is done and is not repeated.
    assert_eq!(failed.plan.current().unwrap().status, StepStatus::Done);

    let retrying = harness.service.retry_placement(&id).await.unwrap();
    assert_eq!(retrying.state, S::Placing);
    assert_eq!(retrying.plan.post().placement, StepStatus::Pending);
    harness.supervisor.advance(&id).await.unwrap();
    let done = harness.get(&id).await;
    assert_eq!(done.state, S::Completed);
    assert_eq!(harness.placement.calls.count(), 2);
    assert_eq!(harness.client.submit_calls.count(), 1);
}

#[tokio::test]
async fn only_a_download_whose_placement_failed_can_retry_placement() {
    let harness = Harness::new();
    let id = harness.downloading().await.id;
    harness
        .report(harness.item(
            &id,
            ClientItemState::Errored {
                message: "refused".into(),
                class: ErrorClass::Permanent,
            },
            0,
        ))
        .await;
    let error = harness.service.retry_placement(&id).await.unwrap_err();
    assert_eq!(error.class(), &ErrorClass::Invalid);
    let running = harness.insert("run", S::Downloading, Some("run")).await;
    assert!(harness.service.retry_placement(&running.id).await.is_err());
}

#[tokio::test]
async fn resuming_after_a_pause_during_a_wait_does_not_wait_any_longer() {
    let harness = Harness::new();
    let id = harness.downloading().await.id;
    let limited = ErrorClass::RateLimited {
        retry_after: secs(60),
    };
    harness
        .report(harness.item(
            &id,
            ClientItemState::Errored {
                message: "slow down".into(),
                class: limited,
            },
            0,
        ))
        .await;
    assert_eq!(harness.state(&id).await, S::Waiting);
    harness.service.pause(&id).await.unwrap();
    assert_eq!(harness.state(&id).await, S::Paused);
    harness.service.resume(&id).await.unwrap();

    harness.resolves_to(&[("movie.mkv", 1_000)]);
    harness.supervisor.advance(&id).await.unwrap();
    assert_eq!(harness.state(&id).await, S::Downloading);
}

// ---- races ------------------------------------------------------------------

/// A store that lets a competing writer win the next save, to show what the
/// supervisor does when its compare-and-set loses.
struct RacyRepo {
    inner: Arc<InMemoryAcquisitionRepo>,
    steal_next_save: Mutex<Option<S>>,
}

#[async_trait]
impl AcquisitionRepo for RacyRepo {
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
        let stolen = self.steal_next_save.lock().unwrap().take();
        if let Some(state) = stolen {
            let current = self.inner.get(&acquisition.id).await?.unwrap();
            let mut rival = current.clone();
            rival.state = state;
            self.inner.save_if_state(&rival, current.state).await?;
        }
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
async fn when_a_user_and_a_worker_change_the_same_download_one_wins_and_the_other_looks_again() {
    let inner = Arc::new(InMemoryAcquisitionRepo::new());
    let racy = Arc::new(RacyRepo {
        inner: inner.clone(),
        steal_next_save: Mutex::new(None),
    });
    let harness = Harness::build(inner, Some(racy.clone()), None);
    let id = harness.downloading().await.id;

    // Just before the pause is saved, something else cancels the download.
    *racy.steal_next_save.lock().unwrap() = Some(S::Cancelled);
    let error = harness.service.pause(&id).await.unwrap_err();

    assert_eq!(harness.state(&id).await, S::Cancelled);
    assert_eq!(
        error.message(),
        "A download that is cancelled cannot be paused."
    );
}

#[tokio::test]
async fn a_download_that_finishes_while_it_is_being_removed_is_removed_anyway() {
    let inner = Arc::new(InMemoryAcquisitionRepo::new());
    let racy = Arc::new(RacyRepo {
        inner: inner.clone(),
        steal_next_save: Mutex::new(None),
    });
    let harness = Harness::build(inner.clone(), Some(racy.clone()), None);
    let id = harness.downloading().await.id;

    // The transfer finishes between `remove`'s load and its cancel: there is
    // nothing left to stop, and the row still goes.
    *racy.steal_next_save.lock().unwrap() = Some(S::Completed);
    harness.service.remove(&id).await.unwrap();
    assert!(inner.get(&id).await.unwrap().is_none());
}

#[tokio::test]
async fn a_pause_that_arrives_while_the_job_is_being_submitted_pauses_the_new_job() {
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let inner = Arc::new(FakeDownloadClient::new(ClientId::new(ENGINE).unwrap()));
    let spy = SpyClient::new(inner.clone(), repo.clone());
    let harness = Harness::build(repo, None, Some(spy.clone() as Arc<dyn DownloadClient>));
    harness.resolves_to(&[("movie.mkv", 1_000)]);
    let id = harness.create().await.id;

    *spy.change_on_submit.lock().unwrap() = Some(S::Paused);
    harness.supervisor.advance(&id).await.unwrap();

    assert_eq!(harness.state(&id).await, S::Paused);
    assert_eq!(
        inner.control_calls.last().unwrap(),
        (reference(&id), ClientCommand::Pause)
    );
}

#[tokio::test]
async fn a_cancel_that_arrives_while_the_job_is_being_submitted_removes_the_new_job() {
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let inner = Arc::new(FakeDownloadClient::new(ClientId::new(ENGINE).unwrap()));
    let spy = SpyClient::new(inner.clone(), repo.clone());
    let harness = Harness::build(repo, None, Some(spy.clone() as Arc<dyn DownloadClient>));
    harness.resolves_to(&[("movie.mkv", 1_000)]);
    let id = harness.create().await.id;

    *spy.change_on_submit.lock().unwrap() = Some(S::Cancelled);
    harness.supervisor.advance(&id).await.unwrap();

    assert_eq!(harness.state(&id).await, S::Cancelled);
    assert_eq!(
        inner.control_calls.last().unwrap(),
        (reference(&id), ClientCommand::Remove { delete_files: true })
    );
}

// ---- the loop ------------------------------------------------------------------

async fn eventually<F, Fut>(what: &str, mut check: F)
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    for _ in 0..400 {
        if check().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("gave up waiting for: {what}");
}

#[tokio::test]
async fn the_loop_drives_a_download_from_a_wake_up_to_completion() {
    let harness = Harness::new();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let running = tokio::spawn(harness.supervisor.clone().run(async {
        let _ = stopped.await;
    }));
    harness.resolves_to(&[("movie.mkv", 1_000)]);
    let created = harness
        .service
        .create(NewAcquisition {
            ..super::test_support::request(super::test_support::LINK)
        })
        .await
        .unwrap();
    let super::CreateOutcome::Created(created) = created else {
        panic!("expected a new acquisition");
    };
    let id = created.id.clone();
    eventually("the download starts", || async {
        harness.state(&id).await == S::Downloading
    })
    .await;
    // A second loop is refused instead of fighting the first.
    tokio::time::timeout(
        secs(2),
        harness.supervisor.clone().run(std::future::pending()),
    )
    .await
    .expect("a second run returns at once");

    // The client finishes; the event reaches the loop through its stream.
    harness.client.emit(ClientEvent::Changed(harness.item(
        &id,
        ClientItemState::Finished,
        1_000,
    )));
    eventually("the download completes", || async {
        harness.state(&id).await == S::Completed
    })
    .await;

    stop.send(()).unwrap();
    tokio::time::timeout(secs(2), running)
        .await
        .expect("the loop stops when asked")
        .unwrap();
}

#[tokio::test]
async fn retry_after_import_failure_keeps_download_and_placement() {
    let harness = Harness::new();
    let id = harness.downloading().await.id;
    harness
        .report(harness.item(&id, ClientItemState::Finished, 1_000))
        .await;
    let mut acq = harness.repo.get(&id).await.unwrap().unwrap();
    let previous = acq.state;
    acq.state = S::Failed;
    acq.plan.post_mut().placement = StepStatus::Done;
    acq.plan.post_mut().import = StepStatus::Failed {
        reason: "Target movie is not present in the embedded library.".into(),
    };
    acq.error = Some(CoreError::not_found("Target movie is missing"));
    harness.repo.save_if_state(&acq, previous).await.unwrap();
    let retried = harness.service.retry(&id).await.unwrap();
    assert_eq!(retried.state, S::Importing);
    assert!(retried.plan.download_done());
    assert_eq!(retried.plan.post().placement, StepStatus::Done);
    assert_eq!(retried.plan.post().import, StepStatus::Pending);
    assert!(retried.error.is_none());
    assert_eq!(retried.files, acq.files);
    assert_eq!(harness.client.submit_calls.count(), 1);
}

#[tokio::test]
async fn resolve_conflicts_transitions_failed_placement_and_stores_decisions() {
    use crate::domain::plan::ConflictResolution;
    use std::collections::BTreeMap;

    let harness = Harness::new();
    let id = harness.downloading().await.id;
    let mut acq = harness.repo.get(&id).await.unwrap().unwrap();
    let previous = acq.state;
    acq.state = S::Failed;
    acq.plan.current_mut().unwrap().status = StepStatus::Done;
    acq.plan.post_mut().placement = StepStatus::Failed {
        reason: "/data/media/tv/Show/S01E01.mkv already exists.".into(),
    };
    acq.error = Some(CoreError::invalid(
        "/data/media/tv/Show/S01E01.mkv already exists.",
    ));
    harness.repo.save_if_state(&acq, previous).await.unwrap();

    let mut decisions = BTreeMap::new();
    decisions.insert("movie.mkv".to_owned(), ConflictResolution::Overwrite);
    let updated = harness
        .service
        .resolve_conflicts(&id, decisions.clone())
        .await
        .unwrap();
    assert_eq!(updated.state, S::Placing);
    assert_eq!(updated.plan.post().placement, StepStatus::Pending);
    assert_eq!(updated.plan.post().conflict_resolutions, decisions);
    assert!(updated.error.is_none());

    // Completed download cannot resolve conflicts.
    let done = harness.insert("done-resolve", S::Completed, None).await;
    let err = harness
        .service
        .resolve_conflicts(&done.id, decisions)
        .await
        .unwrap_err();
    assert_eq!(err.class(), &ErrorClass::Invalid);
}

#[tokio::test]
async fn persisted_youtube_retry_cannot_resolve_or_submit() -> Result<(), CoreError> {
    let harness = Harness::new();
    let mut stored = harness.insert("stream-only-retry", S::Failed, None).await;
    stored.locator = crate::domain::locator::Locator::HostedFile {
        url: crate::domain::locator::SensitiveUrl::new("https://www.youtube.com/embed/AbC012_-xyz"),
    };
    harness.repo.save_if_state(&stored, S::Failed).await?;
    harness.service.retry(&stored.id).await?;
    harness.supervisor.advance(&stored.id).await?;
    let result = harness.get(&stored.id).await;
    assert_eq!(result.state, S::Failed);
    assert!(result.error.as_ref().is_some_and(
        |e| e.class() == &ErrorClass::Permanent && e.message().contains("StreamOnlySource")
    ));
    assert_eq!(harness.resolver.resolve_calls.count(), 0);
    assert_eq!(harness.client.submit_calls.count(), 0);
    Ok(())
}
