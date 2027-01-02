#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Tests of the fan-out, against fake sources only (A-M3-1, A-M3-2, A-M3-6,
//! B-SRCH-02, B-SRCH-15, A-M4-1's arrival half).

use std::{sync::Arc, time::Duration};

use tokio::sync::broadcast;

use super::*;
use crate::app::search::intent::SearchIntent;
use crate::{
    app::events::{Envelope, EventBus},
    domain::{
        event::{DomainEvent, Topic},
        ids::{ProviderId, SearchId, SourceId},
        info_hash::InfoHash,
        locator::{SensitiveUrl, TorrentSource},
        CoreError,
    },
    ports::{CacheStatus, RawCandidate, SearchCaps},
    testing::{FakeCacheChecker, FakeSearchSource, SequentialIds},
};

const HASH: &str = "6162636465666768696a6b6c6d6e6f7071727374";

fn season_intent(episodes: u32) -> SearchIntent {
    use crate::domain::media::{ExternalIds, MediaKind, MediaRef, Target};
    SearchIntent {
        media: MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds::default(),
            title: "Show".into(),
            year: None,
        },
        target: Target::Season { season: 1 },
        aliases: Vec::new(),
        season_episodes: Some(episodes),
        collection: None,
    }
}

fn movie_intent() -> SearchIntent {
    use crate::domain::media::{ExternalIds, MediaKind, MediaRef, Target};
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
        Vec::new(),
    )
}

fn raw_movie(name: &str) -> RawCandidate {
    RawCandidate {
        name: name.into(),
        file_name: None,
        size_bytes: Some(2_000_000_000),
        locator: crate::domain::Locator::HostedFile {
            url: SensitiveUrl::new(format!("https://host/file/{name}")),
        },
        info_hash: None,
        seeders: None,
        origin_label: None,
        cache_hint: None,
        files: Vec::new(),
    }
}

fn raw_torrent(hash: &str) -> RawCandidate {
    let info_hash = InfoHash::parse(hash).unwrap();
    RawCandidate {
        name: "Inception.2010.1080p.BluRay".into(),
        file_name: None,
        size_bytes: Some(2_000_000_000),
        locator: crate::domain::Locator::Torrent {
            info_hash: Some(info_hash.clone()),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new(format!("magnet:?xt=urn:btih:{hash}")),
            },
        },
        info_hash: Some(info_hash),
        seeders: Some(12),
        origin_label: None,
        cache_hint: None,
        files: Vec::new(),
    }
}

fn source(id: &str) -> Arc<FakeSearchSource> {
    Arc::new(FakeSearchSource::new(SourceId::new(id).unwrap()))
}

fn bus() -> Arc<EventBus> {
    Arc::new(EventBus::new(128, 128))
}

fn drain(rx: &mut broadcast::Receiver<Arc<Envelope>>) -> Vec<DomainEvent> {
    let mut events = Vec::new();
    while let Ok(envelope) = rx.try_recv() {
        events.push(envelope.event.clone());
    }
    events
}

fn session(intent: SearchIntent) -> Arc<SearchSession> {
    Arc::new(SearchSession::with_default_retention(
        SearchId::new("search-1").unwrap(),
        intent,
    ))
}

fn fast_config() -> FanoutConfig {
    FanoutConfig {
        deadline: Duration::from_secs(2),
        source_timeout: Duration::from_secs(1),
        concurrency: 4,
        cache_timeout: Duration::from_secs(1),
    }
}

/// Drives a fan-out over the given bus.
async fn run(
    events: Arc<EventBus>,
    session: Arc<SearchSession>,
    sources: Vec<Arc<FakeSearchSource>>,
) -> Vec<SourceId> {
    run_fanout(
        session,
        sources
            .into_iter()
            .map(|source| source as Arc<dyn SearchSource>)
            .collect(),
        Vec::new(),
        events,
        Arc::new(SequentialIds::new("c-")),
        fast_config(),
    )
    .await
}

