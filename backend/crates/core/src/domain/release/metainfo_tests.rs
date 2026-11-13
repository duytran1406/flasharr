//! Tests of the metainfo parser, ported from `torrent/metainfo.rs` with the
//! same assertions.

use super::*;

#[test]
fn inspects_single_file_metainfo() {
    let torrent = b"d4:infod6:lengthi123e4:name9:movie.mkvee";
    let info = inspect_metainfo(torrent).unwrap();
    assert_eq!(info.root_name, "movie.mkv");
    assert_eq!(
        info.files,
        vec![MetainfoFile {
            path_components: vec!["movie.mkv".into()],
            path: "movie.mkv".into(),
            length: 123,
            index: 0
        }]
    );
    assert_eq!(
        (info.total_size, info.file_count, info.media_file_count),
        (123, 1, 1)
    );
}

#[test]
fn inspects_multi_file_metainfo_and_counts_media() {
    let torrent = b"d4:infod5:filesld6:lengthi10e4:pathl5:a.mkveed6:lengthi20e4:pathl10:readme.txteee4:name4:Packee";
    let info = inspect_metainfo(torrent).unwrap();
    assert_eq!(info.root_name, "Pack");
    assert_eq!(info.files[0].path_components, ["a.mkv"]);
    assert_eq!(info.files[1].path, "readme.txt");
    assert_eq!(
        (info.total_size, info.file_count, info.media_file_count),
        (30, 2, 1)
    );
}

#[test]
fn uses_lossy_utf8_without_changing_structure() {
    let info = inspect_metainfo(b"d4:infod6:lengthi1e4:name5:\xff.mkvee").unwrap();
    assert_eq!(info.root_name, "\u{FFFD}.mkv");
    assert_eq!(info.files[0].path_components, ["\u{FFFD}.mkv"]);
}

#[test]
fn rejects_malformed_negative_overflow_and_excessive_depth() {
    assert!(inspect_metainfo(b"not-bencode").is_err());
    assert!(inspect_metainfo(b"d4:infod6:lengthi-1e4:name1:xee").is_err());
    assert!(inspect_metainfo(b"d4:infod6:lengthi18446744073709551616e4:name1:xee").is_err());
    let mut deep = b"d4:info".to_vec();
    deep.extend(std::iter::repeat(b'l').take(129));
    deep.extend(std::iter::repeat(b'e').take(129));
    deep.push(b'e');
    assert!(inspect_metainfo(&deep).is_err());
}

#[test]
fn rejects_more_than_bounded_file_count() {
    let mut torrent = b"d4:infod5:filesl".to_vec();
    for _ in 0..=MAX_FILE_COUNT {
        torrent.extend_from_slice(b"d6:lengthi0e4:pathl1:xee");
    }
    torrent.extend_from_slice(b"e4:name1:xee");
    assert!(inspect_metainfo(&torrent).is_err());
}

#[test]
fn rejects_empty_duplicate_paths_and_total_overflow() {
    assert!(inspect_metainfo(b"d4:infod5:filesld6:lengthi1e4:pathleee4:name1:xee").is_err());
    assert!(inspect_metainfo(
        b"d4:infod5:filesld6:lengthi1e4:pathl1:xeed6:lengthi2e4:pathl1:xeee4:name1:xee"
    )
    .is_err());
    assert!(inspect_metainfo(b"d4:infod5:filesld6:lengthi18446744073709551615e4:pathl1:xeed6:lengthi1e4:pathl1:yeee4:name1:xee").is_err());
}

#[test]
fn rejects_unsafe_components_and_oversized_input() {
    for torrent in [
        b"d4:infod6:lengthi1e4:name2:..ee".as_slice(),
        b"d4:infod6:lengthi1e4:name3:a/bee".as_slice(),
        b"d4:infod6:lengthi1e4:name3:a\\bee".as_slice(),
    ] {
        assert!(inspect_metainfo(torrent).is_err());
    }
    assert!(inspect_metainfo(&vec![b'x'; MAX_INPUT_SIZE + 1]).is_err());
}
