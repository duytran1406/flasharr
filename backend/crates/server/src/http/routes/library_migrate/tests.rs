//! End-to-end handler unit tests for `POST /api/library/migrate/arr/preview`,
//! `POST /api/library/migrate/arr`, and `POST /api/library/scan`.

use std::{collections::HashMap, path::Path, sync::Arc};

use async_trait::async_trait;
use axum::{
    body::{to_bytes, Body},
    extract::Query,
    http::{header, HeaderMap, Method, Request, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use flasharr_core::{
    app::{
        events::EventBus,
        plugins::{
            HealthMonitor, InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance,
            PluginService, PluginServiceParts, PortKind,
        },
        registry::Registry,
        settings::{LibrarySettings, SettingsService},
    },
    domain::{
        media::{ExternalIds, MediaKind, MediaRef},
        CoreError,
    },
    ports::{
        DiscoverQuery, MediaDetails, MediaSummary, MetadataProvider, Page, PluginInstanceRecord,
        PluginInstanceRepo, ProviderHealth, ProviderStatus,
    },
};
use flasharr_store::{
    embedded_library::{SubtitleFormat, WantedReason, WantedTargetKind},
    SecretKey, SqliteEmbeddedLibraryRepo, SqlitePluginInstanceRepo, SqliteSecretStore,
    SqliteSettingsRepo, Store,
};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use tempfile::TempDir;
use tower::ServiceExt;

use crate::{
    bootstrap::{
        system::{RandomIds, SystemClock},
        wiring::config_services_on,
    },
    http::{
        api_router,
        auth_layer::{SessionUser, SessionValidator},
        dto::library_migrate::{
            ArrMigrateExecuteResponse, ArrMigratePreviewResponse, LibraryDiskScanResponse,
        },
        state::{AppState, ConfigServices, EVENT_CHANNEL_CAPACITY, EVENT_RING_CAPACITY},
    },
};

const RADARR_KEY: &str = "radarr-test-key";
const SONARR_KEY: &str = "sonarr-test-key";

struct AcceptCookie;

#[async_trait]
impl SessionValidator for AcceptCookie {
    async fn validate(&self, token: &str) -> Option<SessionUser> {
        (token == "valid-session").then_some(SessionUser {
            user_id: 1,
            role: flasharr_core::ports::UserRole::Admin,
        })
    }
}

async fn test_harness() -> (TempDir, AppState, Arc<SqliteEmbeddedLibraryRepo>) {
    let dir = TempDir::new().unwrap();
    let store = Store::open(dir.path()).await.unwrap();
    let key = SecretKey::load(dir.path()).unwrap();
    let services = Arc::new(config_services_on(store.clone(), key, false).await.unwrap());
    let repo = Arc::new(SqliteEmbeddedLibraryRepo::new(store));
    let state = AppState::new(Arc::new(AcceptCookie), Vec::new())
        .with_config(services)
        .with_embedded_library(Arc::clone(&repo));
    (dir, state, repo)
}

async fn post_raw(state: AppState, uri: &str, authed: bool, body: Value) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json");
    if authed {
        builder = builder.header(header::COOKIE, "flasharr_session=valid-session");
    }
    let req = builder
        .body(Body::from(serde_json::to_vec(&body).unwrap()))
        .unwrap();
    let resp = api_router(state).oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let parsed = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, parsed)
}

async fn post_ok<T: DeserializeOwned>(state: AppState, uri: &str, body: Value) -> T {
    let (status, payload) = post_raw(state, uri, true, body).await;
    assert_eq!(status, StatusCode::OK, "POST {uri} failed: {payload}");
    serde_json::from_value(payload).unwrap()
}

// --- Synthetic Matroska EBML `.mkv` builder for real `media_probe` checks ---

fn ebml_vint(len: usize) -> Vec<u8> {
    if len < 0x7F {
        vec![0x80 | (len as u8)]
    } else {
        vec![0x40 | ((len >> 8) as u8), (len & 0xFF) as u8]
    }
}

fn ebml_el(id: &[u8], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::from(id);
    out.extend_from_slice(&ebml_vint(payload.len()));
    out.extend_from_slice(payload);
    out
}

fn ebml_uint(id: &[u8], val: u32) -> Vec<u8> {
    let bytes = if val <= 0xFF {
        vec![val as u8]
    } else if val <= 0xFFFF {
        (val as u16).to_be_bytes().to_vec()
    } else {
        val.to_be_bytes().to_vec()
    };
    ebml_el(id, &bytes)
}

