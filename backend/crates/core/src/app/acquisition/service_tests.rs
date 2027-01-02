//! Tests of creating acquisitions: the duplicate rules, planning, validation.

use std::sync::Arc;

use super::{
    AcquisitionService, CreateOutcome, NewAcquisition, PipelineParts, Supervisor,
    TorrentLocatorResolver,
    test_support::{ENGINE, Harness, LINK, RESOLVER, drain, request, test_config},
};
use crate::{
    domain::{
        CoreError, ErrorClass,
        acquisition::{AcquisitionState, Origin},
        event::DomainEvent,
        ids::{ClientId, ProviderId},
        info_hash::InfoHash,
        locator::{Locator, SensitiveUrl, TorrentSource},
        plan::Executor,
    },
    ports::{AcquisitionFilter, AcquisitionRepo, LinkResolver},
    testing::{FakeLinkResolver, FixedProviders, SequentialIds},
};

#[tokio::test]
async fn a_new_link_is_stored_queued_with_a_plan_and_announced() {
    let harness = Harness::new();
    let mut events = harness.listen();
    let created = harness.create().await;

    assert_eq!(created.state, AcquisitionState::Queued);
    assert_eq!(created.origin, Origin::Ui);
    assert_eq!(created.title, "File from host.example");
    assert_eq!(
        created.plan.current().unwrap().executor,
        Executor::Engine {
            client: ClientId::new(ENGINE).unwrap(),
            resolver: ProviderId::new(RESOLVER).unwrap(),
            transport: crate::domain::plan::Transport::Http,
        }
    );
    assert_eq!(harness.get(&created.id).await, created);
    assert_eq!(
        drain(&mut events),
        vec![DomainEvent::AcquisitionChanged {
            id: created.id.clone(),
            state: AcquisitionState::Queued,
            progress: None,
            step_index: 0,
            step_total: 1,
            files: Vec::new(),
            fallback_reason: None,
        }]
    );
}

#[tokio::test]
async fn a_given_title_is_kept_and_trimmed() {
    let harness = Harness::new();
    let outcome = harness
        .service
        .create(NewAcquisition {
            title: Some("  My film  ".into()),
            ..request(LINK)
        })
        .await
        .unwrap();
    let CreateOutcome::Created(created) = outcome else {
        panic!("expected a new acquisition");
    };
    assert_eq!(created.title, "My film");
}

