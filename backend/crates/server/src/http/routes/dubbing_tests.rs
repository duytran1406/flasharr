use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::{
    body::{to_bytes, Body},
    http::{header, Method, Request, StatusCode},
};
use flasharr_core::{
    app::{
        dubbing::{
            DubbingBinaryResponse, DubbingClient, DubbingJsonResponse, DubbingMethod,
            DubbingService,
        },
        embedded_arr::FakeEmbeddedCatalogStore,
        events::EventBus,
        settings::{DubbingSettings, SettingsService},
    },
    domain::CoreError,
    ports::Secret,
    testing::{InMemorySecretStore, InMemorySettingsRepo},
};
use serde_json::{json, Value};
use tower::ServiceExt;

use crate::http::{
    api_router,
    auth_layer::{SessionUser, SessionValidator, SESSION_COOKIE},
    state::AppState,
};

struct AcceptAll;

#[async_trait]
impl SessionValidator for AcceptAll {
    async fn validate(&self, token: &str) -> Option<SessionUser> {
        (token == "ok").then_some(SessionUser {
            user_id: 1,
            role: flasharr_core::ports::UserRole::Admin,
        })
    }
}

struct MockDubarrClient {
    last_bearer: Mutex<Option<String>>,
    next_status: Mutex<u16>,
}

#[async_trait]
impl DubbingClient for MockDubarrClient {
    async fn health(
        &self,
        _base_url: &str,
        api_key: Option<&Secret>,
        _timeout_ms: u64,
    ) -> Result<DubbingJsonResponse, CoreError> {
        *self.last_bearer.lock().unwrap() = api_key.map(|k| k.expose().to_owned());
        Ok(DubbingJsonResponse {
            status: 200,
            body: json!({ "status": "ok", "gpu": "mock" }),
        })
    }

    async fn request_json(
        &self,
        _base_url: &str,
        api_key: &Secret,
        method: DubbingMethod,
        path_and_query: &str,
        body: Option<Value>,
    ) -> Result<DubbingJsonResponse, CoreError> {
        *self.last_bearer.lock().unwrap() = Some(api_key.expose().to_owned());
        let status = *self.next_status.lock().unwrap();
        Ok(DubbingJsonResponse {
            status,
            body: json!({
                "method": format!("{method:?}"),
                "path": path_and_query,
                "received": body,
            }),
        })
    }

    async fn request_bytes(
        &self,
        _base_url: &str,
        api_key: &Secret,
        path_and_query: &str,
    ) -> Result<DubbingBinaryResponse, CoreError> {
        *self.last_bearer.lock().unwrap() = Some(api_key.expose().to_owned());
        let status = *self.next_status.lock().unwrap();
        if path_and_query.ends_with(".srt") {
            if status == 404 {
                return Ok(DubbingBinaryResponse {
                    status: 404,
                    content_type: "application/json".to_owned(),
                    bytes: br#"{"detail":"Archived VI SRT not found"}"#.to_vec(),
                });
            }
            return Ok(DubbingBinaryResponse {
                status,
                content_type: "application/x-subrip; charset=utf-8".to_owned(),
                bytes: b"1\n00:00:00,000 --> 00:00:01,000\nXin chao\n".to_vec(),
            });
        }
        if path_and_query.ends_with(".wav") {
            return Ok(DubbingBinaryResponse {
                status: 200,
                content_type: "audio/wav".to_owned(),
                bytes: b"RIFFMOCKWAV".to_vec(),
            });
        }
        Ok(DubbingBinaryResponse {
            status: 200,
            content_type: "audio/mpeg".to_owned(),
            bytes: b"ID3MOCKMP3".to_vec(),
        })
    }
}

fn build_state() -> (AppState, Arc<MockDubarrClient>) {
    let bus = Arc::new(EventBus::new(16, 16));
    let settings = Arc::new(
        SettingsService::new(Arc::new(InMemorySettingsRepo::new()), bus)
            .with_section::<DubbingSettings>(),
    );
    let secrets = Arc::new(InMemorySecretStore::new());
    let catalog = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
    let client = Arc::new(MockDubarrClient {
        last_bearer: Mutex::new(None),
        next_status: Mutex::new(200),
    });
    let dubbing = Arc::new(DubbingService::new(
        settings,
        secrets,
        catalog,
        Arc::clone(&client) as _,
        None,
    ));
    let state = AppState::new(Arc::new(AcceptAll), Vec::new()).with_dubbing(dubbing);
    (state, client)
}

async fn send(
    state: &AppState,
    method: Method,
    path: &str,
    cookie: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Vec<u8>) {
    let mut req = Request::builder().method(method).uri(path);
    if let Some(c) = cookie {
        req = req.header(header::COOKIE, c);
    }
    if body.is_some() {
        req = req.header(header::CONTENT_TYPE, "application/json");
    }
    let req = req
        .body(body.map_or_else(Body::empty, |v| Body::from(v.to_string())))
        .unwrap();
    let resp = api_router(state.clone()).oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap()
        .to_vec();
    (status, bytes)
}

