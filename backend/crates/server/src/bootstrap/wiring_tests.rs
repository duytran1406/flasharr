//! Tests of the wiring over a real SQLite store in a temporary directory, through
//! the HTTP API where it matters.

use std::{fs, path::Path, sync::Arc, time::Duration};

use async_trait::async_trait;
use axum::{
    body::{to_bytes, Body},
    http::{header, Method, Request, StatusCode},
};
use serde_json::{json, Value};
use tower::ServiceExt;

use super::*;
use crate::http::{
    api_router,
    auth_layer::{SessionUser, SessionValidator, SESSION_COOKIE},
};

const TOKEN: &str = "Sup3r-Secret-Token-Value-4711";

struct AcceptAll;

#[async_trait]
impl SessionValidator for AcceptAll {
    async fn validate(&self, _token: &str) -> Option<SessionUser> {
        Some(SessionUser {
            user_id: 1,
            role: flasharr_core::ports::UserRole::Admin,
        })
    }
}

fn key(byte: u8) -> SecretKey {
    SecretKey::from_bytes([byte; 32])
}

async fn services(dir: &Path, key_byte: u8) -> Arc<ConfigServices> {
    Arc::new(config_services(dir, key(key_byte), true).await.unwrap())
}

fn state(services: Arc<ConfigServices>) -> AppState {
    AppState::new(Arc::new(AcceptAll), capabilities()).with_config(services)
}

async fn call(
    state: &AppState,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::COOKIE, format!("{SESSION_COOKIE}=ok"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(body.map_or_else(Body::empty, |value| Body::from(value.to_string())))
        .unwrap();
    let response = api_router(state.clone()).oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn create_demo(state: &AppState, healthy: bool) -> String {
    let body = json!({
        "plugin": "demo",
        "name": "Demo one",
        "enabled": true,
        "settings": { "healthy": healthy },
        "secrets": { "token": TOKEN },
    });
    let (status, created) = call(state, Method::POST, "/api/plugin-instances", Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    created["id"].as_str().unwrap().to_owned()
}

fn files_containing(dir: &Path, needle: &[u8]) -> Vec<String> {
    let mut hits = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            hits.extend(files_containing(&path, needle));
        } else if let Ok(bytes) = fs::read(&path) {
            if bytes.windows(needle.len()).any(|window| window == needle) {
                hits.push(path.display().to_string());
            }
        }
    }
    hits
}

#[tokio::test]
async fn external_arr_plugins_are_gone_and_all_m3_plugins_keep_secrets_private() {
    let dir = tempfile::tempdir().unwrap();
    let services = services(dir.path(), 7).await;
    let state = state(Arc::clone(&services));

    for removed in ["sonarr", "radarr"] {
        let body = json!({
            "plugin": removed,
            "name": removed,
            "enabled": true,
            "settings": { "url": "http://localhost:8989" },
            "secrets": { "api_key": TOKEN },
        });
        let (status, _) = call(&state, Method::POST, "/api/plugin-instances", Some(body)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{removed} must be deleted");
    }

    let (_, plugins) = call(&state, Method::GET, "/api/plugins", None).await;
    let registered: Vec<&str> = plugins
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["plugin"].as_str())
        .collect();
    for expected in [
        "torznab",
        "nyaa",
        "subsplease",
        "yts",
        "eztv",
        "x1337",
        "opensubtitles",
        "subdl",
        "podnapisi",
        "bazarr",
        "jellyfin",
        "emby",
        "http_host",
        "fshare",
        "prowlarr",
        "stremio",
        "tmdb",
        "torbox",
        "tvdb",
    ] {
        assert!(
            registered.contains(&expected),
            "missing plugin descriptor `{expected}` in {registered:?}"
        );
    }

    let jellyfin = json!({
        "plugin": "jellyfin",
        "name": "Local Jellyfin",
        "enabled": true,
        "settings": { "url": "http://127.0.0.1:8096" },
        "secrets": { "api_key": TOKEN },
    });
    let (status, created) = call(
        &state,
        Method::POST,
        "/api/plugin-instances",
        Some(jellyfin),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert!(!created.to_string().contains(TOKEN));
    assert!(files_containing(dir.path(), TOKEN.as_bytes()).is_empty());
}

async fn setup_built_app(dir: &Path) -> (App, String) {
    let config = ServerConfig::from_lookup(|name| {
        (name == "FLASHARR_APPDATA_DIR").then(|| dir.display().to_string())
    })
    .unwrap();
    let app = build(&config).await.unwrap();
    let setup = Request::post("/api/setup")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({ "username": "admin", "password": "a long enough test password" }).to_string(),
        ))
        .unwrap();
    let setup_resp = app.router.clone().oneshot(setup).await.unwrap();
    assert_eq!(setup_resp.status(), StatusCode::OK);
    let cookie = setup_resp.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    (app, cookie)
}

