#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Tests of the group rank (B-SRCH-17: 1080p over 720p; cache is a ranking
//! input; equal ranks keep arrival order — B-SRCH-09).

use super::*;
use crate::domain::{
    ids::{CandidateId, ProviderId, SourceId},
    release::{CacheState, ReleaseCandidate},
};

fn group(name: &str, quality: i32, seeders: Option<u32>, cached: bool) -> CandidateGroup {
    let release = crate::app::search::group::parse_release(name, None);
    let coverage = release.coverage.clone();
    let mut cache = CacheState::Unknown;
    if cached {
        cache = CacheState::Cached {
            provider: ProviderId::new("debrid").unwrap(),
        };
    }
    CandidateGroup {
        coverage,
        candidates: vec![ReleaseCandidate {
            id: CandidateId::new(name).unwrap(),
            source: SourceId::new("s").unwrap(),
            release,
            locator: crate::domain::Locator::HostedFile {
                url: crate::domain::SensitiveUrl::new("https://host/file/x"),
            },
            info_hash: None,
            seeders,
            cache,
            files: Vec::new(),
        }],
        quality,
        seeders,
    }
}

#[test]
fn quality_beats_seeders_beats_nothing() {
    let hd = group("Show.S01E01.1080p.WEB-DL", 120, None, false);
    let sd = group("Show.S01E01.720p.HDTV", 70, None, false);
    assert!(rank_group(&hd) > rank_group(&sd));
}

#[test]
fn a_cached_release_outranks_an_equal_one() {
    let plain = group("Show.S01E01.1080p.WEB-DL", 120, None, false);
    let cached = group("Show.S01E01.1080p.WEB-DL", 120, None, true);
    assert!(rank_group(&cached) > rank_group(&plain));
    assert!((rank_group(&cached) - rank_group(&plain) - 0.05).abs() < 1e-6);
}

#[test]
fn more_seeders_help_but_quality_wins() {
    let quality = group("Show.S01E01.1080p.WEB-DL", 120, None, false);
    let seeded = group("Show.S01E01.720p.HDTV", 70, Some(10_000), false);
    assert!(rank_group(&quality) > rank_group(&seeded));
}

#[test]
fn groups_with_equal_rank_keep_their_order() {
    let a = group("Show.S01E01.1080p.WEB-DL", 120, None, false);
    let b = group("Other.S01E01.1080p.WEB-DL", 120, None, false);
    let first_id = a.candidates[0].id.clone();
    let ranked = rank_groups(vec![a, b]);
    assert_eq!(ranked[0].candidates[0].id, first_id);
    assert_eq!(ranked.len(), 2);
}
