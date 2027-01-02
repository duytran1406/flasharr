//! Contract tests of the Stremio client and source against the fake add-on.

// Test code: the workspace lints allow these only inside #[test] functions,
// not in the helpers and the fake server this test binary shares.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::{collections::BTreeSet, sync::Arc, time::Duration};

use common::fake_stremio::FakeAddon;
use flasharr_core::{
    domain::{
        ids::SourceId,
        media::{ExternalIds, MediaKind, MediaRef, Target},
    },
    ports::{SearchQuery, SearchSource, Secret},
};
use flasharr_providers::stremio::{
    client::StremioClient,
    coverage::compute_coverage,
    episode::episode_of,
    library::EpisodeLibrary,
    manifest::{parse_install_url, Manifest},
    season::{next_wave, representative_seeds},
    source::{StremioSource, PER_ADDON_CONCURRENCY},
    streams::StreamCandidate,
};
use reqwest::Url;
use tokio::sync::Semaphore;

/// The manifest the fake add-on serves.
fn manifest() -> Manifest {
    serde_json::from_str(include_str!("fixtures/stremio/manifest.json")).unwrap()
}

/// A source over the fake add-on.
fn source(addon: &FakeAddon) -> StremioSource {
    StremioSource::without_library(
        SourceId::new("fixture-addon").unwrap(),
        "community.stremio.fixture".into(),
        "Fixture Addon".into(),
        Secret::new(addon.install_url()),
        manifest(),
        Arc::new(Semaphore::new(PER_ADDON_CONCURRENCY)),
    )
    .with_client_factory(Arc::new(|| {
        Ok(StremioClient::for_test(Duration::from_secs(5)))
    }))
}

fn movie_query() -> SearchQuery {
    SearchQuery {
        media: MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds {
                imdb: Some("tt1234567".into()),
                tmdb: Some(999),
                tvdb: None,
            },
            title: "Fixture Movie".into(),
            year: Some(2024),
        },
        target: Target::Movie,
        aliases: Vec::new(),
    }
}

#[tokio::test]
async fn the_client_reads_the_manifest() {
    let addon = common::fake_stremio::start().await;
    let url = Url::parse(&addon.install_url()).unwrap();
    let client = StremioClient::for_test(Duration::from_secs(5));

    let read = client.manifest(&url).await.unwrap();
    assert_eq!(read.id, "community.stremio.fixture");
    assert_eq!(read.types, vec!["movie".to_owned(), "series".to_owned()]);
}

#[tokio::test]
async fn the_client_reads_movie_streams() {
    let addon = common::fake_stremio::start().await;
    let url = Url::parse(&addon.install_url()).unwrap();
    let client = StremioClient::for_test(Duration::from_secs(5));

    let streams = client.movie(&url, "tt1234567").await.unwrap();
    // The stream without an info hash is dropped.
    assert_eq!(streams.len(), 2);
    assert_eq!(streams[0].file_idx, Some(2));
    assert_eq!(
        streams[0].behavior_hints.filename.as_deref(),
        Some("Show.S01E02.1080p.x264-TEST.mkv")
    );
    assert_eq!(streams[0].behavior_hints.video_size, Some(1434497959));
    assert_eq!(
        streams[0].behavior_hints.binge_group.as_deref(),
        Some("fixture-group")
    );

    // The path is the one a Stremio add-on expects.
    assert!(addon
        .paths()
        .iter()
        .any(|path| path.ends_with("/stream/movie/tt1234567.json")));
}

#[tokio::test]
async fn the_client_reads_episode_streams() {
    let addon = common::fake_stremio::start().await;
    let url = Url::parse(&addon.install_url()).unwrap();
    let client = StremioClient::for_test(Duration::from_secs(5));

    client.series(&url, "tt1234567", 1, 2).await.unwrap();
    assert!(addon
        .paths()
        .iter()
        .any(|path| path.ends_with("/stream/series/tt1234567:1:2.json")));
}

