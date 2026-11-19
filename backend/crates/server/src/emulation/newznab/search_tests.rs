use super::*;
use flasharr_core::domain::release::{Coverage, Release};
use flasharr_core::testing::SequentialIds;

fn candidate(locator: Locator, name: &str, size: Option<u64>) -> ReleaseCandidate {
    ReleaseCandidate {
        id: flasharr_core::domain::ids::CandidateId::new("c1").unwrap(),
        source: flasharr_core::domain::ids::SourceId::new("s1").unwrap(),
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
        info_hash: None,
        seeders: None,
        cache: flasharr_core::domain::release::CacheState::Unknown,
    }
}

fn deps() -> SearchDeps {
    SearchDeps {
        service: Arc::new(SearchService::new(
            Vec::new(),
            Vec::new(),
            Arc::new(flasharr_core::app::events::EventBus::new(8, 8)),
            Arc::new(SequentialIds::new("t-")),
        )),
        metadata: Vec::new(),
        host: "localhost:8484".to_owned(),
        api_key: "test-key".to_owned(),
    }
}

#[test]
fn pagination_keeps_total_and_caps_page_size() {
    let items: Vec<_> = (0..205).collect();
    let (page, total) = page_items(items, 100, 1000);
    assert_eq!(total, 205);
    assert_eq!(page.len(), 100);
    assert_eq!(page[0], 100);
    assert_eq!(page[99], 199);
}

#[test]
fn configured_https_public_url_is_not_prefixed_with_http() {
    let mut deps = deps();
    deps.host = "https://flasharr.example".into();
    let link = build_link(&deps, "fcode", "ABC", "Title");
    assert!(
        link.starts_with("https://flasharr.example/newznab/api/download?"),
        "{link}"
    );
}

#[test]
fn hosted_file_becomes_an_item_with_the_nzb_link() {
    let locator = Locator::HostedFile {
        url: flasharr_core::domain::locator::SensitiveUrl::new("https://www.fshare.vn/file/ABCDEF"),
    };
    let item = item_of(
        &candidate(locator, "Movie.2024.1080p.mkv", Some(1024)),
        &MediaCtx {
            tmdb_id: Some(84),
            tvdb_id: None,
            season: None,
            episode: None,
            media_type: "movie",
            title: "Movie Title".to_owned(),
            year: Some(2024),
        },
        "Thu, 01 Jan 2026 00:00:00 +0000",
        &deps(),
    )
    .expect("item");
    assert_eq!(item.guid, "fshare://ABCDEF");
    assert!(item.link.contains("fcode=ABCDEF"), "{}", item.link);
    assert!(item.link.contains("apikey=test-key"), "{}", item.link);
    assert!(item.link.contains("tmdb_id=84"), "{}", item.link);
    assert!(item.link.contains("media_type=movie"), "{}", item.link);
    assert!(
        !item.link.contains("fshare.vn"),
        "no raw page: {}",
        item.link
    );
    assert_eq!(item.size_bytes, 1024);
    assert_eq!(item.category_parent, 2000);
}

#[test]
fn torrent_item_links_through_the_nzb_endpoint() {
    let hash = "aabbccddeeff00112233445566778899aabbccdd";
    let info_hash = flasharr_core::domain::info_hash::InfoHash::parse(hash).unwrap();
    let locator = Locator::Torrent {
        info_hash: Some(info_hash.clone()),
        source: TorrentSource::Magnet {
            uri: flasharr_core::domain::locator::SensitiveUrl::new("magnet:?xt=urn:btih:x"),
        },
    };
    let mut cand = candidate(locator, "Show.S01E02.1080p.mkv", Some(2048));
    cand.info_hash = Some(info_hash);
    let item = item_of(
        &cand,
        &MediaCtx {
            tmdb_id: Some(7),
            tvdb_id: Some(42),
            season: Some(1),
            episode: Some(2),
            media_type: "tv",
            title: "Show Name".to_owned(),
            year: Some(2020),
        },
        "Thu, 01 Jan 2026 00:00:00 +0000",
        &deps(),
    )
    .expect("item");
    assert_eq!(item.guid, format!("torrent://{hash}"));
    assert!(
        item.link.contains(&format!("info_hash={hash}")),
        "{}",
        item.link
    );
    assert!(item.link.contains("tvdb_id=42"), "{}", item.link);
    assert!(item.link.contains("season=1"), "{}", item.link);
    assert!(item.link.contains("episode=2"), "{}", item.link);
    assert_eq!(item.category_subcat, 5040);
}

