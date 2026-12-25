//! Tests of release identity (B-SRCH-13, identity half).

use super::*;
use crate::domain::{
    ids::{CandidateId, SourceId},
    locator::{SensitiveUrl, TorrentSource},
    release::model::{CacheState, Coverage, Release},
};

const HEX: &str = "0123456789abcdef0123456789abcdef01234567";
const BASE32: &str = "AERUKZ4JVPG66AJDIVTYTK6N54ASGRLH";

fn candidate(
    source: &str,
    name: &str,
    size: Option<u64>,
    hash: Option<&str>,
    locator: Locator,
) -> ReleaseCandidate {
    ReleaseCandidate {
        id: CandidateId::new(name).unwrap(),
        source: SourceId::new(source).unwrap(),
        release: Release {
            name: name.to_owned(),
            coverage: Coverage::Movie,
            resolution: None,
            source: None,
            codec: None,
            group: None,
            size_bytes: size,
            languages: Vec::new(),
        },
        locator,
        info_hash: hash.map(|h| InfoHash::parse(h).unwrap()),
        seeders: None,
        cache: CacheState::Unknown,
        files: Vec::new(),
    }
}

fn torrent(hash: Option<&str>) -> Locator {
    Locator::Torrent {
        info_hash: hash.map(|h| InfoHash::parse(h).unwrap()),
        source: TorrentSource::Magnet {
            uri: SensitiveUrl::new("magnet:?xt=urn:btih:x"),
        },
    }
}

// B-SRCH-13: the same hash from Prowlarr (no file index) and from Stremio
// (with a file index, and once in base32) is one identity.
#[test]
fn the_same_hash_from_two_sources_has_one_identity() {
    let prowlarr = candidate(
        "prowlarr",
        "Show.S01E01.1080p.mkv",
        None,
        Some(HEX),
        torrent(None),
    );
    // Stremio carries a file index; the file index does not split identity.
    let stremio = candidate(
        "stremio",
        "Show.S01E01.1080p.mkv",
        None,
        Some(HEX),
        torrent(None),
    );
    assert_eq!(
        ReleaseIdentity::of(&prowlarr),
        ReleaseIdentity::of(&stremio)
    );

    // The same hash written in base32 is the same identity.
    let base32 = candidate(
        "stremio",
        "Other.Name.mkv",
        None,
        Some(BASE32),
        torrent(None),
    );
    assert_eq!(canonical_info_hash(BASE32).unwrap().as_str(), HEX);
    assert_eq!(ReleaseIdentity::of(&base32), ReleaseIdentity::of(&prowlarr));
}

#[test]
fn different_hashes_are_different_releases() {
    let a = candidate("prowlarr", "A.mkv", None, Some(HEX), torrent(None));
    let b = candidate(
        "prowlarr",
        "B.mkv",
        None,
        Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
        torrent(None),
    );
    assert_ne!(ReleaseIdentity::of(&a), ReleaseIdentity::of(&b));
}

#[test]
fn the_same_hosted_file_id_is_one_release_from_any_source() {
    let one = candidate(
        "fshare",
        "Film 2025 1080p.mkv",
        Some(10),
        None,
        Locator::HostedFile {
            url: SensitiveUrl::new("https://www.fshare.vn/file/ABCDEF123"),
        },
    );
    let two = candidate(
        "catalog",
        "Film.2025.1080p.mkv",
        Some(10),
        None,
        Locator::HostedFile {
            url: SensitiveUrl::new("https://fshare.vn/file/abcdef123?token=SECRET"),
        },
    );
    assert_eq!(ReleaseIdentity::of(&one), ReleaseIdentity::of(&two));
    assert_eq!(
        ReleaseIdentity::of(&one),
        ReleaseIdentity::HostedFile("fshare:abcdef123".into())
    );
}

#[test]
fn different_hosted_files_do_not_group() {
    let one = candidate(
        "fshare",
        "Film.mkv",
        Some(10),
        None,
        Locator::HostedFile {
            url: SensitiveUrl::new("https://fshare.vn/file/AAAA"),
        },
    );
    let two = candidate(
        "fshare",
        "Film.mkv",
        Some(10),
        None,
        Locator::HostedFile {
            url: SensitiveUrl::new("https://fshare.vn/file/BBBB"),
        },
    );
    assert_ne!(ReleaseIdentity::of(&one), ReleaseIdentity::of(&two));
}

#[test]
fn a_hosted_folder_is_not_a_hosted_file() {
    let folder = candidate(
        "fshare",
        "Some pack",
        None,
        None,
        Locator::HostedFolder {
            url: SensitiveUrl::new("https://fshare.vn/folder/ABCDEF123"),
        },
    );
    // No hash, no file id: falls back to name and size.
    assert_eq!(
        ReleaseIdentity::of(&folder),
        ReleaseIdentity::NameAndSize("some pack".to_owned(), 0)
    );
}

#[test]
fn a_hosted_url_without_a_code_falls_back_to_the_url() {
    let c = candidate(
        "other-host",
        "Film.mkv",
        None,
        None,
        Locator::HostedFile {
            url: SensitiveUrl::new("https://host.example/d/f-x"),
        },
    );
    assert_eq!(
        ReleaseIdentity::of(&c),
        ReleaseIdentity::HostedFile("https://host.example/d/f-x".into())
    );
}

#[test]
fn an_unnamed_locator_falls_back_to_lowercase_name_and_size() {
    let a = candidate(
        "stremio",
        "Film.2025.1080p.mkv",
        Some(500),
        None,
        torrent(None),
    );
    let b = candidate(
        "prowlarr",
        "film.2025.1080p.MKV",
        Some(500),
        None,
        torrent(None),
    );
    assert_eq!(
        ReleaseIdentity::of(&a),
        ReleaseIdentity::NameAndSize("film.2025.1080p.mkv".into(), 500)
    );
    assert_eq!(ReleaseIdentity::of(&a), ReleaseIdentity::of(&b));
}

#[test]
fn a_hash_wins_over_a_hosted_file() {
    let c = candidate(
        "fshare",
        "Film.mkv",
        None,
        Some(HEX),
        Locator::HostedFile {
            url: SensitiveUrl::new("https://fshare.vn/file/AAAA"),
        },
    );
    assert_eq!(
        ReleaseIdentity::of(&c),
        ReleaseIdentity::InfoHash(HEX.to_owned())
    );
}
