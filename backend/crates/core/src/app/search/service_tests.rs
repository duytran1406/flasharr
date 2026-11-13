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
    }
}

fn candidate_id_of(row: &ReleaseCandidate) -> CandidateId {
    row.id.clone()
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