#[tokio::test]
async fn the_source_turns_streams_into_candidates() {
    let addon = common::fake_stremio::start().await;
    let source = source(&addon);

    let candidates = source.search(&movie_query()).await.unwrap();
    assert_eq!(candidates.len(), 2);
    // The hexadecimal hash stays as it is.
    assert_eq!(
        candidates[0].info_hash.as_ref().unwrap().as_str(),
        "0123456789abcdef0123456789abcdef01234567"
    );
    // The base32 hash is normalised, so the same torrent is one candidate.
    assert_eq!(candidates[1].info_hash.as_ref().unwrap().as_str().len(), 40);
    assert!(candidates[1]
        .info_hash
        .as_ref()
        .unwrap()
        .as_str()
        .bytes()
        .all(|byte| byte.is_ascii_hexdigit()));
    assert_eq!(candidates[0].origin_label.as_deref(), Some("Fixture Addon"));
}

#[tokio::test]
async fn the_source_asks_the_addon_with_the_imdb_id() {
    let addon = common::fake_stremio::start().await;
    let source = source(&addon);

    source.search(&movie_query()).await.unwrap();
    assert!(addon
        .paths()
        .iter()
        .any(|path| path.ends_with("/stream/movie/tt1234567.json")));
}

#[tokio::test]
async fn a_tmdb_only_addon_is_never_asked_with_an_imdb_id() {
    let addon = common::fake_stremio::start().await;
    let mut read = manifest();
    read.id_prefixes = Some(vec!["tmdb:".into()]);
    let source = StremioSource::without_library(
        SourceId::new("fixture-addon").unwrap(),
        "community.stremio.fixture".into(),
        "Fixture Addon".into(),
        Secret::new(addon.install_url()),
        read,
        Arc::new(Semaphore::new(PER_ADDON_CONCURRENCY)),
    )
    .with_client_factory(Arc::new(|| {
        Ok(StremioClient::for_test(Duration::from_secs(5)))
    }));

    // With a TMDB id the add-on is asked, but with the TMDB id.
    let candidates = source.search(&movie_query()).await.unwrap();
    assert_eq!(candidates.len(), 2);
    assert!(addon
        .paths()
        .iter()
        .any(|path| path.ends_with("/stream/movie/tmdb:999.json")));

    // Without a TMDB id the add-on is not asked at all.
    let mut query = movie_query();
    query.media.ids.tmdb = None;
    let before = addon.paths().len();
    let candidates = source.search(&query).await.unwrap();
    assert!(candidates.is_empty());
    assert_eq!(addon.paths().len(), before, "the add-on was asked anyway");
}

#[tokio::test]
async fn the_install_url_is_normalised() {
    let url = parse_install_url("stremio://fixture.addon.test/xyz").unwrap();
    assert_eq!(url.scheme(), "https");
    assert_eq!(url.host_str(), Some("fixture.addon.test"));
    assert!(url.path().ends_with("manifest.json"));

    let with_query = parse_install_url("https://a.test/manifest.json?token=abc").unwrap();
    assert_eq!(with_query.query(), Some("token=abc"));

    // Plain HTTP is refused.
    assert!(parse_install_url("http://a.test/manifest.json").is_err());
}

#[tokio::test]
async fn the_season_search_skips_episodes_the_library_has() {
    let addon = common::fake_stremio::start().await;
    let source = StremioSource::new(
        SourceId::new("fixture-addon").unwrap(),
        "community.stremio.fixture".into(),
        "Fixture Addon".into(),
        Secret::new(addon.install_url()),
        manifest(),
        Arc::new(Semaphore::new(PER_ADDON_CONCURRENCY)),
        Arc::new(EpisodeLibraryStub::new([1, 2, 3])),
    )
    .with_client_factory(Arc::new(|| {
        Ok(StremioClient::for_test(Duration::from_secs(5)))
    }));

    let media = MediaRef {
        kind: MediaKind::Series,
        ids: ExternalIds {
            imdb: Some("tt1234567".into()),
            tmdb: None,
            tvdb: None,
        },
        title: "Fixture Show".into(),
        year: None,
    };
    let episodes: Vec<u32> = (1..=10).collect();
    source.search_season(&media, 1, &episodes).await.unwrap();

    // Episodes 1 to 3 are held by the library, so they are never asked for.
    let paths = addon.paths();
    for episode in 1..=3 {
        let path = format!("/fixture/stream/series/tt1234567:1:{episode}.json");
        assert!(
            !paths.iter().any(|seen| seen == &path),
            "episode {episode} was asked for although the library has it"
        );
    }
    // The first, middle and last remaining episode are asked for first.
    assert!(paths
        .iter()
        .any(|path| path.ends_with("/stream/series/tt1234567:1:4.json")));
    assert!(paths
        .iter()
        .any(|path| path.ends_with("/stream/series/tt1234567:1:7.json")));
    assert!(paths
        .iter()
        .any(|path| path.ends_with("/stream/series/tt1234567:1:10.json")));
}