/// B-EMU-24: a magnet percent-encodes its trackers, so the link must encode
/// them once, not twice. `%3A` in the magnet would otherwise reach the client
/// as `%253A`, an announce url no client can parse.
#[test]
fn a_magnet_tracker_is_encoded_once_not_twice() {
    let hash = "aabbccddeeff00112233445566778899aabbccdd";
    let info_hash = flasharr_core::domain::info_hash::InfoHash::parse(hash).unwrap();
    let locator = Locator::Torrent {
        info_hash: Some(info_hash.clone()),
        source: TorrentSource::Magnet {
            uri: flasharr_core::domain::locator::SensitiveUrl::new(
                "magnet:?xt=urn:btih:x&tr=udp%3A%2F%2Ftracker.example.test%3A80%2Fannounce",
            ),
        },
    };
    let mut cand = candidate(locator, "Show.S01E02.1080p.mkv", Some(2048));
    cand.info_hash = Some(info_hash);
    let item = item_of(
        &cand,
        &MediaCtx {
            tmdb_id: Some(7),
            tvdb_id: Some(42),
            season: Some(1),
            episode: Some(2),
            media_type: "tv",
            title: "Show Name".to_owned(),
            year: Some(2020),
        },
        "Thu, 01 Jan 2026 00:00:00 +0000",
        &deps(),
    )
    .expect("item");
    assert!(
        item.link
            .contains("tracker=udp%3A%2F%2Ftracker.example.test%3A80%2Fannounce"),
        "{}",
        item.link
    );
    assert!(
        !item.link.contains("%253A"),
        "double-encoded tracker in {}",
        item.link
    );
}

#[test]
fn title_is_synthesized_with_the_media_title() {
    let title = synthesize_title(&TitleParts {
        release_name: "raw.mkv",
        media_title: Some("Test Series: The Beginning?"),
        year: Some(2008),
        season: Some(1),
        episode: Some(3),
        resolution: Some("1080p"),
        source: Some("WEB-DL"),
        video_codec: Some("H264"),
        audio_codec: Some("AAC"),
        extension: Some("mkv"),
    });
    // Scene-style with a year and a release group: Radarr's parser refuses
    // names without them ("Unable to parse release", A-M5-3).
    assert_eq!(
        title,
        "Test Series The Beginning 2008 S01E03 1080p WEB-DL H264 AAC-Flasharr.mkv"
    );
}

#[test]
fn title_falls_back_to_the_release_name_without_a_media_title() {
    let title = synthesize_title(&TitleParts {
        release_name: "Raw.Name.mkv",
        media_title: None,
        year: None,
        season: Some(1),
        episode: None,
        resolution: None,
        source: None,
        video_codec: None,
        audio_codec: None,
        extension: Some("mkv"),
    });
    assert_eq!(title, "Raw.Name.mkv");
}

#[test]
fn url_encoding_matches_a_query_value() {
    assert_eq!(url_encode("Test Series & Co"), "Test+Series+%26+Co");
}

#[tokio::test]
async fn a_missing_t_is_an_error_document() {
    let error = build_request(&NewznabParams::default(), &deps())
        .await
        .expect_err("missing t");
    assert_eq!(error.code, error_codes::MISSING_PARAMETER);
}

#[tokio::test]
async fn an_unknown_function_is_error_300_not_100() {
    let params = NewznabParams::from_query(Some("t=nonsense"));
    let error = build_request(&params, &deps())
        .await
        .expect_err("unknown t");
    assert_eq!(error.code, error_codes::UNKNOWN_FUNCTION);
    assert_ne!(error.code, error_codes::BAD_API_KEY);
}

#[tokio::test]
async fn an_empty_search_returns_a_feed_not_an_error() {
    let params = NewznabParams::from_query(Some("t=search"));
    let xml = handle_search(&params, &deps()).await.expect("empty feed");
    assert!(xml.contains("No results found"), "{xml}");
    assert!(!xml.contains("<error"), "{xml}");
}

/// B-EMU-25: Sonarr's indexer probe sends `t=search` with no `q` at all.
/// The feed must still carry items or the probe sees an empty feed and
/// refuses to save the indexer. The default query is "test", and the
/// candidate must clear the movie filter the free-text intent uses — an
/// episode marker needs a score the default query cannot reach.
#[tokio::test]
async fn a_probe_without_a_query_still_returns_items() {
    let source = Arc::new(flasharr_core::testing::FakeSearchSource::new(
        flasharr_core::domain::ids::SourceId::new("prowlarr").unwrap(),
    ));
    source
        .results
        .push(Ok(vec![raw_torrent("Test.2026.1080p.WEB-DL-GRP")]));
    let mut service = SearchService::new(
        vec![source],
        Vec::new(),
        Arc::new(flasharr_core::app::events::EventBus::new(8, 8)),
        Arc::new(SequentialIds::new("t-")),
    );
    service = service.with_enrich_bound(std::time::Duration::ZERO);
    let mut search = deps();
    search.service = Arc::new(service);

    let params = NewznabParams::from_query(Some("t=search&cat=5000,5040,5045"));
    let xml = handle_search(&params, &search).await.expect("feed");
    assert!(xml.contains("<item>"), "no item in: {xml}");
    assert!(
        xml.contains("value=\"5040\"") || xml.contains("value=\"5045\""),
        "no TV subcat in: {xml}"
    );
}

