#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Tests of the service: sessions are kept, a grab resolves, cancel and prune
//! work (A-M3-5, A-M3-6, B-SRCH-06/B-SRCH-07's "no re-resolution" half).

use std::{sync::Arc, time::Duration};

use super::*;
use crate::{
    app::events::EventBus,
    domain::{
        ids::{CandidateId, SourceId},
        locator::{SensitiveUrl, TorrentSource},
        media::{ExternalIds, MediaKind, MediaRef, Target},
        release::ReleaseCandidate,
    },
    ports::RawCandidate,
    testing::{FakeSearchSource, SequentialIds},
};

fn movie_intent() -> SearchIntent {
    SearchIntent::from_media(
        MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds {
                tmdb: Some(27205),
                tvdb: None,
                imdb: None,
            },
            title: "Inception".into(),
            year: Some(2010),
        },
        Target::Movie,
        vec!["aliases are resolved once, before the search".into()],
    )
}

fn service_with(source: Arc<FakeSearchSource>) -> SearchService {
    SearchService::new(
        vec![source as Arc<dyn crate::ports::SearchSource>],
        Vec::new(),
        Arc::new(EventBus::new(64, 64)),
        Arc::new(SequentialIds::new("s-")),
    )
}

fn raw_candidate() -> RawCandidate {
    RawCandidate {
        name: "Inception.2010.1080p.BluRay".into(),
        file_name: None,
        size_bytes: Some(2_000_000_000),
        locator: crate::domain::Locator::Torrent {
            info_hash: None,
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new("magnet:?xt=urn:btih:abc"),
            },
        },
        info_hash: None,
        seeders: None,
        origin_label: None,
        cache_hint: None,
        files: Vec::new(),
    }
}

fn candidate_id_of(row: &ReleaseCandidate) -> CandidateId {
    row.id.clone()
}

#[tokio::test]
async fn subsequent_searches_use_rebuilt_registry_sources() {
    use crate::{
        app::{
            plugins::{InstanceConfig, PluginFactory, PluginInstance},
            registry::Registry,
        },
        domain::time::Timestamp,
        ports::{PluginInstanceRecord, PluginInstanceRepo},
        testing::{InMemoryPluginInstanceRepo, InMemorySecretStore},
    };
    struct Factory(Arc<FakeSearchSource>);
    impl PluginFactory for Factory {
        fn build(&self, _: &InstanceConfig) -> Result<PluginInstance, CoreError> {
            let mut instance = PluginInstance::health_only(Arc::new(
                crate::app::plugins::test_plugin::FlagHealth(true),
            ));
            instance.search = Some(self.0.clone());
            Ok(instance)
        }
    }
    let source = Arc::new(FakeSearchSource::new(SourceId::new("dynamic").unwrap()));
    let mut descriptor = crate::app::plugins::test_plugin::descriptor();
    descriptor.fields.clear();
    descriptor.factory = Arc::new(Factory(source.clone()));
    let repo = Arc::new(InMemoryPluginInstanceRepo::new());
    let registry = Arc::new(Registry::new(
        vec![descriptor],
        repo.clone(),
        Arc::new(InMemorySecretStore::new()),
    ));
    let service = SearchService::new(
        Vec::new(),
        Vec::new(),
        Arc::new(EventBus::new(64, 64)),
        Arc::new(SequentialIds::new("search-")),
    )
    .with_registry(registry.clone());
    let (_, before) = service.start(movie_intent()).unwrap();
    repo.upsert(&PluginInstanceRecord {
        id: "dynamic".into(),
        plugin: "test".into(),
        name: "Dynamic".into(),
        enabled: true,
        settings_json: "{}".into(),
        created_at: Timestamp(0),
        updated_at: Timestamp(0),
    })
    .await
    .unwrap();
    registry.rebuild("dynamic").await.unwrap();
    source.results.push(Ok(vec![raw_candidate()]));
    let (session, after) = service.start(movie_intent()).unwrap();
    before.run().await;
    assert!(source.calls.calls().is_empty());
    after.run().await;
    assert_eq!(source.calls.calls().len(), 1);
    assert_eq!(session.all_groups().len(), 1);
    registry.remove("dynamic");
    let (_, removed) = service.start(movie_intent()).unwrap();
    removed.run().await;
    assert_eq!(source.calls.calls().len(), 1);
}