fn build_synthetic_mkv(width: u32, height: u32, include_vie_eng_subs: bool) -> Vec<u8> {
    let mut hdr_body = ebml_uint(&[0x42, 0x86], 1);
    hdr_body.extend_from_slice(&ebml_el(&[0x42, 0x82], b"matroska"));
    let mut out = ebml_el(&[0x1A, 0x45, 0xDF, 0xA3], &hdr_body);

    let mut video = ebml_uint(&[0xB0], width);
    video.extend_from_slice(&ebml_uint(&[0xBA], height));
    let colour = ebml_uint(&[0x55, 0xBA], 16);
    video.extend_from_slice(&ebml_el(&[0x55, 0xB0], &colour));
    let mut v_entry = ebml_uint(&[0x83], 1);
    v_entry.extend_from_slice(&ebml_el(&[0x86], b"V_MPEGH/ISO/HEVC"));
    v_entry.extend_from_slice(&ebml_el(&[0xE0], &video));
    let mut tracks = ebml_el(&[0xAE], &v_entry);

    let audio = ebml_uint(&[0x9F], 6);
    let mut a_entry = ebml_uint(&[0x83], 2);
    a_entry.extend_from_slice(&ebml_el(&[0x86], b"A_EAC3"));
    a_entry.extend_from_slice(&ebml_el(&[0x22, 0xB5, 0x9C], b"vie"));
    a_entry.extend_from_slice(&ebml_el(&[0xE1], &audio));
    tracks.extend_from_slice(&ebml_el(&[0xAE], &a_entry));

    if include_vie_eng_subs {
        for lang in [b"vie".as_slice(), b"eng".as_slice()] {
            let mut s_entry = ebml_uint(&[0x83], 17);
            s_entry.extend_from_slice(&ebml_el(&[0x86], b"S_TEXT/UTF8"));
            s_entry.extend_from_slice(&ebml_el(&[0x22, 0xB5, 0x9C], lang));
            tracks.extend_from_slice(&ebml_el(&[0xAE], &s_entry));
        }
    }

    let mut seg = ebml_el(&[0x16, 0x54, 0xAE, 0x6B], &tracks);
    seg.extend_from_slice(&ebml_el(&[0x1F, 0x43, 0xB6, 0x75], &[0xAA; 128]));
    out.extend_from_slice(&ebml_el(&[0x18, 0x53, 0x80, 0x67], &seg));
    out
}

fn write_file_creating_dirs(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, bytes).unwrap();
}

// --- In-process mock Radarr v3 & Sonarr v3 HTTP servers ---------------------

fn authed_json(headers: &HeaderMap, expected_key: &str, payload: Value) -> Response {
    let provided = headers
        .get("X-Api-Key")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if provided == expected_key {
        Json(payload).into_response()
    } else {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "message": "Unauthorized" })),
        )
            .into_response()
    }
}

fn mock_profiles_json() -> Value {
    json!([
        {
            "id": 10,
            "name": "Migrated HD-1080p",
            "upgradeAllowed": true,
            "cutoff": 3,
            "minFormatScore": 0,
            "cutoffFormatScore": 0,
            "items": [
                { "quality": { "id": 3, "name": "WEB-DL-1080p", "source": "webdl", "resolution": 1080 }, "items": [], "allowed": true }
            ]
        },
        {
            "id": 20,
            "name": "Migrated Ultra-HD",
            "upgradeAllowed": true,
            "cutoff": 18,
            "minFormatScore": 10,
            "cutoffFormatScore": 80,
            "items": [
                { "quality": { "id": 18, "name": "WEB-DL-2160p", "source": "webdl", "resolution": 2160 }, "items": [], "allowed": true }
            ]
        }
    ])
}

fn mock_radarr_movies_json() -> Value {
    json!([
        {
            "id": 1,
            "title": "Dune: Part Two",
            "year": 2024,
            "tmdbId": 693134,
            "imdbId": "tt15239678",
            "status": "released",
            "minimumAvailability": "released",
            "monitored": true,
            "hasFile": true,
            "path": "/movies-uhd/Dune Part Two (2024)",
            "qualityProfileId": 20,
            "tags": [1, 2],
            "genres": ["Science Fiction"],
            "sizeOnDisk": 4096,
            "collection": { "title": "Dune Collection", "tmdbId": 726871 },
            "movieFile": {
                "id": 901,
                "path": "/movies-uhd/Dune Part Two (2024)/Dune.Part.Two.2024.2160p.WEB-DL.mkv",
                "relativePath": "Dune.Part.Two.2024.2160p.WEB-DL.mkv",
                "size": 4096,
                "releaseGroup": "FLUX",
                "sceneName": "Dune.Part.Two.2024.2160p.WEB-DL.DV.H.265-FLUX",
                "quality": { "quality": { "id": 18, "name": "WEB-DL-2160p", "source": "webdl", "resolution": 2160 } }
            }
        },
        {
            "id": 2,
            "title": "Mickey 17",
            "year": 2025,
            "tmdbId": 696506,
            "status": "inCinemas",
            "minimumAvailability": "inCinemas",
            "monitored": true,
            "hasFile": false,
            "path": "/movies/Mickey 17 (2025)",
            "rootFolderPath": "/movies",
            "qualityProfileId": 10,
            "tags": [],
            "sizeOnDisk": 0,
            "movieFile": null
        },
        {
            "id": 3,
            "title": "Archive Extra",
            "year": 2020,
            "tmdbId": 550001,
            "status": "released",
            "minimumAvailability": "released",
            "monitored": false,
            "hasFile": false,
            "path": "/movies/Archive Extra (2020)",
            "rootFolderPath": "/movies",
            "qualityProfileId": 10,
            "tags": [],
            "sizeOnDisk": 0,
            "movieFile": null
        }
    ])
}