#[tokio::test]
async fn zero_config_embedded_arr_works_out_of_the_box() {
    let dir = tempfile::tempdir().unwrap();
    let movies_dir = dir.path().join("movies");
    let tv_dir = dir.path().join("tv");
    fs::create_dir_all(&movies_dir).unwrap();
    fs::create_dir_all(&tv_dir).unwrap();
    let (app, cookie) = setup_built_app(dir.path()).await;

    // Zero plugin instances configured: all library read, admin, and config endpoints answer 200.
    for path in [
        "/api/library/movies",
        "/api/library/series",
        "/api/library/calendar",
        "/api/arr/queue",
        "/api/arr/history",
        "/api/arr/blocklist",
        "/api/arr/wanted/missing",
        "/api/arr/wanted/cutoff",
        "/api/arr/status",
        "/api/arr/tasks",
        "/api/arr/config/quality-profiles?library=radarr",
        "/api/arr/config/quality-profiles?library=sonarr",
        "/api/arr/config/delay-profiles",
        "/api/arr/config/tags",
        "/api/arr/config/collections?library=radarr",
    ] {
        let req = Request::get(path)
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .unwrap();
        let resp = app.router.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "GET {path} failed");
    }

    // Saving LibrarySettings auto-seeds root folders into SqliteEmbeddedLibraryRepo.
    let put_roots = Request::put("/api/settings/library")
        .header(header::COOKIE, &cookie)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({
                "movies_root": movies_dir.display().to_string(),
                "series_root": tv_dir.display().to_string(),
                "link_kind": "hardlink"
            })
            .to_string(),
        ))
        .unwrap();
    assert_eq!(
        app.router
            .clone()
            .oneshot(put_roots)
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    tokio::time::sleep(Duration::from_millis(50)).await;

    // Adding a movie works immediately against the auto-seeded embedded root folder.
    let add_movie = Request::post("/api/library/movies")
        .header(header::COOKIE, &cookie)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({ "tmdb_id": 27205, "tags": [] }).to_string(),
        ))
        .unwrap();
    let add_resp = app.router.clone().oneshot(add_movie).await.unwrap();
    assert_eq!(add_resp.status(), StatusCode::OK);
    assert!(app.supervisor.shutdown(Duration::from_secs(5)).await);
}

#[tokio::test]
async fn direct_http_downloads_plan_out_of_the_box_while_fshare_still_requires_account() {
    let dir = tempfile::tempdir().unwrap();
    let (app, cookie) = setup_built_app(dir.path()).await;

    let direct_req = Request::post("/api/acquisitions")
        .header(header::COOKIE, &cookie)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({ "url": "https://cdn.example.invalid/Movie.2024.1080p.mkv" }).to_string(),
        ))
        .unwrap();
    let direct_resp = app.router.clone().oneshot(direct_req).await.unwrap();
    assert_eq!(direct_resp.status(), StatusCode::CREATED);

    let fshare_req = Request::post("/api/acquisitions")
        .header(header::COOKIE, &cookie)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({ "url": "https://www.fshare.vn/file/UNCONFIGURED1" }).to_string(),
        ))
        .unwrap();
    let fshare_resp = app.router.clone().oneshot(fshare_req).await.unwrap();
    assert_eq!(fshare_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    assert!(app.supervisor.shutdown(Duration::from_secs(5)).await);
}

#[tokio::test]
async fn no_secret_is_stored_in_plaintext_anywhere_in_the_data_directory() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(services(dir.path(), 7).await);
    let id = create_demo(&state, true).await;
    let general = json!({ "instance_name": "Home", "public_url": "http://flasharr:8484" });
    let (status, _) = call(&state, Method::PUT, "/api/settings/general", Some(general)).await;
    assert_eq!(status, StatusCode::OK);
    let update = json!({ "name": "Renamed", "enabled": true, "settings": { "healthy": false } });
    let path = format!("/api/plugin-instances/{id}");
    let (status, _) = call(&state, Method::PUT, &path, Some(update)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        files_containing(dir.path(), TOKEN.as_bytes()),
        Vec::<String>::new()
    );
}

