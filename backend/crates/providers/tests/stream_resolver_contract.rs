#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

use async_trait::async_trait;
use axum::{
    extract::Path,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::get,
    Router,
};
use flasharr_core::{
    domain::{
        ids::{ProviderId, SourceId},
        locator::{Locator, SensitiveUrl, StreamFormat, StreamHeader},
        media::{ExternalIds, MediaKind, MediaRef, Target},
        ErrorClass,
    },
    ports::{DirectLinkKind, LinkResolver, RawCandidate, ResolveOutcome, SearchCaps, SearchQuery, SearchSource},
};
use flasharr_providers::http_host::{SsrfPolicy, StreamResolver, STREAM_PROVIDER_ID};
use tokio::net::TcpListener;

struct MockStreamSource {
    id: SourceId,
    url_v2: String,
    calls: Arc<AtomicUsize>,
}

#[async_trait]
impl SearchSource for MockStreamSource {
    fn id(&self) -> SourceId {
        self.id.clone()
    }

    fn capabilities(&self) -> SearchCaps {
        SearchCaps {
            movies: true,
            episodes: true,
            season_packs: false,
            needs_external_ids: true,
        }
    }

    async fn search(&self, _query: &SearchQuery) -> Result<Vec<RawCandidate>, flasharr_core::domain::CoreError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(vec![RawCandidate {
            name: "Demo Movie 1080p".to_owned(),
            file_name: None,
            size_bytes: None,
            locator: Locator::Stream {
                url: SensitiveUrl::new(self.url_v2.clone()),
                format: StreamFormat::Hls,
                is_hls: true,
                is_dash: false,
                required_headers: vec![StreamHeader {
                    name: "Referer".to_owned(),
                    value: "https://player.example/".to_owned(),
                }],
                ip_bound: true,
                source_id: Some(self.id.as_str().to_owned()),
                stream_label: Some("Demo Movie 1080p".to_owned()),
            },
            info_hash: None,
            seeders: None,
            origin_label: Some("MockAddon".to_owned()),
            cache_hint: None,
            files: Vec::new(),
        }])
    }
}

async fn start_mock_server() -> String {
    let app = Router::new()
        .route(
            "/mp4/:tok",
            get(|Path(tok): Path<String>, headers: HeaderMap| async move {
                let referer = headers
                    .get("referer")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                if referer != "https://player.example/" {
                    return (StatusCode::FORBIDDEN, "missing referer").into_response();
                }
                if tok == "expired" {
                    return (StatusCode::FORBIDDEN, "expired").into_response();
                }
                (
                    StatusCode::PARTIAL_CONTENT,
                    [
                        ("content-type", "video/mp4"),
                        ("content-range", "bytes 0-0/1024"),
                        ("accept-ranges", "bytes"),
                    ],
                    vec![0x00, 0x00, 0x00, 0x18],
                )
                    .into_response()
            }),
        )
        .route(
            "/proxy/:tok",
            get(|Path(tok): Path<String>, headers: HeaderMap| async move {
                let referer = headers
                    .get("referer")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                if referer != "https://player.example/" || tok == "v1" {
                    return (StatusCode::FORBIDDEN, "expired").into_response();
                }
                (
                    StatusCode::OK,
                    [("content-type", "application/vnd.apple.mpegurl")],
                    "#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXTINF:2.0,\nseg0.ts\n#EXT-X-ENDLIST\n",
                )
                    .into_response()
            }),
        )
        .route(
            "/dash/manifest.mpd",
            get(|| async {
                (
                    StatusCode::OK,
                    [("content-type", "application/dash+xml")],
                    "<MPD type=\"static\"></MPD>",
                )
            }),
        );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    format!("http://{addr}")
}

fn demo_media() -> MediaRef {
    MediaRef {
        kind: MediaKind::Movie,
        ids: ExternalIds {
            tmdb: Some(12345),
            tvdb: None,
            imdb: Some("tt1234567".to_owned()),
        },
        title: "Demo Movie".to_owned(),
        year: Some(2026),
    }
}

#[tokio::test]
async fn direct_mp4_probe_forwards_referer_and_detects_size() {
    let base = start_mock_server().await;
    let resolver = StreamResolver::default_standalone().with_ssrf_policy(SsrfPolicy::AllowPrivate);
    let loc = Locator::Stream {
        url: SensitiveUrl::new(format!("{base}/mp4/live")),
        format: StreamFormat::Mp4,
        is_hls: false,
        is_dash: false,
        required_headers: vec![StreamHeader {
            name: "Referer".to_owned(),
            value: "https://player.example/".to_owned(),
        }],
        ip_bound: true,
        source_id: None,
        stream_label: Some("Demo Movie".to_owned()),
    };
    let ResolveOutcome::Ready(links) = resolver
        .resolve_with_context(&loc, Some(&demo_media()), Some(&Target::Movie), Some("Demo Movie"), &[])
        .await
        .unwrap()
    else {
        panic!("expected Ready");
    };
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].stream_kind, DirectLinkKind::File);
    assert_eq!(links[0].size_bytes, Some(1024));
    assert!(links[0].reusable);
    assert_eq!(links[0].file_name, "Demo Movie (2026).mp4");
    assert_eq!(links[0].headers.len(), 1);
}