fn build_mock_radarr() -> Router {
    Router::new()
        .route(
            "/api/v3/system/status",
            get(|h: HeaderMap| async move {
                authed_json(&h, RADARR_KEY, json!({ "appName": "Radarr", "version": "5.14.0.9383" }))
            }),
        )
        .route(
            "/api/v3/rootfolder",
            get(|h: HeaderMap| async move {
                authed_json(
                    &h,
                    RADARR_KEY,
                    json!([
                        { "id": 1, "path": "/movies", "accessible": true },
                        { "id": 2, "path": "/movies-uhd", "accessible": true }
                    ]),
                )
            }),
        )
        .route(
            "/api/v3/qualityprofile",
            get(|h: HeaderMap| async move { authed_json(&h, RADARR_KEY, mock_profiles_json()) }),
        )
        .route(
            "/api/v3/tag",
            get(|h: HeaderMap| async move {
                authed_json(
                    &h,
                    RADARR_KEY,
                    json!([{ "id": 1, "label": "vietdub" }, { "id": 2, "label": "uhd" }]),
                )
            }),
        )
        .route(
            "/api/v3/movie",
            get(|h: HeaderMap| async move { authed_json(&h, RADARR_KEY, mock_radarr_movies_json()) }),
        )
}

fn mock_sonarr_series_json() -> Value {
    json!([
        {
            "id": 101,
            "title": "Shogun",
            "year": 2024,
            "tvdbId": 392256,
            "tmdbId": 126308,
            "seriesType": "standard",
            "status": "ended",
            "monitored": true,
            "seasonFolder": true,
            "path": "/tv/Shogun (2024)",
            "qualityProfileId": 10,
            "tags": [10],
            "seasons": [{ "seasonNumber": 1, "monitored": true }],
            "statistics": { "seasonCount": 1, "episodeCount": 3, "episodeFileCount": 2, "totalEpisodeCount": 3, "sizeOnDisk": 4096 }
        },
        {
            "id": 102,
            "title": "Severance",
            "year": 2022,
            "tvdbId": 371980,
            "seriesType": "standard",
            "status": "continuing",
            "monitored": false,
            "seasonFolder": true,
            "path": "/tv/Severance (2022)",
            "rootFolderPath": "/tv",
            "qualityProfileId": 10,
            "tags": [],
            "seasons": [{ "seasonNumber": 1, "monitored": true }],
            "statistics": { "seasonCount": 1, "episodeCount": 1, "episodeFileCount": 0, "totalEpisodeCount": 1, "sizeOnDisk": 0 }
        }
    ])
}

fn mock_sonarr_episodes(series_id: &str) -> Value {
    match series_id {
        "101" => json!([
            { "id": 1001, "seriesId": 101, "seasonNumber": 1, "episodeNumber": 1, "title": "Anjin", "airDate": "2024-02-27", "monitored": true, "hasFile": true, "episodeFileId": 501 },
            { "id": 1002, "seriesId": 101, "seasonNumber": 1, "episodeNumber": 2, "title": "Servants of Two Masters", "airDate": "2024-02-27", "monitored": true, "hasFile": true, "episodeFileId": 501 },
            { "id": 1003, "seriesId": 101, "seasonNumber": 1, "episodeNumber": 3, "title": "Tomorrow Is Tomorrow", "airDate": "2024-03-05", "monitored": true, "hasFile": false, "episodeFileId": 0 }
        ]),
        "102" => json!([
            { "id": 2001, "seriesId": 102, "seasonNumber": 1, "episodeNumber": 1, "title": "Good News About Hell", "airDate": "2022-02-18", "monitored": true, "hasFile": false, "episodeFileId": 0 }
        ]),
        _ => json!([]),
    }
}

