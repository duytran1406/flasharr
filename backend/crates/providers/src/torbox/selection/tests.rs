//! Tests of file selection from a TorBox torrent manifest (B-TOR-03,
//! B-TOR-04, B-TOR-05, T14-T16).
#![allow(clippy::unwrap_used)]

use super::*;

fn file(id: u64, name: &str) -> TorBoxFile {
    TorBoxFile {
        id,
        name: name.into(),
        short_name: None,
        size: 10,
        mimetype: None,
    }
}

// ---- ported from the legacy tests ------------------------------------------

#[test]
fn stremio_file_index_is_manifest_position_not_provider_id() {
    // T16/B-TOR-04: the source's file order is a position in the manifest, and
    // the file it picks has a different TorBox id.
    let manifest = [file(0, "first.mkv"), file(7, "pack/second.mkv")];
    let picked = select(
        &SelectionInput::new("hash")
            .with_file_index(0)
            .with_source_filename("first.mkv"),
        &manifest,
    )
    .unwrap();
    assert_eq!(picked[0].id, 0);

    let picked = select(
        &SelectionInput::new("hash")
            .with_file_index(1)
            .with_source_filename("second.mkv"),
        &manifest,
    )
    .unwrap();
    assert_eq!(picked[0].id, 7);
}

#[test]
fn positional_selection_fails_closed() {
    // A file index whose name disagrees is missing, not silently accepted.
    let unique = [file(3, "pack/episode.mkv")];
    assert_eq!(
        select(
            &SelectionInput::new("hash")
                .with_file_index(0)
                .with_source_filename("wrong.mkv"),
            &unique
        ),
        Err(SelectionError::Missing)
    );

    // Two files with the same id: ambiguous.
    let duplicated = [file(7, "pack/episode.mkv"), file(7, "other.mkv")];
    assert_eq!(
        select(&SelectionInput::new("hash").with_file_index(1), &duplicated),
        Err(SelectionError::Ambiguous)
    );

    // An index past the end: missing.
    assert_eq!(
        select(&SelectionInput::new("hash").with_file_index(2), &duplicated),
        Err(SelectionError::Missing)
    );
}

// ---- B-TOR-03: path decides, not the index --------------------------------

#[test]
fn the_right_file_is_selected_by_path_when_the_title_differs_from_every_path() {
    // B-TOR-03: a Prowlarr release title ("Show.S01E02.1080p.WEB-DL") is not a
    // manifest path. Selection by episode pattern finds the right file.
    let manifest = [
        file(11, "Show/S01E01.mkv"),
        file(12, "Show/S01E02.mkv"),
        file(13, "Show/S01E03.mkv"),
    ];
    let picked = select(
        &SelectionInput::new("hash").with_episodes(vec![Episode::new(1, 2)]),
        &manifest,
    )
    .unwrap();
    assert_eq!(picked.len(), 1);
    assert_eq!(picked[0].id, 12);
}

#[test]
fn a_release_title_never_matches_a_manifest_path_by_itself() {
    let manifest = [file(12, "Show/S01E02.mkv")];
    assert_eq!(
        select(
            &SelectionInput::new("hash").with_source_filename("Show.S01E02.1080p.WEB-DL"),
            &manifest
        ),
        Err(SelectionError::Missing)
    );
}

#[test]
fn a_pack_is_every_matching_episode_file() {
    // B-TOR-05: a multi-episode selection returns each file once.
    let manifest = [
        file(1, "Show/S01E01.mkv"),
        file(2, "Show/S01E02.mkv"),
        file(3, "Show/S01E03.mkv"),
    ];
    let picked = select(
        &SelectionInput::new("hash").with_episodes(vec![Episode::new(1, 1), Episode::new(1, 3)]),
        &manifest,
    )
    .unwrap();
    assert_eq!(picked.len(), 2);
    let ids: Vec<u64> = picked.iter().map(|file| file.id).collect();
    assert_eq!(ids, vec![1, 3]);
}

#[test]
fn an_episode_with_no_file_is_missing() {
    let manifest = [file(1, "Show/S01E01.mkv")];
    assert_eq!(
        select(
            &SelectionInput::new("hash").with_episodes(vec![Episode::new(1, 2)]),
            &manifest
        ),
        Err(SelectionError::Missing)
    );
}

#[test]
fn an_episode_with_two_files_is_ambiguous() {
    let manifest = [
        file(1, "Show/720p/S01E02.mkv"),
        file(2, "Show/1080p/S01E02.mkv"),
    ];
    assert_eq!(
        select(
            &SelectionInput::new("hash").with_episodes(vec![Episode::new(1, 2)]),
            &manifest
        ),
        Err(SelectionError::Ambiguous)
    );
}

#[test]
fn the_nxnn_form_names_the_same_episode() {
    let manifest = [file(1, "Show/1x02 - Episode.mkv")];
    let picked = select(
        &SelectionInput::new("hash").with_episodes(vec![Episode::new(1, 2)]),
        &manifest,
    )
    .unwrap();
    assert_eq!(picked[0].id, 1);
}

#[test]
fn an_empty_file_is_zero_size() {
    let mut empty = file(1, "Show/S01E02.mkv");
    empty.size = 0;
    assert_eq!(
        select(
            &SelectionInput::new("hash").with_episodes(vec![Episode::new(1, 2)]),
            &[empty]
        ),
        Err(SelectionError::ZeroSize)
    );
}

// ---- validation ------------------------------------------------------------

#[test]
fn bad_input_is_invalid_input_not_missing() {
    let manifest = [file(1, "a.mkv")];
    // Empty hash.
    assert_eq!(
        select(&SelectionInput::new("   "), &manifest),
        Err(SelectionError::InvalidInput)
    );
    // Season zero.
    assert_eq!(
        select(
            &SelectionInput::new("hash").with_episodes(vec![Episode::new(0, 2)]),
            &manifest
        ),
        Err(SelectionError::InvalidInput)
    );
    // The same episode twice.
    assert_eq!(
        select(
            &SelectionInput::new("hash")
                .with_episodes(vec![Episode::new(1, 2), Episode::new(1, 2)]),
            &manifest
        ),
        Err(SelectionError::InvalidInput)
    );
    // An empty filename.
    assert_eq!(
        select(
            &SelectionInput::new("hash").with_source_filename(""),
            &manifest
        ),
        Err(SelectionError::InvalidInput)
    );
}

#[test]
fn no_selector_at_all_is_missing() {
    let manifest = [file(1, "a.mkv")];
    assert_eq!(
        select(&SelectionInput::new("hash"), &manifest),
        Err(SelectionError::Missing)
    );
}

#[test]
fn a_windows_path_and_a_posix_path_compare_equal() {
    let manifest = [file(9, "Show\\Season 1\\Episode 2.mkv")];
    let picked = select(
        &SelectionInput::new("hash").with_source_filename("Show/Season 1/Episode 2.mkv"),
        &manifest,
    )
    .unwrap();
    assert_eq!(picked[0].id, 9);
}

#[test]
fn the_basename_alone_matches_a_deeper_manifest_path() {
    let manifest = [file(9, "Show/Season 1/Episode 2.mkv")];
    let picked = select(
        &SelectionInput::new("hash")
            .with_file_index(0)
            .with_source_filename("Episode 2.mkv"),
        &manifest,
    )
    .unwrap();
    assert_eq!(picked[0].id, 9);
}
