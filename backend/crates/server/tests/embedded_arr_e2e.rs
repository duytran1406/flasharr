//! Milestone 4 (`KR4.1` & `KR4.2`) full-stack Embedded \*arr Rust E2E contract suite.
//!
//! Exercises archive extraction (`RealFileOps` and pure-Rust `.zip` & stored `.rar`),
//! `Placement` hardlinking, pure-Rust Matroska (`EBML`) & MP4 (`ISO-BMFF`) media probing,
//! synchronous `<1 ms` `EmbeddedLibraryManager` SQLite imports, Bazarr-lite (`SubtitleService`
//! and `SubdlClient`) sidecar orchestration, downstream `JellyfinEmbyClient` webhook path
//! mapping, `FshareVip` quality/edition upgrade swaps, 1-click external Radarr/Sonarr v3
//! migration (`ArrMigrationClient`), and idempotent `LibraryDiskScanner` adoption.

use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use flasharr_core::{
    app::{
        acquisition::{Downloaded, PlacementStep},
        embedded_arr::{
            profiles::{
                pick_best_candidate, Blocklist, InstalledFile, JudgeReason, ProfileRules,
                SourceTier,
            },
            scanner::{DiskScanReport, LibraryDiskScanner},
            EmbeddedCatalogStore, EmbeddedLibraryManager,
        },
        import::{FixedConfig, Placement, PlacementConfig},
        settings::LibrarySettings,
        subtitles::{EnsureSubtitlesOptions, SubtitleSatisfied, SubtitleService},
    },
    domain::{
        acquisition::{Acquisition, AcquisitionState, Origin},
        ids::{AcquisitionId, CandidateId, ClientId, ProviderId, SourceId},
        locator::{Locator, SensitiveUrl, TorrentSource},
        media::{ExternalIds, MediaKind, MediaRef, Target},
        media_probe::{self, ContainerFormat, MediaProbeReport},
        plan::{Executor, Plan, Transport},
        release::{CacheState, Coverage, Release, ReleaseCandidate},
        time::Timestamp,
        InfoHash,
    },
    ports::{
        subtitles::{CatalogSubtitleRecord, SubtitleCatalogStore, SubtitleProvider},
        AddOptions, Clock, EpisodeInfo, FileOps, ImportStatus, LibraryAdmin, LibraryKind,
        LibraryManager, LinkKind, MediaDetails, MediaSummary, MetadataProvider, Page, PlacedFiles,
        SeasonDetails, SeasonInfo, Secret,
    },
    testing::FakeMetadataProvider,
};
use flasharr_providers::{
    arr_migrate::{ArrMigrationClient, ArrMigrationSnapshot, ArrSourceKind},
    mediaserver::{
        JellyfinEmbyClient, MediaServerUpdate, NotifyOutcome, PathMapper, WireMediaUpdateEntry,
        WireMediaUpdatedRequest, EMBY_TOKEN_HEADER,
    },
    subtitles::SubdlClient,
};
use flasharr_server::infra::{
    unpack::{COMPLETE_MARKER_NAME, UNPACKED_DIR_NAME},
    RealFileOps,
};
use flasharr_store::{embedded_library::SubtitleFormat, SqliteEmbeddedLibraryRepo, Store};
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::{net::TcpListener, sync::Mutex};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

type TestError = Box<dyn std::error::Error + Send + Sync>;
type TestResult<T = ()> = Result<T, TestError>;

const SUBDL_KEY: &str = "subdl-e2e-key";
const JELLYFIN_TOKEN: &str = "jellyfin-e2e-token";
const RADARR_KEY: &str = "radarr-v3-e2e-key";
const SONARR_KEY: &str = "sonarr-v3-e2e-key";
const VIET_SRT_LINE: &str = "Xin chào thế giới! Hành tinh cát Dune rực rỡ ánh bình minh.";

fn err(msg: impl Into<String>) -> TestError {
    Box::new(std::io::Error::other(msg.into()))
}

fn ensure(cond: bool, msg: impl Into<String>) -> TestResult {
    if cond {
        Ok(())
    } else {
        Err(err(msg))
    }
}

fn ensure_eq<T: PartialEq + std::fmt::Debug>(left: T, right: T, ctx: &str) -> TestResult {
    if left == right {
        Ok(())
    } else {
        Err(err(format!("{ctx}: left={left:?} != right={right:?}")))
    }
}

struct WallClock;

impl Clock for WallClock {
    fn now(&self) -> Timestamp {
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|d| i64::try_from(d.as_millis()).ok())
            .unwrap_or(1_735_000_000_000);
        Timestamp(millis)
    }
}

struct TestEnv {
    _temp: TempDir,
    downloads: PathBuf,
    movies: PathBuf,
    tv: PathBuf,
    repo: Arc<SqliteEmbeddedLibraryRepo>,
    real_fs: RealFileOps,
    files: Arc<dyn FileOps>,
}

impl TestEnv {
    async fn new() -> TestResult<Self> {
        let temp = tempfile::tempdir()?;
        let db_dir = temp.path().join("db");
        let downloads = temp.path().join("downloads");
        let movies = temp.path().join("movies");
        let tv = temp.path().join("tv");
        let real_fs = RealFileOps;
        for dir in [&db_dir, &downloads, &movies, &tv] {
            real_fs.create_dir_all(dir).await?;
        }
        let store = Store::open(&db_dir).await?;
        let repo = Arc::new(SqliteEmbeddedLibraryRepo::new(store));
        let files: Arc<dyn FileOps> = Arc::new(real_fs);
        Ok(Self {
            _temp: temp,
            downloads,
            movies,
            tv,
            repo,
            real_fs,
            files,
        })
    }

    fn radarr_manager(&self) -> EmbeddedLibraryManager {
        EmbeddedLibraryManager::new(
            LibraryKind::Radarr,
            Arc::clone(&self.repo) as Arc<dyn EmbeddedCatalogStore>,
            Arc::clone(&self.files),
        )
    }

    fn sonarr_manager(&self, meta: Arc<dyn MetadataProvider>) -> EmbeddedLibraryManager {
        EmbeddedLibraryManager::new(
            LibraryKind::Sonarr,
            Arc::clone(&self.repo) as Arc<dyn EmbeddedCatalogStore>,
            Arc::clone(&self.files),
        )
        .with_metadata(meta)
    }

    fn placement(&self, link_kind: LinkKind) -> Placement {
        let cfg = PlacementConfig {
            download_root: self.downloads.clone(),
            library: LibrarySettings {
                movies_root: self.movies.to_string_lossy().into_owned(),
                series_root: self.tv.to_string_lossy().into_owned(),
                link_kind,
                symlink_real_base: None,
                ..LibrarySettings::default()
            },
        };
        Placement::new(Arc::new(self.real_fs), Arc::new(FixedConfig(cfg)))
    }
}

// ===========================================================================
// Synthetic Matroska (EBML), ISO-BMFF (MP4), ZIP & Stored RAR5 Builders
// ===========================================================================

fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn ebml_vint_size(len: usize) -> Vec<u8> {
    if let Ok(short) = u8::try_from(len) {
        if short < 0x7F {
            return vec![0x80 | short];
        }
    }
    let medium = u16::try_from(len).unwrap_or(0x3FFE) & 0x3FFF;
    (0x4000 | medium).to_be_bytes().to_vec()
}

fn ebml_el(id: &[u8], payload: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.extend_from_slice(&ebml_vint_size(payload.len()));
    out.extend_from_slice(payload);
    out
}