fn mock_sonarr_files(series_id: &str) -> Value {
    match series_id {
        "101" => json!([
            {
                "id": 501,
                "seriesId": 101,
                "seasonNumber": 1,
                "relativePath": "Season 01/Shogun.S01E01-E02.1080p.WEB-DL.mkv",
                "size": 4096,
                "releaseGroup": "NTb",
                "quality": { "quality": { "id": 3, "name": "WEB-DL-1080p", "source": "webdl", "resolution": 1080 } }
            }
        ]),
        _ => json!([]),
    }
}

fn build_mock_sonarr() -> Router {
    Router::new()
        .route(
            "/api/v3/system/status",
            get(|h: HeaderMap| async move {
                authed_json(&h, SONARR_KEY, json!({ "appName": "Sonarr", "version": "4.0.9.2244" }))
            }),
        )
        .route(
            "/api/v3/rootfolder",
            get(|h: HeaderMap| async move {
                authed_json(&h, SONARR_KEY, json!([{ "id": 1, "path": "/tv", "accessible": true }]))
            }),
        )
        .route(
            "/api/v3/qualityprofile",
            get(|h: HeaderMap| async move { authed_json(&h, SONARR_KEY, mock_profiles_json()) }),
        )
        .route(
            "/api/v3/tag",
            get(|h: HeaderMap| async move {
                authed_json(&h, SONARR_KEY, json!([{ "id": 10, "label": "vietsub" }]))
            }),
        )
        .route(
            "/api/v3/series",
            get(|h: HeaderMap| async move { authed_json(&h, SONARR_KEY, mock_sonarr_series_json()) }),
        )
        .route(
            "/api/v3/episode",
            get(|h: HeaderMap, Query(q): Query<HashMap<String, String>>| async move {
                let id = q.get("seriesId").map_or("", String::as_str);
                authed_json(&h, SONARR_KEY, mock_sonarr_episodes(id))
            }),
        )
        .route(
            "/api/v3/episodefile",
            get(|h: HeaderMap, Query(q): Query<HashMap<String, String>>| async move {
                let id = q.get("seriesId").map_or("", String::as_str);
                authed_json(&h, SONARR_KEY, mock_sonarr_files(id))
            }),
        )
}

async fn spawn_mock(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}")
}

// --- Tests ------------------------------------------------------------------

#[tokio::test]
async fn migrate_and_scan_routes_require_session_and_reject_bad_credentials() {
    let (_dir, state, _repo) = test_harness().await;
    for uri in [
        "/api/library/migrate/arr/preview",
        "/api/library/migrate/arr",
        "/api/library/scan",
    ] {
        let (status, body) = post_raw(state.clone(), uri, false, json!({})).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri}");
        assert_eq!(body["error"]["code"], "session_required", "{uri}");
    }

    let radarr_url = spawn_mock(build_mock_radarr()).await;
    let leaked_secret = "super-secret-wrong-key-777";
    let (status, body) = post_raw(
        state.clone(),
        "/api/library/migrate/arr/preview",
        true,
        json!({ "kind": "radarr", "url": radarr_url, "api_key": leaked_secret }),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "auth_failed");
    assert!(!body.to_string().contains(leaked_secret));

    let (mismatch_status, mismatch_body) = post_raw(
        state,
        "/api/library/migrate/arr/preview",
        true,
        json!({ "kind": "sonarr", "url": radarr_url, "api_key": RADARR_KEY }),
    )
    .await;
    assert_eq!(mismatch_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(mismatch_body["error"]["code"], "invalid");
}