#[tokio::test]
async fn settings_never_leak_api_key_and_audio_proxy_requires_session() {
    let (state, client) = build_state();
    let cookie = format!("{SESSION_COOKIE}=ok");
    let secret = "dubarr-super-secret-token";

    let (status, bytes) = send(
        &state,
        Method::PUT,
        "/api/dubbing/settings",
        Some(&cookie),
        Some(json!({
            "enabled": true,
            "url": "http://192.168.1.200:8787",
            "default_model": "eleven_flash_v2_5",
            "default_target_language": "vi",
            "default_mix_mode": "demucs",
            "default_output_mode": "new_file",
            "api_key": secret,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let text = String::from_utf8(bytes).unwrap();
    assert!(!text.contains(secret));
    let parsed: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(parsed["api_key_set"], true);

    let (status, bytes) = send(
        &state,
        Method::GET,
        "/api/dubbing/settings",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!String::from_utf8(bytes).unwrap().contains(secret));

    // Unauthenticated audio request rejected
    let (status, _) = send(
        &state,
        Method::GET,
        "/api/dubbing/jobs/job_1/speakers/SPEAKER_00.mp3",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Authenticated audio request succeeds and sends bearer header upstream
    let (status, bytes) = send(
        &state,
        Method::GET,
        "/api/dubbing/jobs/job_1/speakers/SPEAKER_00.mp3",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, b"ID3MOCKMP3");
    assert_eq!(client.last_bearer.lock().unwrap().as_deref(), Some(secret));

    // Rejects non-mp3 speaker clip
    let (status, _) = send(
        &state,
        Method::GET,
        "/api/dubbing/jobs/job_1/speakers/secret.txt",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn plan_batch_validates_idempotency_key_and_forwards_409_conflict() {
    let (state, client) = build_state();
    let cookie = format!("{SESSION_COOKIE}=ok");
    send(
        &state,
        Method::PUT,
        "/api/dubbing/settings",
        Some(&cookie),
        Some(json!({
            "enabled": true,
            "url": "http://192.168.1.200:8787",
            "default_model": "eleven_flash_v2_5",
            "default_target_language": "vi",
            "default_mix_mode": "demucs",
            "default_output_mode": "new_file",
            "api_key": "k-test",
        })),
    )
    .await;

    let (status, _) = send(
        &state,
        Method::POST,
        "/api/dubbing/batches/plan",
        Some(&cookie),
        Some(json!({ "scope": "episode", "items": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    *client.next_status.lock().unwrap() = 409;
    let (status, bytes) = send(
        &state,
        Method::POST,
        "/api/dubbing/batches/plan",
        Some(&cookie),
        Some(json!({
            "scope": "episode",
            "client_request_id": "req-abc",
            "items": []
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        body["received"]["options"]["output_policy"]["mode"],
        "new_file"
    );
    assert_eq!(
        body["received"]["options"]["output_policy"]["auto_publish"],
        false
    );
}

#[tokio::test]
async fn voice_sample_requires_auth_rejects_traversal_and_streams_audio() {
    let (state, _client) = build_state();
    let cookie = format!("{SESSION_COOKIE}=ok");

    // Configure dubbing
    send(
        &state,
        Method::PUT,
        "/api/dubbing/settings",
        Some(&cookie),
        Some(json!({
            "enabled": true,
            "url": "http://192.168.1.200:8787",
            "default_model": "eleven_flash_v2_5",
            "default_target_language": "vi",
            "default_mix_mode": "demucs",
            "default_output_mode": "new_file",
            "api_key": "k-test",
        })),
    )
    .await;

    // 1. Unauthenticated -> 401
    let (status, _) = send(
        &state,
        Method::GET,
        "/api/dubbing/voices/voice_abc/sample.mp3?provider=vibi",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // 2. Traversal / invalid segment -> 400
    let (status, _) = send(
        &state,
        Method::GET,
        "/api/dubbing/voices/..bad/sample.mp3",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 3. Authenticated -> proxies bytes with audio/mpeg fallback
    let (status, _bytes) = send(
        &state,
        Method::GET,
        "/api/dubbing/voices/voice_abc/sample.mp3?provider=vibi",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn approve_batch_forwards_optional_json_body() {
    let (state, _client) = build_state();
    let cookie = format!("{SESSION_COOKIE}=ok");
    send(
        &state,
        Method::PUT,
        "/api/dubbing/settings",
        Some(&cookie),
        Some(json!({
            "enabled": true,
            "url": "http://192.168.1.200:8787",
            "default_model": "eleven_flash_v2_5",
            "default_target_language": "vi",
            "default_mix_mode": "demucs",
            "default_output_mode": "new_file",
            "api_key": "k-test",
        })),
    )
    .await;

    let (status, bytes) = send(
        &state,
        Method::POST,
        "/api/dubbing/batches/b1/approve",
        Some(&cookie),
        Some(json!({ "acknowledge_recheck": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["received"]["acknowledge_recheck"], true);

    let (status_empty, _) = send(
        &state,
        Method::POST,
        "/api/dubbing/batches/b1/approve",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status_empty, StatusCode::OK);
}

#[tokio::test]
async fn settings_round_trips_auto_dub_fields_and_accepts_legacy_payloads() {
    let (state, _client) = build_state();
    let cookie = format!("{SESSION_COOKIE}=ok");

    // 1. Legacy payload without auto_dub_* fields succeeds with safe defaults
    let (status, bytes) = send(
        &state,
        Method::PUT,
        "/api/dubbing/settings",
        Some(&cookie),
        Some(json!({
            "enabled": true,
            "url": "http://192.168.1.200:8787",
            "default_model": "eleven_v3",
            "default_target_language": "vi",
            "default_mix_mode": "demucs",
            "default_output_mode": "new_file",
            "api_key": "k-legacy"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let legacy_saved: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(legacy_saved["auto_dub_enabled"], false);
    assert_eq!(legacy_saved["auto_dub_auto_approve"], true);
    assert!(legacy_saved["auto_dub_max_unknown_bps"].is_null());
    assert!(legacy_saved["auto_dub_budget_cap_cents"].is_null());

    // 2. Explicit auto_dub_* fields persist across GET /api/dubbing/settings
    let (status, bytes) = send(
        &state,
        Method::PUT,
        "/api/dubbing/settings",
        Some(&cookie),
        Some(json!({
            "enabled": true,
            "url": "http://192.168.1.200:8787",
            "default_model": "eleven_v3",
            "default_target_language": "vi",
            "default_mix_mode": "demucs",
            "default_output_mode": "new_file",
            "auto_dub_enabled": true,
            "auto_dub_auto_approve": false,
            "auto_dub_max_unknown_bps": 250,
            "auto_dub_budget_cap_cents": 1250
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let saved: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(saved["auto_dub_enabled"], true);
    assert_eq!(saved["auto_dub_auto_approve"], false);
    assert_eq!(saved["auto_dub_max_unknown_bps"], 250);
    assert_eq!(saved["auto_dub_budget_cap_cents"], 1250);

    let (get_status, get_bytes) = send(
        &state,
        Method::GET,
        "/api/dubbing/settings",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(get_status, StatusCode::OK);
    let fetched: Value = serde_json::from_slice(&get_bytes).unwrap();
    assert_eq!(fetched["auto_dub_enabled"], true);
    assert_eq!(fetched["auto_dub_budget_cap_cents"], 1250);

    // 2b. Sending null clears auto_dub_max_unknown_bps override back to Dubarr default
    let (clr_status, clr_bytes) = send(
        &state,
        Method::PUT,
        "/api/dubbing/settings",
        Some(&cookie),
        Some(json!({
            "enabled": true,
            "url": "http://192.168.1.200:8787",
            "default_model": "eleven_v3",
            "default_target_language": "vi",
            "default_mix_mode": "demucs",
            "default_output_mode": "new_file",
            "auto_dub_enabled": true,
            "auto_dub_auto_approve": false,
            "auto_dub_max_unknown_bps": null,
            "auto_dub_budget_cap_cents": 1250
        })),
    )
    .await;
    assert_eq!(clr_status, StatusCode::OK);
    let cleared: Value = serde_json::from_slice(&clr_bytes).unwrap();
    assert!(cleared["auto_dub_max_unknown_bps"].is_null());

    // 3. Invalid bps > 10000 or 0-cent cap rejected
    let (bad_status, _) = send(
        &state,
        Method::PUT,
        "/api/dubbing/settings",
        Some(&cookie),
        Some(json!({
            "enabled": true,
            "url": "http://192.168.1.200:8787",
            "default_model": "eleven_v3",
            "default_target_language": "vi",
            "default_mix_mode": "demucs",
            "default_output_mode": "new_file",
            "auto_dub_enabled": true,
            "auto_dub_auto_approve": true,
            "auto_dub_max_unknown_bps": 10001,
            "auto_dub_budget_cap_cents": 0
        })),
    )
    .await;
    assert_eq!(bad_status, StatusCode::UNPROCESSABLE_ENTITY);

    // 4. Thin connection-only payload succeeds without sending deprecated pipeline fields
    let (thin_status, thin_bytes) = send(
        &state,
        Method::PUT,
        "/api/dubbing/settings",
        Some(&cookie),
        Some(json!({
            "enabled": true,
            "url": "http://192.168.1.200:8787",
            "auto_dub_enabled": true,
            "api_key": "k-thin"
        })),
    )
    .await;
    assert_eq!(thin_status, StatusCode::OK);
    let thin_saved: Value = serde_json::from_slice(&thin_bytes).unwrap();
    assert_eq!(thin_saved["enabled"], true);
    assert_eq!(thin_saved["auto_dub_enabled"], true);
    assert_eq!(thin_saved["api_key_set"], true);
}

#[tokio::test]
async fn delete_artifacts_maps_upstream_502_to_424_json_for_cloudflare() {
    let (state, client) = build_state();
    let cookie = format!("{SESSION_COOKIE}=ok");
    send(
        &state,
        Method::PUT,
        "/api/dubbing/settings",
        Some(&cookie),
        Some(json!({
            "enabled": true,
            "url": "http://192.168.1.200:8787",
            "default_model": "eleven_flash_v2_5",
            "default_target_language": "vi",
            "default_mix_mode": "demucs",
            "default_output_mode": "new_file",
            "api_key": "k-test"
        })),
    )
    .await;

    *client.next_status.lock().unwrap() = 502;
    let (status, bytes) = send(
        &state,
        Method::DELETE,
        "/api/dubbing/artifacts",
        Some(&cookie),
        Some(json!({ "job_id": "job_123" })),
    )
    .await;
    assert_eq!(status, StatusCode::FAILED_DEPENDENCY);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["error"]["code"], "unavailable");
    assert!(parsed["error"]["message"]
        .as_str()
        .unwrap()
        .contains("Dubarr upstream error (HTTP 502)"));
}

async fn send_with_headers(
    state: &AppState,
    method: Method,
    path: &str,
    cookie: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let mut req = Request::builder().method(method).uri(path);
    if let Some(c) = cookie {
        req = req.header(header::COOKIE, c);
    }
    if body.is_some() {
        req = req.header(header::CONTENT_TYPE, "application/json");
    }
    let req = req
        .body(body.map_or_else(Body::empty, |v| Body::from(v.to_string())))
        .unwrap();
    let resp = api_router(state.clone()).oneshot(req).await.unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap()
        .to_vec();
    (status, headers, bytes)
}

#[tokio::test]
async fn v3_management_routes_enforce_session_validate_segments_and_proxy_all_15_endpoints() {
    let (state, client) = build_state();
    let cookie = format!("{SESSION_COOKIE}=ok");
    let secret = "dubarr-v3-secret-xyz";
    send(
        &state,
        Method::PUT,
        "/api/dubbing/settings",
        Some(&cookie),
        Some(json!({
            "enabled": true,
            "url": "http://192.168.1.200:8787",
            "default_model": "eleven_v3",
            "default_target_language": "vi",
            "default_mix_mode": "demucs",
            "default_output_mode": "new_file",
            "api_key": secret
        })),
    )
    .await;

    // Unauthenticated rejected on GET/PUT/POST/DELETE/WAV
    for (method, path) in [
        (Method::GET, "/api/dubbing/capabilities"),
        (Method::GET, "/api/dubbing/runtime-settings"),
        (Method::PUT, "/api/dubbing/runtime-settings"),
        (Method::GET, "/api/dubbing/jobs"),
        (Method::DELETE, "/api/dubbing/jobs/j1"),
        (Method::DELETE, "/api/dubbing/batches/b1"),
        (Method::GET, "/api/dubbing/jobs/j1/cues/12/original.wav"),
        (Method::GET, "/api/dubbing/jobs/j1/cues/12/dub.wav"),
    ] {
        let (st, _) = send(&state, method, path, None, None).await;
        assert_eq!(st, StatusCode::UNAUTHORIZED, "expected 401 for {path}");
    }

    // Traversal / invalid segments rejected
    for (method, path) in [
        (Method::GET, "/api/dubbing/jobs/..bad"),
        (Method::DELETE, "/api/dubbing/batches/..bad"),
        (Method::GET, "/api/dubbing/jobs/j1/cues/..12/original.wav"),
        (Method::GET, "/api/dubbing/jobs/..j1/cues/12/dub.wav"),
        (Method::POST, "/api/dubbing/jobs/j1/cues/..12/resynth"),
    ] {
        let body = (method == Method::POST).then(|| json!({}));
        let (st, _) = send(&state, method, path, Some(&cookie), body).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "expected 400 for {path}");
    }

    // JSON routes forward exact upstream paths and query strings
    let checks: Vec<(Method, &str, Option<Value>, &str, &str)> = vec![
        (Method::GET, "/api/dubbing/capabilities", None, "Get", "/api/v1/capabilities"),
        (Method::GET, "/api/dubbing/runtime-settings", None, "Get", "/api/v1/settings"),
        (
            Method::PUT,
            "/api/dubbing/runtime-settings",
            Some(json!({ "default_enable_asr": true })),
            "Put",
            "/api/v1/settings",
        ),
        (
            Method::GET,
            "/api/dubbing/jobs?status=failed&batch_id=b1&limit=10",
            None,
            "Get",
            "/api/v1/jobs?status=failed&batch_id=b1&limit=10",
        ),
        (
            Method::POST,
            "/api/dubbing/jobs/plan",
            Some(json!({ "canonical_path": "/data/media/a.mkv" })),
            "Post",
            "/api/v1/jobs/plan",
        ),
        (Method::GET, "/api/dubbing/jobs/job_1", None, "Get", "/api/v1/jobs/job_1"),
        (
            Method::PUT,
            "/api/dubbing/jobs/job_1/casting",
            Some(json!({ "assignments": {} })),
            "Put",
            "/api/v1/jobs/job_1/casting",
        ),
        (
            Method::POST,
            "/api/dubbing/jobs/job_1/approve",
            Some(json!({ "acknowledge_recheck": true })),
            "Post",
            "/api/v1/jobs/job_1/approve",
        ),
        (Method::POST, "/api/dubbing/jobs/job_1/cancel", None, "Post", "/api/v1/jobs/job_1/cancel"),
        (
            Method::POST,
            "/api/dubbing/jobs/job_1/retry?phase=transcribing&enable_asr=true",
            None,
            "Post",
            "/api/v1/jobs/job_1/retry?phase=transcribing&enable_asr=true",
        ),
        (Method::DELETE, "/api/dubbing/jobs/job_1", None, "Delete", "/api/v1/jobs/job_1"),
        (Method::DELETE, "/api/dubbing/batches/b_1", None, "Delete", "/api/v1/batches/b_1"),
        (
            Method::POST,
            "/api/dubbing/jobs/job_1/cues/12/resynth",
            Some(json!({ "character_name": "Bandit", "text": "Go!", "remix_and_publish": false })),
            "Post",
            "/api/v1/jobs/job_1/cues/12/resynth",
        ),
    ];

    for (method, path, body, expected_method, expected_upstream) in checks {
        let (st, bytes) = send(&state, method, path, Some(&cookie), body).await;
        assert_eq!(st, StatusCode::OK, "failed {path}");
        let raw = String::from_utf8(bytes).unwrap();
        assert!(!raw.contains(secret));
        let parsed: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed["method"], expected_method, "method mismatch for {path}");
        assert_eq!(parsed["path"], expected_upstream, "upstream path mismatch for {path}");
        assert_eq!(client.last_bearer.lock().unwrap().as_deref(), Some(secret));
    }

    // Binary WAV passthrough
    for wav_path in [
        "/api/dubbing/jobs/job_1/cues/12/original.wav",
        "/api/dubbing/jobs/job_1/cues/12/dub.wav",
    ] {
        let (st, headers, bytes) =
            send_with_headers(&state, Method::GET, wav_path, Some(&cookie), None).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(bytes, b"RIFFMOCKWAV");
        assert_eq!(
            headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()),
            Some("audio/wav")
        );
        assert_eq!(
            headers.get(header::CACHE_CONTROL).and_then(|v| v.to_str().ok()),
            Some("private, no-store")
        );
    }

    // Status passthrough: 409, 422, and 504 -> 424
    *client.next_status.lock().unwrap() = 409;
    let (st, _) = send(&state, Method::DELETE, "/api/dubbing/jobs/job_active", Some(&cookie), None).await;
    assert_eq!(st, StatusCode::CONFLICT);
    let (st, _) = send(&state, Method::DELETE, "/api/dubbing/batches/b_active", Some(&cookie), None).await;
    assert_eq!(st, StatusCode::CONFLICT);

    *client.next_status.lock().unwrap() = 422;
    let (st, _) = send(
        &state,
        Method::PUT,
        "/api/dubbing/runtime-settings",
        Some(&cookie),
        Some(json!({ "tts_provider": "invalid" })),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);

    *client.next_status.lock().unwrap() = 504;
    let (st, headers, _) = send_with_headers(&state, Method::GET, "/api/dubbing/jobs/job_1", Some(&cookie), None).await;
    assert_eq!(st, StatusCode::FAILED_DEPENDENCY);
    assert_eq!(
        headers.get(header::CACHE_CONTROL).and_then(|v| v.to_str().ok()),
        Some("private, no-store")
    );

    *client.next_status.lock().unwrap() = 200;
    let (st, headers, _) = send_with_headers(&state, Method::GET, "/api/dubbing/batches?limit=50", Some(&cookie), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        headers.get(header::CACHE_CONTROL).and_then(|v| v.to_str().ok()),
        Some("private, no-store")
    );
}

#[tokio::test]
async fn plan_batch_preserves_inherited_asr_and_whisper_defaults() {
    let (state, _client) = build_state();
    let cookie = format!("{SESSION_COOKIE}=ok");
    send(
        &state,
        Method::PUT,
        "/api/dubbing/settings",
        Some(&cookie),
        Some(json!({
            "enabled": true,
            "url": "http://192.168.1.200:8787",
            "default_model": "eleven_v3",
            "default_target_language": "vi",
            "default_mix_mode": "demucs",
            "default_output_mode": "new_file",
            "api_key": "k-test"
        })),
    )
    .await;

    // Omitted enable_asr & whisper_model remain omitted (Dubarr inherits defaults)
    let (st, bytes) = send(
        &state,
        Method::POST,
        "/api/dubbing/batches/plan",
        Some(&cookie),
        Some(json!({
            "scope": "episode",
            "client_request_id": "req-inherit",
            "items": [],
            "options": { "mix_mode": "demucs" }
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    let opts = parsed["received"]["options"].as_object().unwrap();
    assert!(!opts.contains_key("enable_asr"));
    assert!(!opts.contains_key("whisper_model"));

    // Explicit values are forwarded intact (strict v6.2.0: no legacy _explicit keys)
    let (st, bytes) = send(
        &state,
        Method::POST,
        "/api/dubbing/batches/plan",
        Some(&cookie),
        Some(json!({
            "scope": "episode",
            "client_request_id": "req-explicit",
            "items": [],
            "options": {
                "enable_asr": true,
                "whisper_model": "large-v3"
            }
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    let opts = parsed["received"]["options"].as_object().unwrap();
    assert_eq!(parsed["received"]["options"]["enable_asr"], true);
    assert_eq!(parsed["received"]["options"]["whisper_model"], "large-v3");
    assert!(!opts.contains_key("enable_asr_explicit"));
    assert!(!opts.contains_key("whisper_model_explicit"));
}

#[tokio::test]
async fn v43_hybrid_fallback_proxy_routes_forward_payloads_verbatim() {
    let (state, _client) = build_state();
    let cookie = format!("{SESSION_COOKIE}=ok");
    send(
        &state,
        Method::PUT,
        "/api/dubbing/settings",
        Some(&cookie),
        Some(json!({
            "enabled": true,
            "url": "http://192.168.1.200:8787",
            "default_model": "eleven_v3",
            "default_target_language": "vi",
            "default_mix_mode": "demucs",
            "default_output_mode": "new_file",
            "api_key": "k-test"
        })),
    )
    .await;

    // Job approve: recommended_fallback & keep_original
    let (st, bytes) = send(
        &state,
        Method::POST,
        "/api/dubbing/jobs/job_1/approve",
        Some(&cookie),
        Some(json!({
            "strategy": "recommended_fallback",
            "fallback_voice_id": "v_1",
            "fallback_voice_name": "Minh",
            "acknowledge_recheck": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["path"], "/api/v1/jobs/job_1/approve");
    assert_eq!(parsed["received"]["strategy"], "recommended_fallback");
    assert_eq!(parsed["received"]["fallback_voice_id"], "v_1");
    assert_eq!(parsed["received"]["fallback_voice_name"], "Minh");
    assert_eq!(parsed["received"]["acknowledge_recheck"], true);

    let (st, bytes) = send(
        &state,
        Method::POST,
        "/api/dubbing/jobs/job_1/approve",
        Some(&cookie),
        Some(json!({
            "strategy": "keep_original",
            "acknowledge_recheck": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["received"]["strategy"], "keep_original");
    assert_eq!(parsed["received"]["acknowledge_recheck"], true);

    // Batch approve forwards V4.3.0 payload verbatim
    let (st, bytes) = send(
        &state,
        Method::POST,
        "/api/dubbing/batches/b1/approve",
        Some(&cookie),
        Some(json!({
            "strategy": "recommended_fallback",
            "fallback_voice_id": "v_1",
            "fallback_voice_name": "Minh",
            "acknowledge_recheck": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["path"], "/api/v1/batches/b1/approve");
    assert_eq!(parsed["received"]["strategy"], "recommended_fallback");
    assert_eq!(parsed["received"]["fallback_voice_id"], "v_1");

    // Runtime settings forwards unknown_auto_fallback_threshold_pct & unknown_fallback_strategy
    let (st, bytes) = send(
        &state,
        Method::PUT,
        "/api/dubbing/runtime-settings",
        Some(&cookie),
        Some(json!({
            "unknown_auto_fallback_threshold_pct": 12.5,
            "unknown_fallback_strategy": "keep_original"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["path"], "/api/v1/settings");
    assert_eq!(parsed["received"]["unknown_auto_fallback_threshold_pct"], 12.5);
    assert_eq!(parsed["received"]["unknown_fallback_strategy"], "keep_original");

    // Plan batch forwards optional policy overrides only when provided
    let (st, bytes) = send(
        &state,
        Method::POST,
        "/api/dubbing/batches/plan",
        Some(&cookie),
        Some(json!({
            "scope": "season",
            "client_request_id": "req-policy-default",
            "items": [],
            "options": { "mix_mode": "demucs" }
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    let opts = parsed["received"]["options"].as_object().unwrap();
    assert!(!opts.contains_key("unknown_auto_fallback_threshold_pct"));
    assert!(!opts.contains_key("unknown_fallback_strategy"));

    let (st, bytes) = send(
        &state,
        Method::POST,
        "/api/dubbing/batches/plan",
        Some(&cookie),
        Some(json!({
            "scope": "season",
            "client_request_id": "req-policy-override",
            "items": [],
            "options": {
                "unknown_auto_fallback_threshold_pct": 0.0,
                "unknown_fallback_strategy": "always_pause"
            }
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["received"]["options"]["unknown_auto_fallback_threshold_pct"], 0.0);
    assert_eq!(parsed["received"]["options"]["unknown_fallback_strategy"], "always_pause");

    // Voices query forwards page_size=60 without requiring provider
    let (st, bytes) = send(
        &state,
        Method::GET,
        "/api/dubbing/voices?page_size=60",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["path"], "/api/v1/voices?page_size=60");
}

#[tokio::test]
async fn v44_series_policies_and_intro_outro_proxy_routes() {
    let (state, _client) = build_state();
    let cookie = format!("{SESSION_COOKIE}=ok");

    // 1. All 4 series-policies routes require session (401 without cookie)
    for (method, path) in [
        (Method::GET, "/api/dubbing/series-policies"),
        (Method::GET, "/api/dubbing/series-policies/tmdb:tv:12225"),
        (Method::PUT, "/api/dubbing/series-policies/tmdb:tv:12225"),
        (Method::DELETE, "/api/dubbing/series-policies/tmdb:tv:12225"),
    ] {
        let body = (method == Method::PUT).then(|| json!({}));
        let (st, _) = send(&state, method, path, None, body).await;
        assert_eq!(st, StatusCode::UNAUTHORIZED, "expected 401 for {path}");
    }

    send(
        &state,
        Method::PUT,
        "/api/dubbing/settings",
        Some(&cookie),
        Some(json!({
            "enabled": true,
            "url": "http://192.168.1.200:8787",
            "default_model": "eleven_v3",
            "default_target_language": "vi",
            "default_mix_mode": "demucs",
            "default_output_mode": "new_file",
            "api_key": "k-test"
        })),
    )
    .await;

    // 2. Reject path traversal on :scope_key
    for (method, path) in [
        (Method::GET, "/api/dubbing/series-policies/..bad"),
        (Method::PUT, "/api/dubbing/series-policies/..bad"),
        (Method::DELETE, "/api/dubbing/series-policies/..bad"),
    ] {
        let body = (method == Method::PUT).then(|| json!({}));
        let (st, _) = send(&state, method, path, Some(&cookie), body).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "expected 400 for {path}");
    }

    // 3. CRUD forwarding with Cache-Control: private, no-store
    let (st, headers, bytes) = send_with_headers(
        &state,
        Method::GET,
        "/api/dubbing/series-policies",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        headers.get(header::CACHE_CONTROL).and_then(|v| v.to_str().ok()),
        Some("private, no-store")
    );
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["method"], "Get");
    assert_eq!(parsed["path"], "/api/v1/series-policies");

    let (st, bytes) = send(
        &state,
        Method::GET,
        "/api/dubbing/series-policies/tmdb:tv:12225",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["method"], "Get");
    assert_eq!(parsed["path"], "/api/v1/series-policies/tmdb:tv:12225");

    let (st, bytes) = send(
        &state,
        Method::PUT,
        "/api/dubbing/series-policies/tmdb:tv:12225",
        Some(&cookie),
        Some(json!({
            "intro_outro_policy": "skip_intro_outro",
            "intro_window": [0, 85000],
            "outro_window": [1260000, 1345000],
            "enable_segment_db_lookup": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["method"], "Put");
    assert_eq!(parsed["path"], "/api/v1/series-policies/tmdb:tv:12225");
    assert_eq!(parsed["received"]["intro_outro_policy"], "skip_intro_outro");
    assert_eq!(parsed["received"]["intro_window"], json!([0, 85000]));
    assert_eq!(parsed["received"]["outro_window"], json!([1260000, 1345000]));
    assert_eq!(parsed["received"]["enable_segment_db_lookup"], true);

    let (st, bytes) = send(
        &state,
        Method::DELETE,
        "/api/dubbing/series-policies/tmdb:tv:12225",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["method"], "Delete");
    assert_eq!(parsed["path"], "/api/v1/series-policies/tmdb:tv:12225");

    // 4. Runtime settings forwards default_intro_outro_policy & enable_segment_db_lookup
    let (st, bytes) = send(
        &state,
        Method::PUT,
        "/api/dubbing/runtime-settings",
        Some(&cookie),
        Some(json!({
            "default_intro_outro_policy": "skip_outro_only",
            "enable_segment_db_lookup": false
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["received"]["default_intro_outro_policy"], "skip_outro_only");
    assert_eq!(parsed["received"]["enable_segment_db_lookup"], false);

    // 5. Plan batch forwards V4.4 options & item-level imdb_id/intro_outro fields verbatim
    let (st, bytes) = send(
        &state,
        Method::POST,
        "/api/dubbing/batches/plan",
        Some(&cookie),
        Some(json!({
            "scope": "season",
            "client_request_id": "req-v44-intro",
            "items": [{
                "file_id": "42",
                "path": "/data/media/tv/Show/S01E01.mkv",
                "imdb_id": "tt0436992",
                "intro_outro_policy": "skip_intro_outro",
                "intro_window": [1000, 88000],
                "outro_window": [1250000, 1340000]
            }],
            "options": {
                "intro_outro_policy": "skip_outro_only",
                "enable_segment_db_lookup": true,
                "intro_window": [0, 85000],
                "outro_window": [1260000, 1345000]
            }
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["received"]["options"]["intro_outro_policy"], "skip_outro_only");
    assert_eq!(parsed["received"]["options"]["enable_segment_db_lookup"], true);
    assert_eq!(parsed["received"]["options"]["intro_window"], json!([0, 85000]));
    assert_eq!(parsed["received"]["options"]["outro_window"], json!([1260000, 1345000]));
    assert_eq!(parsed["received"]["items"][0]["imdb_id"], "tt0436992");
    assert_eq!(parsed["received"]["items"][0]["intro_outro_policy"], "skip_intro_outro");
    assert_eq!(parsed["received"]["items"][0]["intro_window"], json!([1000, 88000]));
    assert_eq!(parsed["received"]["items"][0]["outro_window"], json!([1250000, 1340000]));
}

#[tokio::test]
async fn wizard_and_options_proxy_routes_enforce_session_validate_segments_and_forward_json() {
    let (state, _client) = build_state();
    let cookie = format!("{SESSION_COOKIE}=ok");

    // 1. All 5 routes require session (401 without cookie)
    for (method, path) in [
        (Method::POST, "/api/dubbing/wizard/preflight"),
        (Method::POST, "/api/dubbing/wizard/casting"),
        (Method::POST, "/api/dubbing/wizard/infer-genre"),
        (Method::PATCH, "/api/dubbing/jobs/job_1/downstream-options"),
        (Method::PATCH, "/api/dubbing/batches/batch_1/pending-options"),
    ] {
        let (st, _) = send(&state, method, path, None, Some(json!({}))).await;
        assert_eq!(st, StatusCode::UNAUTHORIZED, "expected 401 for {path}");
    }

    send(
        &state,
        Method::PUT,
        "/api/dubbing/settings",
        Some(&cookie),
        Some(json!({
            "enabled": true,
            "url": "http://192.168.1.200:8787",
            "default_model": "eleven_v3",
            "default_target_language": "vi",
            "default_mix_mode": "demucs",
            "default_output_mode": "new_file",
            "api_key": "k-test"
        })),
    )
    .await;

    // 2. Reject invalid / traversal segments on job_id and batch_id
    for path in [
        "/api/dubbing/jobs/..bad/downstream-options",
        "/api/dubbing/batches/..bad/pending-options",
    ] {
        let (st, _) = send(&state, Method::PATCH, path, Some(&cookie), Some(json!({}))).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "expected 400 for {path}");
    }

    // 3. Forward method, exact upstream path, JSON body, and Cache-Control header
    let checks = [
        (
            Method::POST,
            "/api/dubbing/wizard/preflight",
            json!({ "scope": "episode", "items": [{ "canonical_path": "/data/media/a.mkv" }] }),
            "Post",
            "/api/v1/wizard/preflight",
        ),
        (
            Method::POST,
            "/api/dubbing/wizard/casting",
            json!({ "scope_key": "tmdb:tv:12225", "tmdb_id": 12225, "season_number": 1 }),
            "Post",
            "/api/v1/wizard/casting",
        ),
        (
            Method::POST,
            "/api/dubbing/wizard/infer-genre",
            json!({
                "title": "Sample Donghua",
                "genres": ["Animation", "Fantasy"],
                "original_language": "zh",
                "origin_country": ["CN"],
                "content_rating": "TV-14",
                "keywords": ["cultivation", "xianxia"],
                "overview": "A young cultivator ascends."
            }),
            "Post",
            "/api/v1/wizard/infer-genre",
        ),
        (
            Method::PATCH,
            "/api/dubbing/jobs/job_42/downstream-options",
            json!({
                "output_policy": {
                    "mode": "mux_in_place",
                    "auto_publish": true,
                    "export_vi_srt": true,
                    "set_vi_default_track": false,
                    "auto_refresh_jellyfin": true
                }
            }),
            "Patch",
            "/api/v1/jobs/job_42/downstream-options",
        ),
        (
            Method::PATCH,
            "/api/dubbing/batches/batch_9/pending-options",
            json!({
                "enable_asr": true,
                "intro_outro_policy": "skip_intro_outro"
            }),
            "Patch",
            "/api/v1/batches/batch_9/pending-options",
        ),
    ];

    for (method, path, payload, expected_method, expected_upstream) in checks {
        let (st, headers, bytes) =
            send_with_headers(&state, method, path, Some(&cookie), Some(payload.clone())).await;
        assert_eq!(st, StatusCode::OK, "failed {path}");
        assert_eq!(
            headers.get(header::CACHE_CONTROL).and_then(|v| v.to_str().ok()),
            Some("private, no-store"),
            "missing no-store for {path}"
        );
        let parsed: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(parsed["method"], expected_method, "method mismatch for {path}");
        assert_eq!(parsed["path"], expected_upstream, "upstream path mismatch for {path}");
        assert_eq!(parsed["received"], payload, "payload mismatch for {path}");
    }

    // 4. plan_batch preserves explicit output_policy fields
    let (st, bytes) = send(
        &state,
        Method::POST,
        "/api/dubbing/batches/plan",
        Some(&cookie),
        Some(json!({
            "scope": "episode",
            "client_request_id": "req-explicit-policy",
            "items": [],
            "options": {
                "output_policy": {
                    "mode": "mux_in_place",
                    "auto_publish": true,
                    "export_vi_srt": true,
                    "set_vi_default_track": true,
                    "auto_refresh_jellyfin": false
                }
            }
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    let policy = &parsed["received"]["options"]["output_policy"];
    assert_eq!(policy["mode"], "mux_in_place");
    assert_eq!(policy["auto_publish"], true);
    assert_eq!(policy["export_vi_srt"], true);
    assert_eq!(policy["set_vi_default_track"], true);
    assert_eq!(policy["auto_refresh_jellyfin"], false);
}

#[tokio::test]
async fn v613_provider_series_bible_and_remix_routes_enforce_session_validate_segments_and_proxy() {
    let (state, client) = build_state();
    let cookie = format!("{SESSION_COOKIE}=ok");
    let secret = "dubarr-v613-secret-token";

    // 1. All 8 routes require session (401 without cookie)
    for (method, path) in [
        (Method::GET, "/api/dubbing/providers/llm/models"),
        (Method::POST, "/api/dubbing/providers/llm/test"),
        (Method::GET, "/api/dubbing/providers/tts/models"),
        (Method::POST, "/api/dubbing/providers/tts/test"),
        (Method::GET, "/api/dubbing/series-bible/tmdb:tv:12345"),
        (Method::PUT, "/api/dubbing/series-bible/tmdb:tv:12345"),
        (
            Method::POST,
            "/api/dubbing/series-bible/tmdb:tv:12345/regenerate",
        ),
        (Method::POST, "/api/dubbing/jobs/job_1/remix"),
    ] {
        let body = (method == Method::PUT).then(|| json!({}));
        let (st, _) = send(&state, method, path, None, body).await;
        assert_eq!(st, StatusCode::UNAUTHORIZED, "expected 401 for {path}");
    }

    let (cfg_status, _) = send(
        &state,
        Method::PUT,
        "/api/dubbing/settings",
        Some(&cookie),
        Some(json!({
            "enabled": true,
            "url": "http://192.168.1.200:8787",
            "default_model": "eleven_v4",
            "default_target_language": "vi",
            "default_mix_mode": "demucs",
            "default_output_mode": "new_file",
            "api_key": secret
        })),
    )
    .await;
    assert_eq!(cfg_status, StatusCode::OK);

    // 2. Reject invalid / traversal segments on scope_key and job_id
    for (method, path) in [
        (Method::GET, "/api/dubbing/series-bible/..bad"),
        (Method::PUT, "/api/dubbing/series-bible/..bad"),
        (Method::POST, "/api/dubbing/series-bible/..bad/regenerate"),
        (Method::POST, "/api/dubbing/jobs/..bad/remix"),
    ] {
        let body = (method == Method::PUT).then(|| json!({}));
        let (st, _) = send(&state, method, path, Some(&cookie), body).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "expected 400 for {path}");
    }

    // 3. Forward method, exact upstream path, ?refresh=true, JSON body, Cache-Control, and Bearer
    let checks: Vec<(Method, &str, Option<Value>, &str, &str)> = vec![
        (
            Method::GET,
            "/api/dubbing/providers/llm/models?refresh=true",
            None,
            "Get",
            "/api/v1/providers/llm/models?refresh=true",
        ),
        (
            Method::POST,
            "/api/dubbing/providers/llm/test",
            Some(json!({ "llm_provider": "openai_compat", "llm_base_url": "http://llm.local/v1" })),
            "Post",
            "/api/v1/providers/llm/test",
        ),
        (
            Method::GET,
            "/api/dubbing/providers/tts/models?refresh=false",
            None,
            "Get",
            "/api/v1/providers/tts/models?refresh=false",
        ),
        (
            Method::POST,
            "/api/dubbing/providers/tts/test",
            Some(json!({})),
            "Post",
            "/api/v1/providers/tts/test",
        ),
        (
            Method::GET,
            "/api/dubbing/series-bible/tmdb:tv:12345",
            None,
            "Get",
            "/api/v1/series-bible/tmdb:tv:12345",
        ),
        (
            Method::PUT,
            "/api/dubbing/series-bible/tmdb:tv:12345",
            Some(json!({ "scope_level": "series", "locked_by_user": true })),
            "Put",
            "/api/v1/series-bible/tmdb:tv:12345",
        ),
        (
            Method::POST,
            "/api/dubbing/series-bible/tmdb:tv:12345/regenerate",
            Some(json!({ "force_overwrite_locked": false })),
            "Post",
            "/api/v1/series-bible/tmdb:tv:12345/regenerate",
        ),
        (
            Method::POST,
            "/api/dubbing/jobs/job_42/remix",
            None,
            "Post",
            "/api/v1/jobs/job_42/remix",
        ),
    ];

    for (method, path, payload, expected_method, expected_upstream) in checks {
        let (st, headers, bytes) =
            send_with_headers(&state, method, path, Some(&cookie), payload.clone()).await;
        assert_eq!(st, StatusCode::OK, "failed {path}");
        assert_eq!(
            headers.get(header::CACHE_CONTROL).and_then(|v| v.to_str().ok()),
            Some("private, no-store"),
            "missing no-store for {path}"
        );
        let raw = String::from_utf8(bytes).unwrap();
        assert!(!raw.contains(secret), "secret leaked in {path}");
        let parsed: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed["method"], expected_method, "method mismatch for {path}");
        assert_eq!(parsed["path"], expected_upstream, "upstream path mismatch for {path}");
        if let Some(expected_body) = payload {
            assert_eq!(parsed["received"], expected_body, "payload mismatch for {path}");
        }
        assert_eq!(client.last_bearer.lock().unwrap().as_deref(), Some(secret));
    }
}

#[tokio::test]
async fn v620_checkpoint_resume_and_reconcile_tts_routes() {
    let (state, client) = build_state();
    let cookie = format!("{SESSION_COOKIE}=ok");
    let secret = "dubarr-v620-secret-token";

    // Unauthenticated rejected
    for (method, path) in [
        (Method::POST, "/api/dubbing/jobs/job_1/retry"),
        (Method::POST, "/api/dubbing/jobs/job_1/reconcile-tts"),
    ] {
        let (st, _) = send(&state, method, path, None, None).await;
        assert_eq!(st, StatusCode::UNAUTHORIZED, "expected 401 for {path}");
    }

    send(
        &state,
        Method::PUT,
        "/api/dubbing/settings",
        Some(&cookie),
        Some(json!({
            "enabled": true,
            "url": "http://192.168.1.200:8787",
            "default_model": "eleven_v4",
            "default_target_language": "vi",
            "default_mix_mode": "broadcast_v5",
            "default_output_mode": "new_file",
            "api_key": secret
        })),
    )
    .await;

    // Invalid traversal rejected
    let (st, _) = send(
        &state,
        Method::POST,
        "/api/dubbing/jobs/..bad/reconcile-tts",
        Some(&cookie),
        Some(json!({ "resume": true, "clear_provider_hold": true })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Retry forwards JSON body strictly
    let retry_body = json!({
        "from_step": "synthesizing",
        "enable_asr": true,
        "reconcile_tts_holds": false
    });
    let (st, headers, bytes) = send_with_headers(
        &state,
        Method::POST,
        "/api/dubbing/jobs/job_1/retry",
        Some(&cookie),
        Some(retry_body.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        headers.get(header::CACHE_CONTROL).and_then(|v| v.to_str().ok()),
        Some("private, no-store")
    );
    let raw = String::from_utf8(bytes).unwrap();
    assert!(!raw.contains(secret));
    let parsed: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(parsed["method"], "Post");
    assert_eq!(parsed["path"], "/api/v1/jobs/job_1/retry");
    assert_eq!(parsed["received"], retry_body);
    assert_eq!(client.last_bearer.lock().unwrap().as_deref(), Some(secret));

    // Retry preserves query-param compatibility (?from_step=...&enable_asr=...)
    let (st, bytes) = send(
        &state,
        Method::POST,
        "/api/dubbing/jobs/job_1/retry?from_step=transcribing&enable_asr=true",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["method"], "Post");
    assert_eq!(
        parsed["path"],
        "/api/v1/jobs/job_1/retry?from_step=transcribing&enable_asr=true"
    );
    assert!(parsed["received"].is_null());

    // Reconcile TTS forwards JSON body strictly
    let reconcile_body = json!({
        "resume": true,
        "clear_provider_hold": true
    });
    let (st, headers, bytes) = send_with_headers(
        &state,
        Method::POST,
        "/api/dubbing/jobs/job_1/reconcile-tts",
        Some(&cookie),
        Some(reconcile_body.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        headers.get(header::CACHE_CONTROL).and_then(|v| v.to_str().ok()),
        Some("private, no-store")
    );
    let raw = String::from_utf8(bytes).unwrap();
    assert!(!raw.contains(secret));
    let parsed: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(parsed["method"], "Post");
    assert_eq!(parsed["path"], "/api/v1/jobs/job_1/reconcile-tts");
    assert_eq!(parsed["received"], reconcile_body);
    assert_eq!(client.last_bearer.lock().unwrap().as_deref(), Some(secret));

    // Verify GET jobs/batches routes remain pass-through for v6.2.0 fields
    for (path, expected_upstream) in [
        ("/api/dubbing/jobs", "/api/v1/jobs"),
        ("/api/dubbing/jobs/job_1", "/api/v1/jobs/job_1"),
        ("/api/dubbing/batches", "/api/v1/batches"),
        ("/api/dubbing/batches/b_1", "/api/v1/batches/b_1"),
    ] {
        let (st, bytes) = send(&state, Method::GET, path, Some(&cookie), None).await;
        assert_eq!(st, StatusCode::OK, "failed {path}");
        let parsed: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(parsed["method"], "Get");
        assert_eq!(parsed["path"], expected_upstream);
    }
}

#[tokio::test]
async fn dubarr_v63_pause_resume_and_bulk_queue_endpoints_proxy_correctly() {
    let (state, client) = build_state();
    let cookie = format!("{SESSION_COOKIE}=ok");
    let secret = "sk-v63-test-secret";
    state
        .dubbing()
        .unwrap()
        .update_config(flasharr_core::app::dubbing::UpdateDubbingConfig {
            enabled: true,
            url: "http://127.0.0.1:8787".to_owned(),
            api_key: Some(secret.to_owned()),
            ..Default::default()
        })
        .await
        .unwrap();

    // Pause/resume single job and batch
    for (local, upstream) in [
        ("/api/dubbing/jobs/job_42/pause", "/api/v1/jobs/job_42/pause"),
        ("/api/dubbing/jobs/job_42/resume", "/api/v1/jobs/job_42/resume"),
        ("/api/dubbing/batches/batch_9/pause", "/api/v1/batches/batch_9/pause"),
        ("/api/dubbing/batches/batch_9/resume", "/api/v1/batches/batch_9/resume"),
    ] {
        let (st, headers, bytes) =
            send_with_headers(&state, Method::POST, local, Some(&cookie), None).await;
        assert_eq!(st, StatusCode::OK, "expected 200 for {local}");
        assert_eq!(
            headers.get(header::CACHE_CONTROL).and_then(|v| v.to_str().ok()),
            Some("private, no-store")
        );
        let raw = String::from_utf8(bytes).unwrap();
        assert!(!raw.contains(secret));
        let parsed: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed["method"], "Post");
        assert_eq!(parsed["path"], upstream);
        assert_eq!(client.last_bearer.lock().unwrap().as_deref(), Some(secret));
    }

    // Invalid path segment rejected with 400
    let (st, _) = send(
        &state,
        Method::POST,
        "/api/dubbing/jobs/bad%2Fseg/pause",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Bulk queue forwards valid action + job_ids/batch_ids
    let bulk_body = json!({
        "action": "pause",
        "job_ids": ["j1", "j2"],
        "batch_ids": ["b1"]
    });
    let (st, headers, bytes) = send_with_headers(
        &state,
        Method::POST,
        "/api/dubbing/queue/bulk",
        Some(&cookie),
        Some(bulk_body.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        headers.get(header::CACHE_CONTROL).and_then(|v| v.to_str().ok()),
        Some("private, no-store")
    );
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["method"], "Post");
    assert_eq!(parsed["path"], "/api/v1/queue/bulk");
    assert_eq!(parsed["received"], bulk_body);

    // Clean completed without ids
    let clean_body = json!({ "action": "clean_completed" });
    let (st, bytes) = send(
        &state,
        Method::POST,
        "/api/dubbing/queue/bulk",
        Some(&cookie),
        Some(clean_body.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["received"], clean_body);

    // Invalid bulk action rejected with 400/422
    let (st, _) = send(
        &state,
        Method::POST,
        "/api/dubbing/queue/bulk",
        Some(&cookie),
        Some(json!({ "action": "nuke_everything" })),
    )
    .await;
    assert!(
        st == StatusCode::BAD_REQUEST || st == StatusCode::UNPROCESSABLE_ENTITY,
        "unexpected status {st}"
    );
}

#[test]
fn dubbing_job_status_v63_classification_and_telemetry_parse() {
    use flasharr_core::app::dubbing::{DubbingJobStatus, DubbingLanesTelemetry};

    for s in [
        "queued_gpu",
        "queued_cpu_dsp",
        "queued_llm",
        "queued_tts",
        "queued_mix",
        "queued_publish",
    ] {
        let st = DubbingJobStatus::from_str_lossy(s);
        assert!(st.is_waiting(), "{s} should be waiting");
        assert!(st.is_pausable(), "{s} should be pausable");
        assert!(!st.is_active() && !st.is_held() && !st.is_terminal());
        assert!(st.pool_hint().is_some());
    }

    let held = DubbingJobStatus::from_str_lossy("held");
    assert!(held.is_held());
    assert!(held.is_resumable());
    assert!(!held.is_action_needed());
    assert!(!held.is_terminal());

    let raw = json!({
        "mode": "pipeline_overlap",
        "pools": {
            "gpu_vram": {
                "name": "gpu_vram",
                "base_max_units": 1,
                "dynamic_max_units": 1,
                "reserved_units": 1,
                "vip_waiters": 0,
                "active_count": 1,
                "active_leases": [{"job_id": "j1"}]
            },
            "cpu_dsp": {
                "name": "cpu_dsp",
                "base_max_units": 3,
                "dynamic_max_units": 2,
                "reserved_units": 2,
                "vip_waiters": 1,
                "active_count": 1,
                "active_leases": []
            }
        },
        "resource_governor": {
            "zone": "YELLOW",
            "signals": {
                "active_nonreclaimable_mb": 4200.5,
                "file_cache_mb": 1800.2,
                "memory_high_mb": 12288.0,
                "memory_max_mb": 14336.0,
                "cpu_some_avg10": 14.3,
                "vram_free_mb": 9800.0,
                "ssd_free_gb": 85.4
            }
        },
        "wip_ledger": {
            "wip_jobs": 6,
            "active_mix_jobs": 1,
            "queued_by_status": { "queued_gpu": 3, "queued_tts": 2 }
        }
    });
    let parsed: DubbingLanesTelemetry = serde_json::from_value(raw).unwrap();
    assert_eq!(parsed.pools["cpu_dsp"].dynamic_max_units, 2);
    assert_eq!(parsed.pools["cpu_dsp"].base_max_units, 3);
    assert_eq!(parsed.resource_governor.as_ref().unwrap().zone, "YELLOW");
    assert_eq!(parsed.wip_ledger.as_ref().unwrap().wip_jobs, 6);
}

#[tokio::test]
async fn v71_unified_titles_and_multitag_voices_proxy() {
    use flasharr_core::app::dubbing::canonical_scope_key;

    assert_eq!(
        canonical_scope_key("series", Some(9001)).as_deref(),
        Some("tmdb:tv:9001")
    );
    assert_eq!(
        canonical_scope_key("season", Some(9001)).as_deref(),
        Some("tmdb:tv:9001")
    );
    assert_eq!(
        canonical_scope_key("episode", Some(9001)).as_deref(),
        Some("tmdb:tv:9001")
    );
    assert_eq!(
        canonical_scope_key("movie", Some(603)).as_deref(),
        Some("tmdb:movie:603")
    );
    assert_eq!(canonical_scope_key("movie", Some(0)), None);
    assert_eq!(canonical_scope_key("collection", Some(10)), None);

    let (state, client) = build_state();
    let cookie = format!("{SESSION_COOKIE}=ok");
    let secret = "dubarr-v71-secret-token";

    // 1. All 4 unified titles routes require session
    for (method, path, body) in [
        (Method::GET, "/api/dubbing/titles", None),
        (
            Method::POST,
            "/api/dubbing/titles/initialize",
            Some(json!({ "tmdb_id": 9001, "media_type": "tv", "title": "Starlight" })),
        ),
        (Method::GET, "/api/dubbing/titles/tmdb:tv:9001", None),
        (
            Method::PUT,
            "/api/dubbing/titles/tmdb:tv:9001",
            Some(json!({ "title": "Starlight" })),
        ),
    ] {
        let (st, _) = send(&state, method, path, None, body).await;
        assert_eq!(st, StatusCode::UNAUTHORIZED, "expected 401 for {path}");
    }

    let (cfg_status, _) = send(
        &state,
        Method::PUT,
        "/api/dubbing/settings",
        Some(&cookie),
        Some(json!({
            "enabled": true,
            "url": "http://192.168.1.200:8787",
            "default_model": "eleven_v4",
            "default_target_language": "vi",
            "default_mix_mode": "demucs",
            "default_output_mode": "new_file",
            "api_key": secret
        })),
    )
    .await;
    assert_eq!(cfg_status, StatusCode::OK);

    // 2. Traversal rejection on scope_key
    for method in [Method::GET, Method::PUT] {
        let body = (method == Method::PUT).then(|| json!({}));
        let (st, _) = send(
            &state,
            method,
            "/api/dubbing/titles/..bad",
            Some(&cookie),
            body,
        )
        .await;
        assert_eq!(st, StatusCode::BAD_REQUEST);
    }

    // 3. Forward titles routes & multi-tag voice filters
    let (st, _, bytes) = send_with_headers(
        &state,
        Method::GET,
        "/api/dubbing/titles?q=starlight&media_type=tv",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["method"], "Get");
    assert_eq!(parsed["path"], "/api/v1/titles?q=starlight&media_type=tv");
    assert_eq!(client.last_bearer.lock().unwrap().as_deref(), Some(secret));

    let (st, _, bytes) = send_with_headers(
        &state,
        Method::POST,
        "/api/dubbing/titles/initialize",
        Some(&cookie),
        Some(json!({ "tmdb_id": 9001, "media_type": "tv", "title": "Starlight" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["method"], "Post");
    assert_eq!(parsed["path"], "/api/v1/titles/initialize");
    assert_eq!(parsed["received"]["scope_key"], json!("tmdb:tv:9001"));

    let (st, _, bytes) = send_with_headers(
        &state,
        Method::GET,
        "/api/dubbing/titles/tmdb:tv:9001",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["method"], "Get");
    assert_eq!(parsed["path"], "/api/v1/titles/tmdb:tv:9001");

    let (st, _, bytes) = send_with_headers(
        &state,
        Method::PUT,
        "/api/dubbing/titles/tmdb:tv:9001",
        Some(&cookie),
        Some(json!({ "title": "Học Viện Ánh Sao" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["method"], "Put");
    assert_eq!(parsed["path"], "/api/v1/titles/tmdb:tv:9001");

    let (st, _, bytes) = send_with_headers(
        &state,
        Method::GET,
        "/api/dubbing/voices?gender=female&age=young&accent=southern&style=Warm&q=linh&language=vi",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    let voices_path = parsed["path"].as_str().unwrap();
    for needle in [
        "gender=female",
        "age=young",
        "accent=southern",
        "style=Warm",
        "q=linh",
        "language=vi",
    ] {
        assert!(
            voices_path.contains(needle),
            "missing {needle} in {voices_path}"
        );
    }
}

#[tokio::test]
async fn v80_queue_reorder_proxies_and_validates_ids() {
    let (state, client) = build_state();
    let cookie = format!("{SESSION_COOKIE}=ok");
    let secret = "v80-reorder-secret";

    // Both reorder routes require session
    for (path, body) in [
        (
            "/api/dubbing/batches/reorder",
            json!({ "batch_ids": ["b1"] }),
        ),
        (
            "/api/dubbing/batches/b1/jobs/reorder",
            json!({ "job_ids": ["j1"] }),
        ),
    ] {
        let (st, _) = send(&state, Method::POST, path, None, Some(body)).await;
        assert_eq!(st, StatusCode::UNAUTHORIZED, "expected 401 for {path}");
    }

    let (cfg_status, _) = send(
        &state,
        Method::PUT,
        "/api/dubbing/settings",
        Some(&cookie),
        Some(json!({
            "enabled": true,
            "url": "http://192.168.1.200:8787",
            "default_model": "eleven_v4",
            "default_target_language": "vi",
            "default_mix_mode": "demucs",
            "default_output_mode": "new_file",
            "api_key": secret
        })),
    )
    .await;
    assert_eq!(cfg_status, StatusCode::OK);

    // Reject missing array or invalid traversal IDs
    let (st, _) = send(
        &state,
        Method::POST,
        "/api/dubbing/batches/reorder",
        Some(&cookie),
        Some(json!({ "batch_ids": ["b1", "../evil"] })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let (st, _) = send(
        &state,
        Method::POST,
        "/api/dubbing/batches/b1/jobs/reorder",
        Some(&cookie),
        Some(json!({ "job_ids": "not-an-array" })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Forward valid batch reorder
    let (st, _, bytes) = send_with_headers(
        &state,
        Method::POST,
        "/api/dubbing/batches/reorder",
        Some(&cookie),
        Some(json!({ "batch_ids": ["b3", "b1", "b2"] })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["method"], "Post");
    assert_eq!(parsed["path"], "/api/v1/batches/reorder");
    assert_eq!(parsed["received"]["batch_ids"], json!(["b3", "b1", "b2"]));
    assert_eq!(client.last_bearer.lock().unwrap().as_deref(), Some(secret));

    // Forward valid child job reorder
    let (st, _, bytes) = send_with_headers(
        &state,
        Method::POST,
        "/api/dubbing/batches/b1/jobs/reorder",
        Some(&cookie),
        Some(json!({ "job_ids": ["j3", "j1", "j2"] })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["method"], "Post");
    assert_eq!(parsed["path"], "/api/v1/batches/b1/jobs/reorder");
    assert_eq!(parsed["received"]["job_ids"], json!(["j3", "j1", "j2"]));
}

#[tokio::test]
async fn v82_title_subtitle_archive_evolve_approve_and_generate_routes_proxy_correctly() {
    let (state, client) = build_state();
    let cookie = format!("{SESSION_COOKIE}=ok");
    let secret = "dubarr-v82-secret-token";

    let (cfg_status, _) = send(
        &state,
        Method::PUT,
        "/api/dubbing/settings",
        Some(&cookie),
        Some(json!({
            "enabled": true,
            "url": "http://192.168.1.200:8787",
            "api_key": secret
        })),
    )
    .await;
    assert_eq!(cfg_status, StatusCode::OK);

    // 1. POST /api/dubbing/titles/:scope_key/evolve
    let (st, _, bytes) = send_with_headers(
        &state,
        Method::POST,
        "/api/dubbing/titles/tmdb:tv:42/evolve",
        Some(&cookie),
        Some(json!({ "use_flasharr": true, "max_episodes": 12 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["method"], "Post");
    assert_eq!(parsed["path"], "/api/v1/titles/tmdb:tv:42/evolve");
    assert_eq!(parsed["received"]["max_episodes"], 12);

    // 2. GET /api/dubbing/titles/:scope_key/subtitles?lang=vi&origin=dub_generated
    let (st, _, bytes) = send_with_headers(
        &state,
        Method::GET,
        "/api/dubbing/titles/tmdb:tv:42/subtitles?lang=vi&origin=dub_generated",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["method"], "Get");
    assert_eq!(
        parsed["path"],
        "/api/v1/titles/tmdb:tv:42/subtitles?lang=vi&origin=dub_generated"
    );

    // 3. PATCH /api/dubbing/titles/:scope_key/subtitles/:entry_id/approve
    let (st, _, bytes) = send_with_headers(
        &state,
        Method::PATCH,
        "/api/dubbing/titles/tmdb:tv:42/subtitles/7/approve",
        Some(&cookie),
        Some(json!({ "approved": true, "evolve_now": false })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["method"], "Patch");
    assert_eq!(
        parsed["path"],
        "/api/v1/titles/tmdb:tv:42/subtitles/7/approve"
    );
    assert_eq!(parsed["received"]["approved"], true);

    // 4. POST /api/dubbing/subtitles/generate
    let (st, _, bytes) = send_with_headers(
        &state,
        Method::POST,
        "/api/dubbing/subtitles/generate",
        Some(&cookie),
        Some(json!({ "canonical_path": "/media/tv/show/S01E07.mkv", "target_lang": "vi", "mode": "auto" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["method"], "Post");
    assert_eq!(parsed["path"], "/api/v1/subtitles/generate");

    // 5. GET /api/dubbing/jobs/:job_id/subtitles/vi.srt -> 200 & 404 passthrough
    let (st, headers, bytes) = send_with_headers(
        &state,
        Method::GET,
        "/api/dubbing/jobs/job-77/subtitles/vi.srt",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .starts_with("application/x-subrip"));
    assert!(std::str::from_utf8(&bytes).unwrap().contains("Xin chao"));

    *client.next_status.lock().unwrap() = 404;
    let (st, _, _) = send_with_headers(
        &state,
        Method::GET,
        "/api/dubbing/jobs/job-missing/subtitles/vi.srt",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    assert_eq!(client.last_bearer.lock().unwrap().as_deref(), Some(secret));
}