#[tokio::test]
async fn asking_again_for_something_unfinished_returns_the_existing_acquisition() {
    let harness = Harness::new();
    let first = harness.create().await;
    for state in [
        AcquisitionState::Queued,
        AcquisitionState::Downloading,
        AcquisitionState::Paused,
        AcquisitionState::Waiting,
    ] {
        let mut stored = harness.get(&first.id).await;
        stored.state = state;
        harness
            .repo
            .save_if_state(&stored, harness.state(&first.id).await)
            .await
            .unwrap();
        let outcome = harness.service.create(request(LINK)).await.unwrap();
        let CreateOutcome::Duplicate(existing) = outcome else {
            panic!("{state:?}: expected a duplicate");
        };
        assert_eq!(existing.id, first.id);
    }
    let (all, _) = harness
        .service
        .list(
            &AcquisitionFilter::default(),
            &crate::ports::PageRequest {
                limit: 10,
                cursor: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(all.len(), 1);
}

#[tokio::test]
async fn a_failed_or_cancelled_acquisition_does_not_block_a_new_request() {
    let harness = Harness::new();
    let first = harness.create().await;
    harness.service.cancel(&first.id).await.unwrap();
    let second = harness.create().await;
    assert_ne!(second.id, first.id);
    harness.supervisor.advance(&second.id).await.ok();
    let mut stored = harness.get(&second.id).await;
    let expected = stored.state;
    stored.state = AcquisitionState::Failed;
    harness.repo.save_if_state(&stored, expected).await.unwrap();
    let third = harness.create().await;
    assert_ne!(third.id, second.id);
}

#[tokio::test]
async fn two_requests_at_the_same_moment_create_one_acquisition() {
    let harness = Arc::new(Harness::new());
    let (a, b) = tokio::join!(
        harness.service.create(request(LINK)),
        harness.service.create(request(LINK)),
    );
    let outcomes = [a.unwrap(), b.unwrap()];
    let created = outcomes
        .iter()
        .filter(|outcome| matches!(outcome, CreateOutcome::Created(_)))
        .count();
    assert_eq!(created, 1);
}

#[tokio::test]
async fn a_link_no_account_can_fetch_is_unavailable_and_nothing_is_stored() {
    let harness = Harness::new();
    harness.providers.set_resolvers(Vec::new());
    let error = harness.service.create(request(LINK)).await.unwrap_err();
    assert_eq!(error.class(), &ErrorClass::Unavailable);
    assert!(error.message().contains("Settings"), "{error}");
    let (all, _) = harness
        .service
        .list(
            &AcquisitionFilter::default(),
            &crate::ports::PageRequest {
                limit: 10,
                cursor: None,
            },
        )
        .await
        .unwrap();
    assert!(all.is_empty());
}

#[tokio::test]
async fn a_blank_link_and_an_overlong_title_are_invalid() {
    let harness = Harness::new();
    let error = harness.service.create(request("   ")).await.unwrap_err();
    assert_eq!(error.class(), &ErrorClass::Invalid);
    let long = NewAcquisition {
        title: Some("x".repeat(201)),
        locator: Locator::HostedFile {
            url: SensitiveUrl::new(LINK),
        },
        ..request(LINK)
    };
    let error = harness.service.create(long).await.unwrap_err();
    assert_eq!(error.class(), &ErrorClass::Invalid);
}

#[tokio::test]
async fn get_of_an_unknown_id_is_not_found() {
    let harness = Harness::new();
    let missing = crate::domain::ids::AcquisitionId::new("nope").unwrap();
    let error = harness.service.get(&missing).await.unwrap_err();
    assert_eq!(error.class(), &ErrorClass::NotFound);
}

/// A service over resolvers that accept only the locators `handles` allows.
fn service_with(handles: fn(&Locator) -> bool) -> AcquisitionService {
    let harness = Harness::new();
    let resolver = FakeLinkResolver::new(ProviderId::new(RESOLVER).unwrap()).with_handles(handles);
    let providers = FixedProviders::new(vec![Arc::new(resolver) as Arc<dyn LinkResolver>], vec![]);
    let parts = PipelineParts {
        repo: harness.repo.clone(),
        providers: Arc::new(providers),
        placement: harness.placement.clone(),
        bus: harness.bus.clone(),
        clock: harness.clock.clone(),
        import: None,
    };
    let supervisor = Supervisor::new(parts, test_config());
    AcquisitionService::new(supervisor, Arc::new(SequentialIds::new("acq")))
}

#[tokio::test]
async fn a_pasted_link_becomes_the_locator_a_resolver_accepts() {
    let files_only = service_with(|locator| matches!(locator, Locator::HostedFile { .. }));
    assert_eq!(
        files_only.locator_for_url(LINK),
        Some(Locator::HostedFile {
            url: SensitiveUrl::new(LINK)
        })
    );
    let folders_only = service_with(|locator| matches!(locator, Locator::HostedFolder { .. }));
    assert_eq!(
        folders_only.locator_for_url(LINK),
        Some(Locator::HostedFolder {
            url: SensitiveUrl::new(LINK)
        })
    );
}

#[tokio::test]
async fn a_pasted_link_no_resolver_accepts_has_no_locator() {
    let nothing = service_with(|_| false);
    assert_eq!(nothing.locator_for_url(LINK), None);
}

#[tokio::test]
async fn a_pasted_magnet_becomes_a_torrent_locator_without_any_resolver() {
    let nothing = service_with(|_| false);
    let magnet = "magnet:?xt=urn:btih:6162636465666768696a6b6c6d6e6f7071727374&dn=test";
    assert_eq!(
        nothing.locator_for_url(magnet),
        Some(Locator::Torrent {
            info_hash: InfoHash::from_magnet(magnet),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new(magnet)
            },
        })
    );

    let upper_magnet = "MAGNET:?xt=urn:btih:6162636465666768696a6b6c6d6e6f7071727374&dn=Upper";
    assert_eq!(
        nothing.locator_for_url(upper_magnet),
        Some(Locator::Torrent {
            info_hash: InfoHash::from_magnet(upper_magnet),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new(upper_magnet)
            },
        })
    );
}

