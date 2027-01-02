//! Computing episode coverage from stream candidates.

use std::collections::{BTreeMap, BTreeSet};

use super::{episode::episode_of, streams::StreamCandidate};

/// Which episodes are covered by an unambiguous pack.
///
/// Ported from legacy `stremio/service.rs` `explicit_coverage` (spec rule 64-65).
/// A release is identified by its hash and binge group. Two files claiming to
/// be the same episode, or one file claimed by two episodes, make the whole
/// release ambiguous and excluded.
pub fn compute_coverage(
    season: u32,
    targets: &BTreeSet<u32>,
    results: &[(u32, Vec<StreamCandidate>)],
) -> BTreeSet<u32> {
    // key = (info_hash, binge_group), value = episode → file_idx
    let mut mappings: BTreeMap<(String, Option<String>), BTreeMap<u32, u32>> = BTreeMap::new();
    let mut ambiguous: BTreeSet<(String, Option<String>)> = BTreeSet::new();

    for (_queried_episode, streams) in results {
        for stream in streams {
            let Some(file_idx) = stream.file_idx else {
                continue;
            };
            let key = (
                stream.info_hash.clone(),
                stream.behavior_hints.binge_group.clone(),
            );
            let Some(episode) = stream
                .behavior_hints
                .filename
                .as_ref()
                .or(stream.behavior_hints.stream_title.as_ref())
                .and_then(|name| episode_of(name, season))
            else {
                continue;
            };
            if !targets.contains(&episode) {
                continue;
            }
            let files = mappings.entry(key.clone()).or_default();
            if files.get(&episode).is_some_and(|old| *old != file_idx)
                || files
                    .iter()
                    .any(|(ep, idx)| *idx == file_idx && *ep != episode)
            {
                ambiguous.insert(key);
            } else {
                files.insert(episode, file_idx);
            }
        }
    }

    mappings
        .iter()
        .filter(|(key, _)| !ambiguous.contains(*key))
        .flat_map(|(_, files)| files.keys().copied())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stremio::streams::{BehaviorHints, StreamCandidate};

    fn make_stream(
        info_hash: &str,
        file_idx: Option<u32>,
        filename: Option<&str>,
        binge_group: Option<&str>,
    ) -> StreamCandidate {
        StreamCandidate {
            info_hash: info_hash.to_owned(),
            file_idx,
            behavior_hints: BehaviorHints {
                filename: filename.map(str::to_owned),
                binge_group: binge_group.map(str::to_owned),
                video_size: None,
                ..BehaviorHints::default()
            },
            debrid: None,
            playback_url: None,
            proxy_headers: Vec::new(),
            stream_format: flasharr_core::domain::locator::StreamFormat::Unknown,
            is_hls: false,
            is_dash: false,
        }
    }

    #[test]
    fn coverage_excludes_ambiguous_packs() {
        let targets: BTreeSet<u32> = [1, 2, 3].into_iter().collect();
        // Two files claiming to be ep1 for the same hash — ambiguous.
        let results = vec![(
            1,
            vec![
                make_stream(
                    "a".repeat(40).as_str(),
                    Some(0),
                    Some("Show.S01E01.mkv"),
                    None,
                ),
                make_stream(
                    "a".repeat(40).as_str(),
                    Some(0),
                    Some("Show.S01E02.mkv"),
                    None,
                ),
            ],
        )];
        let covered = compute_coverage(1, &targets, &results);
        assert!(
            covered.is_empty(),
            "ambiguous pack should not cover episodes"
        );
    }

    #[test]
    fn coverage_includes_unambiguous_packs() {
        let targets: BTreeSet<u32> = [1, 2, 3].into_iter().collect();
        let results = vec![(
            1,
            vec![
                make_stream(
                    "b".repeat(40).as_str(),
                    Some(0),
                    Some("Show.S01E01.mkv"),
                    None,
                ),
                make_stream(
                    "b".repeat(40).as_str(),
                    Some(1),
                    Some("Show.S01E02.mkv"),
                    None,
                ),
            ],
        )];
        let covered = compute_coverage(1, &targets, &results);
        assert!(covered.contains(&1));
        assert!(covered.contains(&2));
        assert_eq!(covered.len(), 2);
    }

    #[test]
    fn binge_group_is_part_of_pack_identity() {
        let targets: BTreeSet<u32> = [1, 2].into_iter().collect();
        let results = vec![(
            1,
            vec![
                make_stream(
                    "c".repeat(40).as_str(),
                    Some(0),
                    Some("S01E01.mkv"),
                    Some("g1"),
                ),
                make_stream(
                    "c".repeat(40).as_str(),
                    Some(1),
                    Some("S01E02.mkv"),
                    Some("g1"),
                ),
                // Different binge group: separate pack.
                make_stream(
                    "c".repeat(40).as_str(),
                    Some(0),
                    Some("S01E01.mkv"),
                    Some("g2"),
                ),
            ],
        )];
        let covered = compute_coverage(1, &targets, &results);
        // g1 pack covers both; g2 pack covers only ep1.
        assert!(covered.contains(&1));
        assert!(covered.contains(&2));
    }

    #[test]
    fn streams_without_file_idx_or_filename_are_skipped() {
        let targets: BTreeSet<u32> = [1].into_iter().collect();
        let results = vec![(
            1,
            vec![
                make_stream("d".repeat(40).as_str(), None, Some("S01E01.mkv"), None),
                make_stream("e".repeat(40).as_str(), Some(0), None, None),
            ],
        )];
        let covered = compute_coverage(1, &targets, &results);
        assert!(covered.is_empty());
    }

    #[test]
    fn parsed_episode_from_different_season_is_ignored() {
        let targets: BTreeSet<u32> = [1, 2].into_iter().collect();
        let results = vec![(
            1,
            vec![
                make_stream(
                    "f".repeat(40).as_str(),
                    Some(0),
                    Some("Show.S01E01.mkv"),
                    None,
                ),
                make_stream(
                    "f".repeat(40).as_str(),
                    Some(1),
                    Some("Show.S02E02.mkv"),
                    None,
                ),
            ],
        )];
        let covered = compute_coverage(1, &targets, &results);
        // Only ep1 of season 1 is covered; S02E02 does not count.
        assert_eq!(covered, BTreeSet::from([1]));
    }
}