#[tokio::test]
async fn radarr_preview_and_execute_imports_catalog_probes_mkv_and_is_idempotent() {
    let (dir, state, repo) = test_harness().await;
    let local_movies = dir.path().join("movies");
    let local_uhd = dir.path().join("uhd");
    let dune_mkv = local_uhd
        .join("Dune Part Two (2024)")
        .join("Dune.Part.Two.2024.2160p.WEB-DL.mkv");
    write_file_creating_dirs(&dune_mkv, &build_synthetic_mkv(3840, 2160, true));

    let radarr_url = spawn_mock(build_mock_radarr()).await;
    let preview: ArrMigratePreviewResponse = post_ok(
        state.clone(),
        "/api/library/migrate/arr/preview",
        json!({ "kind": "radarr", "url": radarr_url, "api_key": RADARR_KEY }),
    )
    .await;
    assert_radarr_preview(&preview);

    let mappings = json!([
        { "from": "/movies", "to": local_movies.to_string_lossy() },
        { "from": "/movies-uhd", "to": local_uhd.to_string_lossy() }
    ]);
    let mon_only: ArrMigrateExecuteResponse = post_ok(
        state.clone(),
        "/api/library/migrate/arr",
        json!({
            "kind": "radarr",
            "url": radarr_url,
            "api_key": RADARR_KEY,
            "path_mappings": mappings,
            "monitored_only": true
        }),
    )
    .await;
    assert_eq!(mon_only.root_folders_imported, 2);
    assert_eq!(mon_only.profiles_imported, 2);
    assert_eq!(mon_only.movies_imported, 2);
    assert_eq!(mon_only.files_linked, 1);
    assert_eq!(mon_only.wanted_queued, 1);

    verify_migrated_radarr_catalog(&repo).await;

    let full_run: ArrMigrateExecuteResponse = post_ok(
        state.clone(),
        "/api/library/migrate/arr",
        json!({
            "kind": "radarr",
            "url": radarr_url,
            "api_key": RADARR_KEY,
            "path_mappings": mappings,
            "monitored_only": false
        }),
    )
    .await;
    assert_eq!(full_run.root_folders_imported, 0);
    assert_eq!(full_run.profiles_imported, 0);
    assert_eq!(full_run.movies_imported, 1);
    assert_eq!(full_run.files_linked, 0);
    assert_eq!(full_run.wanted_queued, 0);

    let repeat: ArrMigrateExecuteResponse = post_ok(
        state,
        "/api/library/migrate/arr",
        json!({
            "kind": "radarr",
            "url": radarr_url,
            "api_key": RADARR_KEY,
            "path_mappings": mappings
        }),
    )
    .await;
    assert_eq!(repeat, ArrMigrateExecuteResponse::default());
    assert_eq!(repo.all_movies().await.unwrap().len(), 3);
}

fn assert_radarr_preview(preview: &ArrMigratePreviewResponse) {
    assert_eq!(preview.app_name, "Radarr");
    assert_eq!(preview.version, "5.14.0.9383");
    assert_eq!(preview.root_folders, vec!["/movies", "/movies-uhd"]);
    assert_eq!(preview.quality_profiles, 2);
    assert_eq!(preview.tags, 2);
    assert_eq!(preview.titles_count, 3);
    assert_eq!(preview.monitored_count, 2);
    assert_eq!(preview.episodes_count, 0);
    assert_eq!(preview.files_count, 1);
}

async fn verify_migrated_radarr_catalog(repo: &SqliteEmbeddedLibraryRepo) {
    let dune = repo.movie_by_tmdb_id(693134).await.unwrap().unwrap();
    assert!(dune.has_file);
    assert_eq!(dune.collection_tmdb_id, Some(726871));
    assert_eq!(dune.tags, vec!["vietdub", "uhd"]);

    let files = repo.files_for_movie(dune.id).await.unwrap();
    assert_eq!(files.len(), 1);
    assert!(files[0].probed_json.contains("matroska"));
    assert!(files[0].probed_json.contains("HEVC"));
    assert!(files[0].languages.iter().any(|l| l == "vi-dub"));
    assert!(files[0].languages.iter().any(|l| l == "vi-sub"));
    assert!(files[0].languages.iter().any(|l| l == "en-sub"));

    let subs = repo.subtitles_for_file(files[0].id).await.unwrap();
    assert_eq!(subs.len(), 2);
    assert!(subs.iter().all(|s| s.format == SubtitleFormat::Embedded));

    let mickey = repo.movie_by_tmdb_id(696506).await.unwrap().unwrap();
    let wanted = repo
        .wanted_job_by_key(&WantedTargetKind::movie_key(mickey.id))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(wanted.reason, WantedReason::Missing);
}