#[tokio::test]
async fn an_http_torrent_url_becomes_a_torrent_locator_before_generic_http_resolvers() {
    // Even if a generic HTTP file resolver claims every HostedFile URL, a `.torrent`
    // URL (with or without query/fragment) must route to the BitTorrent engine!
    let greedy_http = service_with(|locator| matches!(locator, Locator::HostedFile { .. }));
    let torrent_url = "https://tracker.example/dl/Ubuntu-24.04.TORRENT?passkey=SECRET#frag";
    assert_eq!(
        greedy_http.locator_for_url(torrent_url),
        Some(Locator::Torrent {
            info_hash: None,
            source: TorrentSource::TorrentUrl {
                url: SensitiveUrl::new(torrent_url),
            },
        })
    );

    // Non-torrent HTTP URLs with UTF-8 characters still go to the HTTP resolver cleanly.
    let utf8_http = "https://host.example/files/Phim-Động-2026.mkv?type=.torrent";
    assert_eq!(
        greedy_http.locator_for_url(utf8_http),
        Some(Locator::HostedFile {
            url: SensitiveUrl::new(utf8_http),
        })
    );
}

#[tokio::test]
async fn create_resolves_opaque_torrent_locator_before_dedupe_and_persistence() {
    struct FakeLocatorResolver;

    #[async_trait::async_trait]
    impl TorrentLocatorResolver for FakeLocatorResolver {
        async fn resolve_locator(&self, locator: Locator) -> Result<Locator, CoreError> {
            if let Locator::Torrent {
                source: TorrentSource::TorrentUrl { url },
                ..
            } = &locator
            {
                if url.expose().starts_with("prowlarr-ref://") {
                    let hash = InfoHash::parse("6162636465666768696a6b6c6d6e6f7071727374").unwrap();
                    return Ok(Locator::Torrent {
                        info_hash: Some(hash.clone()),
                        source: TorrentSource::Magnet {
                            uri: SensitiveUrl::new(format!("magnet:?xt=urn:btih:{hash}")),
                        },
                    });
                }
            }
            Ok(locator)
        }
    }

    let harness = Harness::new();
    let service = AcquisitionService::new(
        Arc::clone(&harness.supervisor),
        Arc::new(SequentialIds::new("acq")),
    )
    .with_locator_resolver(Arc::new(FakeLocatorResolver));

    let ref_req = NewAcquisition {
        locator: Locator::Torrent {
            info_hash: None,
            source: TorrentSource::TorrentUrl {
                url: SensitiveUrl::new("prowlarr-ref://4fb67fd52b68987d5700195f4167156e"),
            },
        },
        origin: Origin::Ui,
        title: Some("Spidey S01".to_owned()),
        media: None,
        target: None,
        cache_hint: None,
        batch_id: None,
        batch_name: None,
        initial_files: Vec::new(),
        selected_files: Vec::new(),
    };

    let created = match service.create(ref_req).await.unwrap() {
        CreateOutcome::Created(acq) => acq,
        other => panic!("expected Created, got {other:?}"),
    };
    match &created.locator {
        Locator::Torrent {
            info_hash: Some(hash),
            source: TorrentSource::Magnet { uri },
        } => {
            assert_eq!(hash.as_str(), "6162636465666768696a6b6c6d6e6f7071727374");
            assert!(uri.expose().starts_with("magnet:?xt=urn:btih:"));
        }
        other => panic!("expected resolved Magnet locator, got {other:?}"),
    }

    // Grabbing the equivalent magnet afterwards deduplicates against the resolved acquisition.
    let magnet_req = NewAcquisition {
        locator: Locator::Torrent {
            info_hash: Some(InfoHash::parse("6162636465666768696a6b6c6d6e6f7071727374").unwrap()),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new(
                    "magnet:?xt=urn:btih:6162636465666768696a6b6c6d6e6f7071727374",
                ),
            },
        },
        origin: Origin::Ui,
        title: Some("Spidey S01".to_owned()),
        media: None,
        target: None,
        cache_hint: None,
        batch_id: None,
        batch_name: None,
        initial_files: Vec::new(),
        selected_files: Vec::new(),
    };
    match service.create(magnet_req).await.unwrap() {
        CreateOutcome::Duplicate(existing) => assert_eq!(existing.id, created.id),
        other => panic!("expected Duplicate, got {other:?}"),
    }
}