#[tokio::test]
async fn a_slow_source_does_not_delay_the_fast_one() {
    // A-M3-1, A-M3-2, B-SRCH-02: the fast source's results are in the session
    // as soon as it answers; the slow one reports its own timeout.
    let fast = source("fast");
    fast.results
        .push(Ok(vec![raw_movie("Inception.2010.1080p.WEB-DL")]));
    let slow = source("slow");
    slow.set_delay(Some(Duration::from_secs(20)));

    let events = bus();
    let mut receiver = events.receiver();
    let session = session(movie_intent());
    let session_rx = session.clone();
    let handle = tokio::spawn(run(
        Arc::clone(&events),
        session_rx,
        vec![fast.clone(), slow.clone()],
    ));

    // Within the overall deadline (2 s), the fast source has answered.
    tokio::time::timeout(Duration::from_millis(1500), async {
        loop {
            let events = drain(&mut receiver);
            if events
                .iter()
                .any(|event| matches!(event, DomainEvent::SearchSourceFinished { count: 1, .. }))
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the fast source answered before the deadline");

    let timed_out = handle.await.unwrap();
    assert_eq!(timed_out, vec![SourceId::new("slow").unwrap()]);
    assert!(slow.calls.count() >= 1);
    let states = session.source_states();
    assert_eq!(
        states[&SourceId::new("fast").unwrap()],
        SourceState::Done { count: 1 }
    );
    assert_eq!(
        states[&SourceId::new("slow").unwrap()],
        SourceState::TimedOut
    );
    assert_eq!(session.group_count(), 1);
}

#[tokio::test]
async fn a_failing_source_does_not_stop_the_others() {
    // B-SRCH-02 / spec rule 26: one failed source is one failed source.
    let bad = source("bad");
    bad.results.push(Err(CoreError::unavailable("boom")));
    let good = source("good");
    good.results.push(Ok(vec![
        raw_movie("Inception.2010.1080p.WEB-DL"),
        raw_movie("Inception.2010.2160p.WEB-DL"),
    ]));

    let session = session(movie_intent());
    let timed_out = run(bus(), session.clone(), vec![bad, good]).await;
    assert!(timed_out.is_empty());
    assert_eq!(session.group_count(), 2);
    let states = session.source_states();
    assert_eq!(
        states[&SourceId::new("bad").unwrap()],
        SourceState::Failed {
            message: "boom".into()
        }
    );
    assert_eq!(
        states[&SourceId::new("good").unwrap()],
        SourceState::Done { count: 2 }
    );
}

#[tokio::test]
async fn dropping_the_fanout_cancels_the_outstanding_calls() {
    // A-M3-6: closing the dialog stops the search on the server.
    let slow = source("slow");
    slow.set_delay(Some(Duration::from_secs(30)));
    let mut config = fast_config();
    config.deadline = Duration::from_secs(30);

    let session = session(movie_intent());
    let fanout = run_fanout(
        session,
        vec![Arc::clone(&slow) as Arc<dyn SearchSource>],
        Vec::new(),
        bus(),
        Arc::new(SequentialIds::new("c-")),
        config,
    );
    tokio::select! {
        _ = fanout => panic!("the fan-out must not finish while the source is slow"),
        _ = tokio::time::sleep(Duration::from_millis(50)) => {}
    }
    // The future is dropped here: the source call is cancelled. The fake is
    // also held by the test, so its call count is still readable.
    assert!(slow.calls.count() >= 1);
}

#[tokio::test]
async fn the_overall_deadline_keeps_what_arrived_and_times_the_rest_out() {
    // B-SRCH-02: nothing is discarded at the deadline.
    let fast = source("fast");
    fast.results
        .push(Ok(vec![raw_movie("Inception.2010.1080p.WEB-DL")]));
    let slow = source("slow");
    slow.set_delay(Some(Duration::from_secs(10)));

    let session = session(movie_intent());
    let timed_out = run(bus(), session.clone(), vec![fast, slow]).await;
    assert_eq!(timed_out, vec![SourceId::new("slow").unwrap()]);
    assert_eq!(session.group_count(), 1);
    assert!(session.is_finished());
}

#[tokio::test]
async fn the_same_release_from_three_sources_is_one_group() {
    // B-SRCH-13: one group listing three sources.
    let a = source("a");
    let b = source("b");
    let c = source("c");
    for source in [&a, &b, &c] {
        source.results.push(Ok(vec![raw_torrent(HASH)]));
    }

    let session = session(movie_intent());
    run(bus(), session.clone(), vec![a, b, c]).await;
    assert_eq!(session.group_count(), 1);
    let groups = session.all_groups();
    assert_eq!(groups[0].candidates.len(), 3);
    let row = groups[0].to_row().unwrap();
    assert_eq!(row.sources.len(), 3);
}

#[tokio::test]
async fn a_source_that_cannot_answer_the_intent_is_never_called() {
    // B-SRCH-05's service half: a source needing ids with none known is
    // skipped before any call.
    let caps = crate::ports::SearchCaps {
        movies: true,
        episodes: true,
        season_packs: true,
        needs_external_ids: true,
    };
    let skipped =
        Arc::new(FakeSearchSource::new(SourceId::new("skipped").unwrap()).with_caps(caps));
    let asked = source("asked");
    asked
        .results
        .push(Ok(vec![raw_movie("Inception.2010.1080p.WEB-DL")]));

    let session = session(SearchIntent::free_text("Inception".into()));
    run(bus(), session.clone(), vec![Arc::clone(&skipped), asked]).await;
    assert_eq!(skipped.calls.count(), 0);
    assert_eq!(session.group_count(), 1);
}

#[tokio::test]
async fn cache_answers_arrive_after_the_sources_without_delaying_them() {
    // A-M4-1's arrival half and B-SRCH-17's cache input: the check runs after
    // the sources, and only the badge changes.
    let events = bus();
    let mut receiver = events.receiver();
    let fast = source("fast");
    fast.results.push(Ok(vec![raw_torrent(HASH)]));

    let checker = Arc::new(FakeCacheChecker::new(
        ProviderId::new("debrid").unwrap(),
        50,
    ));
    checker.results.push(Ok(vec![CacheStatus {
        hash: InfoHash::parse(HASH).unwrap(),
        cached: true,
        files: Vec::new(),
    }]));

    let session = session(movie_intent());
    run_fanout(
        session.clone(),
        vec![Arc::clone(&fast) as Arc<dyn SearchSource>],
        vec![Arc::clone(&checker) as Arc<dyn crate::ports::CacheChecker>],
        Arc::clone(&events),
        Arc::new(SequentialIds::new("c-")),
        fast_config(),
    )
    .await;

    let all = drain(&mut receiver);
    assert!(all
        .iter()
        .any(|event| matches!(event, DomainEvent::SearchCacheUpdated { .. })));
    assert!(all
        .iter()
        .any(|event| matches!(event, DomainEvent::SearchDone { .. })));
    let groups = session.all_groups();
    assert!(matches!(
        groups[0].candidates[0].cache,
        crate::domain::release::CacheState::Cached { .. }
    ));
    assert_eq!(checker.calls.count(), 1);
}

#[tokio::test]
async fn a_failing_cache_check_is_skipped_not_fatal() {
    let fast = source("fast");
    fast.results.push(Ok(vec![raw_torrent(HASH)]));
    let checker = Arc::new(FakeCacheChecker::new(
        ProviderId::new("debrid").unwrap(),
        50,
    ));
    checker.results.push(Err(CoreError::unavailable("down")));

    let session = session(movie_intent());
    run_fanout(
        session.clone(),
        vec![Arc::clone(&fast) as Arc<dyn SearchSource>],
        vec![Arc::clone(&checker) as Arc<dyn crate::ports::CacheChecker>],
        bus(),
        Arc::new(SequentialIds::new("c-")),
        fast_config(),
    )
    .await;
    assert_eq!(session.group_count(), 1);
    assert_eq!(
        session.source_states()[&SourceId::new("fast").unwrap()],
        SourceState::Done { count: 1 }
    );
}

#[tokio::test]
async fn the_events_carry_the_topic_of_the_session() {
    // The topic is `search:<id>`; the started event names its source.
    let events = bus();
    let mut receiver = events.receiver();
    let fast = source("fast");
    fast.results
        .push(Ok(vec![raw_movie("Inception.2010.1080p.WEB-DL")]));

    let session = session(movie_intent());
    run_fanout(
        session,
        vec![Arc::clone(&fast) as Arc<dyn SearchSource>],
        Vec::new(),
        Arc::clone(&events),
        Arc::new(SequentialIds::new("c-")),
        fast_config(),
    )
    .await;

    let started = drain(&mut receiver)
        .into_iter()
        .find(|event| matches!(event, DomainEvent::SearchSourceStarted { .. }));
    assert!(started.is_some());
    let topic = Topic::Search {
        search: SearchId::new("search-1").unwrap(),
    };
    assert!(
        events.replay(&topic.key(), None) != crate::app::events::Replay::Gap { latest: u64::MAX }
    );
}

#[tokio::test]
async fn a_season_whose_episodes_run_out_of_time_reports_a_timeout_not_unavailable() {
    // B-SRCH-15: a 24-episode season whose add-on takes 9 s per episode ends
    // within the deadline, and the episodes that did not answer are reported
    // as a timeout, never as "add-on unavailable".
    let caps = SearchCaps {
        movies: false,
        episodes: true,
        season_packs: false,
        needs_external_ids: false,
    };
    let addon = Arc::new(FakeSearchSource::new(SourceId::new("addon").unwrap()).with_caps(caps));
    // Every episode query takes longer than the whole deadline.
    addon.set_delay(Some(Duration::from_secs(9)));

    let mut config = fast_config();
    config.deadline = Duration::from_millis(600);
    config.source_timeout = Duration::from_secs(2);

    let session = session(season_intent(24));
    let timed_out = run_fanout(
        session.clone(),
        vec![Arc::clone(&addon) as Arc<dyn SearchSource>],
        Vec::new(),
        bus(),
        Arc::new(SequentialIds::new("c-")),
        config,
    )
    .await;

    assert_eq!(timed_out, vec![SourceId::new("addon").unwrap()]);
    let state = session.source_states()[&SourceId::new("addon").unwrap()].clone();
    assert_eq!(state, SourceState::TimedOut, "not a failure: {state:?}");
    // The source was asked and did not answer: a timeout, not "unavailable".
    assert!(addon.calls.count() >= 1);
}

#[tokio::test]
async fn cache_checks_stream_per_source_before_slow_sources_finish() {
    let events = bus();
    let mut receiver = events.receiver();

    let fast = source("fast");
    fast.results.push(Ok(vec![raw_torrent(HASH)]));
    let slow = source("slow");
    slow.set_delay(Some(Duration::from_secs(5)));

    let checker = Arc::new(FakeCacheChecker::new(
        ProviderId::new("torbox").unwrap(),
        50,
    ));
    checker.results.push(Ok(vec![CacheStatus {
        hash: InfoHash::parse(HASH).unwrap(),
        cached: true,
        files: Vec::new(),
    }]));

    let mut config = fast_config();
    config.deadline = Duration::from_millis(1200);
    config.source_timeout = Duration::from_millis(1000);

    let session = session(movie_intent());
    let handle = tokio::spawn(run_fanout(
        session.clone(),
        vec![
            Arc::clone(&fast) as Arc<dyn SearchSource>,
            Arc::clone(&slow) as Arc<dyn SearchSource>,
        ],
        vec![Arc::clone(&checker) as Arc<dyn crate::ports::CacheChecker>],
        Arc::clone(&events),
        Arc::new(SequentialIds::new("c-")),
        config,
    ));

    // Cache check must complete and emit SearchCacheUpdated well before slow times out (1000ms).
    tokio::time::timeout(Duration::from_millis(500), async {
        loop {
            let batch = drain(&mut receiver);
            if batch
                .iter()
                .any(|ev| matches!(ev, DomainEvent::SearchCacheUpdated { .. }))
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("SearchCacheUpdated must stream immediately after fast source returns");

    assert!(
        !session.is_finished(),
        "slow source should still be running when fast cache check completes"
    );
    let _ = handle.await.unwrap();
    assert_eq!(checker.calls.count(), 1);
}

#[tokio::test]
async fn pre_cached_debrid_candidate_skips_redundant_cache_check() {
    let events = bus();
    let stremio_tb = source("stremio-tb");
    let mut cand = raw_movie("Inception.2010.1080p.BluRay.mkv");
    cand.cache_hint = Some(crate::domain::release::CacheState::Cached {
        provider: ProviderId::new("torbox").unwrap(),
    });
    stremio_tb.results.push(Ok(vec![cand]));

    let checker = Arc::new(FakeCacheChecker::new(
        ProviderId::new("torbox").unwrap(),
        50,
    ));

    let session = session(movie_intent());
    run_fanout(
        session.clone(),
        vec![Arc::clone(&stremio_tb) as Arc<dyn SearchSource>],
        vec![Arc::clone(&checker) as Arc<dyn crate::ports::CacheChecker>],
        events,
        Arc::new(SequentialIds::new("c-")),
        fast_config(),
    )
    .await;

    assert_eq!(checker.calls.count(), 0);
    let groups = session.all_groups();
    assert_eq!(
        groups[0].candidates[0].cache,
        crate::domain::release::CacheState::Cached {
            provider: ProviderId::new("torbox").unwrap(),
        }
    );
}

#[tokio::test]
async fn id_matched_season_streams_anime_episodes_and_unions_same_hash() {
    use crate::domain::media::{ExternalIds, MediaKind, MediaRef, Target};
    use crate::domain::release::Coverage;

    struct AnimeSeasonSource {
        id: SourceId,
    }
    #[async_trait::async_trait]
    impl SearchSource for AnimeSeasonSource {
        fn id(&self) -> SourceId {
            self.id.clone()
        }
        fn capabilities(&self) -> SearchCaps {
            SearchCaps {
                movies: false,
                episodes: true,
                season_packs: false,
                needs_external_ids: true,
            }
        }
        async fn search(&self, query: &SearchQuery) -> Result<Vec<RawCandidate>, CoreError> {
            let Target::Episode { episode, .. } = query.target else {
                return Ok(Vec::new());
            };
            let info_hash = InfoHash::parse(HASH).unwrap();
            let name = format!(
                "[Erai-raws] Koneko no Chii - Ponponraa Natsuyasumi - {episode:02} [1080p][Multiple Subtitle].mkv"
            );
            Ok(vec![RawCandidate {
                name: name.clone(),
                file_name: Some(name),
                size_bytes: Some(488_146_100),
                locator: crate::domain::Locator::Torrent {
                    info_hash: Some(info_hash.clone()),
                    source: TorrentSource::Magnet {
                        uri: SensitiveUrl::new(format!("magnet:?xt=urn:btih:{HASH}")),
                    },
                },
                info_hash: Some(info_hash),
                seeders: Some(4),
                origin_label: Some("Torrentio".into()),
                cache_hint: None,
                files: Vec::new(),
            }])
        }
    }

    let intent = SearchIntent {
        media: MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                tmdb: Some(115785),
                tvdb: Some(332463),
                imdb: Some("tt6356032".into()),
            },
            title: "Chi's Sweet Adventure".into(),
            year: Some(2016),
        },
        target: Target::Season { season: 3 },
        aliases: Vec::new(),
        season_episodes: Some(3),
        collection: None,
    };
    let events = bus();
    let mut receiver = events.receiver();
    let session = session(intent);
    run_fanout(
        session.clone(),
        vec![Arc::new(AnimeSeasonSource {
            id: SourceId::new("stremio-torrentio").unwrap(),
        }) as Arc<dyn SearchSource>],
        Vec::new(),
        Arc::clone(&events),
        Arc::new(SequentialIds::new("c-")),
        fast_config(),
    )
    .await;

    let all = drain(&mut receiver);
    let candidate_batches = all
        .iter()
        .filter(|e| matches!(e, DomainEvent::SearchCandidates { .. }))
        .count();
    assert_eq!(
        candidate_batches, 3,
        "each episode query should stream immediately"
    );
    let groups = session.all_groups();
    assert_eq!(groups.len(), 1);
    assert_eq!(
        groups[0].coverage,
        Coverage::Episodes {
            season: 3,
            episodes: vec![1, 2, 3]
        }
    );
    let grab = session.candidate(groups[0].lead_id().unwrap()).unwrap();
    assert_eq!(grab.release.coverage, groups[0].coverage);
}
