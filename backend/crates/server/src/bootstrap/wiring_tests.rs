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
        Some(SessionUser { user_id: 1 })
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
async fn sabnzbd_config_uses_current_download_root() {
    let dir = tempfile::tempdir().unwrap();
    let services = services(dir.path(), 7).await;
    let state = state(Arc::clone(&services));
    let settings =
        json!({"download_root": "/custom/downloads", "max_concurrent": 3, "speed_limit_kib": null});
    assert_eq!(
        call(
            &state,
            Method::PUT,
            "/api/settings/downloads",
            Some(settings)
        )
        .await
        .0,
        StatusCode::OK
    );
    let response = crate::emulation::sabnzbd::get_config(axum::extract::State(state))
        .await
        .unwrap()
        .0;
    assert_eq!(
        response["config"]["misc"]["complete_dir"],
        "/custom/downloads"
    );
    assert_eq!(
        response["config"]["misc"]["download_dir"],
        "/custom/downloads"
    );
}

#[tokio::test]
async fn arr_plugins_are_registered_and_secret_keys_remain_private() {
    let dir = tempfile::tempdir().unwrap();
    let services = services(dir.path(), 7).await;
    let state = state(Arc::clone(&services));
    for plugin in ["sonarr", "radarr"] {
        let body = json!({
            "plugin": plugin,
            "name": plugin,
            "enabled": true,
            "settings": { "url": "http://localhost:8989" },
            "secrets": { "api_key": TOKEN },
        });
        let (status, created) =
            call(&state, Method::POST, "/api/plugin-instances", Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        assert!(!created.to_string().contains(TOKEN));
    }
    assert_eq!(services.registry.library_managers().len(), 2);
    assert!(files_containing(dir.path(), TOKEN.as_bytes()).is_empty());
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
    assert_eq!(plugins[0]["plugin"], "demo");
    assert_eq!(plugins[0]["fields"][1]["secret"], true);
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
            "discovery",
            "torrents"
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

    // The health checks, the engine's progress ticker, settings follower and
    // BitTorrent session, the acquisition supervisor, catalog sync, and the
    // qBittorrent instance watcher.
    assert_eq!(app.supervisor.running(), 7);
    assert!(
        app.supervisor.shutdown(Duration::from_secs(5)).await,
        "every background task, the acquisition supervisor included, stops on shutdown"
    );
}
