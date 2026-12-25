//! Tests of the supervisor's main flow, against the fakes: the happy path, pause
//! and resume, retries and waits, failures by class, the next plan step, progress.

use std::sync::Arc;

use super::test_support::{drain, links, reference, secs, Harness, ENGINE, RESOLVER};
use crate::{
    domain::{
        acquisition::{AcquisitionFile, AcquisitionState as S},
        event::DomainEvent,
        ids::{ClientId, ProviderId},
        plan::{Executor, Plan, StepStatus, Transport},
        CoreError, ErrorClass,
    },
    ports::{
        AcquisitionRepo, ClientCommand, ClientEvent, ClientItemState, ClientRef, JobPayload,
        ResolveOutcome,
    },
    testing::FakeDownloadClient,
};

fn errored(class: ErrorClass) -> ClientItemState {
    ClientItemState::Errored {
        message: "the client gave up".to_owned(),
        class,
    }
}

#[tokio::test]
async fn a_hosted_file_goes_from_queued_to_completed() {
    let harness = Harness::new();
    harness.resolves_to(&[("Movie.2010.mkv", 1_000)]);
    let created = harness.create().await;
    let id = created.id.clone();
    let mut events = harness.listen();

    harness.supervisor.advance(&id).await.unwrap();
    let downloading = harness.get(&id).await;
    assert_eq!(downloading.state, S::Downloading);
    // The title is the file name once the host has said it.
    assert_eq!(downloading.title, "Movie.2010.mkv");
    assert_eq!(
        downloading.files,
        vec![AcquisitionFile {
            name: "Movie.2010.mkv".into(),
            size_bytes: Some(1_000),
            placed_path: None,
            tracking: None,
        }]
    );
    let step = downloading.plan.current().unwrap();
    assert_eq!(step.status, StepStatus::Running);
    assert_eq!(step.remote_id.as_deref(), Some(id.as_str()));
    let job = harness.client.submit_calls.last().unwrap();
    assert_eq!(job.folder, id.as_str());
    assert_eq!(job.label, "flasharr");
    assert_eq!(job.resolver, Some(ProviderId::new(RESOLVER).unwrap()));
    assert!(matches!(&job.payload, JobPayload::Links(l) if l[0].file_name == "Movie.2010.mkv"));
    assert_eq!(harness.resolver.resolve_calls.count(), 1);

    harness
        .report(harness.item(&id, ClientItemState::Finished, 1_000))
        .await;
    assert_eq!(harness.state(&id).await, S::Placing);
    harness.supervisor.advance(&id).await.unwrap();

    let done = harness.get(&id).await;
    assert_eq!(done.state, S::Completed);
    assert_eq!(done.plan.post().placement, StepStatus::Done);
    assert_eq!(done.progress.unwrap().done_bytes, 1_000);
    assert_eq!(
        harness.placement.calls.calls(),
        vec![(id.clone(), format!("/downloads/{id}"))]
    );
    // The finished job is removed from the client without touching the files,
    // and anything the resolver made remotely is released.
    assert_eq!(
        harness.client.control_calls.last().unwrap(),
        (
            reference(&id),
            ClientCommand::Remove {
                delete_files: false
            }
        )
    );
    assert_eq!(harness.resolver.release_calls.count(), 1);

    let mut states: Vec<S> = drain(&mut events)
        .into_iter()
        .filter_map(|event| match event {
            DomainEvent::AcquisitionChanged { state, .. } => Some(state),
            _ => None,
        })
        .collect();
    states.dedup();
    assert_eq!(
        states,
        vec![S::Resolving, S::Downloading, S::Placing, S::Completed]
    );
}