#[tokio::test]
async fn instances_show_secrets_only_as_set_and_can_be_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(services(dir.path(), 7).await);
    let id = create_demo(&state, true).await;
    let (status, list) = call(&state, Method::GET, "/api/plugin-instances", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!list.to_string().contains(TOKEN));
    assert_eq!(
        list[0]["secrets"],
        json!([{ "name": "token", "set": true }])
    );
    let path = format!("/api/plugin-instances/{id}");
    let (status, _) = call(&state, Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = call(&state, Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");
}

#[tokio::test]
async fn the_status_list_reflects_scheduled_checks_and_an_instance_going_down() {
    let dir = tempfile::tempdir().unwrap();
    let services = services(dir.path(), 7).await;
    let state = state(Arc::clone(&services));
    let id = create_demo(&state, true).await;
    services.health.check_all().await;
    let (_, statuses) = call(&state, Method::GET, "/api/providers/status", None).await;
    assert_eq!(statuses[0]["instance_id"], id.as_str());
    assert_eq!(statuses[0]["last_check"]["healthy"], true);
    let update = json!({ "name": "Demo one", "enabled": true, "settings": { "healthy": false } });
    call(
        &state,
        Method::PUT,
        &format!("/api/plugin-instances/{id}"),
        Some(update),
    )
    .await;
    services.health.check_all().await;
    let (_, statuses) = call(&state, Method::GET, "/api/providers/status", None).await;
    assert_eq!(statuses[0]["last_check"]["healthy"], false);
}

#[tokio::test]
async fn settings_and_instances_survive_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    {
        let state = state(services(dir.path(), 7).await);
        create_demo(&state, true).await;
        let general = json!({ "instance_name": "Home" });
        call(&state, Method::PUT, "/api/settings/general", Some(general)).await;
    }
    let state = state(services(dir.path(), 7).await);
    let (_, general) = call(&state, Method::GET, "/api/settings/general", None).await;
    assert_eq!(general["instance_name"], "Home");
    let (_, statuses) = call(&state, Method::GET, "/api/providers/status", None).await;
    let id = statuses[0]["instance_id"].as_str().unwrap().to_owned();
    let (_, check) = call(
        &state,
        Method::POST,
        &format!("/api/plugin-instances/{id}/test"),
        None,
    )
    .await;
    assert_eq!(check["healthy"], true);
}

#[tokio::test]
async fn after_losing_the_key_an_instance_is_unhealthy_and_the_server_still_starts() {
    let dir = tempfile::tempdir().unwrap();
    create_demo(&state(services(dir.path(), 7).await), true).await;
    let services = services(dir.path(), 8).await;
    let state = state(Arc::clone(&services));
    let (_, list) = call(&state, Method::GET, "/api/plugin-instances", None).await;
    assert_eq!(list[0]["secrets"][0]["set"], false);
    services.health.check_all().await;
    let (_, statuses) = call(&state, Method::GET, "/api/providers/status", None).await;
    assert_eq!(statuses[0]["last_check"]["healthy"], false);
}

#[tokio::test]
async fn bad_settings_are_rejected_with_field_errors() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(services(dir.path(), 7).await);
    let bad = json!({ "instance_name": "", "colour": "red" });
    let (status, body) = call(&state, Method::PUT, "/api/settings/general", Some(bad)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "invalid");
    assert_eq!(body["error"]["details"]["fields"][0]["field"], "colour");
    let (status, _) = call(&state, Method::GET, "/api/settings/nope", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let missing_token = json!({ "plugin": "demo", "name": "x", "enabled": true });
    let (status, body) = call(
        &state,
        Method::POST,
        "/api/plugin-instances",
        Some(missing_token),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["details"]["fields"][0]["field"], "token");
}

#[tokio::test]
async fn plugin_types_and_unsaved_tests_are_available() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(services(dir.path(), 7).await);
    let (_, plugins) = call(&state, Method::GET, "/api/plugins", None).await;
    let demo = plugins
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["plugin"] == "demo")
        .expect("demo plugin must be registered");
    assert_eq!(demo["fields"][1]["secret"], true);
    let body = json!({ "settings": { "healthy": false }, "secrets": { "token": "t" } });
    let (status, check) = call(&state, Method::POST, "/api/plugins/demo/test", Some(body)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(check["healthy"], false);
    let (_, features) = call(&state, Method::GET, "/api/capabilities", None).await;
    assert_eq!(
        features["features"],
        json!([
            "auth",
            "settings",
            "plugins",
            "acquisitions",
            "catalog",
            "search",
            "library",
            "discovery"
        ])
    );
}

