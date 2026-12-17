//! Integration tests for HolyArrs P0 endpoints (`ADR-0020`):
//! - `GET /api/system/doctor` (P0.4)
//! - `GET /api/arr/config/trash-guides/presets` & `POST /api/arr/config/quality-profiles/:id/trash-sync` (P0.3)
//! - `GET /api/arr/lists` CRUD (P0.5)
//! - `GET /api/discovery/calendar/feed-token` & `GET /api/discovery/calendar.ics` scoped HMAC auth boundary (P0.5)

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::{
    body::{to_bytes, Body},
    http::{header, Method, Request, StatusCode},
};
use flasharr_server::{bootstrap::wiring::build, config::ServerConfig};
use serde_json::{json, Value};
use tower::ServiceExt;

async fn boot_test_app() -> (tempfile::TempDir, axum::Router, String) {
    let dir = tempfile::tempdir().unwrap();
    let dl = dir.path().join("downloads");
    let movies = dir.path().join("movies");
    let series = dir.path().join("tv");
    std::fs::create_dir_all(&dl).unwrap();
    std::fs::create_dir_all(&movies).unwrap();
    std::fs::create_dir_all(&series).unwrap();

    let cfg = ServerConfig {
        port: 0,
        data_dir: dir.path().to_path_buf(),
        static_dir: dir.path().join("static"),
        cors_origins: Vec::new(),
        trusted_proxies: Vec::new(),
        cookie_secure: false,
        proxy_auth: Default::default(),
    };
    let app = build(&cfg).await.unwrap();
    let router = app.router;

    // First-run setup creates admin session cookie.
    let setup_req = Request::builder()
        .method(Method::POST)
        .uri("/api/setup")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({ "username": "admin", "password": "CorrectHorseBatteryStaple99!" }).to_string(),
        ))
        .unwrap();
    let setup_resp = router.clone().oneshot(setup_req).await.unwrap();
    assert_eq!(setup_resp.status(), StatusCode::OK);
    let set_cookie = setup_resp
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();

    // Configure local writable roots so System Doctor inspects real temp directories.
    let put_dl = Request::builder()
        .method(Method::PUT)
        .uri("/api/settings/downloads")
        .header(header::COOKIE, &set_cookie)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({
                "download_root": dl.to_string_lossy(),
                "max_concurrent": 3,
                "speed_limit_kib": null,
                "segments_per_file": 4,
                "max_reassign_kib": 512,
                "auto_speed_up": false,
                "seed_ratio_limit": 1.5,
                "seed_time_minutes": 120,
                "cleanup_staging_on_seed_stop": true
            })
            .to_string(),
        ))
        .unwrap();
    let dl_resp = router.clone().oneshot(put_dl).await.unwrap();
    assert_eq!(dl_resp.status(), StatusCode::OK);

    let put_lib = Request::builder()
        .method(Method::PUT)
        .uri("/api/settings/library")
        .header(header::COOKIE, &set_cookie)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({
                "movies_root": movies.to_string_lossy(),
                "series_root": series.to_string_lossy(),
                "link_kind": "hardlink"
            })
            .to_string(),
        ))
        .unwrap();
    let lib_resp = router.clone().oneshot(put_lib).await.unwrap();
    assert_eq!(lib_resp.status(), StatusCode::OK);

    (dir, router, set_cookie)
}

async fn authed_json(
    router: &axum::Router,
    cookie: &str,
    method: Method,
    uri: &str,
    payload: Option<Value>,
) -> (StatusCode, Value) {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::COOKIE, cookie)
        .header(header::CONTENT_TYPE, "application/json")
        .body(payload.map_or_else(Body::empty, |v| Body::from(v.to_string())))
        .unwrap();
    let resp = router.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let val = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, val)
}

