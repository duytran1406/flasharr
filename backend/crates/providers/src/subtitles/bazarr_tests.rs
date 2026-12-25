#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::get,
    Form, Json, Router,
};
use flasharr_core::{
    domain::{
        media::{ExternalIds, MediaKind, MediaRef},
        ErrorClass,
    },
    ports::Secret,
};
use serde_json::json;

use super::{normalize_base_url, BazarrClient, SubtitleQuery};

const TEST_KEY: &str = "BAZARR_SECRET_KEY_777";

#[derive(Clone)]
struct FakeBazarrState {
    provider_500: Arc<AtomicBool>,
    episode_downloaded: Arc<AtomicBool>,
}

fn check_auth(headers: &HeaderMap, params: &HashMap<String, String>) -> Option<axum::response::Response> {
    if params.contains_key("apikey") || params.contains_key("api_key") {
        panic!("Bazarr API key must never be sent in query parameters");
    }
    let header_key = headers.get("x-api-key").and_then(|v| v.to_str().ok());
    if header_key == Some(TEST_KEY) {
        None
    } else {
        Some(
            (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "message": format!("Invalid api key {}", header_key.unwrap_or("none")) })),
            )
                .into_response(),
        )
    }
}

async fn spawn_fake_bazarr() -> (String, FakeBazarrState) {
    let state = FakeBazarrState {
        provider_500: Arc::new(AtomicBool::new(false)),
        episode_downloaded: Arc::new(AtomicBool::new(false)),
    };
    let app = Router::new()
        .route("/api/system/status", get(handle_status))
        .route("/api/movies", get(handle_movies))
        .route(
            "/api/providers/movies",
            get(handle_movie_providers).post(handle_movie_download),
        )
        .route("/api/series", get(handle_series))
        .route("/api/episodes", get(handle_episodes))
        .route(
            "/api/providers/episodes",
            get(handle_episode_providers).post(handle_episode_download),
        )
        .route("/api/subtitles/contents", get(handle_subtitle_contents))
        .with_state(state.clone());

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (url, state)
}

async fn handle_status(
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    if let Some(resp) = check_auth(&headers, &params) {
        return resp;
    }
    Json(json!({ "data": { "bazarr_version": "1.5.1" } })).into_response()
}

async fn handle_movies(
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    if let Some(resp) = check_auth(&headers, &params) {
        return resp;
    }
    Json(json!({
        "data": [{
            "radarrId": 42,
            "imdbId": "tt15239678",
            "title": "Dune: Part Two",
            "year": "2024",
            "alternativeTitles": ["Dune 2"],
            "path": "/movies/Dune.Part.Two.2024/Dune.Part.Two.2024.1080p.mkv",
            "sceneName": "Dune.Part.Two.2024.1080p.WEB-DL",
            "subtitles": [
                {
                    "name": "Vietnamese",
                    "code2": "vi",
                    "code3": "vie",
                    "path": "/movies/Dune.Part.Two.2024/Dune.Part.Two.2024.1080p.vi.srt",
                    "forced": false,
                    "hi": false,
                    "embedded_track_id": null
                },
                {
                    "name": "English",
                    "code2": "en",
                    "code3": "eng",
                    "path": null,
                    "forced": false,
                    "hi": false,
                    "embedded_track_id": 2
                }
            ]
        }]
    }))
    .into_response()
}

async fn handle_movie_providers(
    State(state): State<FakeBazarrState>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    if let Some(resp) = check_auth(&headers, &params) {
        return resp;
    }
    if state.provider_500.load(Ordering::SeqCst) {
        return (StatusCode::INTERNAL_SERVER_ERROR, "All providers throttled").into_response();
    }
    assert_eq!(params.get("radarrid").map(String::as_str), Some("42"));
    Json(json!({
        "data": [
            {
                "language": "en",
                "hearing_impaired": "False",
                "forced": "False",
                "original_format": "False",
                "provider": "opensubtitlescom",
                "subtitle": "os-en-1",
                "release_info": ["Dune.Part.Two.2024.1080p.WEB-DL-FLUX"],
                "score": 95,
                "matches": ["hash", "title"]
            },
            {
                "language": "vi",
                "hearing_impaired": "True",
                "forced": "False",
                "original_format": "False",
                "provider": "subdl",
                "subtitle": "sd-vi-hi",
                "release_info": ["Dune.Part.Two.2024.VI.SDH"],
                "score": 80,
                "matches": ["title"]
            },
            {
                "language": "fr",
                "hearing_impaired": "False",
                "forced": "False",
                "original_format": "False",
                "provider": "subdl",
                "subtitle": "sd-fr",
                "release_info": ["Dune.Part.Two.2024.FR"],
                "score": 90,
                "matches": ["title"]
            }
        ]
    }))
    .into_response()
}

async fn handle_movie_download(
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    if let Some(resp) = check_auth(&headers, &params) {
        return resp;
    }
    StatusCode::NO_CONTENT.into_response()
}