#[tokio::test]
async fn pause_stops_the_job_and_resume_resolves_again_and_continues() {
    let harness = Harness::new();
    let id = harness.downloading().await.id;

    let paused = harness.service.pause(&id).await.unwrap();
    assert_eq!(paused.state, S::Paused);
    assert_eq!(
        harness.client.control_calls.last().unwrap(),
        (reference(&id), ClientCommand::Pause)
    );
    // The job keeps running for a moment; the report is answered with another pause.
    harness
        .report(harness.item(&id, ClientItemState::Downloading, 200))
        .await;
    assert_eq!(harness.state(&id).await, S::Paused);
    assert_eq!(
        harness.client.control_calls.last().unwrap(),
        (reference(&id), ClientCommand::Pause)
    );

    let queued = harness.service.resume(&id).await.unwrap();
    assert_eq!(queued.state, S::Queued);
    harness.resolves_to(&[("movie.mkv", 1_000)]);
    harness.supervisor.advance(&id).await.unwrap();
    assert_eq!(harness.state(&id).await, S::Downloading);
    // Links were resolved again, and the existing job was told to continue.
    assert_eq!(harness.resolver.resolve_calls.count(), 2);
    assert_eq!(
        harness.client.control_calls.last().unwrap(),
        (reference(&id), ClientCommand::Resume)
    );
}

#[tokio::test]
async fn a_job_that_finished_while_paused_is_noticed_on_resume() {
    let harness = Harness::new();
    let id = harness.downloading().await.id;
    harness.service.pause(&id).await.unwrap();
    // Its "finished" event arrives while the download is paused and is not acted on.
    harness
        .report(harness.item(&id, ClientItemState::Finished, 1_000))
        .await;
    assert_eq!(harness.state(&id).await, S::Paused);

    harness.service.resume(&id).await.unwrap();
    harness.resolves_to(&[("movie.mkv", 1_000)]);
    harness.client.snapshots.push(Ok(vec![harness.item(
        &id,
        ClientItemState::Finished,
        1_000,
    )]));
    harness.supervisor.advance(&id).await.unwrap();
    assert_eq!(harness.state(&id).await, S::Placing);
}

#[tokio::test]
async fn a_rate_limit_waits_as_asked_and_then_starts_again() {
    let harness = Harness::new();
    let id = harness.downloading().await.id;
    let limited = ErrorClass::RateLimited {
        retry_after: secs(15),
    };
    harness
        .report(harness.item(&id, errored(limited), 400))
        .await;

    let waiting = harness.get(&id).await;
    assert_eq!(waiting.state, S::Waiting);
    assert_eq!(waiting.progress.unwrap().done_bytes, 400);
    assert_eq!(
        waiting.error.as_ref().unwrap().message(),
        "the client gave up"
    );
    let step = waiting.plan.current().unwrap();
    assert_eq!(step.attempts, 1);
    assert!(
        matches!(&step.status, StepStatus::Waiting { reason, .. } if reason == "the client gave up")
    );

    harness.supervisor.tick().await.unwrap();
    assert_eq!(harness.state(&id).await, S::Waiting);
    harness.clock.advance(secs(16));
    harness.supervisor.tick().await.unwrap();
    assert_eq!(harness.state(&id).await, S::Queued);

    harness.resolves_to(&[("movie.mkv", 1_000)]);
    harness.supervisor.advance(&id).await.unwrap();
    assert_eq!(harness.state(&id).await, S::Downloading);
    assert_eq!(harness.client.submit_calls.count(), 2);
}

#[tokio::test]
async fn transient_failures_wait_longer_each_time_and_then_the_download_fails() {
    let harness = Harness::new();
    let id = harness.downloading().await.id;
    for (round, delay) in [(1_u32, 10_u64), (2, 20)] {
        harness
            .report(harness.item(&id, errored(ErrorClass::Transient), 0))
            .await;
        let waiting = harness.get(&id).await;
        assert_eq!(waiting.state, S::Waiting, "round {round}");
        assert_eq!(waiting.plan.current().unwrap().attempts, round);
        harness.clock.advance(secs(delay - 1));
        harness.supervisor.tick().await.unwrap();
        assert_eq!(
            harness.state(&id).await,
            S::Waiting,
            "not due yet in round {round}"
        );
        harness.clock.advance(secs(2));
        harness.supervisor.tick().await.unwrap();
        harness.resolves_to(&[("movie.mkv", 1_000)]);
        harness.supervisor.advance(&id).await.unwrap();
        assert_eq!(harness.state(&id).await, S::Downloading);
    }
    harness
        .report(harness.item(&id, errored(ErrorClass::Transient), 0))
        .await;
    let failed = harness.get(&id).await;
    assert_eq!(failed.state, S::Failed);
    assert_eq!(failed.error.unwrap().class(), &ErrorClass::Transient);
    assert!(matches!(
        failed.plan.current().unwrap().status,
        StepStatus::Failed { .. }
    ));
}

