//! Tests of `StremioSource` that need no network.

use std::sync::Arc;

use flasharr_core::{
    domain::{
        ids::SourceId,
        media::{ExternalIds, MediaKind, MediaRef, Target},
    },
    ports::{SearchCaps, SearchQuery, SearchSource, Secret},
};
use tokio::sync::Semaphore;

use crate::stremio::{
    manifest::Manifest,
    source::{StremioSource, PER_ADDON_CONCURRENCY},
};

fn manifest(types: &[&str], id_prefixes: Option<&[&str]>) -> Manifest {
    Manifest {
        id: "test-addon".into(),
        name: "Test".into(),
        version: "1".into(),
        resources: vec![serde_json::json!("stream")],
        types: types.iter().map(|t| (*t).to_owned()).collect(),
        id_prefixes: id_prefixes.map(|p| p.iter().map(|s| (*s).to_owned()).collect()),
        ..Manifest::default()
    }
}

fn source(manifest: Manifest) -> StremioSource {
    StremioSource::without_library(
        SourceId::new("test-addon").unwrap(),
        "test-addon".into(),
        "Test".into(),
        Secret::new("https://example.com/addon/manifest.json"),
        manifest,
        Arc::new(Semaphore::new(PER_ADDON_CONCURRENCY)),
    )
}

fn query(imdb: Option<&str>, tmdb: Option<u32>) -> SearchQuery {
    SearchQuery {
        media: MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds {
                imdb: imdb.map(str::to_owned),
                tmdb,
                tvdb: None,
            },
            title: "Test".into(),
            year: None,
        },
        target: Target::Movie,
        aliases: Vec::new(),
    }
}

#[test]
fn a_tmdb_only_addon_is_asked_with_the_tmdb_id() {
    let source = source(manifest(&["movie"], Some(&["tmdb:"])));
    assert!(source.accepts_only_tmdb());
    assert_eq!(
        source.pick_id(&query(Some("tt1234"), Some(567))),
        Some("tmdb:567".to_owned())
    );
}

#[test]
fn a_tmdb_only_addon_is_skipped_without_a_tmdb_id() {
    let source = source(manifest(&["movie"], Some(&["tmdb:"])));
    assert_eq!(source.pick_id(&query(Some("tt1234"), None)), None);
}

#[test]
fn an_addon_without_prefixes_is_asked_with_the_imdb_id() {
    let source = source(manifest(&["movie"], None));
    assert!(!source.accepts_only_tmdb());
    assert_eq!(
        source.pick_id(&query(Some("tt1234"), Some(567))),
        Some("tt1234".to_owned())
    );
}

#[test]
fn an_addon_with_imdb_and_tmdb_prefixes_is_asked_with_imdb() {
    let source = source(manifest(&["movie"], Some(&["tt", "tmdb:"])));
    assert!(!source.accepts_only_tmdb());
    assert_eq!(
        source.pick_id(&query(Some("tt1234"), Some(567))),
        Some("tt1234".to_owned())
    );
}

#[test]
fn capabilities_follow_the_manifest_types() {
    let movie = source(manifest(&["movie"], None)).capabilities();
    let series = source(manifest(&["series"], None)).capabilities();
    assert_eq!(
        movie,
        SearchCaps {
            movies: true,
            episodes: false,
            season_packs: false,
            needs_external_ids: true
        }
    );
    assert_eq!(
        series,
        SearchCaps {
            movies: false,
            episodes: true,
            season_packs: false,
            needs_external_ids: true
        }
    );
}

