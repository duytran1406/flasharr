//! Tests for [`ImportService`].

use std::sync::Arc;

use crate::{
    app::{
        events::EventBus,
        import::{
            confirm::hook_channel,
            service::{ImportParts, ImportService},
        },
    },
    domain::{
        acquisition::{Acquisition, AcquisitionFile, AcquisitionState, Origin},
        ids::{AcquisitionId, ClientId, ProviderId},
        locator::{Locator, SensitiveUrl},
        media::{ExternalIds, MediaKind, MediaRef, Target},
        plan::{Executor, Plan, StepStatus, Transport},
        time::Timestamp,
    },
    ports::{AcquisitionRepo, ImportStatus, LibraryKind},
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

fn acquisition_placing(id: &str) -> Acquisition {
    let now = at(1_000);
    let mut plan = Plan::new(vec![Executor::Engine {
        client: ClientId::new("engine").unwrap(),
        resolver: ProviderId::new("fshare-1").unwrap(),
        transport: Transport::Http,
    }])
    .unwrap();
    plan.current_mut().unwrap().content_path = Some("/downloads/acq".into());
    plan.post_mut().placement = StepStatus::Done;
    Acquisition {
        id: AcquisitionId::new(id).unwrap(),
        origin: Origin::Ui,
        title: "Film".into(),
        media: Some(movie()),
        target: Some(Target::Movie),
        locator: Locator::HostedFile {
            url: SensitiveUrl::new("https://example.com/f"),
        },
        state: AcquisitionState::Placing,
        progress: None,
        files: vec![AcquisitionFile {
            name: "film.mkv".into(),
            size_bytes: Some(1_000_000),
            placed_path: Some("/media/Movies/Film (2020)/Film.mkv".into()),
            tracking: None,
        }],
        plan,
        error: None,
        created_at: now,
        updated_at: now,
        batch_id: None,
        batch_name: None,
    }
}

/// An acquisition already in `Importing`, with a ticket and a start time that
/// the service will read back — the state a restart finds.
fn acquisition_importing(id: &str, started_ms: i64) -> Acquisition {
    let mut acq = acquisition_placing(id);
    acq.state = crate::domain::acquisition::transition(
        acq.state,
        crate::domain::acquisition::AcquisitionEvent::Placed,
    )
    .unwrap();
    acq.plan.post_mut().import = StepStatus::Waiting {
        until: at(started_ms),
        reason: format!("v1:ticket-{id}:3:{started_ms}"),
    };
    acq
}

fn service(
    repo: Arc<InMemoryAcquisitionRepo>,
    libraries: Vec<Arc<FakeLibraryManager>>,
    clock: Arc<FakeClock>,
) -> ImportService {
    ImportService::new(ImportParts {
        repo,
        libraries: libraries
            .into_iter()
            .map(|library| library as Arc<dyn crate::ports::LibraryManager>)
            .collect(),
        clock,
        bus: Arc::new(EventBus::new(16, 16)),
    })
}

// ---- tests ------------------------------------------------------------------

#[tokio::test]
async fn settled_import_does_not_overwrite_cancelled_acquisition() {
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let mut acq = acquisition_importing("cancelled", 1000);
    acq.state = AcquisitionState::Cancelled;
    repo.insert(&acq).await.unwrap();
    let library = Arc::new(FakeLibraryManager::new(LibraryKind::Radarr));
    let svc = service(
        repo.clone(),
        vec![library],
        Arc::new(FakeClock::new(at(1000))),
    );
    let state = svc.settle(&acq.id, true, None).await.unwrap();
    assert_eq!(state, AcquisitionState::Cancelled);
    assert_eq!(
        repo.get(&acq.id).await.unwrap().unwrap().state,
        AcquisitionState::Cancelled
    );
}

#[tokio::test]
async fn cancelled_import_stops_polling_when_hook_wakes_it() {
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let acq = acquisition_importing("cancel-poll", 1000);
    repo.insert(&acq).await.unwrap();
    let library = Arc::new(FakeLibraryManager::new(LibraryKind::Radarr));
    let svc = Arc::new(service(
        repo.clone(),
        vec![library.clone()],
        Arc::new(FakeClock::new(at(1000))),
    ));
    let (tx, rx) = hook_channel();
    let id = acq.id.clone();
    let task = tokio::spawn(async move { svc.run(&id, Some(rx)).await });
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        while library.status_calls.count() == 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let mut cancelled = repo.get(&acq.id).await.unwrap().unwrap();
    cancelled.state = AcquisitionState::Cancelled;
    repo.save_if_state(&cancelled, AcquisitionState::Importing)
        .await
        .unwrap();
    tx.send_modify(|v| *v += 1);
    let result = tokio::time::timeout(std::time::Duration::from_millis(100), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(result, AcquisitionState::Cancelled);
    assert_eq!(library.status_calls.count(), 1);
}

#[tokio::test]
async fn ticket_store_failure_stops_confirmation_polling() {
    use crate::domain::{event::Progress, CoreError};
    use crate::ports::{AcquisitionFilter, PageRequest, SaveOutcome};
    use async_trait::async_trait;
    struct FailTicket(Arc<InMemoryAcquisitionRepo>);
    #[async_trait]
    impl AcquisitionRepo for FailTicket {
        async fn insert(&self, a: &Acquisition) -> Result<(), CoreError> {
            self.0.insert(a).await
        }
        async fn get(&self, id: &AcquisitionId) -> Result<Option<Acquisition>, CoreError> {
            self.0.get(id).await
        }
        async fn save_if_state(
            &self,
            a: &Acquisition,
            state: AcquisitionState,
        ) -> Result<SaveOutcome, CoreError> {
            if matches!(a.plan.post().import, StepStatus::Waiting { ref reason, .. } if reason.starts_with("v1:ticket-"))
            {
                return Err(CoreError::permanent("store unavailable"));
            }
            self.0.save_if_state(a, state).await
        }
        async fn record_progress(&self, id: &AcquisitionId, p: Progress) -> Result<(), CoreError> {
            self.0.record_progress(id, p).await
        }
        async fn list(
            &self,
            f: &AcquisitionFilter,
            p: &PageRequest,
        ) -> Result<(Vec<Acquisition>, Option<String>), CoreError> {
            self.0.list(f, p).await
        }
        async fn find_active_by_locator(&self, key: &str) -> Result<Vec<Acquisition>, CoreError> {
            self.0.find_active_by_locator(key).await
        }
        async fn delete(&self, id: &AcquisitionId) -> Result<(), CoreError> {
            self.0.delete(id).await
        }
    }
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let acq = acquisition_placing("ticket-store");
    repo.insert(&acq).await.unwrap();
    let library = Arc::new(FakeLibraryManager::new(LibraryKind::Radarr));
    library.statuses.push(Ok(ImportStatus::Imported));
    let svc = ImportService::new(ImportParts {
        repo: Arc::new(FailTicket(repo)),
        libraries: vec![library.clone()],
        clock: Arc::new(FakeClock::new(at(1000))),
        bus: Arc::new(EventBus::new(16, 16)),
    });
    assert!(svc.run(&acq.id, None).await.is_err());
    assert_eq!(library.status_calls.count(), 0);
}

#[tokio::test]
async fn movie_is_never_sent_to_sonarr() {
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let acq = acquisition_placing("wrong-manager");
    repo.insert(&acq).await.unwrap();
    let library = Arc::new(FakeLibraryManager::new(LibraryKind::Sonarr));
    library.statuses.push(Ok(ImportStatus::Imported));
    let svc = service(
        repo,
        vec![library.clone()],
        Arc::new(FakeClock::new(at(1000))),
    );
    assert!(svc.run(&acq.id, None).await.is_err());
    assert_eq!(library.import_calls.count(), 0);
}

#[tokio::test]
async fn imported_reaches_completed() {
    use crate::domain::acquisition::{AcquisitionFileState, AcquisitionFileTracking};
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let mut acq = acquisition_placing("a1");
    acq.files[0].tracking = Some(AcquisitionFileTracking {
        index: Some(0),
        done_bytes: 1_000_000,
        selected: true,
        ready: true,
        state: AcquisitionFileState::Downloaded,
        error: None,
        ticket: None,
        import_started_at: None,
    });
    acq.files.push(AcquisitionFile {
        name: "trailer.mkv".into(),
        placed_path: None,
        ..acq.files[0].clone()
    });
    repo.insert(&acq).await.unwrap();

    let library = Arc::new(FakeLibraryManager::new(LibraryKind::Radarr));
    library.statuses.push(Ok(ImportStatus::Imported));

    let clock = Arc::new(FakeClock::new(at(1_000)));
    let svc = service(repo.clone(), vec![library.clone()], clock);

    let state = svc.run(&acq.id, None).await.unwrap();
    assert_eq!(state, AcquisitionState::Completed);

    let stored = repo.get(&acq.id).await.unwrap().unwrap();
    assert_eq!(stored.state, AcquisitionState::Completed);
    assert_eq!(stored.error, None);
    assert_eq!(
        stored.files[0].tracking.as_ref().unwrap().state,
        AcquisitionFileState::Imported
    );
    assert_eq!(
        stored.files[1].tracking.as_ref().unwrap().state,
        AcquisitionFileState::Skipped
    );
    // request_import once, import_status once.
    assert_eq!(library.import_calls.count(), 1);
    assert!(library.status_calls.count() >= 1);
}

#[tokio::test]
async fn import_request_failure_records_error_and_preserves_placed_files() {
    for initial_state in [AcquisitionState::Placing, AcquisitionState::Importing] {
        let repo = Arc::new(InMemoryAcquisitionRepo::new());
        let mut acq = acquisition_placing("request-failed");
        acq.state = initial_state;
        if initial_state == AcquisitionState::Importing {
            acq.plan.post_mut().import = StepStatus::Waiting {
                until: at(1_000),
                reason: "v1::0:1000".into(),
            };
        }
        repo.insert(&acq).await.unwrap();
        let library = Arc::new(FakeLibraryManager::new(LibraryKind::Radarr));
        let message = "Target movie is not present in the embedded library.";
        library
            .imports
            .push(Err(crate::domain::CoreError::not_found(message)));
        let svc = service(
            repo.clone(),
            vec![library.clone()],
            Arc::new(FakeClock::new(at(1_000))),
        );

        assert_eq!(svc.run(&acq.id, None).await.unwrap_err().message(), message);
        let failed = repo.get(&acq.id).await.unwrap().unwrap();
        assert_eq!(failed.state, AcquisitionState::Failed);
        assert_eq!(failed.error.as_ref().unwrap().message(), message);
        assert_eq!(
            failed.plan.post().import,
            StepStatus::Failed {
                reason: message.into()
            }
        );
        assert_eq!(failed.plan.post().placement, StepStatus::Done);
        assert_eq!(failed.files, acq.files);
        assert_eq!(library.status_calls.count(), 0);

        // An import-only retry uses the placed files, never the transfer plan.
        let mut retry = failed.clone();
        retry.state = crate::domain::acquisition::transition(
            failed.state,
            crate::domain::acquisition::AcquisitionEvent::RetryImport,
        )
        .unwrap();
        retry.plan.post_mut().import = StepStatus::Pending;
        retry.error = None;
        repo.save_if_state(&retry, failed.state).await.unwrap();
        library.statuses.push(Ok(ImportStatus::Imported));
        assert_eq!(
            svc.run(&acq.id, None).await.unwrap(),
            AcquisitionState::Completed
        );
        assert_eq!(repo.get(&acq.id).await.unwrap().unwrap().files, acq.files);
        assert_eq!(library.import_calls.count(), 2);
    }
}

#[tokio::test]
async fn rejected_reaches_failed_with_message() {
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let acq = acquisition_placing("a2");
    repo.insert(&acq).await.unwrap();

    let library = Arc::new(FakeLibraryManager::new(LibraryKind::Radarr));
    library.statuses.push(Ok(ImportStatus::Failed {
        message: "wrong episode".into(),
    }));

    let clock = Arc::new(FakeClock::new(at(1_000)));
    let svc = service(repo.clone(), vec![library.clone()], clock);

    let state = svc.run(&acq.id, None).await.unwrap();
    assert_eq!(state, AcquisitionState::Failed);

    let stored = repo.get(&acq.id).await.unwrap().unwrap();
    assert_eq!(stored.state, AcquisitionState::Failed);
    let err = stored.error.as_ref().expect("rejection stored");
    assert!(err.message().contains("wrong episode"));
}

#[tokio::test]
async fn timeout_reaches_failed() {
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let acq = acquisition_importing("a3", 0);
    repo.insert(&acq).await.unwrap();

    let library = Arc::new(FakeLibraryManager::new(LibraryKind::Radarr));
    library.statuses.set_default(Ok(ImportStatus::Pending));

    // Started at 0, now is 1 ms past the 600 s deadline.
    let clock = Arc::new(FakeClock::new(at(600_001)));
    let svc = service(repo.clone(), vec![library.clone()], clock);

    let state = svc.run(&acq.id, None).await.unwrap();
    assert_eq!(state, AcquisitionState::Failed);

    let stored = repo.get(&acq.id).await.unwrap().unwrap();
    let err = stored.error.as_ref().expect("timeout error stored");
    assert!(err.message().contains("600"));
}

#[tokio::test]
async fn a_placing_acquisition_gets_a_fresh_deadline() {
    // Placement just finished, so the clock starts now, not at whatever the
    // previous run left behind. One Pending then Imported on the next poll.
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let acq = acquisition_placing("a6");
    repo.insert(&acq).await.unwrap();

    let library = Arc::new(FakeLibraryManager::new(LibraryKind::Radarr));
    library.statuses.push(Ok(ImportStatus::Imported));
    let clock = Arc::new(FakeClock::new(at(1_000)));
    let svc = service(repo.clone(), vec![library.clone()], clock);

    assert_eq!(
        svc.run(&acq.id, None).await.unwrap(),
        AcquisitionState::Completed
    );
}

#[tokio::test]
async fn restart_reuses_stored_ticket_no_second_request_import() {
    // A restart finds the acquisition in Importing with a ticket already stored.
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let acq = acquisition_importing("a4", 1_000);
    repo.insert(&acq).await.unwrap();

    let library = Arc::new(FakeLibraryManager::new(LibraryKind::Radarr));
    library.statuses.push(Ok(ImportStatus::Imported));

    let clock = Arc::new(FakeClock::new(at(2_000)));
    let svc = service(repo.clone(), vec![library.clone()], clock);

    let state = svc.run(&acq.id, None).await.unwrap();
    assert_eq!(state, AcquisitionState::Completed);

    // No second request_import.
    assert_eq!(
        library.import_calls.count(),
        0,
        "restart must not call request_import"
    );
    // A status check was made on the restored ticket.
    let last_ticket = library.status_calls.last().unwrap();
    assert_eq!(last_ticket.0, "ticket-a4");
}

#[tokio::test]
async fn hook_speeds_up_confirmation() {
    // Arrange: Pending, then Imported. The hook fires before the timer so the
    // second poll arrives faster than 8 seconds.
    let repo = Arc::new(InMemoryAcquisitionRepo::new());
    let acq = acquisition_placing("a5");
    repo.insert(&acq).await.unwrap();

    let library = Arc::new(FakeLibraryManager::new(LibraryKind::Radarr));
    library.statuses.push(Ok(ImportStatus::Pending));
    library.statuses.push(Ok(ImportStatus::Imported));

    let clock = Arc::new(FakeClock::new(at(1_000)));
    let (tx, rx) = hook_channel();

    // Fire the hook shortly after the service starts its first wait.
    let hook_task = {
        let tx = tx.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            let _ = tx.send(1);
        })
    };

    let svc = service(repo.clone(), vec![library.clone()], clock);
    let state = svc.run(&acq.id, Some(rx)).await.unwrap();
    hook_task.await.unwrap();

    assert_eq!(state, AcquisitionState::Completed);
    // Pending then Imported: two polls.
    assert_eq!(library.status_calls.count(), 2);
}
