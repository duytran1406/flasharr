#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Tests of grouping: one parse per name, one group per release, coverage
//! from the parser (B-SRCH-13, B-SRCH-18, A-M3-3).

use super::*;
use crate::app::search::group::parse_release;
use crate::domain::{
    ids::{CandidateId, SourceId},
    locator::{SensitiveUrl, TorrentSource},
    release::{CacheState, ReleaseCandidate, ReleaseIdentity},
};

const HASH_HEX: &str = "6162636465666768696a6b6c6d6e6f7071727374";

fn torrent_candidate(source: &str, name: &str, hash: Option<&str>) -> ReleaseCandidate {
    let info_hash = hash.map(|h| crate::domain::InfoHash::parse(h).unwrap());
    ReleaseCandidate {
        id: CandidateId::new(format!("c-{source}")).unwrap(),
        source: SourceId::new(source).unwrap(),
        release: parse_release(name, None),
        locator: crate::domain::Locator::Torrent {
            info_hash: info_hash.clone(),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new(format!("magnet:?xt=urn:btih:{}", hash.unwrap_or("x"))),
            },
        },
        info_hash,
        seeders: None,
        cache: CacheState::Unknown,
    }
}

fn movie_candidate(source: &str, name: &str) -> ReleaseCandidate {
    ReleaseCandidate {
        id: CandidateId::new(format!("f-{source}")).unwrap(),
        source: SourceId::new(source).unwrap(),
        release: parse_release(name, None),
        locator: crate::domain::Locator::HostedFile {
            url: SensitiveUrl::new(format!("https://host/file/{source}")),
        },
        info_hash: None,
        seeders: None,
        cache: CacheState::Unknown,
    }
}

#[test]
fn the_same_hash_from_two_sources_is_one_group() {
    let mut groups = GroupSet::new();
    groups.insert(torrent_candidate(
        "prowlarr",
        "Show.S01E01.1080p.WEB-DL",
        Some(HASH_HEX),
    ));
    groups.insert(torrent_candidate(
        "stremio",
        "Show.S01E01.1080p.WEB-DL",
        Some(HASH_HEX),
    ));
    let all = groups.into_vec();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].candidates.len(), 2);
    assert_eq!(all[0].candidates[0].source.as_str(), "prowlarr");
    assert_eq!(all[0].candidates[1].source.as_str(), "stremio");
}

#[test]
fn base32_and_hex_hashes_group_together() {
    // B-SRCH-13: the same hash, once hex and once base32.
    let base32 = "MFRGGZDFMZTWQ2LKNNWG23TPOBYXE43U";
    let mut groups = GroupSet::new();
    groups.insert(torrent_candidate("a", "Show.S01E01.1080p", Some(HASH_HEX)));
    groups.insert(torrent_candidate("b", "Show.S01E01.1080p", Some(base32)));
    assert_eq!(groups.groups().len(), 1);
}

#[test]
fn different_hashes_are_different_groups() {
    let mut groups = GroupSet::new();
    groups.insert(torrent_candidate("a", "Show.S01E01.1080p", Some(HASH_HEX)));
    groups.insert(torrent_candidate(
        "b",
        "Show.S01E01.1080p",
        Some("ffffffffffffffffffffffffffffffffffffffff"),
    ));
    assert_eq!(groups.groups().len(), 2);
}

#[test]
fn the_same_hosted_file_is_one_group() {
    let mut groups = GroupSet::new();
    let mut first = movie_candidate("a", "Movie.2024.1080p.WEB-DL");
    let mut second = movie_candidate("b", "Movie.2024.1080p.WEB-DL");
    first.locator = crate::domain::Locator::HostedFile {
        url: SensitiveUrl::new("https://host/file/SAMECODE"),
    };
    second.locator = crate::domain::Locator::HostedFile {
        url: SensitiveUrl::new("https://host/file/SAMECODE"),
    };
    groups.insert(first);
    groups.insert(second);
    assert_eq!(groups.groups().len(), 1);
}

#[test]
fn coverage_comes_from_the_parse() {
    assert_eq!(
        coverage_of("Some.Show.S01E02.720p.HDTV"),
        Coverage::Episodes {
            season: 1,
            episodes: vec![2]
        }
    );
    assert_eq!(
        coverage_of("Some.Show.S02.1080p.WEB-DL"),
        Coverage::SeasonPack { season: 2 }
    );
    assert_eq!(coverage_of("Some.Movie.2019.1080p.BluRay"), Coverage::Movie);
}

#[test]
fn quality_comes_from_the_same_parse() {
    // B-SRCH-18: the identity filter and the ranking read one parse result.
    assert!(quality_of("Show.S01E01.1080p.WEB-DL") > quality_of("Show.S01E01.720p.HDTV"));
}

