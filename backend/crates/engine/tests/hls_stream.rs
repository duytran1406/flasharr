#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    process::Command,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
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
        ids::{AcquisitionId, ClientId, ProviderId},
        locator::{Locator, SensitiveUrl, StreamHeader},
        CoreError, ErrorClass,
    },
    ports::{
        ClientEvent, ClientItemState, ClientJob, DirectLink, DirectLinkKind, DownloadClient,
        JobPayload, LinkResolver, ResolveOutcome,
    },
};
use flasharr_engine::{
    hls::playlist::{parse, Playlist},
    Engine, EngineConfig, ResolverLookup,
};
use futures_util::StreamExt;
use reqwest::Url;
use tokio::net::TcpListener;

#[test]
fn playlist_parser_selects_highest_bandwidth_and_default_audio() {
    let body = r#"#EXTM3U
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="aud",NAME="English",DEFAULT=YES,URI="audio/en.m3u8"
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="aud",NAME="Other",DEFAULT=NO,URI="audio/fr.m3u8"
#EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=640x360,AUDIO="aud"
low/index.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=5000000,RESOLUTION=1920x1080,AUDIO="aud"
high/index.m3u8
"#;
    let base = Url::parse("https://cdn.example/video/master.m3u8").unwrap();
    let Playlist::Master(master) = parse(body, &base).unwrap() else {
        panic!("expected Master");
    };
    let (v, a) = master.pick_best().unwrap();
    assert_eq!(v.uri, "https://cdn.example/video/high/index.m3u8");
    assert_eq!(v.bandwidth, 5_000_000);
    assert_eq!(a.unwrap().uri, "https://cdn.example/video/audio/en.m3u8");
}

#[test]
fn playlist_parser_rejects_drm_live_and_non_http_uris() {
    let base = Url::parse("https://cdn.example/v/list.m3u8").unwrap();

    let drm = "#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"k\"\n#EXTINF:4,\ns0.ts\n#EXT-X-ENDLIST\n";
    assert!(parse(drm, &base).is_err());

    let live = "#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4,\ns0.ts\n";
    assert!(parse(live, &base).is_err());

    let local_file = "#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4,\nfile:///etc/passwd\n#EXT-X-ENDLIST\n";
    assert!(parse(local_file, &base).is_err());
}

struct RefreshingResolver {
    id: ProviderId,
    fresh_url: String,
    fresh_headers: Vec<StreamHeader>,
    refreshes: Arc<AtomicUsize>,
    always_fail: bool,
}

#[async_trait]
impl LinkResolver for RefreshingResolver {
    fn id(&self) -> ProviderId {
        self.id.clone()
    }

    fn handles(&self, _locator: &Locator) -> bool {
        true
    }

    async fn resolve(&self, _locator: &Locator) -> Result<ResolveOutcome, CoreError> {
        Err(CoreError::unavailable("unused"))
    }

    async fn refresh(&self, link: &DirectLink) -> Result<DirectLink, CoreError> {
        self.refreshes.fetch_add(1, Ordering::SeqCst);
        if self.always_fail {
            return Err(CoreError::auth("expired permanently"));
        }
        let mut next = link.clone();
        next.url = SensitiveUrl::new(self.fresh_url.clone());
        next.headers = self.fresh_headers.clone();
        Ok(next)
    }

    async fn release(&self, _locator: &Locator) -> Result<(), CoreError> {
        Ok(())
    }
}

fn generate_ts_segments(dir: &std::path::Path, count: usize) -> Vec<Vec<u8>> {
    let mp4 = dir.join("tiny.mp4");
    let status = Command::new("ffmpeg")
        .args([
            "-y",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=64x64:d=2:r=10",
            "-c:v",
            "libx264",
            "-g",
            "10",
            "-keyint_min",
            "10",
            "-sc_threshold",
            "0",
            "-f",
            "hls",
            "-hls_time",
            "1",
            "-hls_list_size",
            "0",
            "-hls_segment_filename",
            &dir.join("seg_%d.ts").display().to_string(),
            &dir.join("out.m3u8").display().to_string(),
        ])
        .status()
        .expect("ffmpeg must be installed on VM 200");
    assert!(status.success(), "ffmpeg fixture generation failed");
    let _ = mp4;
    let mut out = Vec::new();
    for i in 0..count {
        let p = dir.join(format!("seg_{i}.ts"));
        out.push(std::fs::read(&p).unwrap_or_else(|_| std::fs::read(dir.join("seg_0.ts")).unwrap()));
    }
    out
}