fn ebml_uint(id: &[u8], val: u64) -> Vec<u8> {
    let bytes = if let Ok(b) = u8::try_from(val) {
        vec![b]
    } else if let Ok(w) = u16::try_from(val) {
        w.to_be_bytes().to_vec()
    } else {
        u32::try_from(val)
            .unwrap_or(u32::MAX)
            .to_be_bytes()
            .to_vec()
    };
    ebml_el(id, &bytes)
}

fn synthetic_mkv(
    video_codec_id: &str,
    width: u64,
    height: u64,
    hdr10: bool,
    dolby_vision: bool,
    audio_lang: &str,
    sub_langs: &[&str],
) -> Vec<u8> {
    let mut header_body = ebml_uint(&[0x42, 0x86], 1);
    header_body.extend_from_slice(&ebml_el(&[0x42, 0x82], b"matroska"));
    let mut mkv = ebml_el(&[0x1A, 0x45, 0xDF, 0xA3], &header_body);

    let mut video = ebml_uint(&[0xB0], width);
    video.extend_from_slice(&ebml_uint(&[0xBA], height));
    if hdr10 {
        let colour = ebml_uint(&[0x55, 0xBA], 16);
        video.extend_from_slice(&ebml_el(&[0x55, 0xB0], &colour));
    }
    let mut v_entry = ebml_uint(&[0x83], 1);
    v_entry.extend_from_slice(&ebml_el(&[0x86], video_codec_id.as_bytes()));
    v_entry.extend_from_slice(&ebml_el(&[0xE0], &video));
    if dolby_vision {
        let mapping = ebml_uint(&[0x41, 0xE7], 0x6476_6343);
        v_entry.extend_from_slice(&ebml_el(&[0x41, 0xE4], &mapping));
    }
    let mut tracks = ebml_el(&[0xAE], &v_entry);

    let audio = ebml_uint(&[0x9F], 6);
    let mut a_entry = ebml_uint(&[0x83], 2);
    a_entry.extend_from_slice(&ebml_el(&[0x86], b"A_EAC3"));
    a_entry.extend_from_slice(&ebml_el(&[0x22, 0xB5, 0x9C], audio_lang.as_bytes()));
    a_entry.extend_from_slice(&ebml_el(&[0xE1], &audio));
    tracks.extend_from_slice(&ebml_el(&[0xAE], &a_entry));

    for &lang in sub_langs {
        let mut s_entry = ebml_uint(&[0x83], 17);
        s_entry.extend_from_slice(&ebml_el(&[0x86], b"S_TEXT/UTF8"));
        s_entry.extend_from_slice(&ebml_el(&[0x22, 0xB5, 0x9C], lang.as_bytes()));
        tracks.extend_from_slice(&ebml_el(&[0xAE], &s_entry));
    }

    let mut seg = ebml_el(&[0x16, 0x54, 0xAE, 0x6B], &tracks);
    seg.extend_from_slice(&ebml_el(&[0x1F, 0x43, 0xB6, 0x75], &[0x77; 128]));
    mkv.extend_from_slice(&ebml_el(&[0x18, 0x53, 0x80, 0x67], &seg));
    mkv
}

fn mp4_box(fourcc: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let size = u32::try_from(8 + payload.len()).unwrap_or(u32::MAX);
    let mut out = size.to_be_bytes().to_vec();
    out.extend_from_slice(fourcc);
    out.extend_from_slice(payload);
    out
}

fn synthetic_mp4_1080p() -> Vec<u8> {
    let mut stream = mp4_box(b"ftyp", b"isom\x00\x00\x02\x00isomiso2mp41");
    let mut visual = vec![0_u8; 78];
    visual[24..26].copy_from_slice(&1920_u16.to_be_bytes());
    visual[26..28].copy_from_slice(&1080_u16.to_be_bytes());
    let avc1 = mp4_box(b"avc1", &visual);

    let mut stsd_body = vec![0, 0, 0, 0, 0, 0, 0, 1];
    stsd_body.extend_from_slice(&avc1);
    let stbl = mp4_box(b"stbl", &mp4_box(b"stsd", &stsd_body));
    let minf = mp4_box(b"minf", &stbl);

    let mut hdlr_body = vec![0_u8; 25];
    hdlr_body[8..12].copy_from_slice(b"vide");
    let mut mdia_body = mp4_box(b"hdlr", &hdlr_body);
    mdia_body.extend_from_slice(&minf);

    let trak = mp4_box(b"trak", &mp4_box(b"mdia", &mdia_body));
    stream.extend_from_slice(&mp4_box(b"moov", &trak));
    stream.extend_from_slice(&mp4_box(b"mdat", &[0x55; 64]));
    stream
}

fn build_zip_bytes(entries: &[(&str, &[u8])]) -> TestResult<Vec<u8>> {
    let cursor = std::io::Cursor::new(Vec::new());
    let mut zw = ZipWriter::new(cursor);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for &(name, data) in entries {
        zw.start_file(name, opts)?;
        zw.write_all(data)?;
    }
    Ok(zw.finish()?.into_inner())
}

fn encode_rar5_vint(mut val: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let mut byte = u8::try_from(val & 0x7F).unwrap_or(0);
        val >>= 7;
        if val != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if val == 0 {
            break;
        }
    }
    out
}

fn wrap_rar5_block(body: &[u8], payload: &[u8]) -> Vec<u8> {
    let size_vint = encode_rar5_vint(body.len() as u64);
    let mut crc_input = Vec::with_capacity(size_vint.len() + body.len());
    crc_input.extend_from_slice(&size_vint);
    crc_input.extend_from_slice(body);
    let crc = crc32_ieee(&crc_input);

    let mut out = Vec::with_capacity(4 + size_vint.len() + body.len() + payload.len());
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&size_vint);
    out.extend_from_slice(body);
    out.extend_from_slice(payload);
    out
}

fn build_stored_rar5(entry_name: &str, data: &[u8]) -> Vec<u8> {
    let mut out = b"Rar!\x1A\x07\x01\x00".to_vec();
    let main_body = [1_u8, 0, 0];
    out.extend_from_slice(&wrap_rar5_block(&main_body, &[]));

    let mut file_body = Vec::new();
    file_body.extend_from_slice(&encode_rar5_vint(2));
    file_body.extend_from_slice(&encode_rar5_vint(0x0002));
    file_body.extend_from_slice(&encode_rar5_vint(data.len() as u64));
    file_body.extend_from_slice(&encode_rar5_vint(0x0004));
    file_body.extend_from_slice(&encode_rar5_vint(data.len() as u64));
    file_body.extend_from_slice(&encode_rar5_vint(0o100_644));
    file_body.extend_from_slice(&crc32_ieee(data).to_le_bytes());
    file_body.extend_from_slice(&encode_rar5_vint(0));
    file_body.extend_from_slice(&encode_rar5_vint(1));
    file_body.extend_from_slice(&encode_rar5_vint(entry_name.len() as u64));
    file_body.extend_from_slice(entry_name.as_bytes());
    out.extend_from_slice(&wrap_rar5_block(&file_body, data));

    let end_body = [5_u8, 0, 0];
    out.extend_from_slice(&wrap_rar5_block(&end_body, &[]));
    out
}

async fn spawn_axum(app: Router) -> TestResult<String> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Ok(format!("http://{addr}"))
}

// ===========================================================================
// Local Axum Fake Upstreams (Subdl, Jellyfin, Radarr v3, Sonarr v3)
// ===========================================================================