async fn handle_series(
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    if let Some(resp) = check_auth(&headers, &params) {
        return resp;
    }
    Json(json!({
        "data": [{
            "sonarrSeriesId": 7,
            "tvdbId": 403294,
            "imdbId": "tt14452776",
            "title": "The Bear",
            "year": 2022,
            "alternativeTitles": []
        }]
    }))
    .into_response()
}

async fn handle_episodes(
    State(state): State<FakeBazarrState>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    if let Some(resp) = check_auth(&headers, &params) {
        return resp;
    }
    let subtitles = if state.episode_downloaded.load(Ordering::SeqCst) {
        json!([{
            "name": "Vietnamese",
            "code2": "vi",
            "code3": "vie",
            "path": "/tv/The Bear/Season 01/The.Bear.S01E02.vi.srt",
            "forced": false,
            "hi": false,
            "embedded_track_id": null
        }])
    } else {
        json!([])
    };
    Json(json!({
        "data": [{
            "sonarrSeriesId": 7,
            "sonarrEpisodeId": 102,
            "season": 1,
            "episode": 2,
            "path": "/tv/The Bear/Season 01/The.Bear.S01E02.mkv",
            "sceneName": "The.Bear.S01E02.1080p.WEB.H264",
            "subtitles": subtitles
        }]
    }))
    .into_response()
}

async fn handle_episode_providers(
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    if let Some(resp) = check_auth(&headers, &params) {
        return resp;
    }
    assert_eq!(params.get("episodeid").map(String::as_str), Some("102"));
    Json(json!({
        "data": [{
            "language": "vi",
            "hearing_impaired": "False",
            "forced": "False",
            "original_format": "False",
            "provider": "subdl",
            "subtitle": "ep-vi-2",
            "release_info": ["The.Bear.S01E02.1080p.WEB.H264-CAKES"],
            "score": 88,
            "matches": ["series", "season", "episode"]
        }]
    }))
    .into_response()
}

async fn handle_episode_download(
    State(state): State<FakeBazarrState>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
    Form(form): Form<HashMap<String, String>>,
) -> impl IntoResponse {
    if let Some(resp) = check_auth(&headers, &params) {
        return resp;
    }
    assert_eq!(form.get("seriesid").map(String::as_str), Some("7"));
    assert_eq!(form.get("episodeid").map(String::as_str), Some("102"));
    assert_eq!(form.get("provider").map(String::as_str), Some("subdl"));
    assert_eq!(form.get("subtitle").map(String::as_str), Some("ep-vi-2"));
    assert_eq!(form.get("hi").map(String::as_str), Some("False"));
    state.episode_downloaded.store(true, Ordering::SeqCst);
    StatusCode::NO_CONTENT.into_response()
}

async fn handle_subtitle_contents(
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    if let Some(resp) = check_auth(&headers, &params) {
        return resp;
    }
    let path = params
        .get("subtitlePath")
        .map(String::as_str)
        .unwrap_or("");
    let line = if path.contains("The.Bear") {
        "Vâng, thưa bếp trưởng!"
    } else {
        "Lisan al Gaib!"
    };
    Json(json!({
        "data": [{
            "index": 1,
            "content": line,
            "start": { "hours": 0, "minutes": 0, "seconds": 2, "microseconds": 500000 },
            "end": { "hours": 0, "minutes": 0, "seconds": 5, "microseconds": 125000 }
        }]
    }))
    .into_response()
}

#[test]
fn normalizes_bazarr_urls_and_rejects_unsafe_inputs() {
    assert_eq!(
        normalize_base_url("192.168.1.10").unwrap().as_str(),
        "http://192.168.1.10:6767/"
    );
    assert_eq!(
        normalize_base_url("192.168.1.10:6768").unwrap().as_str(),
        "http://192.168.1.10:6768/"
    );
    assert_eq!(
        normalize_base_url("bazarr.lan/sub").unwrap().as_str(),
        "http://bazarr.lan:6767/sub"
    );
    assert_eq!(
        normalize_base_url("https://media.example.org/bazarr/")
            .unwrap()
            .as_str(),
        "https://media.example.org/bazarr"
    );
    assert_eq!(
        normalize_base_url("[::1]:6767").unwrap().as_str(),
        "http://[::1]:6767/"
    );

    for bad in [
        "",
        "   ",
        "ftp://192.168.1.10:6767",
        "http://user:pass@192.168.1.10:6767",
        "http://192.168.1.10:6767?apikey=leak",
        "http://192.168.1.10:6767#frag",
        "/bazarr",
        "http://192.168.1.10:0",
    ] {
        assert!(normalize_base_url(bad).is_err(), "expected error for {bad:?}");
    }
}