#[tokio::test]
async fn hls_download_expires_midway_refreshes_resumes_and_remuxes_to_mkv() {
    let tmp = tempfile::tempdir().unwrap();
    let dl_root = tmp.path().join("downloads");
    let seg_dir = tmp.path().join("fixture");
    std::fs::create_dir_all(&seg_dir).unwrap();
    let segments = Arc::new(generate_ts_segments(&seg_dir, 2));

    let seg0_hits = Arc::new(AtomicUsize::new(0));
    let seg1_hits = Arc::new(AtomicUsize::new(0));
    let expired_v1 = Arc::new(AtomicBool::new(false));

    let s0 = Arc::clone(&seg0_hits);
    let s1 = Arc::clone(&seg1_hits);
    let exp = Arc::clone(&expired_v1);
    let segs_srv = Arc::clone(&segments);

    let app = Router::new()
        .route(
            "/:tok/master.m3u8",
            get(|Path(tok): Path<String>, headers: HeaderMap| async move {
                if headers.get("referer").and_then(|v| v.to_str().ok()) != Some("https://vid.example/") {
                    return (StatusCode::FORBIDDEN, "bad referer").into_response();
                }
                let body = format!(
                    "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=100000\n/{tok}/media.m3u8\n"
                );
                (StatusCode::OK, [("content-type", "application/vnd.apple.mpegurl")], body).into_response()
            }),
        )
        .route(
            "/:tok/media.m3u8",
            get(|Path(tok): Path<String>| async move {
                let body = format!(
                    "#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXTINF:1.0,\n/{tok}/seg_0.ts\n#EXTINF:1.0,\n/{tok}/seg_1.ts\n#EXT-X-ENDLIST\n"
                );
                (StatusCode::OK, [("content-type", "application/vnd.apple.mpegurl")], body).into_response()
            }),
        )
        .route(
            "/:tok/seg_0.ts",
            get(move |Path(_tok): Path<String>, headers: HeaderMap| {
                let s0 = Arc::clone(&s0);
                let exp = Arc::clone(&exp);
                let segs_srv = Arc::clone(&segs_srv);
                async move {
                    if headers.get("referer").and_then(|v| v.to_str().ok()) != Some("https://vid.example/") {
                        return (StatusCode::FORBIDDEN, "bad referer").into_response();
                    }
                    s0.fetch_add(1, Ordering::SeqCst);
                    // Trigger v1 expiry right after seg_0 is served.
                    exp.store(true, Ordering::SeqCst);
                    (StatusCode::OK, segs_srv[0].clone()).into_response()
                }
            }),
        )
        .route(
            "/:tok/seg_1.ts",
            get(move |Path(tok): Path<String>, headers: HeaderMap| {
                let s1 = Arc::clone(&s1);
                let exp = Arc::clone(&expired_v1);
                let segs_srv = Arc::clone(&segments);
                async move {
                    if headers.get("referer").and_then(|v| v.to_str().ok()) != Some("https://vid.example/") {
                        return (StatusCode::FORBIDDEN, "bad referer").into_response();
                    }
                    if tok == "v1" && exp.load(Ordering::SeqCst) {
                        return (StatusCode::FORBIDDEN, "token expired").into_response();
                    }
                    s1.fetch_add(1, Ordering::SeqCst);
                    (StatusCode::OK, segs_srv[1].clone()).into_response()
                }
            }),
        );

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let refreshes = Arc::new(AtomicUsize::new(0));
    let resolver_id = ProviderId::new("direct_stream").unwrap();
    let resolver: Arc<dyn LinkResolver> = Arc::new(RefreshingResolver {
        id: resolver_id.clone(),
        fresh_url: format!("{base}/v2/master.m3u8"),
        fresh_headers: vec![StreamHeader {
            name: "Referer".to_owned(),
            value: "https://vid.example/".to_owned(),
        }],
        refreshes: Arc::clone(&refreshes),
        always_fail: false,
    });
    let lookup: ResolverLookup = Arc::new(move |id| (id == &resolver_id).then(|| Arc::clone(&resolver)));

    let engine = Engine::new(
        ClientId::new("engine").unwrap(),
        EngineConfig {
            retry_delay_override: Some(Duration::from_millis(10)),
            ..EngineConfig::default()
        },
        lookup,
    )
    .unwrap();
    let settings = flasharr_engine::DownloadSettings {
        download_root: dl_root.display().to_string(),
        segments_per_file: 1, // deterministic: fetch seg_0 then seg_1
        ..Default::default()
    };
    engine.apply_settings(&settings);

    let mut events = engine.events();
    let job = ClientJob {
        acquisition: AcquisitionId::new("acq-hls-1").unwrap(),
        payload: JobPayload::Links(vec![DirectLink {
            url: SensitiveUrl::new(format!("{base}/v1/master.m3u8")),
            file_name: "movie.mkv".to_owned(),
            size_bytes: None,
            expires_at: None,
            reusable: true,
            checksum: None,
            headers: vec![StreamHeader {
                name: "Referer".to_owned(),
                value: "https://vid.example/".to_owned(),
            }],
            stream_kind: DirectLinkKind::Hls,
        }]),
        folder: "acq-hls-1".to_owned(),
        label: "flasharr".to_owned(),
        resolver: Some(ProviderId::new("direct_stream").unwrap()),
        target: None,
        selected_files: Vec::new(),
    };
    engine.submit(&job).await.unwrap();

    let finished = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if let Some(ClientEvent::Changed(item)) = events.next().await {
                if matches!(item.state, ClientItemState::Finished | ClientItemState::Errored { .. }) {
                    break item;
                }
            }
        }
    })
    .await
    .unwrap();

    assert_eq!(finished.state, ClientItemState::Finished);
    assert_eq!(refreshes.load(Ordering::SeqCst), 1);
    assert_eq!(seg0_hits.load(Ordering::SeqCst), 1, "seg_0 must NOT be re-fetched after resume");
    assert_eq!(seg1_hits.load(Ordering::SeqCst), 1);

    let out_file = dl_root.join("acq-hls-1/movie.mkv");
    let bytes = std::fs::read(&out_file).unwrap();
    assert!(bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]), "output must be valid Matroska EBML");
    assert!(!dl_root.join("acq-hls-1/movie.mkv.hls_parts").exists(), "staging dir must be cleaned up");
}