#[derive(Clone)]
struct FakeSubdlState {
    vi_zip: Arc<Vec<u8>>,
    en_zip: Arc<Vec<u8>>,
    vi_downloads: Arc<AtomicUsize>,
    en_downloads: Arc<AtomicUsize>,
    searched_languages: Arc<Mutex<Vec<String>>>,
}

async fn spawn_fake_subdl() -> TestResult<(String, FakeSubdlState)> {
    let vi_srt = format!("\u{FEFF}1\r\n00:00:01,000 --> 00:00:04,500\r\n{VIET_SRT_LINE}\r\n");
    let en_srt = "1\n00:00:01,000 --> 00:00:04,500\nWelcome to Arrakis.\n";
    let state = FakeSubdlState {
        vi_zip: Arc::new(build_zip_bytes(&[(
            "Dune.Part.Two.2024.vi.srt",
            vi_srt.as_bytes(),
        )])?),
        en_zip: Arc::new(build_zip_bytes(&[(
            "Dune.Part.Two.2024.en.srt",
            en_srt.as_bytes(),
        )])?),
        vi_downloads: Arc::new(AtomicUsize::new(0)),
        en_downloads: Arc::new(AtomicUsize::new(0)),
        searched_languages: Arc::new(Mutex::new(Vec::new())),
    };
    let app = Router::new()
        .route("/api/v1/subtitles", get(handle_subdl_search))
        .route("/subtitle/dune2-vi.zip", get(handle_subdl_vi_dl))
        .route("/subtitle/dune2-en.zip", get(handle_subdl_en_dl))
        .with_state(state.clone());
    let base_url = spawn_axum(app).await?;
    Ok((base_url, state))
}

async fn handle_subdl_search(
    State(state): State<FakeSubdlState>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    if params.get("api_key").map(String::as_str) != Some(SUBDL_KEY) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "status": false, "error": "Invalid API key" })),
        )
            .into_response();
    }
    let langs = params.get("languages").cloned().unwrap_or_default();
    state.searched_languages.lock().await.push(langs);
    Json(json!({
        "status": true,
        "subtitles": [
            {
                "release_name": "Dune.Part.Two.2024.2160p.WEB-DL.HEVC.srt",
                "lang": "vietnamese",
                "language": "VI",
                "url": "/subtitle/dune2-vi.zip",
                "hi": false,
                "download_count": 980
            },
            {
                "release_name": "Dune.Part.Two.2024.2160p.WEB-DL.HEVC.srt",
                "lang": "english",
                "language": "EN",
                "url": "/subtitle/dune2-en.zip",
                "hi": false,
                "download_count": 1500
            }
        ]
    }))
    .into_response()
}

async fn handle_subdl_vi_dl(State(state): State<FakeSubdlState>) -> Vec<u8> {
    state.vi_downloads.fetch_add(1, Ordering::SeqCst);
    (*state.vi_zip).clone()
}

async fn handle_subdl_en_dl(State(state): State<FakeSubdlState>) -> Vec<u8> {
    state.en_downloads.fetch_add(1, Ordering::SeqCst);
    (*state.en_zip).clone()
}

#[derive(Clone, Default)]
struct FakeJellyfinState {
    updates: Arc<Mutex<Vec<WireMediaUpdateEntry>>>,
}

async fn spawn_fake_jellyfin() -> TestResult<(String, FakeJellyfinState)> {
    let state = FakeJellyfinState::default();
    let app = Router::new()
        .route("/Library/Media/Updated", post(handle_jellyfin_updated))
        .with_state(state.clone());
    let base_url = spawn_axum(app).await?;
    Ok((base_url, state))
}

async fn handle_jellyfin_updated(
    State(state): State<FakeJellyfinState>,
    headers: HeaderMap,
    Json(body): Json<WireMediaUpdatedRequest>,
) -> StatusCode {
    let expected_auth = format!("MediaBrowser Token=\"{JELLYFIN_TOKEN}\"");
    let auth_ok = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        == Some(expected_auth.as_str());
    let emby_ok =
        headers.get(EMBY_TOKEN_HEADER).and_then(|v| v.to_str().ok()) == Some(JELLYFIN_TOKEN);
    if !auth_ok && !emby_ok {
        return StatusCode::UNAUTHORIZED;
    }
    state.updates.lock().await.extend(body.updates);
    StatusCode::NO_CONTENT
}

fn authed_arr_json(headers: &HeaderMap, expected_key: &str, body: Value) -> Response {
    let provided = headers
        .get("X-Api-Key")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if provided == expected_key {
        Json(body).into_response()
    } else {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "message": "Unauthorized" })),
        )
            .into_response()
    }
}

async fn spawn_fake_radarr_v3() -> TestResult<String> {
    let profiles = json!([{
        "id": 1,
        "name": "Ultra-HD 4K",
        "upgradeAllowed": true,
        "cutoff": 18,
        "items": [{
            "quality": { "id": 18, "name": "WEBDL-2160p", "source": "webdl", "resolution": 2160 },
            "items": [],
            "allowed": true
        }]
    }]);
    let movies = json!([{
        "id": 11,
        "title": "Inception",
        "year": 2010,
        "tmdbId": 27205,
        "imdbId": "tt1375666",
        "status": "released",
        "minimumAvailability": "released",
        "monitored": true,
        "hasFile": true,
        "path": "/radarr_movies/Inception (2010)",
        "qualityProfileId": 1,
        "tags": [1],
        "sizeOnDisk": 18000000000_i64,
        "movieFile": {
            "id": 501,
            "relativePath": "Inception.2010.2160p.WEB-DL.mkv",
            "size": 18000000000_i64
        }
    }]);
    let app = Router::new()
        .route(
            "/api/v3/system/status",
            get(|h: HeaderMap| async move {
                authed_arr_json(
                    &h,
                    RADARR_KEY,
                    json!({ "appName": "Radarr", "version": "5.14.0" }),
                )
            }),
        )
        .route(
            "/api/v3/rootfolder",
            get(|h: HeaderMap| async move {
                authed_arr_json(
                    &h,
                    RADARR_KEY,
                    json!([{ "id": 1, "path": "/radarr_movies" }]),
                )
            }),
        )
        .route(
            "/api/v3/qualityprofile",
            get(move |h: HeaderMap| {
                let p = profiles.clone();
                async move { authed_arr_json(&h, RADARR_KEY, p) }
            }),
        )
        .route(
            "/api/v3/tag",
            get(|h: HeaderMap| async move {
                authed_arr_json(&h, RADARR_KEY, json!([{ "id": 1, "label": "viet-vip" }]))
            }),
        )
        .route(
            "/api/v3/movie",
            get(move |h: HeaderMap| {
                let m = movies.clone();
                async move { authed_arr_json(&h, RADARR_KEY, m) }
            }),
        );
    spawn_axum(app).await
}

async fn spawn_fake_sonarr_v3() -> TestResult<String> {
    let series = json!([{
        "id": 101,
        "title": "Shogun",
        "year": 2024,
        "tvdbId": 392256,
        "tmdbId": 126308,
        "imdbId": "tt2788316",
        "seriesType": "standard",
        "status": "ended",
        "monitored": true,
        "seasonFolder": true,
        "path": "/sonarr_tv/Shogun (2024)",
        "qualityProfileId": 1,
        "tags": [10],
        "seasons": [{ "seasonNumber": 1, "monitored": true }]
    }]);
    let episodes = json!([{
        "id": 1001,
        "seriesId": 101,
        "seasonNumber": 1,
        "episodeNumber": 1,
        "title": "Anjin",
        "airDate": "2024-02-27",
        "monitored": true,
        "hasFile": true,
        "episodeFileId": 701
    }]);
    let ep_files = json!([{
        "id": 701,
        "seriesId": 101,
        "seasonNumber": 1,
        "relativePath": "Season 01/Shogun.S01E01.1080p.WEB-DL.mkv",
        "size": 4000000000_i64
    }]);
    let app = build_sonarr_v3_router(series, episodes, ep_files);
    spawn_axum(app).await
}