#[tokio::test]
async fn proxy_url_without_m3u8_extension_is_detected_as_hls() {
    let base = start_mock_server().await;
    let resolver = StreamResolver::default_standalone().with_ssrf_policy(SsrfPolicy::AllowPrivate);
    let loc = Locator::Stream {
        url: SensitiveUrl::new(format!("{base}/proxy/v2")),
        format: StreamFormat::Unknown,
        is_hls: false,
        is_dash: false,
        required_headers: vec![StreamHeader {
            name: "Referer".to_owned(),
            value: "https://player.example/".to_owned(),
        }],
        ip_bound: true,
        source_id: None,
        stream_label: Some("Demo Movie".to_owned()),
    };
    let ResolveOutcome::Ready(links) = resolver
        .resolve_with_context(&loc, Some(&demo_media()), Some(&Target::Movie), None, &[])
        .await
        .unwrap()
    else {
        panic!("expected Ready");
    };
    assert_eq!(links[0].stream_kind, DirectLinkKind::Hls);
    assert_eq!(links[0].file_name, "Demo Movie (2026).mkv");
}

#[tokio::test]
async fn dash_manifest_is_rejected() {
    let base = start_mock_server().await;
    let resolver = StreamResolver::default_standalone().with_ssrf_policy(SsrfPolicy::AllowPrivate);
    let loc = Locator::Stream {
        url: SensitiveUrl::new(format!("{base}/dash/manifest.mpd")),
        format: StreamFormat::Unknown,
        is_hls: false,
        is_dash: false,
        required_headers: Vec::new(),
        ip_bound: false,
        source_id: None,
        stream_label: None,
    };
    let err = resolver.resolve(&loc).await.unwrap_err();
    assert_eq!(err.class(), &ErrorClass::Permanent);
}

#[tokio::test]
async fn strict_ssrf_rejects_loopback() {
    let resolver = StreamResolver::default_standalone();
    let loc = Locator::Stream {
        url: SensitiveUrl::new("http://127.0.0.1:9999/master.m3u8"),
        format: StreamFormat::Hls,
        is_hls: true,
        is_dash: false,
        required_headers: Vec::new(),
        ip_bound: false,
        source_id: None,
        stream_label: None,
    };
    let err = resolver.resolve(&loc).await.unwrap_err();
    assert_eq!(err.class(), &ErrorClass::Invalid);
}

#[tokio::test]
async fn expired_initial_url_rematerializes_via_originating_search_source() {
    let base = start_mock_server().await;
    let calls = Arc::new(AtomicUsize::new(0));
    let source: Arc<dyn SearchSource> = Arc::new(MockStreamSource {
        id: SourceId::new("stremio-mock").unwrap(),
        url_v2: format!("{base}/proxy/v2"),
        calls: Arc::clone(&calls),
    });
    let resolver = StreamResolver::new(
        ProviderId::new(STREAM_PROVIDER_ID).unwrap(),
        Arc::new(move || vec![Arc::clone(&source)]),
    )
    .with_ssrf_policy(SsrfPolicy::AllowPrivate);

    let expired_loc = Locator::Stream {
        url: SensitiveUrl::new(format!("{base}/proxy/v1")),
        format: StreamFormat::Hls,
        is_hls: true,
        is_dash: false,
        required_headers: vec![StreamHeader {
            name: "Referer".to_owned(),
            value: "https://player.example/".to_owned(),
        }],
        ip_bound: true,
        source_id: Some("stremio-mock".to_owned()),
        stream_label: Some("Demo Movie 1080p".to_owned()),
    };

    let ResolveOutcome::Ready(links) = resolver
        .resolve_with_context(
            &expired_loc,
            Some(&demo_media()),
            Some(&Target::Movie),
            Some("Demo Movie"),
            &[],
        )
        .await
        .unwrap()
    else {
        panic!("expected Ready");
    };
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(links[0].url.expose().ends_with("/proxy/v2"));
    assert_eq!(links[0].stream_kind, DirectLinkKind::Hls);

    // Calling refresh() also re-queries the source and preserves file_name.
    let refreshed = resolver.refresh(&links[0]).await.unwrap();
    assert!(calls.load(Ordering::SeqCst) >= 2);
    assert_eq!(refreshed.file_name, links[0].file_name);
    assert!(refreshed.url.expose().ends_with("/proxy/v2"));
}