#[tokio::test]
async fn failures_are_forgotten_once_bytes_move_again() {
    let harness = Harness::new();
    let id = harness.downloading().await.id;
    harness
        .report(harness.item(&id, errored(ErrorClass::Transient), 400))
        .await;
    harness.clock.advance(secs(11));
    harness.supervisor.tick().await.unwrap();
    harness.resolves_to(&[("movie.mkv", 1_000)]);
    harness.supervisor.advance(&id).await.unwrap();
    assert_eq!(harness.get(&id).await.plan.current().unwrap().attempts, 1);

    // The job resumes where it stopped: no new bytes yet, the count stays.
    harness
        .report(harness.item(&id, ClientItemState::Downloading, 400))
        .await;
    assert_eq!(harness.get(&id).await.plan.current().unwrap().attempts, 1);
    harness
        .report(harness.item(&id, ClientItemState::Downloading, 500))
        .await;
    assert_eq!(harness.get(&id).await.plan.current().unwrap().attempts, 0);
}

#[tokio::test]
async fn a_resolver_that_fails_twice_and_then_works_completes_the_download() {
    let harness = Harness::new();
    harness
        .resolver
        .resolves
        .push(Err(CoreError::transient("host busy")));
    harness
        .resolver
        .resolves
        .push(Err(CoreError::transient("host busy")));
    harness.resolves_to(&[("movie.mkv", 1_000)]);
    let id = harness.create().await.id;

    for (wait, attempts) in [(11, 1), (21, 2)] {
        harness.supervisor.advance(&id).await.unwrap();
        let waiting = harness.get(&id).await;
        assert_eq!(waiting.state, S::Waiting);
        assert_eq!(waiting.plan.current().unwrap().attempts, attempts);
        harness.clock.advance(secs(wait));
        harness.supervisor.tick().await.unwrap();
    }
    harness.supervisor.advance(&id).await.unwrap();
    assert_eq!(harness.state(&id).await, S::Downloading);
    harness
        .report(harness.item(&id, ClientItemState::Finished, 1_000))
        .await;
    harness.supervisor.advance(&id).await.unwrap();
    assert_eq!(harness.state(&id).await, S::Completed);
    assert_eq!(harness.resolver.resolve_calls.count(), 3);
}

#[tokio::test]
async fn a_host_that_is_still_preparing_is_asked_again_without_failing() {
    let harness = Harness::new();
    for _ in 0..2 {
        harness.resolver.resolves.push(Ok(ResolveOutcome::Pending {
            retry_after: secs(3),
        }));
    }
    harness.resolves_to(&[("movie.mkv", 1_000)]);
    let id = harness.create().await.id;

    harness.supervisor.advance(&id).await.unwrap();
    assert_eq!(harness.state(&id).await, S::Resolving);
    // Asking too early does nothing.
    harness.supervisor.advance(&id).await.unwrap();
    assert_eq!(harness.resolver.resolve_calls.count(), 1);

    for expected_calls in [2, 3] {
        harness.clock.advance(secs(4));
        harness.supervisor.tick().await.unwrap();
        harness.supervisor.advance(&id).await.unwrap();
        assert_eq!(harness.resolver.resolve_calls.count(), expected_calls);
    }
    assert_eq!(harness.state(&id).await, S::Downloading);
}

#[tokio::test]
async fn each_error_class_that_cannot_be_retried_fails_the_download() {
    let causes = [
        CoreError::auth("The password was refused."),
        CoreError::not_found("The file was deleted."),
        CoreError::invalid("That link is malformed."),
        CoreError::permanent("The host refused."),
        CoreError::unavailable("Not cached."),
    ];
    for cause in causes {
        let harness = Harness::new();
        harness.resolver.resolves.push(Err(cause.clone()));
        let id = harness.create().await.id;
        harness.supervisor.advance(&id).await.unwrap();
        let failed = harness.get(&id).await;
        assert_eq!(failed.state, S::Failed, "{cause}");
        assert_eq!(failed.error.as_ref(), Some(&cause));
        assert_eq!(
            failed.plan.current().unwrap().status,
            StepStatus::Failed {
                reason: cause.message().to_owned()
            }
        );
    }
}