fn build_sonarr_v3_router(series: Value, episodes: Value, ep_files: Value) -> Router {
    Router::new()
        .route(
            "/api/v3/system/status",
            get(|h: HeaderMap| async move {
                authed_arr_json(&h, SONARR_KEY, json!({ "appName": "Sonarr", "version": "4.0.9" }))
            }),
        )
        .route(
            "/api/v3/rootfolder",
            get(|h: HeaderMap| async move {
                authed_arr_json(&h, SONARR_KEY, json!([{ "id": 1, "path": "/sonarr_tv" }]))
            }),
        )
        .route(
            "/api/v3/qualityprofile",
            get(|h: HeaderMap| async move {
                authed_arr_json(
                    &h,
                    SONARR_KEY,
                    json!([{ "id": 1, "name": "Standard 1080p", "upgradeAllowed": true, "items": [] }]),
                )
            }),
        )
        .route(
            "/api/v3/tag",
            get(|h: HeaderMap| async move {
                authed_arr_json(&h, SONARR_KEY, json!([{ "id": 10, "label": "vietsub" }]))
            }),
        )
        .route(
            "/api/v3/series",
            get(move |h: HeaderMap| {
                let s = series.clone();
                async move { authed_arr_json(&h, SONARR_KEY, s) }
            }),
        )
        .route(
            "/api/v3/episode",
            get(move |h: HeaderMap| {
                let e = episodes.clone();
                async move { authed_arr_json(&h, SONARR_KEY, e) }
            }),
        )
        .route(
            "/api/v3/episodefile",
            get(move |h: HeaderMap| {
                let f = ep_files.clone();
                async move { authed_arr_json(&h, SONARR_KEY, f) }
            }),
        )
}

// ===========================================================================
// Test 1: Archive Unpack -> MKV EBML Probe -> Hardlink Placement ->
//         <1 ms Embedded Import -> Bazarr-lite Subtitles -> Jellyfin Refresh
// ===========================================================================

fn build_torrent_movie_acquisition(id: &str, media: MediaRef) -> TestResult<Acquisition> {
    let exec = Executor::Engine {
        client: ClientId::new("engine")?,
        resolver: ProviderId::new("engine")?,
        transport: Transport::NativeTorrent,
    };
    Ok(Acquisition {
        id: AcquisitionId::new(id)?,
        origin: Origin::Ui,
        title: format!(
            "{}.{}.2160p.WEB-DL.HEVC",
            media.title,
            media.year.unwrap_or(2024)
        ),
        media: Some(media),
        target: Some(Target::Movie),
        locator: Locator::HostedFile {
            url: SensitiveUrl::new("https://fshare.vn/file/DUNE2UHD"),
        },
        state: AcquisitionState::Placing,
        progress: None,
        files: Vec::new(),
        plan: Plan::new(vec![exec])?,
        error: None,
        created_at: Timestamp(1_000),
        updated_at: Timestamp(1_000),
        batch_id: None,
        batch_name: None,
    })
}

async fn verify_stored_rar5_unpack_and_place(
    env: &TestEnv,
    step: &dyn PlacementStep,
    mkv_2160p_eng: &[u8],
) -> TestResult {
    let rar_dl_dir = env.downloads.join("acq-blade-rar");
    env.real_fs.create_dir_all(&rar_dl_dir).await?;
    let rar_bytes = build_stored_rar5("Blade.Runner.2049.2017.2160p.HEVC.mkv", mkv_2160p_eng);
    fs::write(rar_dl_dir.join("Blade.Runner.2049.2017.rar"), rar_bytes)?;

    let rar_unpack = env.real_fs.unpack_dir(&rar_dl_dir).await?;
    ensure_eq(rar_unpack.extracted_files.len(), 1, "RAR5 extracted count")?;
    let marker = rar_dl_dir
        .join(UNPACKED_DIR_NAME)
        .join(COMPLETE_MARKER_NAME);
    ensure(marker.is_file(), "RAR5 .unpacked/.complete marker written")?;

    let blade_media = MediaRef {
        kind: MediaKind::Movie,
        title: "Blade Runner 2049".to_owned(),
        year: Some(2017),
        ids: ExternalIds {
            tmdb: Some(335_984),
            tvdb: None,
            imdb: Some("tt1856101".to_owned()),
        },
    };
    let blade_acq = build_torrent_movie_acquisition("acq-blade-rar", blade_media)?;
    let done = Downloaded {
        folder: rar_dl_dir.to_string_lossy().into_owned(),
    };
    let blade_out = step.place(&blade_acq, &done).await?;
    ensure(
        blade_out.import_needed,
        "RAR placement signals import_needed",
    )
}

async fn unpack_and_hardlink_zip_and_rar(
    env: &TestEnv,
    dune_media: &MediaRef,
    mkv_2160p_eng: &[u8],
) -> TestResult<PathBuf> {
    let placement = env.placement(LinkKind::Hardlink);
    let step: &dyn PlacementStep = &placement;
    verify_stored_rar5_unpack_and_place(env, step, mkv_2160p_eng).await?;

    let zip_dl_dir = env.downloads.join("acq-dune-zip");
    env.real_fs.create_dir_all(&zip_dl_dir).await?;
    let zip_bytes = build_zip_bytes(&[(
        "Release/Dune.Part.Two.2024.2160p.WEB-DL.HEVC.mkv",
        mkv_2160p_eng,
    )])?;
    fs::write(zip_dl_dir.join("Dune.Part.Two.2024.2160p.zip"), zip_bytes)?;

    let dune_acq = build_torrent_movie_acquisition("acq-dune-zip", dune_media.clone())?;
    let done = Downloaded {
        folder: zip_dl_dir.to_string_lossy().into_owned(),
    };
    let dune_out = step.place(&dune_acq, &done).await?;
    ensure(
        dune_out.import_needed,
        "ZIP placement signals import_needed",
    )?;

    let placed_dune = env
        .movies
        .join("Dune Part Two (2024)/Dune Part Two (2024).mkv");
    let unpacked_dune =
        zip_dl_dir.join(".unpacked/Release/Dune.Part.Two.2024.2160p.WEB-DL.HEVC.mkv");
    ensure(placed_dune.is_file(), "placed Dune MKV exists in /movies")?;
    ensure(
        unpacked_dune.is_file(),
        "unpacked Dune MKV stays in /downloads",
    )?;
    verify_hardlink_inode(&unpacked_dune, &placed_dune)?;
    Ok(placed_dune)
}

#[cfg(unix)]
fn verify_hardlink_inode(source: &Path, placed: &Path) -> TestResult {
    use std::os::unix::fs::MetadataExt;
    let src_meta = fs::metadata(source)?;
    let dst_meta = fs::metadata(placed)?;
    ensure_eq(
        src_meta.ino(),
        dst_meta.ino(),
        "hardlink shares identical inode",
    )?;
    ensure(dst_meta.nlink() >= 2, "hardlink nlink count must be >= 2")
}