#[tokio::test]
async fn sonarr_preview_and_execute_links_multi_episode_files_and_queues_wanted() {
    let (dir, state, repo) = test_harness().await;
    let local_tv = dir.path().join("tv");
    let shogun_mkv = local_tv
        .join("Shogun (2024)")
        .join("Season 01")
        .join("Shogun.S01E01-E02.1080p.WEB-DL.mkv");
    write_file_creating_dirs(&shogun_mkv, &build_synthetic_mkv(1920, 1080, false));

    let sonarr_url = spawn_mock(build_mock_sonarr()).await;
    let preview: ArrMigratePreviewResponse = post_ok(
        state.clone(),
        "/api/library/migrate/arr/preview",
        json!({ "kind": "sonarr", "url": sonarr_url, "api_key": SONARR_KEY }),
    )
    .await;
    assert_eq!(preview.app_name, "Sonarr");
    assert_eq!(preview.version, "4.0.9.2244");
    assert_eq!(preview.root_folders, vec!["/tv"]);
    assert_eq!(preview.titles_count, 2);
    assert_eq!(preview.monitored_count, 1);
    assert_eq!(preview.episodes_count, 4);
    assert_eq!(preview.files_count, 2);

    let mappings = json!([{ "from": "/tv", "to": local_tv.to_string_lossy() }]);
    let exec: ArrMigrateExecuteResponse = post_ok(
        state.clone(),
        "/api/library/migrate/arr",
        json!({
            "kind": "sonarr",
            "url": sonarr_url,
            "api_key": SONARR_KEY,
            "path_mappings": mappings
        }),
    )
    .await;
    assert_eq!(exec.root_folders_imported, 1);
    assert_eq!(exec.profiles_imported, 2);
    assert_eq!(exec.series_imported, 2);
    assert_eq!(exec.episodes_imported, 4);
    assert_eq!(exec.files_linked, 1);
    assert_eq!(exec.wanted_queued, 1);

    let shogun = repo.series_by_tvdb_id(392256).await.unwrap().unwrap();
    let eps = repo.episodes_for_series(shogun.id).await.unwrap();
    assert_eq!(eps.len(), 3);
    assert!(eps[0].has_file && eps[1].has_file && !eps[2].has_file);
    assert_eq!(eps[0].file_id, eps[1].file_id);

    let files = repo.files_for_series(shogun.id).await.unwrap();
    assert_eq!(files.len(), 1);
    assert!(files[0].probed_json.contains("matroska"));

    let ep3_key = WantedTargetKind::episode_key(shogun.id, 1, 3);
    assert!(repo.wanted_job_by_key(&ep3_key).await.unwrap().is_some());

    let repeat: ArrMigrateExecuteResponse = post_ok(
        state,
        "/api/library/migrate/arr",
        json!({
            "kind": "sonarr",
            "url": sonarr_url,
            "api_key": SONARR_KEY,
            "path_mappings": mappings
        }),
    )
    .await;
    assert_eq!(repeat, ArrMigrateExecuteResponse::default());
}