#[tokio::test]
async fn refused_credentials_mark_the_provider_unhealthy_at_once() {
    let harness = Harness::new();
    harness
        .resolver
        .resolves
        .push(Err(CoreError::auth("Wrong password.")));
    let id = harness.create().await.id;
    let mut events = harness.listen();
    harness.supervisor.advance(&id).await.unwrap();
    assert!(
        drain(&mut events).contains(&DomainEvent::ProviderStatusChanged {
            instance: RESOLVER.to_owned(),
            healthy: false,
            message: "Wrong password.".to_owned(),
        })
    );
}

#[tokio::test]
async fn a_deleted_account_fails_the_download_with_a_clear_message() {
    let harness = Harness::new();
    let id = harness.create().await.id;
    harness.providers.set_resolvers(Vec::new());
    harness.supervisor.advance(&id).await.unwrap();
    let failed = harness.get(&id).await;
    assert_eq!(failed.state, S::Failed);
    assert!(failed
        .error
        .unwrap()
        .message()
        .contains("no longer available"));
}

#[tokio::test]
async fn a_native_torrent_step_needs_no_link_resolver() {
    let harness = Harness::new();
    let id = harness.create().await.id;
    let mut stored = harness.get(&id).await;
    stored.locator = crate::domain::locator::Locator::Torrent {
        info_hash: None,
        source: crate::domain::locator::TorrentSource::Magnet {
            uri: crate::domain::locator::SensitiveUrl::new("magnet:?xt=urn:btih:abc"),
        },
    };
    stored.plan = Plan::new(vec![Executor::Engine {
        client: ClientId::new(ENGINE).unwrap(),
        resolver: ProviderId::new("engine").unwrap(),
        transport: Transport::NativeTorrent,
    }])
    .unwrap();
    harness
        .repo
        .save_if_state(&stored, S::Queued)
        .await
        .unwrap();
    // No resolver will answer; the native step must go straight to the client.
    harness.providers.set_resolvers(Vec::new());

    harness.supervisor.advance(&id).await.unwrap();

    let after = harness.get(&id).await;
    assert_eq!(after.state, S::Downloading);
    assert_eq!(harness.resolver.resolve_calls.count(), 0);
    assert_eq!(harness.client.submit_calls.count(), 1);
    assert!(matches!(
        harness.client.submit_calls.last().unwrap().payload,
        JobPayload::Torrent(_)
    ));
}

#[tokio::test]
async fn an_unavailable_step_hands_over_to_the_next_one_and_releases_the_remote_item() {
    let harness = Harness::new();
    let second = Arc::new(FakeDownloadClient::new(ClientId::new("client-2").unwrap()));
    harness.providers.set_clients(vec![
        harness.client.clone() as Arc<dyn crate::ports::DownloadClient>,
        second.clone(),
    ]);
    let id = harness.create().await.id;
    let mut stored = harness.get(&id).await;
    stored.plan = Plan::new(vec![
        Executor::Engine {
            client: ClientId::new(ENGINE).unwrap(),
            resolver: ProviderId::new(RESOLVER).unwrap(),
            transport: Transport::Http,
        },
        Executor::External {
            client: ClientId::new("client-2").unwrap(),
        },
    ])
    .unwrap();
    stored
        .files
        .push(crate::domain::acquisition::AcquisitionFile {
            name: "old.mkv".into(),
            size_bytes: Some(10),
            placed_path: None,
            tracking: None,
        });
    harness
        .repo
        .save_if_state(&stored, S::Queued)
        .await
        .unwrap();
    harness
        .resolver
        .resolves
        .push(Err(CoreError::unavailable("Not cached.")));

    harness.supervisor.advance(&id).await.unwrap();

    let after = harness.get(&id).await;
    assert_eq!(after.state, S::Downloading);
    assert_eq!(after.plan.current_index(), 1);
    assert!(after.files.is_empty());
    assert_eq!(
        after.plan.steps()[0].status,
        StepStatus::Failed {
            reason: "Not cached.".to_owned()
        }
    );
    assert_eq!(harness.resolver.release_calls.count(), 1);
    assert_eq!(second.submit_calls.count(), 1);
    assert!(matches!(
        second.submit_calls.last().unwrap().payload,
        JobPayload::Torrent(_)
    ));
    assert_eq!(
        after.plan.current().unwrap().remote_id.as_deref(),
        Some(id.as_str())
    );
}