#[tokio::test]
async fn the_season_search_stops_when_every_episode_is_covered() {
    let addon = common::fake_stremio::start().await;
    let source = source(&addon);
    let media = MediaRef {
        kind: MediaKind::Series,
        ids: ExternalIds {
            imdb: Some("tt1234567".into()),
            tmdb: None,
            tvdb: None,
        },
        title: "Fixture Show".into(),
        year: None,
    };

    // The fake answers with a stream for episode 2 and episode 3 of season 1,
    // so the episode 2 request covers episode 2 and the search converges.
    source.search_season(&media, 1, &[1, 2, 3]).await.unwrap();

    let paths = addon.paths();
    // Episode 1 is asked for (it is a seed), but the search does not ask again
    // for an episode it already asked for.
    let asked: Vec<&String> = paths
        .iter()
        .filter(|path| path.contains("/stream/series/"))
        .collect();
    let mut unique = BTreeSet::new();
    for path in &asked {
        unique.insert((*path).clone());
    }
    assert_eq!(unique.len(), asked.len(), "an episode was asked for twice");
}

/// A library that holds the given episodes of season 1.
struct EpisodeLibraryStub {
    episodes: BTreeSet<u32>,
}

impl EpisodeLibraryStub {
    fn new(episodes: impl IntoIterator<Item = u32>) -> Self {
        Self {
            episodes: episodes.into_iter().collect(),
        }
    }
}

#[async_trait::async_trait]
impl EpisodeLibrary for EpisodeLibraryStub {
    async fn present_episodes(
        &self,
        _media: &MediaRef,
        _season: u32,
    ) -> Result<BTreeSet<u32>, flasharr_core::domain::CoreError> {
        Ok(self.episodes.clone())
    }
}

#[test]
fn the_seeds_are_the_first_the_middle_and_the_last() {
    let targets: BTreeSet<u32> = (1..=9).collect();
    assert_eq!(representative_seeds(&targets), vec![1, 5, 9]);
}

#[test]
fn the_next_wave_skips_what_is_covered_and_what_was_asked() {
    let targets: BTreeSet<u32> = (1..=10).collect();
    let covered: BTreeSet<u32> = [1, 2].into_iter().collect();
    let queried: BTreeSet<u32> = [1, 2, 3, 4, 5].into_iter().collect();
    assert_eq!(
        next_wave(&targets, &covered, &queried, 6),
        vec![6, 7, 8, 9, 10]
    );
}

#[test]
fn the_coverage_of_a_pack_is_its_episodes() {
    let targets: BTreeSet<u32> = (1..=5).collect();
    let results = vec![(
        1,
        vec![StreamCandidate {
            info_hash: "a".repeat(40),
            file_idx: Some(0),
            behavior_hints: flasharr_providers::stremio::streams::BehaviorHints {
                filename: Some("Show.S01E01.mkv".into()),
                ..Default::default()
            },
            debrid: None,
            playback_url: None,
            proxy_headers: Vec::new(),
            stream_format: flasharr_core::domain::locator::StreamFormat::Unknown,
            is_hls: false,
            is_dash: false,
        }],
    )];
    let covered = compute_coverage(1, &targets, &results);
    assert_eq!(covered, BTreeSet::from([1]));
}

#[test]
fn an_episode_is_read_from_a_file_name() {
    assert_eq!(episode_of("Show.S01E02.mkv", 1), Some(2));
    assert_eq!(episode_of("Show.S01E02.mkv", 2), None);
}