/// The captured Sonarr probe (tcpdump on staging): bare `t=tvsearch` with
/// categories, no query and no ids. It must return TV-categorized items or
/// Sonarr refuses to save the indexer (B-EMU-25).
#[tokio::test]
async fn a_bare_tvsearch_probe_returns_tv_items() {
    let source = Arc::new(flasharr_core::testing::FakeSearchSource::new(
        flasharr_core::domain::ids::SourceId::new("prowlarr").unwrap(),
    ));
    source
        .results
        .push(Ok(vec![raw_torrent("Test.2026.1080p.WEB-DL-GRP")]));
    let mut service = SearchService::new(
        vec![source],
        Vec::new(),
        Arc::new(flasharr_core::app::events::EventBus::new(8, 8)),
        Arc::new(SequentialIds::new("t-")),
    );
    service = service.with_enrich_bound(std::time::Duration::ZERO);
    let mut search = deps();
    search.service = Arc::new(service);

    let params = NewznabParams::from_query(Some(
        "t=tvsearch&cat=5000,5040,5045&extended=1&offset=0&limit=100",
    ));
    let xml = handle_search(&params, &search).await.expect("feed");
    assert!(xml.contains("<item>"), "no item in: {xml}");
    assert!(xml.contains("value=\"5000\""), "no TV parent in: {xml}");
}

/// The Radarr counterpart: bare `t=movie` with movie categories, no query
/// and no ids (B-EMU-25).
#[tokio::test]
async fn a_bare_movie_probe_returns_movie_items() {
    let source = Arc::new(flasharr_core::testing::FakeSearchSource::new(
        flasharr_core::domain::ids::SourceId::new("prowlarr").unwrap(),
    ));
    source
        .results
        .push(Ok(vec![raw_torrent("Test.2026.1080p.WEB-DL-GRP")]));
    let mut service = SearchService::new(
        vec![source],
        Vec::new(),
        Arc::new(flasharr_core::app::events::EventBus::new(8, 8)),
        Arc::new(SequentialIds::new("t-")),
    );
    service = service.with_enrich_bound(std::time::Duration::ZERO);
    let mut search = deps();
    search.service = Arc::new(service);

    let params = NewznabParams::from_query(Some(
        "t=movie&cat=2000,2040,2045&extended=1&offset=0&limit=100",
    ));
    let xml = handle_search(&params, &search).await.expect("feed");
    assert!(xml.contains("<item>"), "no item in: {xml}");
    assert!(xml.contains("value=\"2000\""), "no movie parent in: {xml}");
}

/// B-EMU-02: a search that a source answers must produce feed items.
///
/// Regression: on staging every search answered "No results found" while the
/// browser's own search of the same query showed 26 rows.
#[tokio::test]
async fn a_source_that_answers_produces_feed_items() {
    let source = Arc::new(flasharr_core::testing::FakeSearchSource::new(
        flasharr_core::domain::ids::SourceId::new("prowlarr").unwrap(),
    ));
    source.results.push(Ok(vec![raw_torrent(
        "Inception.2010.1080p.BluRay.x264-GRP",
    )]));
    let mut service = SearchService::new(
        vec![source],
        Vec::new(),
        Arc::new(flasharr_core::app::events::EventBus::new(8, 8)),
        Arc::new(SequentialIds::new("t-")),
    );
    service = service.with_enrich_bound(std::time::Duration::ZERO);
    let mut search = deps();
    search.service = Arc::new(service);

    let params = NewznabParams::from_query(Some("t=search&q=Inception"));
    let xml = handle_search(&params, &search).await.expect("feed");
    assert!(xml.contains("<item>"), "no item in: {xml}");
}

/// B-EMU-25: Sonarr's indexer probe sends `t=search` with a TV-only `cat` list
/// (e.g. `cat=5000,5040,5045`). The response must carry TV categories or the
/// probe sees an empty feed and refuses to save the indexer.
#[tokio::test]
async fn sonarr_tv_probe_returns_tv_categorized_items() {
    let source = Arc::new(flasharr_core::testing::FakeSearchSource::new(
        flasharr_core::domain::ids::SourceId::new("prowlarr").unwrap(),
    ));
    source
        .results
        .push(Ok(vec![raw_torrent("Dead.End.Job.2026.1080p.WEB-DL.mkv")]));
    let mut service = SearchService::new(
        vec![source],
        Vec::new(),
        Arc::new(flasharr_core::app::events::EventBus::new(8, 8)),
        Arc::new(SequentialIds::new("t-")),
    );
    service = service.with_enrich_bound(std::time::Duration::ZERO);
    let mut search = deps();
    search.service = Arc::new(service);

    let params = NewznabParams::from_query(Some("t=search&q=dead+end+job&cat=5000,5040,5045"));
    let xml = handle_search(&params, &search).await.expect("feed");
    assert!(xml.contains("<item>"), "no item in: {xml}");
    assert!(
        xml.contains("value=\"5040\"") || xml.contains("value=\"5045\""),
        "no TV subcat in: {xml}"
    );
    assert!(xml.contains("value=\"5000\""), "no TV parent in: {xml}");
}

