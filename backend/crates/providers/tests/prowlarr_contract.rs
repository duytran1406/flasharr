//! The Prowlarr contract (`specs/torrent-debrid.md` rules P1-P12, S1-S7).
//!
//! The tests run against the fake Prowlarr of `common/fake_prowlarr.rs`, so
//! they check what the source really asked for, not only what it parsed.

// Test code: the workspace lints allow these only inside #[test] functions,
// not in the helpers and the fake server this test binary shares.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::fake_prowlarr::{self, Fake};
use flasharr_core::{
    domain::{
        ids::SourceId,
        locator::{Locator, TorrentSource},
        media::{ExternalIds, MediaKind, MediaRef, Target},
    },
    ports::{RawCandidate, SearchCaps, SearchQuery, SearchSource},
};
use flasharr_providers::prowlarr::{
    client::ProwlarrClient,
    download_ref::{self, DownloadRefs},
    source::ProwlarrSource,
};

fn ids() -> ExternalIds {
    ExternalIds {
        tmdb: Some(12345),
        tvdb: Some(999),
        imdb: Some("tt1234567".to_owned()),
    }
}

fn query(target: Target) -> SearchQuery {
    SearchQuery {
        media: MediaRef {
            kind: MediaKind::Series,
            ids: ids(),
            title: "Example Show".to_owned(),
            year: None,
        },
        target,
        aliases: Vec::new(),
    }
}

fn source(base: &str, _fake: &Fake) -> ProwlarrSource {
    let client = ProwlarrClient::new(
        base,
        flasharr_core::ports::Secret::new(fake_prowlarr::API_KEY),
    )
    .unwrap();
    ProwlarrSource::new(
        SourceId::new("prowlarr-test".to_owned()).unwrap(),
        client,
        DownloadRefs::new(),
        100,
        None,
    )
}

/// The locator of a candidate, as a plain string for comparison.
fn locator_of(candidate: &RawCandidate) -> String {
    match &candidate.locator {
        Locator::Torrent { source, .. } => match source {
            TorrentSource::Magnet { uri } => format!("magnet:{}", uri.expose()),
            TorrentSource::TorrentUrl { url } => url.expose().to_owned(),
            TorrentSource::TorrentBytes { filename, .. } => {
                format!("torrent-bytes:{}", filename.as_deref().unwrap_or("unnamed"))
            }
        },
        _ => "other".to_owned(),
    }
}

#[tokio::test]
async fn the_indexer_list_keeps_enabled_torrent_indexers_only() {
    let (base, fake) = fake_prowlarr::start().await;
    let source = source(&base, &fake);
    let client = ProwlarrClient::new(
        &base,
        flasharr_core::ports::Secret::new(fake_prowlarr::API_KEY),
    )
    .unwrap();
    let indexers = client.indexers().await.unwrap();
    let names: Vec<&str> = indexers
        .iter()
        .map(|indexer| indexer.name.as_str())
        .collect();
    assert_eq!(
        names,
        vec![
            "Example TV",
            "Example Movies",
            "Example General",
            "Example General Mirror"
        ]
    );
    let _ = source;
}

#[tokio::test]
async fn one_search_asks_each_lane_once_and_never_twice() {
    let (base, fake) = fake_prowlarr::start().await;
    let source = source(&base, &fake);
    source
        .search(&query(Target::Episode {
            season: 2,
            episode: 3,
        }))
        .await
        .unwrap();
    let requests = fake.search_requests();
    assert!(!requests.is_empty());
    assert_eq!(fake.duplicate_searches(), 0, "no request may be made twice");
    // Every request names the season, and the episode one names the episode.
    assert!(fake.count_pair("season", "2") >= 1);
    assert_eq!(fake.count_pair("episode", "3"), 1);
    // The aggregate query runs once.
    assert_eq!(fake.count_pair("type", "search"), 1);
    assert!(fake.all_keyed(), "every request carries the API key header");
}

#[tokio::test]
async fn the_search_shape_follows_the_target() {
    let (base, fake) = fake_prowlarr::start().await;
    let source = source(&base, &fake);
    source
        .search(&query(Target::Season { season: 2 }))
        .await
        .unwrap();
    // A season search asks for the season, not an episode.
    assert_eq!(fake.count_pair("episode", "3"), 0);
    assert!(fake.count_pair("season", "2") >= 1);
}