#[tokio::test]
async fn exhausted_stream_refreshes_return_transient_error() {
    let app = Router::new().route(
        "/dead.m3u8",
        get(|| async { (StatusCode::FORBIDDEN, "expired") }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let tmp = tempfile::tempdir().unwrap();
    let refreshes = Arc::new(AtomicUsize::new(0));
    let resolver_id = ProviderId::new("direct_stream").unwrap();
    let resolver: Arc<dyn LinkResolver> = Arc::new(RefreshingResolver {
        id: resolver_id.clone(),
        fresh_url: format!("{base}/dead.m3u8"),
        fresh_headers: Vec::new(),
        refreshes: Arc::clone(&refreshes),
        always_fail: false,
    });
    let lookup: ResolverLookup = Arc::new(move |id| (id == &resolver_id).then(|| Arc::clone(&resolver)));

    let engine = Engine::new(
        ClientId::new("engine").unwrap(),
        EngineConfig {
            retry_delay_override: Some(Duration::from_millis(5)),
            ..EngineConfig::default()
        },
        lookup,
    )
    .unwrap();
    let settings = flasharr_engine::DownloadSettings {
        download_root: tmp.path().display().to_string(),
        ..Default::default()
    };
    engine.apply_settings(&settings);

    let mut events = engine.events();
    let job = ClientJob {
        acquisition: AcquisitionId::new("acq-hls-dead").unwrap(),
        payload: JobPayload::Links(vec![DirectLink {
            url: SensitiveUrl::new(format!("{base}/dead.m3u8")),
            file_name: "dead.mkv".to_owned(),
            size_bytes: None,
            expires_at: None,
            reusable: true,
            checksum: None,
            headers: Vec::new(),
            stream_kind: DirectLinkKind::Hls,
        }]),
        folder: "acq-hls-dead".to_owned(),
        label: "flasharr".to_owned(),
        resolver: Some(ProviderId::new("direct_stream").unwrap()),
        target: None,
        selected_files: Vec::new(),
    };
    engine.submit(&job).await.unwrap();

    let item = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Some(ClientEvent::Changed(item)) = events.next().await {
                if matches!(item.state, ClientItemState::Errored { .. }) {
                    break item;
                }
            }
        }
    })
    .await
    .unwrap();

    let ClientItemState::Errored { class, .. } = item.state else {
        panic!("expected Errored");
    };
    assert_eq!(class, ErrorClass::Transient, "exhausted stream refresh must be Transient");
    assert_eq!(refreshes.load(Ordering::SeqCst), 5, "ephemeral streams must try 5 refreshes");
}