#[test]
fn a_base32_hash_becomes_hexadecimal() {
    use crate::stremio::streams::{BehaviorHints, StreamCandidate};

    let source = source(manifest(&["movie"], None));
    let candidates = source.streams_to_candidates(vec![StreamCandidate {
        info_hash: "abcdefghijklmnopqrstuvwxyz234567".into(),
        file_idx: Some(1),
        behavior_hints: BehaviorHints {
            filename: Some("x.mkv".into()),
            ..BehaviorHints::default()
        },
        debrid: None,
        playback_url: None,
        proxy_headers: Vec::new(),
        stream_format: flasharr_core::domain::locator::StreamFormat::Unknown,
        is_hls: false,
        is_dash: false,
    }]);
    assert_eq!(candidates.len(), 1);
    let hash = candidates[0].info_hash.as_ref().unwrap().as_str();
    assert_eq!(hash.len(), 40);
    assert!(hash.bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert_eq!(candidates[0].name, "x.mkv");
}

#[test]
fn a_stream_without_a_filename_is_named_after_the_addon() {
    use crate::stremio::streams::StreamCandidate;

    let source = source(manifest(&["movie"], None));
    let candidates = source.streams_to_candidates(vec![StreamCandidate {
        info_hash: "a".repeat(40),
        file_idx: None,
        behavior_hints: Default::default(),
        debrid: None,
        playback_url: None,
        proxy_headers: Vec::new(),
        stream_format: flasharr_core::domain::locator::StreamFormat::Unknown,
        is_hls: false,
        is_dash: false,
    }]);
    assert_eq!(candidates[0].name, "Test stream");
    assert_eq!(candidates[0].file_name, None);
}

#[test]
fn stream_title_seeders_and_parsed_size_populate_candidate_when_filename_omitted() {
    use crate::stremio::streams::{BehaviorHints, StreamCandidate};

    let source = source(manifest(&["movie"], None));
    let candidates = source.streams_to_candidates(vec![StreamCandidate {
        info_hash: "b".repeat(40),
        file_idx: Some(0),
        behavior_hints: BehaviorHints {
            stream_title: Some("Dune.Part.Two.2024.2160p.WEB-DL.mkv".into()),
            seeders: Some(88),
            parsed_size: Some(18_200_000_000),
            ..BehaviorHints::default()
        },
        debrid: None,
        playback_url: None,
        proxy_headers: Vec::new(),
        stream_format: flasharr_core::domain::locator::StreamFormat::Unknown,
        is_hls: false,
        is_dash: false,
    }]);
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].name, "Dune.Part.Two.2024.2160p.WEB-DL.mkv");
    assert_eq!(
        candidates[0].file_name.as_deref(),
        Some("Dune.Part.Two.2024.2160p.WEB-DL.mkv")
    );
    assert_eq!(candidates[0].seeders, Some(88));
    assert_eq!(candidates[0].size_bytes, Some(18_200_000_000));
}

#[test]
fn embedded_debrid_streams_become_cached_hosted_files_and_uncached_stay_torrents() {
    use crate::stremio::streams::{BehaviorHints, DebridStreamHint, StreamCandidate};
    use flasharr_core::domain::{
        ids::ProviderId,
        locator::{Locator, SensitiveUrl},
        release::CacheState,
    };

    let source = source(manifest(&["series"], None));
    let candidates = source.streams_to_candidates(vec![
        StreamCandidate {
            info_hash: String::new(),
            file_idx: Some(0),
            behavior_hints: BehaviorHints {
                filename: Some("Penguins.S01E01.1080p.mkv".into()),
                ..BehaviorHints::default()
            },
            debrid: Some(DebridStreamHint {
                provider: "torbox".into(),
                instant_cached: true,
            }),
            playback_url: Some(SensitiveUrl::new(
                "https://comet.elfhosted.com/cfg/playback/ep1",
            )),
            proxy_headers: Vec::new(),
            stream_format: flasharr_core::domain::locator::StreamFormat::Unknown,
            is_hls: false,
            is_dash: false,
        },
        StreamCandidate {
            info_hash: "c".repeat(40),
            file_idx: Some(0),
            behavior_hints: BehaviorHints {
                filename: Some("Penguins.S01E01.720p.mkv".into()),
                ..BehaviorHints::default()
            },
            debrid: Some(DebridStreamHint {
                provider: "torbox".into(),
                instant_cached: false,
            }),
            playback_url: Some(SensitiveUrl::new(
                "https://torrentio.strem.fun/resolve/torbox/key/cccccccccccccccccccccccccccccccccccccccc/0/ep1.mkv",
            )),
            proxy_headers: Vec::new(),
            stream_format: flasharr_core::domain::locator::StreamFormat::Unknown,
            is_hls: false,
            is_dash: false,
        },
        // Uncached stream with no info_hash must be skipped (never download placeholder clip).
        StreamCandidate {
            info_hash: String::new(),
            file_idx: None,
            behavior_hints: BehaviorHints {
                filename: Some("Penguins.S01E01.480p.mkv".into()),
                ..BehaviorHints::default()
            },
            debrid: Some(DebridStreamHint {
                provider: "torbox".into(),
                instant_cached: false,
            }),
            playback_url: Some(SensitiveUrl::new(
                "https://comet.elfhosted.com/cfg/playback/uncached",
            )),
            proxy_headers: Vec::new(),
            stream_format: flasharr_core::domain::locator::StreamFormat::Unknown,
            is_hls: false,
            is_dash: false,
        },
    ]);

    assert_eq!(candidates.len(), 2);
    assert!(matches!(candidates[0].locator, Locator::HostedFile { .. }));
    assert_eq!(candidates[0].info_hash, None);
    assert_eq!(
        candidates[0].cache_hint,
        Some(CacheState::Cached {
            provider: ProviderId::new("torbox").unwrap(),
        })
    );

    assert!(matches!(candidates[1].locator, Locator::Torrent { .. }));
    assert_eq!(candidates[1].cache_hint, None);
    assert_eq!(
        candidates[1].info_hash.as_ref().map(|h| h.as_str()),
        Some("cccccccccccccccccccccccccccccccccccccccc")
    );
}