/// The same, through `t=movie` with a title.
#[tokio::test]
async fn a_movie_request_produces_feed_items() {
    let source = Arc::new(flasharr_core::testing::FakeSearchSource::new(
        flasharr_core::domain::ids::SourceId::new("prowlarr").unwrap(),
    ));
    source.results.push(Ok(vec![raw_torrent(
        "Inception.2010.1080p.BluRay.x264-GRP",
    )]));
    let mut service = SearchService::new(
        vec![source],
        Vec::new(),
        Arc::new(flasharr_core::app::events::EventBus::new(8, 8)),
        Arc::new(SequentialIds::new("t-")),
    );
    service = service.with_enrich_bound(std::time::Duration::ZERO);
    let mut search = deps();
    search.service = Arc::new(service);

    let params = NewznabParams::from_query(Some("t=movie&q=Inception"));
    let xml = handle_search(&params, &search).await.expect("feed");
    assert!(xml.contains("<item>"), "no item in: {xml}");
}

fn raw_torrent(name: &str) -> flasharr_core::ports::RawCandidate {
    let hash = "aabbccddeeff00112233445566778899aabbccdd";
    flasharr_core::ports::RawCandidate {
        name: name.to_owned(),
        file_name: None,
        size_bytes: Some(1024),
        seeders: Some(10),
        info_hash: Some(flasharr_core::domain::info_hash::InfoHash::parse(hash).unwrap()),
        locator: Locator::Torrent {
            info_hash: Some(flasharr_core::domain::info_hash::InfoHash::parse(hash).unwrap()),
            source: TorrentSource::Magnet {
                uri: flasharr_core::domain::locator::SensitiveUrl::new("magnet:?xt=urn:btih:x"),
            },
        },
        origin_label: None,
    }
}

#[test]
fn category_filter_matches_parent_and_subcat() {
    let item = FeedItem {
        title: "test".into(),
        guid: "g".into(),
        link: "l".into(),
        size_bytes: 0,
        pub_date_rfc2822: "".into(),
        category_subcat: 5040,
        category_parent: 5000,
    };
    assert!(matches_category(&item, "5000"));
    assert!(matches_category(&item, "5040"));
    assert!(matches_category(&item, "2000,5040"));
    assert!(!matches_category(&item, "2000"));
    assert!(!matches_category(&item, "2040"));
}

/// The names Prowlarr's indexers actually return, filtered by a movie intent.
///
/// Regression: on staging the indexer was searched and answered, but every
/// item was dropped before the feed.
#[test]
fn prowlarr_shaped_movie_names_survive_the_intent_filter() {
    use flasharr_core::app::search::intent::{SearchIntent, SearchRequest};
    use flasharr_core::domain::media::{ExternalIds, MediaKind, MediaRef};
    let intent = SearchIntent::from_request(&SearchRequest {
        media: MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds::default(),
            title: "Inception".to_owned(),
            year: None,
        },
        target: flasharr_core::domain::media::Target::Movie,
    });
    for name in [
        "Inception 2010 UHD BluRay 2160p DTS HD MA 5 1 DV HEVC HYBRID REMUX FraMeSToR",
        "Inception 2010 UHD BluRay 2160p HDR10 DV HEVC DTS HD MA 5 1 x265",
        "Inception 2010 ViE 2160p UHD Blu-ray REMUX HEVC HDR DTS-HD MA 5.1-c0kE",
        "Inception 2010 SPECIAL HYBRID 2160p REMUX DV HDR10 DTS HD MA 5 1 jennaortegaUHD",
    ] {
        let item = item_of(
            &candidate(
                Locator::HostedFile {
                    url: flasharr_core::domain::locator::SensitiveUrl::new(
                        "https://www.fshare.vn/file/ABC",
                    ),
                },
                name,
                Some(1024),
            ),
            &MediaCtx {
                tmdb_id: None,
                tvdb_id: None,
                season: None,
                episode: None,
                media_type: "movie",
                title: "Inception".to_owned(),
                year: None,
            },
            "Thu, 01 Jan 2026 00:00:00 +0000",
            &deps(),
        );
        assert!(item.is_some(), "dropped: {name}");
    }
    let _ = intent;
}