#[tokio::test]
async fn torrent_resolver_auth_advances_and_reports_unhealthy() {
    let harness = Harness::new();
    let second = Arc::new(FakeDownloadClient::new(ClientId::new("client-2").unwrap()));
    harness
        .providers
        .set_clients(vec![harness.client.clone(), second.clone()]);
    let id = harness.create().await.id;
    let mut stored = harness.get(&id).await;
    stored.locator = crate::domain::locator::Locator::Torrent {
        info_hash: None,
        source: crate::domain::locator::TorrentSource::Magnet {
            uri: crate::domain::locator::SensitiveUrl::new(
                "magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef01",
            ),
        },
    };
    stored.plan = Plan::new(vec![
        Executor::Engine {
            client: ClientId::new(ENGINE).unwrap(),
            resolver: ProviderId::new(RESOLVER).unwrap(),
            transport: Transport::Http,
        },
        Executor::External {
            client: ClientId::new("client-2").unwrap(),
        },
    ])
    .unwrap();
    harness
        .repo
        .save_if_state(&stored, S::Queued)
        .await
        .unwrap();
    let mut events = harness.listen();
    harness
        .resolver
        .resolves
        .push(Err(CoreError::auth("Credentials refused.")));
    harness.supervisor.advance(&id).await.unwrap();
    let after = harness.get(&id).await;
    assert_eq!(after.state, S::Downloading);
    assert_eq!(after.plan.current_index(), 1);
    assert_eq!(after.plan.fallback_reason(), Some("Credentials refused."));
    assert_eq!(harness.resolver.release_calls.count(), 1);
    assert_eq!(second.submit_calls.count(), 1);
    assert!(drain(&mut events).iter().any(|event| matches!(event,
        DomainEvent::ProviderStatusChanged { instance, healthy: false, .. } if instance == RESOLVER
    )));
}

#[tokio::test]
async fn torrent_resolver_auth_without_fallback_fails_and_reports_unhealthy() {
    let harness = Harness::new();
    let id = harness.create().await.id;
    let mut stored = harness.get(&id).await;
    stored.locator = crate::domain::locator::Locator::Torrent {
        info_hash: None,
        source: crate::domain::locator::TorrentSource::Magnet {
            uri: crate::domain::locator::SensitiveUrl::new(
                "magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef01",
            ),
        },
    };
    harness
        .repo
        .save_if_state(&stored, S::Queued)
        .await
        .unwrap();
    let mut events = harness.listen();
    harness
        .resolver
        .resolves
        .push(Err(CoreError::auth("Credentials refused.")));
    harness.supervisor.advance(&id).await.unwrap();
    let after = harness.get(&id).await;
    assert_eq!(after.state, S::Failed);
    assert_eq!(after.plan.current_index(), 0);
    assert_eq!(harness.client.submit_calls.count(), 0);
    assert!(drain(&mut events).iter().any(|event| matches!(event,
        DomainEvent::ProviderStatusChanged { instance, healthy: false, .. } if instance == RESOLVER
    )));
}

#[tokio::test]
async fn old_client_events_cannot_finish_a_fallback_step() {
    let harness = Harness::new();
    let id = harness.downloading().await.id;
    let mut stored = harness.get(&id).await;
    let mut plan = Plan::new(vec![
        Executor::Engine {
            client: ClientId::new("old-client").unwrap(),
            resolver: ProviderId::new(RESOLVER).unwrap(),
            transport: Transport::Http,
        },
        Executor::External {
            client: ClientId::new(ENGINE).unwrap(),
        },
    ])
    .unwrap();
    assert!(plan.advance("unavailable"));
    plan.current_mut().unwrap().remote_id = Some(id.to_string());
    stored.plan = plan;
    harness
        .repo
        .save_if_state(&stored, S::Downloading)
        .await
        .unwrap();
    let mut stale = harness.item(&id, ClientItemState::Finished, 1_000);
    stale.reference.client = ClientId::new("old-client").unwrap();
    harness.report(stale).await;
    assert_eq!(harness.state(&id).await, S::Downloading);
}