#[test]
fn a_group_takes_the_best_quality_and_most_seeders_of_its_offers() {
    let mut groups = GroupSet::new();
    let mut low = torrent_candidate("a", "Show.S01E01.720p.HDTV", Some(HASH_HEX));
    low.seeders = Some(30);
    let mut high = torrent_candidate("b", "Show.S01E01.2160p.WEB-DL", Some(HASH_HEX));
    high.seeders = Some(10);
    groups.insert(low);
    groups.insert(high);
    let group = groups.into_vec().remove(0);
    assert_eq!(group.quality, quality_of("Show.S01E01.2160p.WEB-DL"));
    assert_eq!(group.seeders, Some(30));
}

#[test]
fn the_row_carries_no_locator() {
    // A-M3-5: the browser holds ids only. The row type has no locator field,
    // which the compiler proves; this test pins the ids it does carry.
    let mut groups = GroupSet::new();
    groups.insert(torrent_candidate(
        "a",
        "Show.S01E01.1080p.WEB-DL",
        Some(HASH_HEX),
    ));
    groups.insert(torrent_candidate(
        "b",
        "Show.S01E01.1080p.WEB-DL",
        Some(HASH_HEX),
    ));
    let row = groups.into_vec().remove(0).to_row().unwrap();
    assert_eq!(row.id.as_str(), "c-a");
    assert_eq!(
        row.candidates,
        vec![
            CandidateId::new("c-a").unwrap(),
            CandidateId::new("c-b").unwrap()
        ]
    );
    assert_eq!(row.sources, vec!["a".to_owned(), "b".to_owned()]);
    assert_eq!(
        row.coverage,
        Coverage::Episodes {
            season: 1,
            episodes: vec![1]
        }
    );
}

#[test]
fn a_late_offer_of_a_shown_release_keeps_the_lead_id() {
    let mut groups = GroupSet::new();
    groups.insert(torrent_candidate(
        "a",
        "Show.S01E01.1080p.WEB-DL",
        Some(HASH_HEX),
    ));
    groups.insert(torrent_candidate(
        "b",
        "Show.S01E01.1080p.WEB-DL",
        Some(HASH_HEX),
    ));
    let group = groups.into_vec().remove(0);
    assert_eq!(group.lead_id().unwrap().as_str(), "c-a");
    assert_eq!(
        ReleaseIdentity::of(&group.candidates[0]),
        ReleaseIdentity::of(&group.candidates[1])
    );
}

#[test]
fn a_single_episode_torrent_and_a_hosted_file_are_two_rows_that_are_not_packs() {
    // B-SRCH-11: a one-episode torrent and a hosted file for the same episode
    // both appear (as two rows, since they are two different releases), and
    // neither is labelled a season pack.
    let mut groups = GroupSet::new();
    let torrent = torrent_candidate("indexer", "Show.S01E02.1080p.WEB-DL", Some(HASH_HEX));
    let file = movie_candidate("host", "Show.S01E02.1080p.WEB-DL");
    groups.insert(torrent);
    groups.insert(file);

    let rows: Vec<_> = groups
        .into_vec()
        .iter()
        .filter_map(|g| g.to_row())
        .collect();
    assert_eq!(rows.len(), 2);
    for row in &rows {
        assert_eq!(
            row.coverage,
            Coverage::Episodes {
                season: 1,
                episodes: vec![2]
            },
            "a one-episode release is not a pack: {row:?}"
        );
    }
    let mut sources: Vec<_> = rows.iter().flat_map(|row| row.sources.clone()).collect();
    sources.sort();
    assert_eq!(sources, vec!["host".to_owned(), "indexer".to_owned()]);
}

#[test]
fn a_movie_name_with_a_year_answers_a_request_without_one() {
    // B-SRCH-11 FIX: the request's year is the target, the file's year comes
    // from its own name, and a request without a year rejects nothing on the
    // year axis — the file's year stands in so the year bonus still applies.
    use crate::app::search::group::candidate_from_raw;
    use crate::domain::locator::SensitiveUrl;
    use crate::domain::media::{ExternalIds, MediaKind, MediaRef, Target};
    let raw = RawCandidate {
        name: "Eragon.2006.1080p.NF.WEB-DL.DDP5.1.x264_Viet Sub.mkv".to_owned(),
        file_name: None,
        size_bytes: Some(6_061_607_420),
        locator: crate::domain::Locator::HostedFile {
            url: SensitiveUrl::new("https://host/file/eragon".to_owned()),
        },
        info_hash: None,
        seeders: None,
        origin_label: None,
        cache_hint: None,
    };
    let intent = SearchIntent::from_request(&crate::app::search::intent::SearchRequest {
        media: MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds {
                tmdb: None,
                tvdb: None,
                imdb: None,
            },
            title: "Eragon".to_owned(),
            year: None,
        },
        target: Target::Movie,
        collection: None,
    });
    let candidate = candidate_from_raw(
        &raw,
        &SourceId::new("fshare-catalog").unwrap(),
        CandidateId::new("c-1").unwrap(),
        &intent,
    );
    assert!(
        candidate.is_some(),
        "a movie with its year must answer a year-less request"
    );
}