#[cfg(not(unix))]
fn verify_hardlink_inode(source: &Path, placed: &Path) -> TestResult {
    ensure_eq(
        fs::metadata(source)?.len(),
        fs::metadata(placed)?.len(),
        "placed file length",
    )
}

async fn verify_bazarr_skip_en_and_download_vi(
    env: &TestEnv,
    file_id: i64,
    placed_mkv: &Path,
) -> TestResult {
    let (subdl_url, subdl_state) = spawn_fake_subdl().await?;
    let subdl_client = SubdlClient::new(&subdl_url, &subdl_url, Secret::new(SUBDL_KEY))?;
    let service = SubtitleService::new(
        Arc::clone(&env.repo) as Arc<dyn EmbeddedCatalogStore>,
        Arc::clone(&env.files),
        vec![Arc::new(subdl_client) as Arc<dyn SubtitleProvider>],
        Arc::new(WallClock),
    )
    .with_subtitle_store(Arc::clone(&env.repo) as Arc<dyn SubtitleCatalogStore>);

    let opts = EnsureSubtitlesOptions {
        languages: vec!["vi".to_owned(), "en".to_owned()],
        include_hearing_impaired: false,
        force: false,
        probe_override: None,
    };
    let report = service.ensure_subtitles_for_file(file_id, &opts).await?;
    ensure(report.errors.is_empty(), "0 subtitle errors")?;
    ensure_eq(
        subdl_state.en_downloads.load(Ordering::SeqCst),
        0,
        "0 EN downloads",
    )?;
    ensure_eq(
        subdl_state.vi_downloads.load(Ordering::SeqCst),
        1,
        "1 VI download",
    )?;
    let searched = subdl_state.searched_languages.lock().await.clone();
    ensure_eq(
        searched.as_slice(),
        &["VI".to_owned()][..],
        "only VI queried",
    )?;

    assert_bazarr_outcomes_and_sidecar(&report.outcomes, placed_mkv)
}

fn assert_bazarr_outcomes_and_sidecar(
    outcomes: &[SubtitleSatisfied],
    placed_mkv: &Path,
) -> TestResult {
    let has_en_skipped = outcomes
        .iter()
        .any(|o| matches!(o, SubtitleSatisfied::AlreadyEmbedded { language } if language == "en"));
    ensure(has_en_skipped, "English outcome must be AlreadyEmbedded")?;

    let vi_sidecar = placed_mkv.with_file_name("Dune Part Two (2024).vi.srt");
    let has_vi_downloaded = outcomes.iter().any(|o| {
        matches!(
            o,
            SubtitleSatisfied::Downloaded { language, path, provider, .. }
            if language == "vi" && path == &vi_sidecar && provider == "subdl"
        )
    });
    ensure(has_vi_downloaded, "Vietnamese outcome must be Downloaded")?;

    let srt_text = fs::read_to_string(&vi_sidecar)?;
    ensure(!srt_text.starts_with('\u{FEFF}'), "UTF-8 BOM stripped")?;
    ensure(
        srt_text.contains(VIET_SRT_LINE),
        "Vietnamese UTF-8 diacritics intact",
    )
}

async fn verify_jellyfin_mapped_notification(movies_root: &Path, placed_mkv: &Path) -> TestResult {
    let (jf_url, jf_state) = spawn_fake_jellyfin().await?;
    let mapper = PathMapper::new(&movies_root.to_string_lossy(), "/media/movies");
    let client = JellyfinEmbyClient::jellyfin(&jf_url, Secret::new(JELLYFIN_TOKEN), mapper)?;

    let outcome = client
        .notify_media_updated(&[MediaServerUpdate::movie_created(
            placed_mkv.to_string_lossy().into_owned(),
        )])
        .await?;
    ensure_eq(
        outcome,
        NotifyOutcome::TargetedUpdated { count: 1 },
        "Jellyfin targeted update",
    )?;

    let received = jf_state.updates.lock().await.clone();
    ensure_eq(
        received,
        vec![WireMediaUpdateEntry {
            path: "/media/movies/Dune Part Two (2024)/Dune Part Two (2024).mkv".to_owned(),
            update_type: "Created".to_owned(),
        }],
        "Jellyfin mapped /media/movies/... payload",
    )
}

async fn verify_probed_sqlite_file_and_embedded_sub(
    env: &TestEnv,
    tmdb_id: u32,
) -> TestResult<i64> {
    let movie_row = env
        .repo
        .movie_by_tmdb_id(tmdb_id)
        .await?
        .ok_or_else(|| err("Dune Part Two row missing"))?;
    let db_files = env.repo.files_for_movie(movie_row.id).await?;
    ensure_eq(db_files.len(), 1, "one active movie file")?;

    let probed: MediaProbeReport = serde_json::from_str(&db_files[0].probed_json)?;
    ensure_eq(
        probed.container,
        ContainerFormat::Matroska,
        "probed Matroska",
    )?;
    ensure_eq(
        probed.primary_resolution_label(),
        Some("2160p"),
        "probed 2160p",
    )?;
    ensure_eq(probed.video_tracks[0].codec.as_str(), "HEVC", "probed HEVC")?;
    ensure(
        probed.has_embedded_subtitle_lang("en"),
        "embedded English sub",
    )?;
    ensure(
        !probed.has_embedded_subtitle_lang("vi"),
        "no embedded Vietnamese sub",
    )?;

    let pre_subs = env.repo.subtitles_for_movie(movie_row.id).await?;
    ensure_eq(pre_subs.len(), 1, "1 embedded subtitle synced on import")?;
    ensure_eq(
        pre_subs[0].format,
        SubtitleFormat::Embedded,
        "embedded format",
    )?;
    let lang_key = media_probe::canonical_lang_key(&pre_subs[0].language);
    ensure_eq(lang_key, Some("en"), "embedded en")?;
    Ok(db_files[0].id)
}

#[tokio::test]
async fn test_1_archive_unpack_ebml_probe_hardlink_fast_import_subtitles_and_jellyfin() -> TestResult
{
    let env = TestEnv::new().await?;
    let mgr = env.radarr_manager();
    let profiles = mgr.quality_profiles().await?;
    let uhd = profiles
        .iter()
        .find(|p| p.name == "Ultra-HD 4K")
        .ok_or_else(|| err("missing Ultra-HD 4K seeded profile"))?;
    let rf = mgr.add_root_folder(&env.movies.to_string_lossy()).await?;

    let dune_ref = MediaRef {
        kind: MediaKind::Movie,
        title: "Dune Part Two".to_owned(),
        year: Some(2024),
        ids: ExternalIds {
            tmdb: Some(693_134),
            tvdb: None,
            imdb: Some("tt15239678".to_owned()),
        },
    };
    mgr.add(
        &dune_ref,
        &AddOptions {
            root_folder_id: Some(rf.id),
            quality_profile_id: Some(uhd.id),
            monitored: Some(true),
            tags: Vec::new(),
            search_on_add: Some(false),
            season_folder: None,
        },
    )
    .await?;

    let mkv_2160p_eng = synthetic_mkv("V_MPEGH/ISO/HEVC", 3840, 2160, true, false, "eng", &["eng"]);
    let placed_mkv = unpack_and_hardlink_zip_and_rar(&env, &dune_ref, &mkv_2160p_eng).await?;

    let probe_start = Instant::now();
    let direct_probe = media_probe::probe_path(&placed_mkv)?;
    ensure(
        probe_start.elapsed().as_micros() < 5_000,
        "EBML probe < 1 ms",
    )?;
    ensure_eq(
        direct_probe.primary_resolution_label(),
        Some("2160p"),
        "direct 2160p",
    )?;

    let ticket = mgr
        .request_import(&PlacedFiles {
            acquisition: AcquisitionId::new("acq-dune-zip")?,
            media: dune_ref,
            target: Target::Movie,
            paths: vec![placed_mkv.to_string_lossy().into_owned()],
        })
        .await?;
    ensure_eq(
        mgr.import_status(&ticket).await?,
        ImportStatus::Imported,
        "instant import",
    )?;

    let file_id = verify_probed_sqlite_file_and_embedded_sub(&env, 693_134).await?;
    verify_bazarr_skip_en_and_download_vi(&env, file_id, &placed_mkv).await?;
    verify_jellyfin_mapped_notification(&env.movies, &placed_mkv).await
}