#[tokio::test]
async fn progress_is_published_without_ever_going_back_and_stored_on_a_timer() {
    let harness = Harness::new();
    let id = harness.downloading().await.id;
    let mut events = harness.listen();

    for done in [200, 500, 300, 500, 600] {
        harness
            .report(harness.item(&id, ClientItemState::Downloading, done))
            .await;
    }
    let seen: Vec<u64> = drain(&mut events)
        .into_iter()
        .filter_map(|event| match event {
            DomainEvent::AcquisitionChanged {
                progress: Some(progress),
                ..
            } => Some(progress.done_bytes),
            _ => None,
        })
        .collect();
    // 300 is below what was already seen and nothing else changed: not news.
    assert_eq!(seen, vec![200, 500, 600]);
    assert!(seen.windows(2).all(|pair| pair[0] <= pair[1]));

    // Written to the store at most every few seconds, and never older than that.
    assert_eq!(harness.repo.progress(&id), None);
    harness.supervisor.tick().await.unwrap();
    assert_eq!(harness.repo.progress(&id), None);
    harness.clock.advance(secs(4));
    harness.supervisor.tick().await.unwrap();
    assert_eq!(harness.repo.progress(&id).unwrap().done_bytes, 600);
}

#[tokio::test]
async fn a_client_that_pauses_a_running_download_is_told_to_continue() {
    let harness = Harness::new();
    let id = harness.downloading().await.id;
    harness
        .report(harness.item(&id, ClientItemState::Paused, 100))
        .await;
    assert_eq!(harness.state(&id).await, S::Downloading);
    assert_eq!(
        harness.client.control_calls.last().unwrap(),
        (reference(&id), ClientCommand::Resume)
    );
}

#[tokio::test]
async fn reports_about_jobs_we_do_not_know_are_ignored() {
    let harness = Harness::new();
    let stranger = crate::domain::ids::AcquisitionId::new("not-ours").unwrap();
    harness
        .report(harness.item(&stranger, ClientItemState::Downloading, 5))
        .await;
    let mut unnamed = harness.item(&stranger, ClientItemState::Downloading, 5);
    unnamed.acquisition = None;
    harness.report(unnamed).await;
    harness
        .supervisor
        .on_client_event(ClientEvent::Removed(ClientRef {
            client: ClientId::new(ENGINE).unwrap(),
            remote_id: "x".into(),
        }))
        .await
        .unwrap();
    harness
        .supervisor
        .on_client_event(ClientEvent::Health {
            healthy: false,
            message: "down".into(),
        })
        .await
        .unwrap();
    assert_eq!(harness.client.control_calls.count(), 0);
}

#[tokio::test]
async fn placement_completes_when_no_library_manager_is_configured() {
    let harness = Harness::new();
    let placing = harness.insert("no-manager", S::Placing, Some("job")).await;
    harness
        .placement
        .results
        .push(Ok(crate::app::acquisition::PlacementOutcome {
            import_needed: true,
            files: vec![],
        }));
    harness.supervisor.advance(&placing.id).await.unwrap();
    assert_eq!(harness.state(&placing.id).await, S::Completed);
}

#[tokio::test]
async fn waiting_for_imports_never_holds_a_download_slot() {
    // Three downloads are finished and waiting for their import (legacy bug
    // B-ACQ-05: they blocked the three workers for up to ten minutes).
    let harness = Harness::new();
    for index in 0..3 {
        harness
            .insert(&format!("imp{index}"), S::Importing, Some("job"))
            .await;
    }
    harness.resolves_to(&[("fourth.mkv", 10)]);
    let fourth = harness
        .create_for("https://host.example/file/FOURTH")
        .await
        .id;
    tokio::time::timeout(secs(1), harness.supervisor.advance(&fourth))
        .await
        .expect("the fourth download must not wait for the imports")
        .unwrap();
    assert_eq!(harness.state(&fourth).await, S::Downloading);
}