#[tokio::test]
async fn creating_from_torrent_bytes_prepopulates_files_and_title() {
    use crate::domain::{info_hash::InfoHash, locator::encode_base64};

    let torrent = concat!(
        "d4:infod",
        "5:filesl",
        "d6:lengthi100e4:pathl7:E01.mkvee",
        "d6:lengthi200e4:pathl7:E02.mkvee",
        "e",
        "4:name12:Show.S01.MP4",
        "ee"
    );
    let harness = Harness::new();
    let outcome = harness
        .service
        .create(NewAcquisition {
            locator: Locator::Torrent {
                info_hash: InfoHash::from_torrent_bytes(torrent.as_bytes()),
                source: TorrentSource::TorrentBytes {
                    bytes_base64: encode_base64(torrent.as_bytes()),
                    filename: Some("fallback.torrent".to_owned()),
                },
            },
            origin: Origin::Ui,
            title: None,
            media: None,
            target: None,
            cache_hint: None,
            batch_id: None,
            batch_name: None,
            initial_files: Vec::new(),
            selected_files: Vec::new(),
        })
        .await
        .unwrap();
    let CreateOutcome::Created(created) = outcome else {
        panic!("expected Created");
    };
    assert_eq!(created.title, "Show.S01.MP4");
    assert_eq!(created.files.len(), 2);
    assert_eq!(created.files[0].name, "E01.mkv");
    assert_eq!(created.files[0].size_bytes, Some(100));
    assert!(created.files[0].tracking.is_none());
    assert_eq!(created.files[1].name, "E02.mkv");
    assert_eq!(created.files[1].size_bytes, Some(200));
}