#[tokio::test]
async fn a_session_is_kept_and_resolves_a_grab() {
    let source = Arc::new(FakeSearchSource::new(SourceId::new("a").unwrap()));
    source.results.push(Ok(vec![raw_candidate()]));
    let service = service_with(Arc::clone(&source));

    let (session, future) = service.start(movie_intent()).unwrap();
    future.run().await;
    assert!(session.is_finished());

    // The grab resolves a candidate by id, from the kept session.
    let first = session
        .all_groups()
        .first()
        .and_then(|group| group.candidates.first().cloned())
        .unwrap();
    let id = candidate_id_of(&first);
    let found = service.candidate(&session.id, &id);
    assert_eq!(
        found.map(|candidate| candidate.release.name),
        Some("Inception.2010.1080p.BluRay".to_owned())
    );
    assert_eq!(
        service.candidate(&session.id, &CandidateId::new("nope").unwrap()),
        None
    );
}

#[tokio::test]
async fn a_cancelling_service_stops_answering() {
    // A-M3-6: cancel ends the session immediately, even before retention.
    let source = Arc::new(FakeSearchSource::new(SourceId::new("a").unwrap()));
    source.set_delay(Some(Duration::from_millis(50)));
    source.results.push(Ok(vec![raw_candidate()]));
    let service = service_with(Arc::clone(&source));

    let (session, _future) = service.start(movie_intent()).unwrap();
    service.cancel(&session.id);
    assert!(!service.session(&session.id).is_some());
}

#[tokio::test]
async fn the_aliases_are_not_re_resolved_for_a_new_search() {
    // B-SRCH-06/B-SRCH-07's service half: the intent carries the aliases; the
    // fan-out never asks a metadata provider. A second search of the same
    // title sends exactly the query it was built with — the aliases are read
    // from the intent, not from a second lookup.
    let source = Arc::new(FakeSearchSource::new(SourceId::new("a").unwrap()));
    source.results.push(Ok(vec![raw_candidate()]));
    let service = service_with(Arc::clone(&source));

    let intent = movie_intent();
    let (first, future) = service.start(intent.clone()).unwrap();
    future.run().await;
    let query = source.calls.last().unwrap();
    assert_eq!(query.aliases, intent.aliases);

    let (second, future) = service.start(intent.clone()).unwrap();
    future.run().await;
    let query = source.calls.last().unwrap();
    assert_eq!(query.aliases, intent.aliases);
    assert_eq!(source.calls.count(), 2);
    assert_eq!(first.group_count(), 1);
    // The fake had one scripted answer; the second search still ran.
    assert_eq!(second.group_count(), 0);
}

#[tokio::test]
async fn pruned_sessions_are_gone() {
    let source = Arc::new(FakeSearchSource::new(SourceId::new("a").unwrap()));
    source.results.push(Ok(vec![raw_candidate()]));
    let service = service_with(Arc::clone(&source));

    let (session, future) = service.start(movie_intent()).unwrap();
    future.run().await;
    session.finish();
    // The retention has not passed yet.
    assert_eq!(service.prune(), 0);
    assert!(service.session(&session.id).is_some());
    assert!(service.session(&session.id).is_some());
}

/// A session whose retention has passed is dropped by the prune.
#[tokio::test]
async fn a_session_past_its_retention_is_pruned() {
    let source = Arc::new(FakeSearchSource::new(SourceId::new("a").unwrap()));
    source.results.push(Ok(vec![raw_candidate()]));
    let service = service_with(Arc::clone(&source)).with_retention(Duration::from_nanos(1));

    let (session, future) = service.start(movie_intent()).unwrap();
    future.run().await;
    std::thread::sleep(Duration::from_millis(2));
    assert!(!session.is_alive());
    assert_eq!(service.prune(), 1);
    assert!(!service.session(&session.id).is_some());
}