#[test]
fn instant_cached_season_pack_with_hash_keeps_torrent_locator_and_cache_hint() {
    use crate::stremio::streams::{BehaviorHints, DebridStreamHint, StreamCandidate};
    use flasharr_core::domain::{
        ids::ProviderId,
        locator::{Locator, SensitiveUrl},
        release::CacheState,
    };

    let hash = "2a614c42af1a7809cc73a60c1e267a75b3bd671c";
    let candidates = source(manifest(&["series"], None)).streams_to_candidates(vec![
        StreamCandidate {
            info_hash: hash.into(),
            file_idx: None,
            behavior_hints: BehaviorHints {
                filename: Some(
                    "Marvels Spidey And His Amazing Friends S01 1080p HULU WEBRip DDP5 1 x264-LAZY"
                        .into(),
                ),
                video_size: Some(25_512_000_000),
                ..BehaviorHints::default()
            },
            debrid: Some(DebridStreamHint {
                provider: "torbox".into(),
                instant_cached: true,
            }),
            playback_url: Some(SensitiveUrl::new(format!(
                "https://torrentio.strem.fun/resolve/torbox/key/{hash}/0/ep1.mkv"
            ))),
            proxy_headers: Vec::new(),
            stream_format: flasharr_core::domain::locator::StreamFormat::Unknown,
            is_hls: false,
            is_dash: false,
        },
        StreamCandidate {
            info_hash: hash.into(),
            file_idx: Some(0),
            behavior_hints: BehaviorHints {
                filename: Some("Marvels.Spidey.S01E01.1080p.WEB-DL.mkv".into()),
                video_size: Some(950_000_000),
                ..BehaviorHints::default()
            },
            debrid: Some(DebridStreamHint {
                provider: "torbox".into(),
                instant_cached: true,
            }),
            playback_url: Some(SensitiveUrl::new(format!(
                "https://torrentio.strem.fun/resolve/torbox/key/{hash}/0/ep1.mkv"
            ))),
            proxy_headers: Vec::new(),
            stream_format: flasharr_core::domain::locator::StreamFormat::Unknown,
            is_hls: false,
            is_dash: false,
        },
    ]);

    assert_eq!(candidates.len(), 2);
    assert!(matches!(candidates[0].locator, Locator::Torrent { .. }));
    assert_eq!(
        candidates[0].info_hash.as_ref().map(|h| h.as_str()),
        Some(hash)
    );
    assert_eq!(
        candidates[0].cache_hint,
        Some(CacheState::Cached {
            provider: ProviderId::new("torbox").unwrap(),
        })
    );
    // Single-episode instant-cached stream still keeps HostedFile with no info_hash.
    assert!(matches!(candidates[1].locator, Locator::HostedFile { .. }));
    assert_eq!(candidates[1].info_hash, None);
}

#[test]
fn falls_back_to_tmdb_or_tvdb_when_imdb_missing_and_manifest_supports_it() {
    let tmdb_source = source(manifest(&["series"], Some(&["tt", "tmdb:"])));
    assert_eq!(
        tmdb_source.pick_id(&query(None, Some(115785))),
        Some("tmdb:115785".to_owned())
    );

    let tvdb_source = source(manifest(&["series"], Some(&["tt", "tvdb:"])));
    let tvdb_query = SearchQuery {
        media: MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                imdb: None,
                tmdb: None,
                tvdb: Some(332463),
            },
            title: "Chi's Sweet Adventure".into(),
            year: Some(2016),
        },
        target: Target::Episode {
            season: 3,
            episode: 1,
        },
        aliases: Vec::new(),
    };
    assert_eq!(tvdb_source.pick_id(&tvdb_query), Some("tvdb:332463".to_owned()));

    let imdb_only = source(manifest(&["series"], Some(&["tt"])));
    assert_eq!(imdb_only.pick_id(&query(None, Some(115785))), None);
    assert_eq!(imdb_only.pick_id(&tvdb_query), None);
}