#[tokio::test]
async fn disk_scan_adopts_offline_media_sidecars_multi_episodes_and_rejects_malware() {
    let (dir, state, repo) = test_harness().await;
    let movies_root = dir.path().join("movies");
    let series_root = dir.path().join("tv");
    state
        .config
        .as_ref()
        .unwrap()
        .settings
        .set(LibrarySettings {
            movies_root: movies_root.to_string_lossy().into_owned(),
            series_root: series_root.to_string_lossy().into_owned(),
            ..LibrarySettings::default()
        })
        .await
        .unwrap();

    populate_disk_scan_fixtures(&movies_root, &series_root);

    let first: LibraryDiskScanResponse =
        post_ok(state.clone(), "/api/library/scan", json!({})).await;
    assert_eq!(first.movies_adopted, 1);
    assert_eq!(first.series_adopted, 1);
    assert_eq!(first.episodes_linked, 2);
    assert_eq!(first.files_adopted, 2);
    assert_eq!(first.subtitles_linked, 3);
    assert_eq!(first.skipped_existing, 0);
    assert_eq!(first.unmatched_files.len(), 2);
    assert!(first
        .unmatched_files
        .iter()
        .any(|u| u.reason.starts_with("probe_rejected:")));
    assert!(first
        .unmatched_files
        .iter()
        .any(|u| u.reason == "missing_episode_number"));

    verify_disk_scan_catalog(&repo).await;

    let second: LibraryDiskScanResponse =
        post_ok(state.clone(), "/api/library/scan", json!({})).await;
    assert_eq!(second.movies_adopted, 0);
    assert_eq!(second.series_adopted, 0);
    assert_eq!(second.episodes_linked, 0);
    assert_eq!(second.files_adopted, 0);
    assert_eq!(second.subtitles_linked, 0);
    assert_eq!(second.skipped_existing, 2);

    let extra_movies = dir.path().join("extra_movies");
    write_file_creating_dirs(
        &extra_movies.join("Heat (1995)/Heat.1995.1080p.BluRay.mkv"),
        &build_synthetic_mkv(1920, 1080, false),
    );
    let targeted: LibraryDiskScanResponse = post_ok(
        state.clone(),
        "/api/library/scan",
        json!({ "kind": "movie", "path": extra_movies.to_string_lossy() }),
    )
    .await;
    assert_eq!(targeted.movies_adopted, 1);
    assert_eq!(targeted.files_adopted, 1);

    let (bad_status, bad_body) =
        post_raw(state, "/api/library/scan", true, json!({ "kind": "bogus" })).await;
    assert_eq!(bad_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(bad_body["error"]["code"], "invalid");
}

fn populate_disk_scan_fixtures(movies_root: &Path, series_root: &Path) {
    let movie_dir = movies_root.join("Dune Part Two (2024)");
    write_file_creating_dirs(
        &movie_dir.join("Dune.Part.Two.2024.2160p.WEB-DL.mkv"),
        &build_synthetic_mkv(3840, 2160, true),
    );
    write_file_creating_dirs(
        &movie_dir.join("Dune.Part.Two.2024.2160p.WEB-DL.vi.srt"),
        "1\n00:00:01,000 --> 00:00:03,000\nXin chào hành tinh cát!\n".as_bytes(),
    );
    write_file_creating_dirs(
        &movie_dir.join("Dune.Part.Two.2024.2160p.WEB-DL.en.srt"),
        b"1\n00:00:01,000 --> 00:00:03,000\nHello Arrakis!\n",
    );

    let mut fake_pe = b"MZ\x90\x00".to_vec();
    fake_pe.extend_from_slice(&[0u8; 64]);
    write_file_creating_dirs(
        &movies_root.join("Disguised Malware (2024)/Disguised.Malware.2024.1080p.mkv"),
        &fake_pe,
    );

    let s1_dir = series_root.join("Shogun (2024)/Season 01");
    write_file_creating_dirs(
        &s1_dir.join("Shogun.S01E01-E02.1080p.WEB-DL.mkv"),
        &build_synthetic_mkv(1920, 1080, false),
    );
    write_file_creating_dirs(
        &s1_dir.join("Shogun.S01E01-E02.1080p.WEB-DL.vi.srt"),
        "1\n00:00:01,000 --> 00:00:02,500\nLãnh chúa Toranaga\n".as_bytes(),
    );
    write_file_creating_dirs(
        &series_root.join("Shogun (2024)/BonusClipWithoutEpisodeNumber.mkv"),
        &build_synthetic_mkv(1280, 720, false),
    );
}

async fn verify_disk_scan_catalog(repo: &SqliteEmbeddedLibraryRepo) {
    let roots = repo.list_root_folders(None).await.unwrap();
    assert_eq!(roots.len(), 2);

    let movies = repo.all_movies().await.unwrap();
    assert_eq!(movies.len(), 1);
    assert_eq!(movies[0].year, Some(2024));
    assert!(movies[0].has_file);

    let m_files = repo.files_for_movie(movies[0].id).await.unwrap();
    assert_eq!(m_files.len(), 1);
    assert!(m_files[0].probed_json.contains("matroska"));
    let m_subs = repo.subtitles_for_file(m_files[0].id).await.unwrap();
    // 2 embedded tracks (vie + eng) + 2 sidecar `.srt` tracks (vi + en) = 4
    assert_eq!(m_subs.len(), 4);
    assert_eq!(
        m_subs
            .iter()
            .filter(|s| s.format == SubtitleFormat::Srt)
            .count(),
        2
    );

    let series = repo.all_series().await.unwrap();
    assert_eq!(series.len(), 1);
    assert_eq!(series[0].year, Some(2024));
    let eps = repo.episodes_for_series(series[0].id).await.unwrap();
    assert_eq!(eps.len(), 2);
    assert!(eps[0].has_file && eps[1].has_file);
    assert_eq!(eps[0].file_id, eps[1].file_id);
}

struct FakeMetadataPlugin;

#[async_trait]
impl ProviderHealth for FakeMetadataPlugin {
    async fn check(&self) -> ProviderStatus {
        ProviderStatus {
            healthy: true,
            message: "ok".to_owned(),
            latency_ms: Some(0),
        }
    }
}

#[async_trait]
impl MetadataProvider for FakeMetadataPlugin {
    async fn details(&self, _media: &MediaRef) -> Result<MediaDetails, CoreError> {
        Err(CoreError::not_found("not found"))
    }

    async fn discover(&self, query: &DiscoverQuery) -> Result<Page<MediaSummary>, CoreError> {
        let q = query.query.as_deref().unwrap_or("").to_ascii_lowercase();
        let items = if query.kind == MediaKind::Movie && q.contains("dune") {
            vec![MediaSummary {
                media: MediaRef {
                    kind: MediaKind::Movie,
                    ids: ExternalIds {
                        tmdb: Some(693_134),
                        ..ExternalIds::default()
                    },
                    title: "Dune: Part Two".to_owned(),
                    year: Some(2024),
                },
                original_title: None,
                overview: Some("Canonical TMDB match".to_owned()),
                poster: None,
                backdrop: None,
                release_date: Some("2024-03-01".to_owned()),
                rating: Some(8.4),
                genre_ids: Vec::new(),
            }]
        } else {
            Vec::new()
        };
        Ok(Page {
            items,
            page: 1,
            total_pages: 1,
            header: None,
        })
    }

    async fn resolve_ids(
        &self,
        _kind: MediaKind,
        ids: &ExternalIds,
    ) -> Result<ExternalIds, CoreError> {
        Ok(ids.clone())
    }
}

struct FakeMetadataFactory;

impl PluginFactory for FakeMetadataFactory {
    fn build(&self, _cfg: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let mut inst = PluginInstance::health_only(Arc::new(FakeMetadataPlugin));
        inst.metadata = Some(Arc::new(FakeMetadataPlugin));
        Ok(inst)
    }
}

async fn state_with_fake_metadata(dir: &Path) -> (AppState, Arc<SqliteEmbeddedLibraryRepo>) {
    let store = Store::open(dir).await.unwrap();
    let key = SecretKey::load(dir).unwrap();
    let bus = Arc::new(EventBus::new(EVENT_RING_CAPACITY, EVENT_CHANNEL_CAPACITY));
    let clock = Arc::new(SystemClock);
    let plugin_repo = Arc::new(SqlitePluginInstanceRepo::new(store.clone()));
    plugin_repo
        .upsert(&PluginInstanceRecord {
            id: "fake-tmdb-1".to_owned(),
            plugin: "fake_meta".to_owned(),
            name: "Fake TMDB".to_owned(),
            enabled: true,
            settings_json: "{}".to_owned(),
            created_at: flasharr_core::domain::Timestamp(1_000),
            updated_at: flasharr_core::domain::Timestamp(1_000),
        })
        .await
        .unwrap();
    let secrets = Arc::new(SqliteSecretStore::new(store.clone(), key));
    let settings = Arc::new(
        SettingsService::new(
            Arc::new(SqliteSettingsRepo::new(store.clone())),
            Arc::clone(&bus),
        )
        .with_section::<LibrarySettings>(),
    );
    let desc = PluginDescriptor {
        plugin: "fake_meta",
        name: "Fake Meta",
        ports: vec![PortKind::MetadataProvider],
        fields: Vec::new(),
        factory: Arc::new(FakeMetadataFactory),
    };
    let registry = Arc::new(Registry::new(
        vec![desc],
        plugin_repo.clone(),
        secrets.clone(),
    ));
    registry.load_all().await.unwrap();
    let health = Arc::new(HealthMonitor::new(
        Arc::clone(&registry),
        Arc::clone(&bus),
        clock.clone(),
    ));
    let plugins = Arc::new(PluginService::new(PluginServiceParts {
        registry: Arc::clone(&registry),
        repo: plugin_repo,
        secrets: Arc::clone(&secrets) as _,
        bus: Arc::clone(&bus),
        clock,
        ids: Arc::new(RandomIds),
        health: Arc::clone(&health),
    }));
    let cfg = Arc::new(ConfigServices {
        settings,
        plugins,
        health,
        secrets: secrets as _,
        bus,
        registry,
    });
    let repo = Arc::new(SqliteEmbeddedLibraryRepo::new(store));
    let state = AppState::new(Arc::new(AcceptCookie), Vec::new())
        .with_config(cfg)
        .with_embedded_library(Arc::clone(&repo));
    (state, repo)
}

#[tokio::test]
async fn disk_scan_uses_active_registry_metadata_providers_when_configured() {
    let dir = TempDir::new().unwrap();
    let (state, repo) = state_with_fake_metadata(dir.path()).await;
    let movies_dir = dir.path().join("movies");
    write_file_creating_dirs(
        &movies_dir.join("Dune Part Two (2024)/Dune.Part.Two.2024.1080p.WEB-DL.mkv"),
        &build_synthetic_mkv(1920, 1080, false),
    );
    write_file_creating_dirs(
        &movies_dir.join("Nonexistent Obscure Film (2099)/Nonexistent.2099.1080p.mkv"),
        &build_synthetic_mkv(1920, 1080, false),
    );

    let scan: LibraryDiskScanResponse = post_ok(
        state,
        "/api/library/scan",
        json!({ "kind": "movie", "path": movies_dir.to_string_lossy() }),
    )
    .await;
    assert_eq!(scan.movies_adopted, 1);
    assert_eq!(scan.files_adopted, 1);
    assert_eq!(scan.unmatched_files.len(), 1);
    assert_eq!(scan.unmatched_files[0].reason, "metadata_not_found");

    let canonical = repo.movie_by_tmdb_id(693_134).await.unwrap().unwrap();
    assert_eq!(canonical.title, "Dune: Part Two");
    assert_eq!(canonical.overview.as_deref(), Some("Canonical TMDB match"));
}