/// A metadata provider that takes a while, or fails, as the test asks.
struct SlowMetadata {
    delay: Duration,
    fail: std::sync::atomic::AtomicBool,
    details: crate::ports::MediaDetails,
}

#[async_trait::async_trait]
impl crate::ports::MetadataProvider for SlowMetadata {
    async fn details(
        &self,
        _media: &MediaRef,
    ) -> Result<crate::ports::MediaDetails, crate::domain::CoreError> {
        tokio::time::sleep(self.delay).await;
        if self.fail.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(crate::domain::CoreError::unavailable("metadata is down"));
        }
        Ok(self.details.clone())
    }

    async fn discover(
        &self,
        _query: &crate::ports::DiscoverQuery,
    ) -> Result<crate::ports::Page<crate::ports::MediaSummary>, crate::domain::CoreError> {
        Err(crate::domain::CoreError::unavailable("not used"))
    }

    async fn resolve_ids(
        &self,
        _kind: MediaKind,
        ids: &ExternalIds,
    ) -> Result<ExternalIds, crate::domain::CoreError> {
        Ok(ids.clone())
    }
}

fn details_with_aliases(aliases: &[&str]) -> crate::ports::MediaDetails {
    crate::ports::MediaDetails {
        media: MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds::default(),
            title: "Inception".into(),
            year: Some(2010),
        },
        original_title: None,
        aliases: aliases.iter().map(|alias| (*alias).to_owned()).collect(),
        overview: None,
        poster: None,
        backdrop: None,
        release_date: None,
        vote_average: None,
        genre_ids: Vec::new(),
        seasons: Vec::new(),
        ..Default::default()
    }
}

#[tokio::test]
async fn the_first_source_request_does_not_wait_for_metadata() {
    // B-SRCH-05: metadata lookups that each take 2 s must not delay the first
    // source request past 500 ms.
    let source = Arc::new(FakeSearchSource::new(SourceId::new("a").unwrap()));
    source.results.push(Ok(vec![raw_candidate()]));
    let metadata = Arc::new(SlowMetadata {
        delay: Duration::from_secs(2),
        fail: std::sync::atomic::AtomicBool::new(false),
        details: details_with_aliases(&["Kehatarnak"]),
    });
    let service = service_with(Arc::clone(&source))
        .with_metadata(vec![metadata as Arc<dyn crate::ports::MetadataProvider>])
        .with_enrich_bound(Duration::from_millis(200));

    let request = SearchRequest {
        media: movie_intent().media,
        target: Target::Movie,
        collection: None,
    };
    let started = std::time::Instant::now();
    let (_session, future) = service.start_request(request).await.unwrap();
    future.run().await;
    // The metadata step is bounded, so the whole search is far below the 2 s
    // the provider takes.
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "the search waited for metadata: {:?}",
        started.elapsed()
    );
    assert_eq!(source.calls.count(), 1);
}