#[tokio::test]
async fn the_health_task_runs_under_the_supervisor_and_stops_on_shutdown() {
    let dir = tempfile::tempdir().unwrap();
    let services = services(dir.path(), 7).await;
    let supervisor = TaskSupervisor::new();
    start_health_checks(&supervisor, Arc::clone(&services.health));
    assert_eq!(supervisor.running(), 1);
    assert!(supervisor.shutdown(Duration::from_secs(5)).await);
}

#[tokio::test]
async fn built_app_starts_a_search_without_configured_sources() {
    let dir = tempfile::tempdir().unwrap();
    let config = ServerConfig::from_lookup(|name| {
        (name == "FLASHARR_APPDATA_DIR").then(|| dir.path().display().to_string())
    })
    .unwrap();
    let app = build(&config).await.unwrap();
    let setup = Request::post("/api/setup")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({
                "username": "admin", "password": "a long enough test password"
            })
            .to_string(),
        ))
        .unwrap();
    let response = app.router.clone().oneshot(setup).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let cookie = response.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let request = Request::post("/api/searches")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::COOKIE, cookie)
        .body(Body::from(
            json!({
                "media": { "type": "movie", "title": "Inception", "year": 2010 },
                "target": { "kind": "movie" }
            })
            .to_string(),
        ))
        .unwrap();
    let response = app.router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    let session: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(session["id"].as_str().is_some());
    assert!(app.supervisor.shutdown(Duration::from_secs(5)).await);
}

#[tokio::test]
async fn the_acquisition_supervisor_runs_under_the_task_supervisor_and_stops_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let data_dir = dir.path().display().to_string();
    let config = ServerConfig::from_lookup(|name| {
        (name == "FLASHARR_APPDATA_DIR").then(|| data_dir.clone())
    })
    .unwrap();

    let app = build(&config).await.unwrap();

    // The health checks, qBittorrent poller supervisor, the engine's progress
    // ticker, settings follower and BitTorrent session, the acquisition
    // supervisor, catalog sync, the 5 embedded-arr automation loops (gates,
    // rss, wanted, refresh, events), the Dubarr V2 SSE relay and webhook outbox.
    assert_eq!(app.supervisor.running(), 14);
    assert!(
        app.supervisor.shutdown(Duration::from_secs(5)).await,
        "every background task, the acquisition supervisor included, stops on shutdown"
    );
}