#[tokio::test]
async fn system_doctor_trash_sync_outside_lists_and_scoped_calendar_ics_work_end_to_end() {
    let (_dir, router, cookie) = boot_test_app().await;

    // 1) System Doctor reports hardlink topology OK (shared tempdir st_dev) and writable roots.
    let (doc_status, doc) =
        authed_json(&router, &cookie, Method::GET, "/api/system/doctor", None).await;
    assert_eq!(doc_status, StatusCode::OK);
    let checks = doc["checks"].as_array().unwrap();
    assert!(checks
        .iter()
        .any(|c| c["id"] == "hardlink-topology" && c["status"] == "OK"));
    assert!(checks
        .iter()
        .any(|c| c["id"] == "sqlite-wal-fs" && c["status"] == "OK"));
    assert!(checks
        .iter()
        .any(|c| c["id"] == "bt-staging-hygiene" && c["status"] == "OK"));

    // 2) TRaSH Guides presets list & 1-click sync into seeded quality profile #1.
    let (presets_st, presets) = authed_json(
        &router,
        &cookie,
        Method::GET,
        "/api/arr/config/trash-guides/presets",
        None,
    )
    .await;
    assert_eq!(presets_st, StatusCode::OK);
    assert!(presets.as_array().unwrap().len() >= 4);

    let (sync_st, synced) = authed_json(
        &router,
        &cookie,
        Method::POST,
        "/api/arr/config/quality-profiles/1/trash-sync",
        Some(json!({ "pack_id": "hd-bluray-web" })),
    )
    .await;
    assert_eq!(sync_st, StatusCode::OK);
    assert!(synced["applied_rules"].as_u64().unwrap() >= 5);
    assert!(!synced["profile"]["custom_formats"]
        .as_array()
        .unwrap()
        .is_empty());

    // 3) Outside Watchlists CRUD round-trip.
    let (create_st, created_list) = authed_json(
        &router,
        &cookie,
        Method::POST,
        "/api/arr/lists",
        Some(json!({
            "name": "Trakt Sci-Fi Watchlist",
            "kind": "trakt_list",
            "list_ref": "demo/watchlist",
            "media_kind": "movie",
            "root_folder_id": 1,
            "quality_profile_id": 1,
            "monitor_scope": "all",
            "search_on_add": true,
            "sync_interval_hours": 12,
            "enabled": true
        })),
    )
    .await;
    assert_eq!(create_st, StatusCode::CREATED);
    let list_id = created_list["id"].as_i64().unwrap();

    let (list_st, lists) = authed_json(&router, &cookie, Method::GET, "/api/arr/lists", None).await;
    assert_eq!(list_st, StatusCode::OK);
    assert_eq!(lists.as_array().unwrap().len(), 1);

    let (del_st, _) = authed_json(
        &router,
        &cookie,
        Method::DELETE,
        &format!("/api/arr/lists/{list_id}"),
        None,
    )
    .await;
    assert_eq!(del_st, StatusCode::NO_CONTENT);

    // 4) Calendar .ics feed enforces scoped HMAC token boundary:
    //    - Unauthenticated without token -> 401
    //    - Unauthenticated with wrong token -> 401
    //    - Unauthenticated with valid scoped token -> 200 text/calendar VCALENDAR
    //    - Valid calendar token sent to /api/system/doctor -> 401 (strictly path-scoped!)
    let unauth_ics = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/discovery/calendar.ics")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth_ics.status(), StatusCode::UNAUTHORIZED);

    let bad_tok_ics = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/discovery/calendar.ics?token=invalid_token_value")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_tok_ics.status(), StatusCode::UNAUTHORIZED);

    let (tok_st, tok_body) = authed_json(
        &router,
        &cookie,
        Method::GET,
        "/api/discovery/calendar/feed-token",
        None,
    )
    .await;
    assert_eq!(tok_st, StatusCode::OK);
    let ics_path = tok_body["ics_path"].as_str().unwrap();
    let cal_token = tok_body["token"].as_str().unwrap();

    let valid_ics = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(ics_path)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(valid_ics.status(), StatusCode::OK);
    assert!(valid_ics
        .headers()
        .get(header::CONTENT_TYPE)
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("text/calendar"));
    let ics_text = String::from_utf8(
        to_bytes(valid_ics.into_body(), 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(ics_text.contains("BEGIN:VCALENDAR"));
    assert!(ics_text.contains("END:VCALENDAR"));

    // Scoped calendar token MUST NOT authenticate any other endpoint!
    let cross_route = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/system/doctor?token={cal_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cross_route.status(), StatusCode::UNAUTHORIZED);
}