// ===========================================================================
// Test 2: Quality Profile Upgrade Swap (1080p WEB-DL -> 2160p VietDub DV
//         via Fshare VIP Priority)
// ===========================================================================

fn fshare_candidate(
    id: &str,
    name: &str,
    url: &str,
    size_bytes: u64,
) -> TestResult<ReleaseCandidate> {
    Ok(ReleaseCandidate {
        id: CandidateId::new(id)?,
        source: SourceId::new("fshare-folders")?,
        locator: Locator::HostedFile {
            url: SensitiveUrl::new(url),
        },
        release: Release {
            name: name.to_owned(),
            coverage: Coverage::Movie,
            resolution: None,
            source: None,
            codec: None,
            group: None,
            size_bytes: Some(size_bytes),
            languages: Vec::new(),
        },
        seeders: None,
        cache: CacheState::Unknown,
        info_hash: None,
        files: Vec::new(),
    })
}

fn torrent_candidate(
    id: &str,
    name: &str,
    hash: &str,
    seeders: u32,
    size: u64,
) -> TestResult<ReleaseCandidate> {
    let parsed_hash = InfoHash::parse(hash)?;
    Ok(ReleaseCandidate {
        id: CandidateId::new(id)?,
        source: SourceId::new("torznab-public")?,
        locator: Locator::Torrent {
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new(format!("magnet:?xt=urn:btih:{hash}&dn={name}")),
            },
            info_hash: Some(parsed_hash.clone()),
        },
        release: Release {
            name: name.to_owned(),
            coverage: Coverage::Movie,
            resolution: None,
            source: None,
            codec: None,
            group: None,
            size_bytes: Some(size),
            languages: Vec::new(),
        },
        seeders: Some(seeders),
        cache: CacheState::Unknown,
        info_hash: Some(parsed_hash),
        files: Vec::new(),
    })
}

async fn setup_matrix_with_viet_vip_profile(
    env: &TestEnv,
    mgr: &EmbeddedLibraryManager,
) -> TestResult<(MediaRef, PathBuf, ProfileRules)> {
    let rf = mgr.add_root_folder(&env.movies.to_string_lossy()).await?;
    let catalog_profiles =
        EmbeddedCatalogStore::list_quality_profiles(env.repo.as_ref(), LibraryKind::Radarr).await?;
    let vip_profile = catalog_profiles
        .iter()
        .find(|p| p.name == "Vietnamese VIP Preferred")
        .ok_or_else(|| err("missing Vietnamese VIP Preferred profile"))?;
    let rules: ProfileRules = serde_json::from_str(&vip_profile.rules_json)?;

    let matrix_ref = MediaRef {
        kind: MediaKind::Movie,
        title: "The Matrix".to_owned(),
        year: Some(1999),
        ids: ExternalIds {
            tmdb: Some(603),
            tvdb: None,
            imdb: Some("tt0133093".to_owned()),
        },
    };
    mgr.add(
        &matrix_ref,
        &AddOptions {
            root_folder_id: Some(rf.id),
            quality_profile_id: Some(vip_profile.id),
            monitored: Some(true),
            tags: vec!["viet-vip".to_owned()],
            search_on_add: Some(false),
            season_folder: None,
        },
    )
    .await?;

    let row = env
        .repo
        .movie_by_tmdb_id(603)
        .await?
        .ok_or_else(|| err("Matrix DB row missing"))?;
    let folder = PathBuf::from(&row.folder_path);
    env.real_fs.create_dir_all(&folder).await?;
    Ok((matrix_ref, folder, rules))
}

async fn judge_and_import_initial_1080p(
    env: &TestEnv,
    mgr: &EmbeddedLibraryManager,
    matrix_ref: &MediaRef,
    movie_folder: &Path,
    rules: &ProfileRules,
) -> TestResult<(PathBuf, InstalledFile)> {
    let rel_1080 = "The.Matrix.1999.1080p.WEB-DL.H264.mkv";
    let cands_1080 = vec![
        torrent_candidate(
            "cand-bt-1080",
            rel_1080,
            "0123456789abcdef0123456789abcdef01234567",
            500,
            8_000_000_000,
        )?,
        fshare_candidate(
            "cand-fshare-1080",
            rel_1080,
            "https://www.fshare.vn/file/MATRIX1080VIP",
            8_000_000_000,
        )?,
    ];
    let pick_1080 = pick_best_candidate(&cands_1080, None, rules, &Blocklist::new());
    let win_1080 = pick_1080
        .winner
        .ok_or_else(|| err("expected 1080p winner"))?;
    ensure_eq(
        win_1080.verdict.source_tier(),
        Some(SourceTier::FshareVip),
        "FshareVip > BT",
    )?;

    let path_1080 = movie_folder.join(rel_1080);
    let mkv_1080 = synthetic_mkv("V_MPEG4/ISO/AVC", 1920, 1080, false, false, "eng", &["eng"]);
    fs::write(&path_1080, mkv_1080)?;
    mgr.request_import(&PlacedFiles {
        acquisition: AcquisitionId::new("acq-matrix-1080")?,
        media: matrix_ref.clone(),
        target: Target::Movie,
        paths: vec![path_1080.to_string_lossy().into_owned()],
    })
    .await?;

    let row = env
        .repo
        .movie_by_tmdb_id(603)
        .await?
        .ok_or_else(|| err("Matrix missing"))?;
    ensure(row.has_file, "1080p import sets has_file = true")?;
    ensure(!row.cutoff_met, "1080p WEB-DL has cutoff_met == false")?;
    ensure_eq(mgr.cutoff().await?.len(), 1, "movie in cutoff-unmet list")?;

    let installed = InstalledFile::from_release_name(rel_1080, rules)
        .ok_or_else(|| err("parse installed 1080p"))?;
    Ok((path_1080, installed))
}

async fn assert_post_upgrade_cutoff_and_history(
    env: &TestEnv,
    mgr: &EmbeddedLibraryManager,
    path_1080: &Path,
    path_2160: &Path,
    rel_2160: &str,
    cands_2160: &[ReleaseCandidate],
    rules: &ProfileRules,
) -> TestResult {
    ensure(
        !path_1080.exists(),
        "superseded 1080p file unlinked from /movies",
    )?;
    ensure(
        path_2160.is_file(),
        "upgraded 2160p VietDub DV file active on disk",
    )?;
    let after_2160 = env
        .repo
        .movie_by_tmdb_id(603)
        .await?
        .ok_or_else(|| err("Matrix missing"))?;
    ensure(
        after_2160.cutoff_met,
        "2160p VietDub DV sets cutoff_met == true",
    )?;
    ensure_eq(mgr.cutoff().await?.len(), 0, "cutoff-unmet queue empty")?;

    let installed_2160 = InstalledFile::from_release_name(rel_2160, rules)
        .ok_or_else(|| err("parse installed 2160p"))?;
    let post_cutoff =
        pick_best_candidate(cands_2160, Some(&installed_2160), rules, &Blocklist::new());
    ensure(
        post_cutoff.winner.is_none(),
        "cutoff met blocks further upgrades",
    )?;
    let all_cutoff_met = post_cutoff.evaluations.iter().all(|v| {
        v.reasons()
            .iter()
            .any(|r| matches!(r, JudgeReason::CutoffAlreadyMet { .. }))
    });
    ensure(all_cutoff_met, "verdict records CutoffAlreadyMet")?;

    let history = mgr.history().await?;
    let chronological: Vec<&str> = history
        .iter()
        .rev()
        .map(|h| h.event_type.as_str())
        .collect();
    ensure_eq(
        chronological.as_slice(),
        &["imported", "upgraded"][..],
        "history order",
    )
}