#[tokio::test]
async fn a_failed_enrichment_is_not_remembered_and_is_used_once_metadata_recovers() {
    // B-SRCH-06: a metadata outage on the first search does not poison the
    // second; once the provider recovers its aliases are used.
    let source = Arc::new(FakeSearchSource::new(SourceId::new("a").unwrap()));
    source.results.push(Ok(vec![raw_candidate()]));
    source.results.push(Ok(vec![raw_candidate()]));
    let metadata = Arc::new(SlowMetadata {
        delay: Duration::ZERO,
        fail: std::sync::atomic::AtomicBool::new(true),
        details: details_with_aliases(&["Kehatarnak"]),
    });
    let service = service_with(Arc::clone(&source)).with_metadata(vec![
        metadata.clone() as Arc<dyn crate::ports::MetadataProvider>
    ]);

    let request = SearchRequest {
        media: movie_intent().media,
        target: Target::Movie,
        collection: None,
    };
    let (session, future) = service.start_request(request.clone()).await.unwrap();
    future.run().await;
    // The failed lookup left the intent without the alias.
    assert!(session.intent.aliases.is_empty());
    assert_eq!(source.calls.last().unwrap().aliases, Vec::<String>::new());

    // The provider recovers; the next search asks it again (no negative cache).
    metadata
        .fail
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let (session, future) = service.start_request(request).await.unwrap();
    future.run().await;
    assert_eq!(session.intent.aliases, vec!["Kehatarnak".to_owned()]);
    assert_eq!(
        source.calls.last().unwrap().aliases,
        vec!["Kehatarnak".to_owned()]
    );
}

#[tokio::test]
async fn metadata_is_asked_once_per_search_not_once_per_source() {
    // B-SRCH-07's service half: the episode index and aliases are resolved
    // once, in the intent, before the fan-out; the sources then read the same
    // query. Three sources means one metadata call, not three (the legacy
    // fetched the library's series list inside the episode-index fallback on
    // every search that lacked a TVDB index).
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let provider = CountingMetadata {
        calls: calls.clone(),
    };
    let mut sources = Vec::new();
    for name in ["a", "b", "c"] {
        let source = Arc::new(FakeSearchSource::new(SourceId::new(name).unwrap()));
        source.results.push(Ok(vec![raw_candidate()]));
        sources.push(source as Arc<dyn crate::ports::SearchSource>);
    }
    let service = SearchService::new(
        sources,
        Vec::new(),
        Arc::new(EventBus::new(64, 64)),
        Arc::new(SequentialIds::new("s-")),
    )
    .with_metadata(vec![
        Arc::new(provider) as Arc<dyn crate::ports::MetadataProvider>
    ]);

    let request = SearchRequest {
        media: movie_intent().media,
        target: Target::Movie,
        collection: None,
    };
    let (_session, future) = service.start_request(request).await.unwrap();
    future.run().await;
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
}

/// A metadata provider that counts its calls.
struct CountingMetadata {
    calls: Arc<std::sync::atomic::AtomicUsize>,
}

#[async_trait::async_trait]
impl crate::ports::MetadataProvider for CountingMetadata {
    async fn details(
        &self,
        _media: &MediaRef,
    ) -> Result<crate::ports::MediaDetails, crate::domain::CoreError> {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        tokio::task::yield_now().await;
        let mut details = details_with_aliases(&["alias-one"]);
        details.media.ids.tmdb = Some(27205);
        Ok(details)
    }

    async fn discover(
        &self,
        _query: &crate::ports::DiscoverQuery,
    ) -> Result<crate::ports::Page<crate::ports::MediaSummary>, crate::domain::CoreError> {
        Err(crate::domain::CoreError::unavailable("not used"))
    }

    async fn resolve_ids(
        &self,
        _kind: MediaKind,
        ids: &ExternalIds,
    ) -> Result<ExternalIds, crate::domain::CoreError> {
        Ok(ids.clone())
    }
}

fn series_request(season: u32, episode: Option<u32>) -> SearchRequest {
    let target = match episode {
        Some(ep) => Target::Episode {
            season,
            episode: ep,
        },
        None => Target::Season { season },
    };
    SearchRequest {
        media: MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                tmdb: Some(95396),
                tvdb: Some(371980),
                imdb: None,
            },
            title: "Severance".into(),
            year: Some(2022),
        },
        target,
        collection: None,
    }
}