#[tokio::test]
async fn a_finished_download_without_a_known_folder_fails_in_placement() {
    let harness = Harness::new();
    let placing = harness.insert("p1", S::Placing, Some("p1")).await;
    let mut stored = harness.get(&placing.id).await;
    stored.plan.current_mut().unwrap().content_path = None;
    harness
        .repo
        .save_if_state(&stored, S::Placing)
        .await
        .unwrap();
    harness.supervisor.advance(&placing.id).await.unwrap();
    let failed = harness.get(&placing.id).await;
    assert_eq!(failed.state, S::Failed);
    assert!(matches!(
        failed.plan.post().placement,
        StepStatus::Failed { .. }
    ));
    assert_eq!(harness.placement.calls.count(), 0);
}

#[test]
fn the_helpers_build_what_the_tests_expect() {
    let built = links(&[("a.mkv", 1), ("b.mkv", 2)]);
    assert_eq!(built.len(), 2);
    assert_eq!(built[1].size_bytes, Some(2));
}

#[tokio::test]
async fn rate_limited_retries_stagger_with_jitter() {
    let mut config = super::test_support::test_config();
    config.retry_jitter_max = secs(15);
    let harness = Harness::with_config(config);

    let now = crate::ports::Clock::now(harness.clock.as_ref());
    let mut untils = std::collections::BTreeSet::new();
    for idx in 0..5 {
        let id = format!("rl-{idx}");
        let acq = harness.insert(&id, S::Downloading, Some(&id)).await;
        let limited = ErrorClass::RateLimited {
            retry_after: secs(60),
        };
        harness
            .report(harness.item(&acq.id, errored(limited), 0))
            .await;
        let saved = harness.get(&acq.id).await;
        assert_eq!(saved.state, S::Waiting);
        let StepStatus::Waiting { until, .. } = saved.plan.current().unwrap().status else {
            panic!("expected Waiting status");
        };
        let delta_ms = until.millis() - now.millis();
        assert!(
            (60_000..=75_000).contains(&delta_ms),
            "expected [60s, 75s], got {delta_ms}ms"
        );
        untils.insert(until.millis());
    }
    assert!(
        untils.len() > 1,
        "expected distinct jittered retry times, got {untils:?}"
    );
}

#[tokio::test]
async fn resolve_concurrency_caps_simultaneous_resolver_calls() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CountingResolver {
        active: Arc<AtomicUsize>,
        max_active: Arc<AtomicUsize>,
    }

    #[async_trait::async_trait]
    impl crate::ports::LinkResolver for CountingResolver {
        fn id(&self) -> ProviderId {
            ProviderId::new(RESOLVER).unwrap()
        }

        fn handles(&self, _locator: &crate::domain::locator::Locator) -> bool {
            true
        }

        async fn resolve(
            &self,
            _locator: &crate::domain::locator::Locator,
        ) -> Result<ResolveOutcome, CoreError> {
            let now = self.active.fetch_add(1, Ordering::SeqCst) + 1;
            self.max_active.fetch_max(now, Ordering::SeqCst);
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
            self.active.fetch_sub(1, Ordering::SeqCst);
            Ok(ResolveOutcome::Ready(links(&[("movie.mkv", 1_000)])))
        }

        async fn refresh(
            &self,
            _link: &crate::ports::DirectLink,
        ) -> Result<crate::ports::DirectLink, CoreError> {
            Err(CoreError::unavailable("unused"))
        }

        async fn release(&self, _locator: &crate::domain::locator::Locator) -> Result<(), CoreError> {
            Ok(())
        }
    }

    let mut config = super::test_support::test_config();
    config.resolve_concurrency = 1;
    let active = Arc::new(AtomicUsize::new(0));
    let max_active = Arc::new(AtomicUsize::new(0));
    let resolver: Arc<dyn crate::ports::LinkResolver> = Arc::new(CountingResolver {
        active: Arc::clone(&active),
        max_active: Arc::clone(&max_active),
    });
    let harness = Harness::with_config_and_resolver(config, resolver);

    let mut ids = Vec::new();
    for idx in 0..3 {
        let created = harness
            .create_for(&format!("https://host.example/file/CONC{idx}"))
            .await;
        ids.push(created.id);
    }

    let futs: Vec<_> = ids.iter().map(|id| harness.supervisor.advance(id)).collect();
    for res in futures_util::future::join_all(futs).await {
        res.unwrap();
    }
    assert_eq!(max_active.load(Ordering::SeqCst), 1);
}