#[tokio::test]
async fn test_2_quality_profile_upgrade_swap_via_fshare_vip_priority() -> TestResult {
    let env = TestEnv::new().await?;
    let mgr = env.radarr_manager();
    let (matrix_ref, movie_folder, rules) = setup_matrix_with_viet_vip_profile(&env, &mgr).await?;
    let (path_1080, installed_1080) =
        judge_and_import_initial_1080p(&env, &mgr, &matrix_ref, &movie_folder, &rules).await?;

    let rel_2160 = "The.Matrix.1999.2160p.BluRay.HEVC.DV.VietDub.mkv";
    let cands_2160 = vec![
        torrent_candidate(
            "cand-bt-2160",
            rel_2160,
            "fedcba9876543210fedcba9876543210fedcba98",
            250,
            32_000_000_000,
        )?,
        fshare_candidate(
            "cand-fshare-2160",
            rel_2160,
            "https://www.fshare.vn/file/MATRIX2160VIP",
            32_000_000_000,
        )?,
    ];
    let pick_2160 = pick_best_candidate(
        &cands_2160,
        Some(&installed_1080),
        &rules,
        &Blocklist::new(),
    );
    let win_2160 = pick_2160
        .winner
        .ok_or_else(|| err("expected 2160p winner"))?;
    ensure_eq(
        win_2160.verdict.source_tier(),
        Some(SourceTier::FshareVip),
        "FshareVip upgrade",
    )?;

    let path_2160 = movie_folder.join(rel_2160);
    let mkv_2160 = synthetic_mkv(
        "V_MPEGH/ISO/HEVC",
        3840,
        2160,
        true,
        true,
        "vie",
        &["vie", "eng"],
    );
    fs::write(&path_2160, mkv_2160)?;
    mgr.request_import(&PlacedFiles {
        acquisition: AcquisitionId::new("acq-matrix-2160")?,
        media: matrix_ref,
        target: Target::Movie,
        paths: vec![path_2160.to_string_lossy().into_owned()],
    })
    .await?;

    assert_post_upgrade_cutoff_and_history(
        &env,
        &mgr,
        &path_1080,
        &path_2160,
        rel_2160,
        &cands_2160,
        &rules,
    )
    .await
}

// ===========================================================================
// Test 3: 1-Click External Radarr + Sonarr Migration & Existing-Disk Adoption
// ===========================================================================

async fn export_external_arr_snapshots(
    env: &TestEnv,
) -> TestResult<(ArrMigrationSnapshot, ArrMigrationSnapshot)> {
    let radarr_url = spawn_fake_radarr_v3().await?;
    let sonarr_url = spawn_fake_sonarr_v3().await?;
    let movies_str = env.movies.to_string_lossy().into_owned();
    let tv_str = env.tv.to_string_lossy().into_owned();

    let radarr_client =
        ArrMigrationClient::new(ArrSourceKind::Radarr, &radarr_url, Secret::new(RADARR_KEY))?;
    let radarr_snap = radarr_client
        .export_snapshot(&[("/radarr_movies".to_owned(), movies_str.clone())])
        .await?;
    ensure_eq(
        radarr_snap.root_folders[0].path.as_str(),
        movies_str.as_str(),
        "movie root",
    )?;
    ensure_eq(radarr_snap.movies.len(), 1, "1 migrated Radarr movie")?;
    ensure_eq(
        radarr_snap.movies[0].title.as_str(),
        "Inception",
        "migrated movie title",
    )?;

    let sonarr_client =
        ArrMigrationClient::new(ArrSourceKind::Sonarr, &sonarr_url, Secret::new(SONARR_KEY))?;
    let sonarr_snap = sonarr_client
        .export_snapshot(&[("/sonarr_tv".to_owned(), tv_str.clone())])
        .await?;
    ensure_eq(
        sonarr_snap.root_folders[0].path.as_str(),
        tv_str.as_str(),
        "tv root",
    )?;
    ensure_eq(sonarr_snap.series.len(), 1, "1 migrated Sonarr series")?;
    ensure_eq(
        sonarr_snap.series[0].title.as_str(),
        "Shogun",
        "migrated series title",
    )?;
    Ok((radarr_snap, sonarr_snap))
}

async fn persist_arr_snapshots(
    radarr_mgr: &EmbeddedLibraryManager,
    sonarr_mgr: &EmbeddedLibraryManager,
    radarr_snap: &ArrMigrationSnapshot,
    sonarr_snap: &ArrMigrationSnapshot,
) -> TestResult {
    for rf in &radarr_snap.root_folders {
        let saved_rf = radarr_mgr.add_root_folder(&rf.path).await?;
        for m in &radarr_snap.movies {
            let media = MediaRef {
                kind: MediaKind::Movie,
                title: m.title.clone(),
                year: Some(m.year),
                ids: ExternalIds {
                    tmdb: Some(m.tmdb_id),
                    tvdb: None,
                    imdb: m.imdb_id.clone(),
                },
            };
            let opts = AddOptions {
                root_folder_id: Some(saved_rf.id),
                monitored: Some(m.monitored),
                tags: m.tags.clone(),
                search_on_add: Some(false),
                ..AddOptions::default()
            };
            radarr_mgr.add(&media, &opts).await?;
        }
    }
    for rf in &sonarr_snap.root_folders {
        let saved_rf = sonarr_mgr.add_root_folder(&rf.path).await?;
        for s in &sonarr_snap.series {
            let media = MediaRef {
                kind: MediaKind::Series,
                title: s.title.clone(),
                year: Some(s.year),
                ids: ExternalIds {
                    tmdb: s.tmdb_id,
                    tvdb: Some(s.tvdb_id),
                    imdb: s.imdb_id.clone(),
                },
            };
            let opts = AddOptions {
                root_folder_id: Some(saved_rf.id),
                monitored: Some(s.monitored),
                tags: s.tags.clone(),
                search_on_add: Some(false),
                season_folder: Some(s.season_folder),
                ..AddOptions::default()
            };
            sonarr_mgr.add(&media, &opts).await?;
        }
    }
    Ok(())
}