#[tokio::test]
async fn dedupe_allows_different_episodes_from_same_pack_and_blocks_overlaps() {
    use crate::domain::{info_hash::InfoHash, media::Target};

    let hash = InfoHash::parse("6162636465666768696a6b6c6d6e6f7071727374").unwrap();
    let locator = Locator::Torrent {
        info_hash: Some(hash),
        source: TorrentSource::Magnet {
            uri: SensitiveUrl::new("magnet:?xt=urn:btih:6162636465666768696a6b6c6d6e6f7071727374"),
        },
    };
    let harness = Harness::new();

    // Episode 1 created.
    let ep1 = harness
        .service
        .create(NewAcquisition {
            locator: locator.clone(),
            origin: Origin::Ui,
            title: Some("Show S01E01".to_owned()),
            media: None,
            target: Some(Target::Episode {
                season: 1,
                episode: 1,
            }),
            cache_hint: None,
            batch_id: None,
            batch_name: None,
            initial_files: Vec::new(),
            selected_files: vec!["E01.mkv".to_owned()],
        })
        .await
        .unwrap();
    let CreateOutcome::Created(ep1) = ep1 else {
        panic!("expected Created for ep1");
    };

    // Episode 2 from the same torrent is NOT a duplicate.
    let ep2 = harness
        .service
        .create(NewAcquisition {
            locator: locator.clone(),
            origin: Origin::Ui,
            title: Some("Show S01E02".to_owned()),
            media: None,
            target: Some(Target::Episode {
                season: 1,
                episode: 2,
            }),
            cache_hint: None,
            batch_id: None,
            batch_name: None,
            initial_files: Vec::new(),
            selected_files: vec!["E02.mkv".to_owned()],
        })
        .await
        .unwrap();
    assert!(matches!(ep2, CreateOutcome::Created(_)));

    // Episode 1 again IS a duplicate.
    let ep1_dup = harness
        .service
        .create(NewAcquisition {
            locator: locator.clone(),
            origin: Origin::Ui,
            title: Some("Show S01E01".to_owned()),
            media: None,
            target: Some(Target::Episode {
                season: 1,
                episode: 1,
            }),
            cache_hint: None,
            batch_id: None,
            batch_name: None,
            initial_files: Vec::new(),
            selected_files: vec!["E01.mkv".to_owned()],
        })
        .await
        .unwrap();
    assert!(matches!(ep1_dup, CreateOutcome::Duplicate(existing) if existing.id == ep1.id));

    // Full Season 1 covers Episode 3 when created first.
    let s1 = harness
        .service
        .create(NewAcquisition {
            locator: locator.clone(),
            origin: Origin::Ui,
            title: Some("Show S01".to_owned()),
            media: None,
            target: Some(Target::Season { season: 1 }),
            cache_hint: None,
            batch_id: None,
            batch_name: None,
            initial_files: Vec::new(),
            selected_files: Vec::new(),
        })
        .await
        .unwrap();
    let CreateOutcome::Created(s1) = s1 else {
        panic!("expected Created for s1");
    };
    let s3_request = NewAcquisition {
        locator: locator.clone(),
        target: Some(Target::Season { season: 3 }),
        ..request(LINK)
    };
    let CreateOutcome::Created(s3) = harness.service.create(s3_request.clone()).await.unwrap()
    else {
        panic!("season 3 must not replace season 1");
    };
    assert_ne!(s1.id, s3.id);
    assert_eq!(
        harness.get(&s1.id).await.target,
        Some(Target::Season { season: 1 })
    );
    assert_eq!(harness.get(&s3.id).await.target, s3_request.target);
    assert!(matches!(harness.service.create(s3_request).await.unwrap(),
        CreateOutcome::Duplicate(existing) if existing.id == s3.id));
    let ep3 = harness
        .service
        .create(NewAcquisition {
            locator,
            origin: Origin::Ui,
            title: Some("Show S01E03".to_owned()),
            media: None,
            target: Some(Target::Episode {
                season: 1,
                episode: 3,
            }),
            cache_hint: None,
            batch_id: None,
            batch_name: None,
            initial_files: Vec::new(),
            selected_files: Vec::new(),
        })
        .await
        .unwrap();
    assert!(matches!(ep3, CreateOutcome::Duplicate(existing) if existing.id == s1.id));
}

#[tokio::test]
async fn official_embeds_are_rejected_before_acquisition_persistence() -> Result<(), CoreError> {
    let harness = Harness::new();
    let error = harness
        .service
        .create(request("https://www.youtube.com/embed/AbC012_-xyz"))
        .await
        .err()
        .ok_or_else(|| CoreError::invalid("embed acquisition accepted"))?;
    assert_eq!(error.class(), &ErrorClass::Permanent);
    assert!(error.message().contains("StreamOnlySource"));
    let (all, _) = harness
        .service
        .list(
            &AcquisitionFilter::default(),
            &crate::ports::PageRequest {
                limit: 10,
                cursor: None,
            },
        )
        .await?;
    assert!(all.is_empty());
    assert_eq!(harness.resolver.resolve_calls.count(), 0);
    Ok(())
}