#[tokio::test]
async fn the_api_key_never_reaches_a_candidate() {
    let (base, fake) = fake_prowlarr::start().await;
    let source = source(&base, &fake);
    let candidates = source
        .search(&query(Target::Episode {
            season: 2,
            episode: 3,
        }))
        .await
        .unwrap();
    assert!(!candidates.is_empty());
    for candidate in &candidates {
        let locator = locator_of(candidate);
        assert!(
            !locator.contains(fake_prowlarr::API_KEY),
            "the API key must not be exposed: {locator}"
        );
        assert!(
            !locator.contains("apikey"),
            "the API key must not be exposed"
        );
    }
}

#[tokio::test]
async fn a_download_url_becomes_an_opaque_reference() {
    let (base, fake) = fake_prowlarr::start().await;
    let source = source(&base, &fake);
    let candidates = source
        .search(&query(Target::Episode {
            season: 2,
            episode: 3,
        }))
        .await
        .unwrap();
    let download = candidates
        .iter()
        .find(|candidate| {
            matches!(
                candidate.locator,
                Locator::Torrent {
                    source: TorrentSource::TorrentUrl { .. },
                    ..
                }
            )
        })
        .expect("a download url result");
    let locator = locator_of(download);
    assert!(locator.starts_with("prowlarr-ref://"), "{locator}");
    let reference = locator.trim_start_matches("prowlarr-ref://");
    assert!(!reference.contains("indexer.example.test"));
    // The reference resolves to the raw url, which does carry the key.
    let raw = source.refs().resolve(reference).unwrap();
    assert!(raw.contains("indexer.example.test"));
}

#[tokio::test]
async fn a_magnet_stays_a_magnet() {
    let (base, fake) = fake_prowlarr::start().await;
    let source = source(&base, &fake);
    let candidates = source
        .search(&query(Target::Episode {
            season: 2,
            episode: 3,
        }))
        .await
        .unwrap();
    let magnet = candidates
        .iter()
        .find(|candidate| locator_of(candidate).starts_with("magnet:"))
        .expect("a magnet result");
    assert!(locator_of(magnet).contains("0123456789abcdef0123456789abcdef01234567"));
    assert_eq!(
        magnet.info_hash.as_ref().map(|hash| hash.as_str()),
        Some("0123456789abcdef0123456789abcdef01234567")
    );
}

#[tokio::test]
async fn the_same_release_is_one_candidate() {
    let (base, fake) = fake_prowlarr::start().await;
    let source = source(&base, &fake);
    let candidates = source
        .search(&query(Target::Episode {
            season: 2,
            episode: 3,
        }))
        .await
        .unwrap();
    let hashes: Vec<&str> = candidates
        .iter()
        .filter_map(|candidate| candidate.info_hash.as_ref().map(|hash| hash.as_str()))
        .collect();
    let mut unique = hashes.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(hashes.len(), unique.len(), "the same hash is one candidate");
}

#[tokio::test]
async fn a_torznab_xml_answer_parses_like_the_json_one() {
    let (base, fake) = fake_prowlarr::start().await;
    *fake.xml.lock().unwrap() = true;
    let source = source(&base, &fake);
    let candidates = source
        .search(&query(Target::Episode {
            season: 2,
            episode: 3,
        }))
        .await
        .unwrap();
    assert!(!candidates.is_empty());
    let episode = candidates
        .iter()
        .find(|candidate| candidate.name.contains("S02E03"))
        .expect("the episode");
    assert_eq!(episode.size_bytes, Some(1_468_006_400));
    assert_eq!(episode.seeders, Some(34));
    assert!(
        episode.info_hash.is_none(),
        "a link without a hash carries none"
    );
    // The special episode keeps its entities decoded.
    let special = candidates
        .iter()
        .find(|candidate| candidate.name.contains("Special"))
        .expect("the special episode");
    assert_eq!(
        special.name,
        "Example Show & Special S01 'Best' \"Episode\" 720p"
    );
    assert_eq!(special.seeders, Some(7));
}

#[tokio::test]
async fn a_wrong_api_key_is_an_auth_error() {
    let (base, _fake) = fake_prowlarr::start().await;
    let client =
        ProwlarrClient::new(&base, flasharr_core::ports::Secret::new("WRONG-KEY")).unwrap();
    let error = client.indexers().await.unwrap_err();
    assert_eq!(
        error.class(),
        &flasharr_core::domain::ErrorClass::Auth,
        "{error}"
    );
}