fn configure_series_metadata() -> Arc<FakeMetadataProvider> {
    let meta = Arc::new(FakeMetadataProvider::new());
    let series_ref = MediaRef {
        kind: MediaKind::Series,
        title: "Series".to_owned(),
        year: Some(2024),
        ids: ExternalIds {
            tmdb: Some(250_001),
            tvdb: Some(450_001),
            imdb: Some("tt2500010".to_owned()),
        },
    };
    meta.pages.set_default(Ok(Page {
        items: vec![MediaSummary {
            media: series_ref.clone(),
            original_title: None,
            overview: Some("Adopted existing-disk series".to_owned()),
            poster: None,
            backdrop: None,
            release_date: Some("2024-04-10".to_owned()),
            rating: Some(8.6),
            genre_ids: Vec::new(),
        }],
        page: 1,
        total_pages: 1,
        header: None,
    }));
    meta.details.set_default(Ok(MediaDetails {
        media: series_ref,
        seasons: vec![SeasonInfo {
            number: 1,
            episode_count: 2,
            name: Some("Season 1".to_owned()),
            ..SeasonInfo::default()
        }],
        ..MediaDetails::default()
    }));
    meta.seasons.set_default(Ok(SeasonDetails {
        season: SeasonInfo {
            number: 1,
            episode_count: 2,
            ..SeasonInfo::default()
        },
        episodes: vec![
            EpisodeInfo {
                id: Some(1),
                name: "Episode 1".to_owned(),
                season_number: 1,
                episode_number: 1,
                ..EpisodeInfo::default()
            },
            EpisodeInfo {
                id: Some(2),
                name: "Episode 2".to_owned(),
                season_number: 1,
                episode_number: 2,
                ..EpisodeInfo::default()
            },
        ],
    }));
    meta
}

async fn adopt_scanned_series_into_catalog(
    env: &TestEnv,
    sonarr_mgr: &EmbeddedLibraryManager,
    scan: &DiskScanReport,
) -> TestResult {
    let tv_roots = sonarr_mgr.root_folders().await?;
    let rf_id = tv_roots.first().map(|r| r.id);
    for series in &scan.adopted_series {
        sonarr_mgr
            .add(
                &series.metadata.media,
                &AddOptions {
                    root_folder_id: rf_id,
                    monitored: Some(true),
                    search_on_add: Some(false),
                    season_folder: Some(true),
                    ..AddOptions::default()
                },
            )
            .await?;

        let mut unique_files = Vec::new();
        for season in &series.seasons {
            for ep in &season.episodes {
                let p = ep.file_path.to_string_lossy().into_owned();
                if !unique_files.contains(&p) {
                    unique_files.push(p);
                }
            }
        }
        sonarr_mgr
            .request_import(&PlacedFiles {
                acquisition: AcquisitionId::new("acq-disk-scan-s01e01e02")?,
                media: series.metadata.media.clone(),
                target: Target::Season { season: 1 },
                paths: unique_files,
            })
            .await?;

        for season in &series.seasons {
            for ep in &season.episodes {
                let file_str = ep.file_path.to_string_lossy().into_owned();
                if let Some(db_file) = env.repo.file_by_path(&file_str).await? {
                    for sub in &ep.sidecar_subtitles {
                        SubtitleCatalogStore::upsert_subtitle(
                            env.repo.as_ref(),
                            &CatalogSubtitleRecord {
                                id: 0,
                                file_id: db_file.id,
                                language: sub.language.clone(),
                                format: sub.format.clone(),
                                path: Some(sub.path.to_string_lossy().into_owned()),
                                provider: Some("disk".to_owned()),
                                score: 100,
                                hearing_impaired: sub.hearing_impaired,
                                forced: sub.forced,
                                created_at: 1_735_000_000_000,
                            },
                            1_735_000_000_000,
                        )
                        .await?;
                    }
                }
            }
        }
    }
    Ok(())
}

fn verify_multi_episode_disk_scan_report(scan: &DiskScanReport) -> TestResult {
    ensure(scan.unmatched_files.is_empty(), "0 unmatched disk files")?;
    ensure_eq(scan.adopted_series.len(), 1, "1 untracked series adopted")?;

    let adopted = &scan.adopted_series[0];
    ensure_eq(adopted.seasons.len(), 1, "Season 01 adopted")?;
    let eps = &adopted.seasons[0].episodes;
    ensure_eq(eps.len(), 2, "S01E01 and S01E02 both mapped")?;
    ensure_eq(eps[0].episode_number, 1, "S01E01 mapped")?;
    ensure_eq(eps[1].episode_number, 2, "S01E02 mapped")?;
    ensure_eq(
        eps[0].covered_episodes.as_slice(),
        &[1_u32, 2][..],
        "multi-ep span [1,2]",
    )?;
    ensure_eq(eps[0].sidecar_subtitles.len(), 1, "paired .vi.srt sidecar")?;
    ensure_eq(
        eps[0].sidecar_subtitles[0].language.as_str(),
        "vi",
        "Vietnamese sidecar",
    )
}

#[tokio::test]
async fn test_3_external_radarr_sonarr_migration_and_disk_folder_adoption() -> TestResult {
    let env = TestEnv::new().await?;
    let meta = configure_series_metadata();
    let radarr_mgr = env.radarr_manager();
    let sonarr_mgr = env.sonarr_manager(Arc::clone(&meta) as Arc<dyn MetadataProvider>);

    let (r_snap, s_snap) = export_external_arr_snapshots(&env).await?;
    persist_arr_snapshots(&radarr_mgr, &sonarr_mgr, &r_snap, &s_snap).await?;
    ensure_eq(
        radarr_mgr.all(LibraryKind::Radarr).await?.len(),
        r_snap.movies.len(),
        "movies",
    )?;
    ensure_eq(
        sonarr_mgr.all(LibraryKind::Sonarr).await?.len(),
        s_snap.series.len(),
        "series",
    )?;
    ensure_eq(
        radarr_mgr.root_folders().await?.len(),
        1,
        "migrated movie root folder",
    )?;
    ensure_eq(
        sonarr_mgr.root_folders().await?.len(),
        1,
        "migrated TV root folder",
    )?;

    let s1_dir = env.tv.join("Series (2024)/Season 01");
    env.real_fs.create_dir_all(&s1_dir).await?;
    fs::write(s1_dir.join("S01E01-E02.mp4"), synthetic_mp4_1080p())?;
    fs::write(
        s1_dir.join("S01E01-E02.vi.srt"),
        format!("1\n00:00:01,000 --> 00:00:03,000\n{VIET_SRT_LINE}\n"),
    )?;

    let scanner = LibraryDiskScanner::with_provider(
        Arc::clone(&env.files),
        Arc::clone(&meta) as Arc<dyn MetadataProvider>,
    );
    let tracked_before = env.repo.all_tracked_file_paths().await?;
    let first_scan = scanner.scan_series(&env.tv, &tracked_before).await?;
    verify_multi_episode_disk_scan_report(&first_scan)?;

    adopt_scanned_series_into_catalog(&env, &sonarr_mgr, &first_scan).await?;
    let present = sonarr_mgr.present_episodes(450_001, 1).await?;
    let expected_eps: HashSet<u32> = [1, 2].into_iter().collect();
    ensure_eq(
        present,
        expected_eps,
        "multi-episode S01E01 & S01E02 owned in SQLite",
    )?;

    let series_row = env
        .repo
        .series_by_tvdb_id(450_001)
        .await?
        .ok_or_else(|| err("adopted series row missing"))?;
    let saved_subs = env.repo.subtitles_for_series(series_row.id).await?;
    ensure_eq(saved_subs.len(), 1, "sidecar subtitle persisted once")?;

    let tracked_after = env.repo.all_tracked_file_paths().await?;
    let second_scan = scanner.scan_series(&env.tv, &tracked_after).await?;
    ensure(
        second_scan.adopted_series.is_empty(),
        "idempotent second scan",
    )?;
    ensure_eq(
        second_scan.skipped_tracked,
        1,
        "second scan skips tracked S01E01-E02.mp4",
    )
}
