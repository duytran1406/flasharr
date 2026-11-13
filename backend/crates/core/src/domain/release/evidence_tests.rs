//! Tests of the evidence analysis, ported from `torrent/evidence.rs` with the
//! same assertions.

use super::*;
use crate::domain::release::identity::build_magnet_url;
use crate::domain::release::metainfo::{is_media_path, Metainfo, MetainfoFile};

fn meta(paths: &[(&str, u64)]) -> Metainfo {
    let files = paths
        .iter()
        .enumerate()
        .map(|(index, (path, length))| MetainfoFile {
            index,
            path_components: path.split('/').map(str::to_string).collect(),
            path: (*path).into(),
            length: *length,
        })
        .collect::<Vec<_>>();
    Metainfo {
        root_name: "Pack".into(),
        total_size: files.iter().map(|f| f.length).sum(),
        file_count: files.len(),
        media_file_count: files.iter().filter(|f| is_media_path(&f.path)).count(),
        files,
    }
}

#[test]
fn preserves_payload_identity() {
    let m = meta(&[("Season 01/Show.S01E01.mkv", 100), ("readme.txt", 7)]);
    let e = analyze_metainfo(&m, Some(107));
    assert_eq!(
        (
            e.files[0].file_idx,
            e.files[0].path.as_str(),
            e.files[0].bytes
        ),
        (0, "Season 01/Show.S01E01.mkv", 100)
    );
    assert_eq!(e.files[0].path_components, m.files[0].path_components);
    assert_eq!(e.files[1].role, PayloadRole::NonMedia);
}

#[test]
fn compound_ranges_and_specials_are_bounded() {
    for (name, want) in [
        ("Show.S01E01E02.mkv", vec![1, 2]),
        ("Show.S01E01-E03.mkv", vec![1, 2, 3]),
        ("Show.S01E01-03.mkv", vec![1, 2, 3]),
        ("Show.S01E01+E02.mkv", vec![1, 2]),
        ("Show.S00E01.mkv", vec![1]),
    ] {
        let e = analyze_metainfo(&meta(&[(name, 1)]), None);
        assert_eq!(
            e.files[0]
                .episodes
                .iter()
                .map(|x| x.episode)
                .collect::<Vec<_>>(),
            want,
            "{name}"
        );
    }
    for name in [
        "Show.S01E03-E01.mkv",
        "Show.S01E01-E101.mkv",
        "Show.S01E01-.mkv",
        "Show.S01E0000.mkv",
    ] {
        assert_eq!(
            analyze_metainfo(&meta(&[(name, 1)]), None).files[0].mapping_state,
            MappingState::Ambiguous,
            "{name}"
        );
    }
}

#[test]
fn roles_cannot_prove_coverage() {
    for (path, role) in [
        ("Sample/Show.S01E01.mkv", PayloadRole::Sample),
        ("Extras/featurette.mp4", PayloadRole::Extra),
        ("trailer.mp4", PayloadRole::Trailer),
        (".padding/123", PayloadRole::Padding),
        ("Show.S01E01.mkv", PayloadRole::ZeroByte),
    ] {
        let bytes = u64::from(path != "Show.S01E01.mkv");
        let e = analyze_metainfo(&meta(&[(path, bytes)]), None);
        let expected = role;
        assert_eq!(e.files[0].role, expected);
        assert!(e.covered_episodes.is_empty());
    }
}

#[test]
fn folder_context_conflict_and_absolute_fail_closed() {
    let contextual = analyze_metainfo(&meta(&[("Season 02/Show.E03.mkv", 1)]), None);
    assert_eq!(contextual.files[0].mapping_state, MappingState::Contextual);
    assert_eq!(contextual.files[0].episodes[0].season, Some(2));
    let conflict = analyze_metainfo(&meta(&[("Season 02/Show.S01E03.mkv", 1)]), None);
    assert_eq!(conflict.files[0].mapping_state, MappingState::Ambiguous);
    let claims = conflict.files[0].conflict.as_ref().unwrap();
    assert_eq!((claims.basename_season, claims.folder_season), (1, 2));
    assert_eq!(claims.episodes, vec![3]);
    assert!(conflict.covered_episodes.is_empty());
    let absolute = analyze_metainfo(&meta(&[("Show.123.mkv", 1)]), None);
    assert!(absolute.covered_episodes.is_empty());
}

#[test]
fn role_and_episode_patterns_require_component_boundaries() {
    for name in [
        "notpadding_file_movie.mkv",
        "exampleshow.S01E01.mkv",
        "resampled.movie.mkv",
    ] {
        assert_eq!(
            analyze_metainfo(&meta(&[(name, 1)]), None).files[0].role,
            PayloadRole::PrimaryMedia,
            "{name}"
        );
    }
    for name in ["prefixS01E01.mkv", "Show.S01E01suffix.mkv"] {
        assert!(
            analyze_metainfo(&meta(&[(name, 1)]), None)
                .covered_episodes
                .is_empty(),
            "{name}"
        );
    }
}

#[test]
fn aggregates_duplicates_scope_size_and_quality() {
    let e = analyze_metainfo(
        &meta(&[
            ("Show.S01E01.1080p.WEB-DL.mkv", 100),
            ("Show.S01E01.2160p.BluRay.mkv", 100),
            ("Show.S02E02.mkv", 100),
        ]),
        Some(999),
    );
    assert_eq!(e.scope, TorrentScope::MultiSeasonPack);
    assert_eq!(e.duplicate_mappings[0].file_indices, vec![0, 1]);
    assert_eq!(e.quality_consistency, QualityConsistency::Mixed);
    assert_eq!(e.size_check, SizeCheck::WithinTolerance);
    assert_eq!(e.confidence, EvidenceConfidence::Low);
}

#[test]
fn magnet_urls_use_the_canonical_hash_and_escape_the_name() {
    let magnet = build_magnet_url(
        "6162636465666768696A6B6C6D6E6F7071727374",
        Some("Show 01.mkv"),
    );
    assert_eq!(
        magnet.as_deref(),
        Some("magnet:?xt=urn:btih:6162636465666768696a6b6c6d6e6f7071727374&dn=Show%2001.mkv")
    );
    // A name that is only whitespace is omitted.
    assert_eq!(
        build_magnet_url("6162636465666768696a6b6c6d6e6f7071727374", Some("  ")).as_deref(),
        Some("magnet:?xt=urn:btih:6162636465666768696a6b6c6d6e6f7071727374")
    );
    // A bad hash has no magnet.
    assert_eq!(build_magnet_url("nope", Some("x")), None);
}