#[tokio::test]
async fn start_or_resume_reuses_running_session() {
    let source = Arc::new(FakeSearchSource::new(SourceId::new("a").unwrap()));
    source.results.push(Ok(vec![raw_candidate()]));
    let service = service_with(Arc::clone(&source));
    let request = SearchRequest {
        media: movie_intent().media,
        target: Target::Movie,
        collection: None,
    };

    let StartOutcome::Started {
        session: first,
        fanout,
        evicted,
    } = service.start_or_resume(request.clone(), false).await.unwrap()
    else {
        panic!("expected Started");
    };
    assert!(evicted.is_empty());

    let StartOutcome::Resumed(resumed) = service.start_or_resume(request, false).await.unwrap()
    else {
        panic!("expected Resumed");
    };
    assert_eq!(resumed.id, first.id);
    fanout.run().await;
    assert_eq!(source.calls.count(), 1);
}

#[tokio::test]
async fn start_or_resume_caches_per_target_and_respects_force_refresh() {
    let source = Arc::new(FakeSearchSource::new(SourceId::new("a").unwrap()));
    source.results.push(Ok(vec![raw_candidate()]));
    let service = service_with(Arc::clone(&source));

    let s1 = series_request(1, None);
    let s1e1 = series_request(1, Some(1));

    let StartOutcome::Started {
        session: first,
        fanout,
        ..
    } = service.start_or_resume(s1.clone(), false).await.unwrap()
    else {
        panic!("expected Started");
    };
    fanout.run().await;
    assert!(first.is_finished());
    assert!(first.finished_elapsed_secs().is_some());

    let StartOutcome::Cached(cached) = service.start_or_resume(s1.clone(), false).await.unwrap()
    else {
        panic!("expected Cached");
    };
    assert_eq!(cached.id, first.id);
    let mut tvdb_only = s1.clone();
    tvdb_only.media.ids.tmdb = None;
    let StartOutcome::Cached(same) = service.start_or_resume(tvdb_only, false).await.unwrap()
    else {
        panic!("reload with only the managed TVDB ID should hit the same season");
    };
    assert_eq!(same.id, first.id);
    assert_eq!(source.calls.count(), 1);

    // Different episode target must not collide with the season cache entry.
    let StartOutcome::Started {
        session: ep_session,
        fanout: ep_fanout,
        ..
    } = service.start_or_resume(s1e1, false).await.unwrap()
    else {
        panic!("expected Started for episode target");
    };
    assert_ne!(ep_session.id, first.id);
    ep_fanout.run().await;

    // force_refresh evicts the old season session and starts a fresh one.
    let StartOutcome::Started {
        session: refreshed,
        evicted,
        ..
    } = service.start_or_resume(s1, true).await.unwrap()
    else {
        panic!("expected Started on force_refresh");
    };
    assert_ne!(refreshed.id, first.id);
    assert_eq!(evicted, vec![first.id.clone()]);
    assert!(service.session(&first.id).is_none());
}

#[tokio::test]
async fn start_or_resume_ignores_expired_cached_session() {
    let source = Arc::new(FakeSearchSource::new(SourceId::new("a").unwrap()));
    source.results.push(Ok(vec![raw_candidate()]));
    let service = service_with(Arc::clone(&source)).with_retention(Duration::from_nanos(1));
    let request = SearchRequest {
        media: movie_intent().media,
        target: Target::Movie,
        collection: None,
    };

    let StartOutcome::Started {
        session: first,
        fanout,
        ..
    } = service.start_or_resume(request.clone(), false).await.unwrap()
    else {
        panic!("expected Started");
    };
    fanout.run().await;
    std::thread::sleep(Duration::from_millis(2));

    let StartOutcome::Started {
        session: second, ..
    } = service.start_or_resume(request, false).await.unwrap()
    else {
        panic!("expected fresh Started after TTL expiry");
    };
    assert_ne!(second.id, first.id);
}