#[tokio::test]
async fn a_torrent_is_fetched_through_the_guard() {
    let (base, _fake) = fake_prowlarr::start().await;
    let client = ProwlarrClient::new(
        &base,
        flasharr_core::ports::Secret::new(fake_prowlarr::API_KEY),
    )
    .unwrap();
    let refs = DownloadRefs::new();
    let reference = refs.insert(format!("{base}/download?ref=season"));
    let fetched = download_ref::fetch_torrent(&refs, client.base(), client.api_key(), &reference)
        .await
        .unwrap();
    assert!(!fetched.bytes.is_empty());
    // The bencoded fixture has the hash of its own info dictionary.
    assert_eq!(
        fetched.info_hash.as_ref().map(|hash| hash.as_str()),
        Some("6eaf2d89d7a8e1ea1c640340f6b49e9126cc3df1")
    );
}

#[tokio::test]
async fn an_expired_or_unknown_reference_is_refused() {
    let (base, _fake) = fake_prowlarr::start().await;
    let client = ProwlarrClient::new(
        &base,
        flasharr_core::ports::Secret::new(fake_prowlarr::API_KEY),
    )
    .unwrap();
    let refs = DownloadRefs::new();
    let error = match download_ref::fetch_torrent(&refs, client.base(), client.api_key(), "no-such")
        .await
    {
        Err(error) => error,
        Ok(_) => panic!("an unknown reference must not fetch"),
    };
    assert_eq!(error.class(), &flasharr_core::domain::ErrorClass::Invalid);
}

#[tokio::test]
async fn the_source_declares_what_it_can_search() {
    let (base, fake) = fake_prowlarr::start().await;
    let source = source(&base, &fake);
    let caps: SearchCaps = source.capabilities();
    assert!(caps.movies);
    assert!(caps.episodes);
    assert!(caps.season_packs);
}

/// A Newznab-style indexer gives Prowlarr a download url with no info hash
/// (B-EMU-NEW-1, found on staging in M5-6). Reading the redirect's magnet is
/// what gives such a candidate its hash, so the Newznab feed can emit it.
#[tokio::test]
async fn peeking_a_download_url_returns_the_magnet_it_redirects_to() {
    let (base, fake) = fake_prowlarr::start().await;
    let hash = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    *fake.magnet_redirect.lock().unwrap() = Some(format!(
        "magnet:?xt=urn:btih:{hash}&dn=Example+Show+S02&tr=udp%3A%2F%2Ftracker.example.test%3A80%2Fannounce"
    ));
    let client = ProwlarrClient::new(
        &base,
        flasharr_core::ports::Secret::new(fake_prowlarr::API_KEY),
    )
    .unwrap();
    let refs = DownloadRefs::new();
    let reference = refs.insert(format!("{base}/download?ref=season"));
    let peeked = download_ref::peek_magnet(&refs, client.base(), client.api_key(), &reference)
        .await
        .unwrap()
        .expect("a magnet redirect");
    assert_eq!(peeked.info_hash.as_str(), hash);
    assert_eq!(
        peeked.trackers,
        vec!["udp://tracker.example.test:80/announce"]
    );
    assert!(peeked.uri.starts_with("magnet:?xt=urn:btih:"));
    // The key the probe carried never comes back in the magnet.
    assert!(!peeked.uri.contains(fake_prowlarr::API_KEY));
}

/// A download url that answers a body rather than a redirect has no magnet to
/// read: the probe reports nothing and the search is unaffected.
#[tokio::test]
async fn peeking_a_download_url_without_a_redirect_finds_no_magnet() {
    let (base, _fake) = fake_prowlarr::start().await;
    let client = ProwlarrClient::new(
        &base,
        flasharr_core::ports::Secret::new(fake_prowlarr::API_KEY),
    )
    .unwrap();
    let refs = DownloadRefs::new();
    let reference = refs.insert(format!("{base}/download?ref=season"));
    assert!(
        download_ref::peek_magnet(&refs, client.base(), client.api_key(), &reference)
            .await
            .unwrap()
            .is_none()
    );
}

/// An unknown reference has nothing to peek at.
#[tokio::test]
async fn peeking_an_unknown_reference_is_none_not_an_error() {
    let (base, _fake) = fake_prowlarr::start().await;
    let client = ProwlarrClient::new(
        &base,
        flasharr_core::ports::Secret::new(fake_prowlarr::API_KEY),
    )
    .unwrap();
    let refs = DownloadRefs::new();
    assert!(
        download_ref::peek_magnet(&refs, client.base(), client.api_key(), "no-such")
            .await
            .unwrap()
            .is_none()
    );
}