#[tokio::test]
async fn built_app_wires_m4_scheduler_subtitles_disk_scan_and_proxy_auth() {
    let dir = tempfile::tempdir().unwrap();
    let data_dir = dir.path().display().to_string();
    let config = ServerConfig::from_lookup(|name| match name {
        "FLASHARR_APPDATA_DIR" => Some(data_dir.clone()),
        "FLASHARR_AUTH_MODE" => Some("hybrid".to_owned()),
        "FLASHARR_PROXY_USER_HEADER" => Some("X-Forwarded-User".to_owned()),
        "FLASHARR_TRUSTED_PROXIES" => Some("127.0.0.1/32".to_owned()),
        _ => None,
    })
    .unwrap();
    let app = build(&config).await.unwrap();

    let setup_req = Request::post("/api/setup")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({
                "username": "admin",
                "password": "a long enough test password"
            })
            .to_string(),
        ))
        .unwrap();
    let setup_resp = app.router.clone().oneshot(setup_req).await.unwrap();
    assert_eq!(setup_resp.status(), StatusCode::OK);
    let cookie = setup_resp.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();

    let auth_cfg_req = Request::get("/api/auth/config")
        .header(header::COOKIE, &cookie)
        .body(Body::empty())
        .unwrap();
    let auth_cfg_resp = app.router.clone().oneshot(auth_cfg_req).await.unwrap();
    assert_eq!(auth_cfg_resp.status(), StatusCode::OK);
    let auth_cfg: Value =
        serde_json::from_slice(&to_bytes(auth_cfg_resp.into_body(), 65536).await.unwrap()).unwrap();
    assert_eq!(auth_cfg["auth_mode"], "hybrid");
    assert_eq!(auth_cfg["trusted_proxy_enabled"], true);

    let tasks_req = Request::get("/api/arr/tasks")
        .header(header::COOKIE, &cookie)
        .body(Body::empty())
        .unwrap();
    let tasks_resp = app.router.clone().oneshot(tasks_req).await.unwrap();
    assert_eq!(tasks_resp.status(), StatusCode::OK);
    let tasks_json: Value =
        serde_json::from_slice(&to_bytes(tasks_resp.into_body(), 65536).await.unwrap()).unwrap();
    assert_eq!(tasks_json["items"].as_array().map(Vec::len), Some(10));

    let run_req = Request::post("/api/arr/tasks/run")
        .header(header::COOKIE, &cookie)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "task_name": "rss_sync" }).to_string()))
        .unwrap();
    let run_resp = app.router.clone().oneshot(run_req).await.unwrap();
    assert_eq!(run_resp.status(), StatusCode::OK);
    let run_json: Value =
        serde_json::from_slice(&to_bytes(run_resp.into_body(), 65536).await.unwrap()).unwrap();
    let ticket_id = run_json["id"].as_str().unwrap_or_default();
    assert!(
        ticket_id.starts_with("embedded:movies:rss_sync:") && !ticket_id.contains(','),
        "expected single deduplicated global rss_sync ticket id, got: {ticket_id}"
    );

    let wanted_req = Request::post("/api/arr/tasks/run")
        .header(header::COOKIE, &cookie)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({ "task_name": "wanted_search" }).to_string(),
        ))
        .unwrap();
    let wanted_resp = app.router.clone().oneshot(wanted_req).await.unwrap();
    assert_eq!(wanted_resp.status(), StatusCode::OK);
    let wanted_json: Value =
        serde_json::from_slice(&to_bytes(wanted_resp.into_body(), 65536).await.unwrap()).unwrap();
    let wanted_ticket = wanted_json["id"].as_str().unwrap_or_default();
    assert!(
        wanted_ticket.contains("embedded:movies:wanted_search:")
            && wanted_ticket.contains("embedded:series:wanted_search:"),
        "expected per-library wanted_search tickets, got: {wanted_ticket}"
    );

    let scan_req = Request::post("/api/library/scan")
        .header(header::COOKIE, &cookie)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "kind": "all" }).to_string()))
        .unwrap();
    let scan_resp = app.router.clone().oneshot(scan_req).await.unwrap();
    assert_eq!(scan_resp.status(), StatusCode::OK);

    let sub_req = Request::get("/api/subtitles/file/999999")
        .header(header::COOKIE, &cookie)
        .body(Body::empty())
        .unwrap();
    let sub_resp = app.router.clone().oneshot(sub_req).await.unwrap();
    assert_eq!(sub_resp.status(), StatusCode::NOT_FOUND);

    assert!(app.supervisor.shutdown(Duration::from_secs(2)).await);
}

#[tokio::test]
async fn registry_torrent_locator_resolver_handles_passthrough_fallback_and_expiry() {
    let dir = tempfile::tempdir().unwrap();
    let services = services(dir.path(), 42).await;
    let resolver = RegistryTorrentLocatorResolver {
        registry: Arc::clone(&services.registry),
    };

    // Normal HTTP .torrent URLs pass through unchanged.
    let http_locator = Locator::Torrent {
        info_hash: None,
        source: TorrentSource::TorrentUrl {
            url: SensitiveUrl::new("https://tracker.example/file.torrent"),
        },
    };
    assert_eq!(
        resolver.resolve_locator(http_locator.clone()).await.unwrap(),
        http_locator
    );

    // Expired prowlarr-ref:// with known info_hash falls back to a magnet URI.
    let hash =
        flasharr_core::domain::info_hash::InfoHash::parse("6162636465666768696a6b6c6d6e6f7071727374")
            .unwrap();
    let ref_with_hash = Locator::Torrent {
        info_hash: Some(hash.clone()),
        source: TorrentSource::TorrentUrl {
            url: SensitiveUrl::new("prowlarr-ref://4fb67fd52b68987d5700195f4167156e"),
        },
    };
    match resolver.resolve_locator(ref_with_hash).await.unwrap() {
        Locator::Torrent {
            info_hash: Some(out_hash),
            source: TorrentSource::Magnet { uri },
        } => {
            assert_eq!(out_hash, hash);
            assert_eq!(
                uri.expose(),
                "magnet:?xt=urn:btih:6162636465666768696a6b6c6d6e6f7071727374"
            );
        }
        other => panic!("expected magnet fallback, got {other:?}"),
    }

    // Expired prowlarr-ref:// without info_hash returns a clean invalid error.
    let ref_no_hash = Locator::Torrent {
        info_hash: None,
        source: TorrentSource::TorrentUrl {
            url: SensitiveUrl::new("prowlarr-ref://4fb67fd52b68987d5700195f4167156e"),
        },
    };
    let err = resolver.resolve_locator(ref_no_hash).await.unwrap_err();
    assert!(err.message().contains("expired"), "unexpected error: {err}");
    assert!(!err.message().contains("prowlarr-ref://"));
}