#[tokio::test]
async fn health_probe_uses_header_and_redacts_bad_keys() {
    let (base_url, _) = spawn_fake_bazarr().await;
    let ok_client = BazarrClient::new(&base_url, Secret::new(TEST_KEY)).unwrap();
    ok_client.health_probe().await.unwrap();

    let bad_secret = "BAD_BAZARR_KEY_999";
    let bad_client = BazarrClient::new(&base_url, Secret::new(bad_secret)).unwrap();
    let err = bad_client.health_probe().await.unwrap_err();
    assert_eq!(err.class(), &ErrorClass::Auth);
    assert!(!err.message().contains(bad_secret));
    assert!(err.message().contains("[REDACTED]"));
}

#[tokio::test]
async fn movie_search_returns_indexed_and_provider_results_and_downloads_srt() {
    let (base_url, state) = spawn_fake_bazarr().await;
    let client = BazarrClient::new(&base_url, Secret::new(TEST_KEY)).unwrap();

    let mut query = SubtitleQuery::movie("Dune: Part Two", Some(2024), Some(693134));
    query.imdb_id = Some("tt15239678".to_owned());
    query.include_hearing_impaired = false;

    let results = client.search(&query).await.unwrap();
    // Keeps indexed VI sidecar + EN provider result; skips embedded EN track, HI VI, and FR.
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].language, "vi");
    assert!(results[0].hash_matched);
    assert_eq!(results[1].language, "en");
    assert!(results[1].hash_matched);

    let payload = client.download(&results[0].download_id).await.unwrap();
    assert_eq!(payload.format, "srt");
    let text = std::str::from_utf8(&payload.bytes).unwrap();
    assert!(text.contains("00:00:02,500 --> 00:00:05,125"));
    assert!(text.contains("Lisan al Gaib!"));

    // Graceful fallback to indexed sidecars when /api/providers/movies returns 500.
    state.provider_500.store(true, Ordering::SeqCst);
    let fallback = client.search(&query).await.unwrap();
    assert_eq!(fallback.len(), 1);
    assert_eq!(fallback[0].language, "vi");

    // Unmatched movie returns Ok(vec![]).
    let missing = client
        .search(&SubtitleQuery::movie("Nonexistent Movie", Some(1999), None))
        .await
        .unwrap();
    assert!(missing.is_empty());
}

#[tokio::test]
async fn episode_search_and_provider_download_fetch_srt_contents() {
    let (base_url, _) = spawn_fake_bazarr().await;
    let client = BazarrClient::new(&base_url, Secret::new(TEST_KEY)).unwrap();

    let mut ep_query = SubtitleQuery::for_media(
        MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                tmdb: Some(136315),
                tvdb: Some(403294),
                imdb: None,
            },
            title: "The Bear".to_owned(),
            year: Some(2022),
        },
        vec!["vi".to_owned()],
    );
    ep_query.season = Some(1);
    ep_query.episode = Some(2);

    let results = client.search(&ep_query).await.unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].language, "vi");

    let payload = client.download(&results[0].download_id).await.unwrap();
    assert_eq!(payload.format, "srt");
    let text = std::str::from_utf8(&payload.bytes).unwrap();
    assert!(text.contains("Vâng, thưa bếp trưởng!"));
}

#[tokio::test]
async fn bazarr_handles_null_fields_float_scores_string_tvdb_and_year_suffixed_titles() {
    let app = Router::new()
        .route(
            "/api/series",
            get(|| async {
                Json(json!({
                    "data": [{
                        "sonarrSeriesId": 19,
                        "tvdbId": "353546",
                        "imdbId": null,
                        "title": "Bluey",
                        "year": "2018",
                        "alternativeTitles": null
                    }]
                }))
            }),
        )
        .route(
            "/api/episodes",
            get(|| async {
                Json(json!({
                    "data": [{
                        "sonarrSeriesId": 19,
                        "sonarrEpisodeId": 301,
                        "season": 3,
                        "episode": 1,
                        "path": "/tv/Bluey/Season 03/Bluey.S03E01.mkv",
                        "sceneName": null,
                        "subtitles": null
                    }]
                }))
            }),
        )
        .route(
            "/api/providers/episodes",
            get(|| async {
                Json(json!({
                    "data": [{
                        "language": "vi",
                        "hearing_impaired": "False",
                        "forced": "False",
                        "original_format": "False",
                        "provider": "subdl",
                        "subtitle": "bluey-vi-1",
                        "release_info": null,
                        "score": 94.5,
                        "matches": null
                    }]
                }))
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let client = BazarrClient::new(&url, Secret::new(TEST_KEY)).unwrap();
    let mut query = SubtitleQuery::episode("Bluey (2018)", 3, 1, Some(82728));
    query.year = Some(2018);
    query.languages = vec!["vi".to_owned()];

    let results = client.search(&query).await.unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].language, "vi");
    assert_eq!(results[0].download_count, 95);
    assert_eq!(results[0].release_name, "Bluey.S03E01");
}