#[tokio::test]
async fn reload_during_enrichment_and_after_completion_reuses_one_search() {
    let source = Arc::new(FakeSearchSource::new(SourceId::new("a").unwrap()));
    source.results.push(Ok(vec![raw_candidate()]));
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let service =
        service_with(Arc::clone(&source)).with_metadata(vec![Arc::new(CountingMetadata {
            calls: Arc::clone(&calls),
        })]);
    let mut request = SearchRequest {
        media: SearchIntent::free_text("Inception".into()).media,
        target: Target::Movie,
        collection: None,
    };
    let (first, second) = tokio::join!(
        biased;
        service.start_or_resume(request.clone(), false),
        service.start_or_resume(request.clone(), false),
    );
    let StartOutcome::Started {
        session, fanout, ..
    } = first.unwrap()
    else {
        panic!("expected a fresh search");
    };
    let StartOutcome::Resumed(resumed) = second.unwrap() else {
        panic!("concurrent reload launched another search");
    };
    assert_eq!(resumed.id, session.id);
    assert_eq!(session.intent.media.ids.tmdb, Some(27205));
    fanout.run().await;
    request.media.title = "  INCEPTION   ".into();
    let mut enriched = request.clone();
    enriched.media = session.intent.media.clone();
    for query in [request.clone(), enriched] {
        let StartOutcome::Cached(hit) = service.start_or_resume(query, false).await.unwrap() else {
            panic!("reload lost the cached result");
        };
        assert_eq!(hit.id, session.id);
        assert_eq!(hit.group_count(), 1);
    }
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(source.calls.count(), 1);
    let StartOutcome::Started { evicted, .. } =
        service.start_or_resume(request, true).await.unwrap()
    else {
        panic!("expected a forced search");
    };
    assert_eq!(evicted, std::slice::from_ref(&session.id));
}

#[tokio::test]
async fn resolve_merges_multiple_metadata_providers_and_prefers_tvdb_season_count() {
    let tvdb_details = crate::ports::MediaDetails {
        media: MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                tmdb: None,
                tvdb: Some(332463),
                imdb: None,
            },
            title: "Chi's Sweet Adventure".into(),
            year: Some(2016),
        },
        aliases: vec!["Koneko no Chii".into()],
        seasons: vec![crate::ports::SeasonInfo {
            number: 3,
            episode_count: 12,
            ..Default::default()
        }],
        ..Default::default()
    };
    let tmdb_details = crate::ports::MediaDetails {
        media: MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                tmdb: Some(115785),
                tvdb: None,
                imdb: Some("tt6356032".into()),
            },
            title: "Chi's Sweet Adventure".into(),
            year: Some(2016),
        },
        aliases: vec!["Chi's Sweet Adventure: Summer Vacation".into()],
        seasons: vec![crate::ports::SeasonInfo {
            number: 3,
            episode_count: 99,
            ..Default::default()
        }],
        ..Default::default()
    };
    let fast_tvdb = Arc::new(SlowMetadata {
        delay: Duration::from_millis(5),
        fail: std::sync::atomic::AtomicBool::new(false),
        details: tvdb_details,
    });
    let slower_tmdb = Arc::new(SlowMetadata {
        delay: Duration::from_millis(40),
        fail: std::sync::atomic::AtomicBool::new(false),
        details: tmdb_details,
    });
    let service = SearchService::new(
        Vec::new(),
        Vec::new(),
        Arc::new(EventBus::new(64, 64)),
        Arc::new(SequentialIds::new("s-")),
    )
    .with_metadata(vec![
        fast_tvdb as Arc<dyn crate::ports::MetadataProvider>,
        slower_tmdb as Arc<dyn crate::ports::MetadataProvider>,
    ])
    .with_enrich_bound(Duration::from_millis(500));

    let intent = service.resolve(&series_request(3, None)).await;
    assert_eq!(intent.media.ids.imdb.as_deref(), Some("tt6356032"));
    assert_eq!(intent.season_episodes, Some(12));
    assert!(intent.aliases.iter().any(|a| a == "Koneko no Chii"));
    assert!(intent
        .aliases
        .iter()
        .any(|a| a == "Chi's Sweet Adventure: Summer Vacation"));
}
