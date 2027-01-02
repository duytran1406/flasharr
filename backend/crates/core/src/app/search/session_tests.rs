#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Tests of the session state (B-SRCH-09: the order is stable; A-M3-4: the
//! grab resolves a candidate id from the session).

use super::*;
use crate::{
    app::search::group::parse_release,
    domain::{
        ids::{CandidateId, ProviderId, SourceId},
        locator::{SensitiveUrl, TorrentSource},
        release::{CacheState, ReleaseCandidate},
    },
};

fn candidate(source: &str, id: &str, name: &str) -> ReleaseCandidate {
    ReleaseCandidate {
        id: CandidateId::new(id).unwrap(),
        source: SourceId::new(source).unwrap(),
        release: parse_release(name, None),
        locator: crate::domain::Locator::Torrent {
            info_hash: None,
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new("magnet:?xt=urn:btih:abc"),
            },
        },
        info_hash: None,
        seeders: Some(10),
        cache: CacheState::Unknown,
        files: Vec::new(),
    }
}

fn session() -> SearchSession {
    SearchSession::with_default_retention(
        SearchId::new("search-1").unwrap(),
        SearchIntent::free_text("anything".into()),
    )
}

#[test]
fn candidates_become_groups_in_rank_order() {
    let session = session();
    session.add_candidates(vec![
        candidate("a", "c1", "Show.S01E01.720p.HDTV"),
        candidate("a", "c2", "Show.S01E01.1080p.WEB-DL"),
    ]);
    let groups = session.all_groups();
    assert_eq!(groups.len(), 2);
    assert!(groups[0].quality >= groups[1].quality);
}

#[test]
fn a_shown_group_gains_the_second_source_without_moving() {
    let session = session();
    let hash = "6162636465666768696a6b6c6d6e6f7071727374";
    let mut first = candidate("a", "c1", "Show.S01E01.1080p.WEB-DL");
    first.info_hash = crate::domain::InfoHash::parse(hash).ok();
    first.locator = crate::domain::Locator::Torrent {
        info_hash: first.info_hash.clone(),
        source: TorrentSource::Magnet {
            uri: SensitiveUrl::new("magnet:?xt=urn:btih:abc"),
        },
    };
    let mut second = candidate("b", "c2", "Show.S01E01.1080p.WEB-DL");
    second.info_hash = crate::domain::InfoHash::parse(hash).ok();
    second.locator = crate::domain::Locator::Torrent {
        info_hash: second.info_hash.clone(),
        source: TorrentSource::Magnet {
            uri: SensitiveUrl::new("magnet:?xt=urn:btih:abc"),
        },
    };
    let id = first.id.clone();
    session.add_candidates(vec![first]);
    let before = session.all_groups();
    second.files.push(PackFileInfo {
        name: "E01.mkv".into(),
        path: "Season 1/E01.mkv".into(),
        size_bytes: 100,
        file_id: None,
        season: Some(1),
        episodes: vec![1],
    });
    let batch = session.add_candidates(vec![second]);
    let grab = session.candidate(&id).unwrap();
    assert_eq!(grab.source.as_str(), "a");
    assert_eq!(grab.files[0].path, "Season 1/E01.mkv");
    let after = session.all_groups();
    assert_eq!(before.len(), 1);
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].candidates.len(), 2);
    // The row keeps its place: index 0 in both.
    assert_eq!(batch.rows[0].0, 0);
}

#[test]
fn a_candidate_id_is_added_only_once() {
    let session = session();
    session.add_candidates(vec![candidate("a", "c1", "Show.S01E01.1080p.WEB-DL")]);
    let batch = session.add_candidates(vec![candidate("a", "c1", "Show.S01E01.1080p.WEB-DL")]);
    assert!(batch.rows.is_empty());
    assert_eq!(session.candidate_count(), 1);
    assert_eq!(session.group_count(), 1);
}

#[test]
fn a_candidate_is_resolved_by_its_id() {
    let session = session();
    session.add_candidates(vec![candidate("a", "c1", "Show.S01E01.1080p.WEB-DL")]);
    let found = session.candidate(&CandidateId::new("c1").unwrap());
    assert_eq!(
        found.map(|c| c.id.as_str().to_owned()),
        Some("c1".to_owned())
    );
    assert!(session
        .candidate(&CandidateId::new("nope").unwrap())
        .is_none());
}

#[test]
fn the_session_is_alive_while_it_runs_and_for_its_retention_after() {
    let session = session();
    assert!(session.is_alive());
    assert!(!session.is_finished());
    session.finish();
    assert!(session.is_finished());
    assert!(session.is_alive());
}

#[test]
fn the_cache_answers_change_the_candidates_and_are_reported() {
    let session = session();
    let mut candidate = candidate("a", "c1", "Show.S01E01.1080p.WEB-DL");
    candidate.info_hash =
        crate::domain::InfoHash::parse("6162636465666768696a6b6c6d6e6f7071727374").ok();
    session.add_candidates(vec![candidate]);
    let hash = crate::domain::InfoHash::parse("6162636465666768696a6b6c6d6e6f7071727374").unwrap();
    let provider = ProviderId::new("debrid").unwrap();
    let changed = session.apply_cache_stats(&[(hash, true, provider)]);
    assert_eq!(changed.len(), 1);
    assert!(matches!(changed[0].1, CacheState::Cached { .. }));
    // A second, identical answer changes nothing.
    assert!(session
        .apply_cache_stats(&[(
            crate::domain::InfoHash::parse("6162636465666768696a6b6c6d6e6f7071727374").unwrap(),
            true,
            ProviderId::new("debrid").unwrap(),
        )])
        .is_empty());
}

#[test]
fn a_hash_the_checker_did_not_answer_stays_unknown() {
    let session = session();
    let mut candidate = candidate("a", "c1", "Show.S01E01.1080p.WEB-DL");
    candidate.info_hash =
        crate::domain::InfoHash::parse("6162636465666768696a6b6c6d6e6f7071727374").ok();
    session.add_candidates(vec![candidate]);
    let other = crate::domain::InfoHash::parse("ffffffffffffffffffffffffffffffffffffffff").unwrap();
    let changed = session.apply_cache_stats(&[(other, true, ProviderId::new("d").unwrap())]);
    assert!(changed.is_empty());
    let found = session.candidate(&CandidateId::new("c1").unwrap()).unwrap();
    assert_eq!(found.cache, CacheState::Unknown);
}

#[test]
fn the_source_states_are_kept_per_source() {
    let session = session();
    session.set_source_state(SourceId::new("a").unwrap(), SourceState::Searching);
    session.set_source_state(SourceId::new("b").unwrap(), SourceState::Done { count: 3 });
    let states = session.source_states();
    assert_eq!(states.len(), 2);
    assert_eq!(
        states[&SourceId::new("b").unwrap()],
        SourceState::Done { count: 3 }
    );
}
