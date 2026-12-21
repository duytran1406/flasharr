//! Unit and local `axum` fake-server contract tests for Jellyfin & Emby
//! targeted non-destructive media refresh (`KR3.4`).

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
};

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use flasharr_core::{
    app::{plugins::InstanceConfig, registry::Registry},
    domain::ErrorClass,
    ports::{PluginInstanceRecord, PluginInstanceRepo, Secret, SecretStore},
    testing::{InMemoryPluginInstanceRepo, InMemorySecretStore},
};
use serde_json::{json, Value};

use super::*;

const VALID_TOKEN: &str = "jf-secret-token-99887766";
const BAD_TOKEN: &str = "leaked-wrong-secret-token-112233";

#[derive(Clone, Debug)]
struct RecordedItemRefresh {
    item_id: String,
    query: HashMap<String, String>,
}

#[derive(Clone, Default)]
struct FakeServerState {
    expected_token: String,
    server_name: String,
    version: String,
    media_updated_status: Option<StatusCode>,
    recorded_updates: Arc<Mutex<Vec<Value>>>,
    recorded_item_refreshes: Arc<Mutex<Vec<RecordedItemRefresh>>>,
    refresh_calls: Arc<AtomicUsize>,
    media_updated_calls: Arc<AtomicUsize>,
}

impl FakeServerState {
    fn new(server_name: &str, version: &str) -> Self {
        Self {
            expected_token: VALID_TOKEN.to_owned(),
            server_name: server_name.to_owned(),
            version: version.to_owned(),
            media_updated_status: None,
            recorded_updates: Arc::new(Mutex::new(Vec::new())),
            recorded_item_refreshes: Arc::new(Mutex::new(Vec::new())),
            refresh_calls: Arc::new(AtomicUsize::new(0)),
            media_updated_calls: Arc::new(AtomicUsize::new(0)),
        }
    }
}

fn reject_bad_token(headers: &HeaderMap, expected: &str) -> Option<Response> {
    if let Some(auth) = headers.get("Authorization") {
        assert!(!headers.contains_key(EMBY_TOKEN_HEADER));
        if auth == format!(r#"MediaBrowser Token="{expected}""#).as_str() {
            return None;
        }
        return Some(StatusCode::UNAUTHORIZED.into_response());
    }
    let provided = headers
        .get(EMBY_TOKEN_HEADER)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if provided == expected {
        None
    } else {
        // Deliberately echo `provided` in body to verify client error messages redact it.
        Some(
            (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": format!("invalid token {provided}") })),
            )
                .into_response(),
        )
    }
}

async fn handle_system_info(State(state): State<FakeServerState>, headers: HeaderMap) -> Response {
    if let Some(resp) = reject_bad_token(&headers, &state.expected_token) {
        return resp;
    }
    Json(json!({
        "ServerName": state.server_name,
        "Version": state.version,
        "ProductName": "Jellyfin Server",
        "Id": "srv-homelab-01",
        "OperatingSystem": "Linux"
    }))
    .into_response()
}

async fn handle_media_updated(
    State(state): State<FakeServerState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    state.media_updated_calls.fetch_add(1, Ordering::SeqCst);
    if let Some(resp) = reject_bad_token(&headers, &state.expected_token) {
        return resp;
    }
    if let Some(forced) = state.media_updated_status {
        return forced.into_response();
    }
    state.recorded_updates.lock().unwrap().push(body);
    StatusCode::NO_CONTENT.into_response()
}

async fn handle_library_refresh(
    State(state): State<FakeServerState>,
    headers: HeaderMap,
) -> Response {
    state.refresh_calls.fetch_add(1, Ordering::SeqCst);
    if let Some(resp) = reject_bad_token(&headers, &state.expected_token) {
        return resp;
    }
    StatusCode::NO_CONTENT.into_response()
}

async fn handle_item_refresh(
    State(state): State<FakeServerState>,
    headers: HeaderMap,
    Path(item_id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    if let Some(resp) = reject_bad_token(&headers, &state.expected_token) {
        return resp;
    }
    state
        .recorded_item_refreshes
        .lock()
        .unwrap()
        .push(RecordedItemRefresh { item_id, query });
    StatusCode::NO_CONTENT.into_response()
}

fn build_fake_router(state: FakeServerState) -> Router {
    Router::new()
        .route("/System/Info", get(handle_system_info))
        .route("/Library/Media/Updated", post(handle_media_updated))
        .route("/Library/Refresh", post(handle_library_refresh))
        .route("/Items/:id/Refresh", post(handle_item_refresh))
        .with_state(state)
}

async fn spawn_server(router: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    format!("http://{addr}")
}

fn instance_config(
    url: &str,
    key: Option<&str>,
    from: Option<&str>,
    to: Option<&str>,
) -> InstanceConfig {
    let mut settings = serde_json::Map::new();
    settings.insert("url".to_owned(), json!(url));
    if let Some(f) = from {
        settings.insert("path_from".to_owned(), json!(f));
    }
    if let Some(t) = to {
        settings.insert("path_to".to_owned(), json!(t));
    }
    let mut secrets = HashMap::new();
    if let Some(k) = key {
        secrets.insert("api_key".to_owned(), Secret::new(k));
    }
    InstanceConfig {
        id: "ms-1".to_owned(),
        name: "Homelab Media".to_owned(),
        settings,
        secrets,
    }
}

#[test]
fn path_mapper_enforces_segment_boundaries_and_trailing_slashes() {
    for (from, to) in [
        ("/data/movies", "/media/movies"),
        ("/data/movies/", "/media/movies"),
        ("/data/movies", "/media/movies/"),
        ("/data/movies///", "/media/movies///"),
    ] {
        let mapper = PathMapper::new(from, to);
        assert_eq!(
            mapper.translate("/data/movies/Inception (2010)/Inception.mkv"),
            "/media/movies/Inception (2010)/Inception.mkv"
        );
        assert_eq!(mapper.translate("/data/movies"), "/media/movies");
        assert_eq!(mapper.translate("/data/movies/"), "/media/movies");
        // Sibling prefixes must NEVER match!
        assert_eq!(
            mapper.translate("/data/movies2/Other (2020)/Other.mkv"),
            "/data/movies2/Other (2020)/Other.mkv"
        );
        assert_eq!(
            mapper.translate("/data/movies_uhd/Dune (2021)/Dune.mkv"),
            "/data/movies_uhd/Dune (2021)/Dune.mkv"
        );
        assert_eq!(
            mapper.translate("/mnt/tv/Severance (2022)/Season 1/S01E01.mkv"),
            "/mnt/tv/Severance (2022)/Season 1/S01E01.mkv"
        );
    }
}

#[test]
fn path_mapper_handles_identity_roots_windows_targets_and_validation() {
    let identity = PathMapper::from_pair(None, None).unwrap();
    assert!(identity.is_identity());
    assert_eq!(
        identity.translate("/data/movies/A.mkv"),
        "/data/movies/A.mkv"
    );

    assert_eq!(
        PathMapper::from_pair(Some("/data"), None)
            .unwrap_err()
            .class(),
        &ErrorClass::Invalid
    );
    assert_eq!(
        PathMapper::from_pair(None, Some("/media"))
            .unwrap_err()
            .class(),
        &ErrorClass::Invalid
    );

    let from_root = PathMapper::new("/", "/host_fs/");
    assert_eq!(from_root.translate("/data/a.mkv"), "/host_fs/data/a.mkv");
    assert_eq!(from_root.translate("/"), "/host_fs");

    let to_root = PathMapper::new("/host_fs", "/");
    assert_eq!(to_root.translate("/host_fs/media/a.mkv"), "/media/a.mkv");
    assert_eq!(to_root.translate("/host_fs"), "/");

    let win = PathMapper::new("/data/movies", r"D:\Media\Movies\");
    assert_eq!(
        win.translate("/data/movies/Inception (2010)/Inception.mkv"),
        r"D:\Media\Movies\Inception (2010)\Inception.mkv"
    );
}

#[test]
fn parent_media_folder_extracts_movie_directory_without_overclimbing() {
    assert_eq!(
        parent_media_folder("/media/movies/Inception (2010)/Inception (2010).mkv"),
        "/media/movies/Inception (2010)"
    );
    assert_eq!(
        parent_media_folder("/media/movies/Mr. & Mrs. Smith (2005)/Mr. & Mrs. Smith (2005).mp4"),
        "/media/movies/Mr. & Mrs. Smith (2005)"
    );
    // Already-directory paths containing dots or year tokens must not climb to `/media/movies`.
    assert_eq!(
        parent_media_folder("/media/movies/Mr. & Mrs. Smith (2005)"),
        "/media/movies/Mr. & Mrs. Smith (2005)"
    );
    assert_eq!(
        parent_media_folder("/media/movies/Movie.2024"),
        "/media/movies/Movie.2024"
    );
    assert_eq!(
        parent_media_folder("/media/movies/Inception (2010)/"),
        "/media/movies/Inception (2010)"
    );
}

#[tokio::test]
async fn descriptors_validate_schema_and_attach_notifier_extension() {
    let all = descriptors();
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].plugin, JELLYFIN_PLUGIN);
    assert_eq!(all[0].name, "Jellyfin");
    assert_eq!(all[1].plugin, EMBY_PLUGIN);
    assert_eq!(all[1].name, "Emby");

    for desc in &all {
        assert!(desc.field("url").unwrap().required);
        let key_field = desc.field("api_key").unwrap();
        assert!(key_field.required && key_field.secret);
        assert!(!desc.field("path_from").unwrap().required);
        assert!(!desc.field("path_to").unwrap().required);

        let valid = json!({
            "url": "http://192.168.1.10:8096",
            "path_from": "/data",
            "path_to": "/media"
        });
        assert!(desc
            .validate(valid.as_object().unwrap(), &|_| true)
            .is_empty());

        let cred_url = json!({ "url": "http://admin:pw@192.168.1.10:8096" });
        assert_eq!(
            desc.validate(cred_url.as_object().unwrap(), &|_| true)
                .len(),
            1
        );

        let cfg = instance_config(
            "http://jellyfin:8096",
            Some(VALID_TOKEN),
            Some("/data"),
            Some("/media"),
        );
        let built = desc.factory.build(&cfg).unwrap();
        let notifier = extract_notifier(&built).expect("notifier extension attached");
        assert_eq!(notifier.kind().plugin_id(), desc.plugin);
        assert_eq!(notifier.path_mapper().path_from(), Some("/data"));
        assert_eq!(notifier.path_mapper().path_to(), Some("/media"));
    }

    // Also verify Registry::load_all + registered_notifiers end-to-end.
    let repo = Arc::new(InMemoryPluginInstanceRepo::new());
    let secrets = Arc::new(InMemorySecretStore::new());
    repo.upsert(&PluginInstanceRecord {
        id: "jf-home".into(),
        plugin: "jellyfin".into(),
        name: "Home Jellyfin".into(),
        enabled: true,
        settings_json: r#"{"url":"http://jellyfin:8096","path_from":"/data","path_to":"/media"}"#
            .into(),
        created_at: flasharr_core::domain::Timestamp(1),
        updated_at: flasharr_core::domain::Timestamp(1),
    })
    .await
    .unwrap();
    secrets
        .put("jf-home", "api_key", &Secret::new(VALID_TOKEN))
        .await
        .unwrap();
    let registry = Registry::new(descriptors(), repo, secrets);
    assert_eq!(registry.load_all().await.unwrap(), 1);
    assert_eq!(registered_notifiers(&registry).len(), 1);
}

#[test]
fn factory_and_client_reject_missing_secret_or_invalid_url() {
    let jf = jellyfin();
    let missing_key = instance_config("http://jellyfin:8096", None, None, None);
    let err = match jf.factory.build(&missing_key) {
        Err(e) => e,
        Ok(_) => panic!("missing api_key must fail"),
    };
    assert_eq!(err.class(), &ErrorClass::Auth);

    let blank_key = instance_config("http://jellyfin:8096", Some("   "), None, None);
    let err = match jf.factory.build(&blank_key) {
        Err(e) => e,
        Ok(_) => panic!("blank api_key must fail"),
    };
    assert_eq!(err.class(), &ErrorClass::Auth);

    for bad_url in [
        "",
        "ftp://jellyfin:8096",
        "http://user:pass@jellyfin:8096",
        "http://jellyfin:8096?api_key=leak",
        "http://jellyfin:8096#frag",
    ] {
        let err =
            JellyfinEmbyClient::jellyfin(bad_url, Secret::new(VALID_TOKEN), PathMapper::identity())
                .unwrap_err();
        assert_eq!(err.class(), &ErrorClass::Invalid, "url={bad_url}");
    }
}

#[tokio::test]
async fn system_info_and_provider_health_verify_jellyfin_authorization_and_subpath() {
    let state = FakeServerState::new("Flasharr Homelab", "10.10.3");
    let router = build_fake_router(state).layer(axum::middleware::from_fn(
        |req: axum::extract::Request, next: axum::middleware::Next| async move {
            assert!(req.headers().contains_key("Authorization"));
            next.run(req).await
        },
    ));
    let subpath_router = Router::new().nest("/jellyfin", router);
    let base = format!("{}/jellyfin", spawn_server(subpath_router).await);

    let desc = jellyfin();
    let cfg = instance_config(&base, Some(VALID_TOKEN), None, None);
    let instance = desc.factory.build(&cfg).unwrap();
    let client = extract_notifier(&instance).unwrap();

    let info = client.system_info().await.unwrap();
    assert_eq!(info.server_name, "Flasharr Homelab");
    assert_eq!(info.version, "10.10.3");
    assert_eq!(info.product_name.as_deref(), Some("Jellyfin Server"));

    let health = instance.health.check().await;
    assert!(health.healthy, "{health:?}");
    assert!(health.message.contains("Flasharr Homelab"));
    assert!(health.message.contains("10.10.3"));
    assert!(health.latency_ms.is_some());
}

#[tokio::test]
async fn notify_media_updated_handles_import_and_movie_upgrade() {
    let state = FakeServerState::new("Emby Living Room", "4.8.10.0");
    let base = spawn_server(build_fake_router(state.clone())).await;
    let client = JellyfinEmbyClient::emby(
        &base,
        Secret::new(VALID_TOKEN),
        PathMapper::new("/data/", "/media/"),
    )
    .unwrap();

    // Empty batch is a zero-network NoOp.
    assert_eq!(
        client.notify_media_updated(&[]).await.unwrap(),
        NotifyOutcome::NoOp
    );
    assert_eq!(state.media_updated_calls.load(Ordering::SeqCst), 0);

    // 1. Fresh movie + episode import.
    let imported = [
        MediaServerUpdate::movie_created("/data/movies/Inception (2010)/Inception.mkv"),
        MediaServerUpdate::series_created(
            "/data/tv/Severance (2022)/Season 1/Severance - S01E01.mkv",
        ),
    ];
    let outcome = client.notify_media_updated(&imported).await.unwrap();
    assert_eq!(outcome, NotifyOutcome::TargetedUpdated { count: 2 });

    // 2. Movie upgrade replacement: sends Deleted old path AND Created parent folder!
    let upgraded = MediaServerUpdate::movie_upgraded(
        Some("/data/movies/Inception (2010)/Inception.1080p.mkv"),
        "/data/movies/Inception (2010)/Inception.2160p.DV.mkv",
    );
    let outcome = client.notify_media_updated(&upgraded).await.unwrap();
    assert_eq!(outcome, NotifyOutcome::TargetedUpdated { count: 2 });

    assert_eq!(state.refresh_calls.load(Ordering::SeqCst), 0);
    let payloads = state.recorded_updates.lock().unwrap().clone();
    assert_eq!(payloads.len(), 2);
    assert_eq!(
        payloads[0],
        json!({
            "Updates": [
                { "Path": "/media/movies/Inception (2010)/Inception.mkv", "UpdateType": "Created" },
                { "Path": "/media/tv/Severance (2022)/Season 1/Severance - S01E01.mkv", "UpdateType": "Created" }
            ]
        })
    );
    assert_eq!(
        payloads[1],
        json!({
            "Updates": [
                { "Path": "/media/movies/Inception (2010)/Inception.1080p.mkv", "UpdateType": "Deleted" },
                { "Path": "/media/movies/Inception (2010)", "UpdateType": "Created" }
            ]
        })
    );
}

#[tokio::test]
async fn notify_media_updated_handles_in_place_upgrade_rename_and_delete() {
    let state = FakeServerState::new("Jellyfin Cinema", "10.10.3");
    let base = spawn_server(build_fake_router(state.clone())).await;
    let client = JellyfinEmbyClient::jellyfin(
        &base,
        Secret::new(VALID_TOKEN),
        PathMapper::new("/data", "/media"),
    )
    .unwrap();

    // In-place movie upgrade without separate old path still targets parent folder.
    let in_place = [MediaServerUpdate {
        path: "/data/movies/Dune (2021)/Dune (2021).mkv".to_owned(),
        update_type: MediaUpdateKind::Modified,
        is_series: false,
        is_upgrade_replacement: true,
    }];
    assert_eq!(
        client.notify_media_updated(&in_place).await.unwrap(),
        NotifyOutcome::TargetedUpdated { count: 1 }
    );

    let mut rename_and_delete = MediaServerUpdate::renamed(
        "/data/tv/Severance (2022)/Season 1/Old.mkv",
        "/data/tv/Severance (2022)/Season 1/Severance - S01E02.mkv",
        true,
    );
    rename_and_delete.push(MediaServerUpdate::movie_deleted(
        "/data/movies/Old Movie (1999)/Old Movie.mkv",
    ));
    assert_eq!(
        client
            .notify_media_updated(&rename_and_delete)
            .await
            .unwrap(),
        NotifyOutcome::TargetedUpdated { count: 3 }
    );

    let payloads = state.recorded_updates.lock().unwrap().clone();
    assert_eq!(
        payloads[0],
        json!({
            "Updates": [{ "Path": "/media/movies/Dune (2021)", "UpdateType": "Modified" }]
        })
    );
    assert_eq!(
        payloads[1],
        json!({
            "Updates": [
                { "Path": "/media/tv/Severance (2022)/Season 1/Old.mkv", "UpdateType": "Deleted" },
                { "Path": "/media/tv/Severance (2022)/Season 1/Severance - S01E02.mkv", "UpdateType": "Created" },
                { "Path": "/media/movies/Old Movie (1999)/Old Movie.mkv", "UpdateType": "Deleted" }
            ]
        })
    );
}

#[tokio::test]
async fn unauthorized_401_returns_redacted_auth_error_without_fallback() {
    let state = FakeServerState::new("Jellyfin", "10.9.11");
    let base = spawn_server(build_fake_router(state.clone())).await;

    let desc = jellyfin();
    let cfg = instance_config(&base, Some(BAD_TOKEN), None, None);
    let instance = desc.factory.build(&cfg).unwrap();
    let client = extract_notifier(&instance).unwrap();

    let err = client
        .notify_media_updated(&[MediaServerUpdate::movie_created("/movies/A.mkv")])
        .await
        .unwrap_err();
    assert_eq!(err.class(), &ErrorClass::Auth);
    assert!(!err.message().contains(BAD_TOKEN), "leaked token: {err}");
    assert_eq!(state.refresh_calls.load(Ordering::SeqCst), 0);

    let status = instance.health.check().await;
    assert!(!status.healthy);
    assert!(!status.message.contains(BAD_TOKEN));
}

#[tokio::test]
async fn fallback_library_refresh_runs_only_on_404_never_on_500() {
    let mut state_404 = FakeServerState::new("Legacy Emby", "4.7.0");
    state_404.media_updated_status = Some(StatusCode::NOT_FOUND);
    let base_404 = spawn_server(build_fake_router(state_404.clone())).await;
    let client_404 =
        JellyfinEmbyClient::emby(&base_404, Secret::new(VALID_TOKEN), PathMapper::identity())
            .unwrap();

    let outcome = client_404
        .notify_media_updated(&[MediaServerUpdate::movie_modified("/media/A.mkv")])
        .await
        .unwrap();
    assert_eq!(outcome, NotifyOutcome::FallbackLibraryRefresh);
    assert_eq!(state_404.media_updated_calls.load(Ordering::SeqCst), 1);
    assert_eq!(state_404.refresh_calls.load(Ordering::SeqCst), 1);

    // 500 Internal Server Error must fail as Transient and NOT trigger full /Library/Refresh.
    let mut state_500 = FakeServerState::new("Busy Jellyfin", "10.10.0");
    state_500.media_updated_status = Some(StatusCode::INTERNAL_SERVER_ERROR);
    let base_500 = spawn_server(build_fake_router(state_500.clone())).await;
    let client_500 =
        JellyfinEmbyClient::jellyfin(&base_500, Secret::new(VALID_TOKEN), PathMapper::identity())
            .unwrap();

    let err = client_500
        .notify_media_updated(&[MediaServerUpdate::movie_created("/media/A.mkv")])
        .await
        .unwrap_err();
    assert_eq!(err.class(), &ErrorClass::Transient);
    assert_eq!(state_500.refresh_calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn targeted_item_refresh_preserves_custom_metadata_and_guards_net_policy() {
    let state = FakeServerState::new("Jellyfin", "10.10.3");
    let base = spawn_server(build_fake_router(state.clone())).await;
    let client =
        JellyfinEmbyClient::jellyfin(&base, Secret::new(VALID_TOKEN), PathMapper::identity())
            .unwrap();

    client.refresh_item("item_abc-123").await.unwrap();
    let calls = state.recorded_item_refreshes.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].item_id, "item_abc-123");
    assert_eq!(
        calls[0].query.get("ReplaceAllMetadata").map(String::as_str),
        Some("false")
    );
    assert_eq!(
        calls[0].query.get("ReplaceAllImages").map(String::as_str),
        Some("false")
    );
    assert_eq!(
        calls[0].query.get("Recursive").map(String::as_str),
        Some("true")
    );

    // Path traversal in item_id is rejected before touching the network.
    let bad_id = client.refresh_item("../System/Shutdown").await.unwrap_err();
    assert_eq!(bad_id.class(), &ErrorClass::Invalid);

    // Strict public-IP-only policy rejects loopback/LAN targets via `common::net_guard`.
    let strict_client = client.clone().with_private_lan(false);
    let blocked = strict_client.system_info().await.unwrap_err();
    assert_eq!(blocked.class(), &ErrorClass::Invalid);

    // Cross-origin redirect is rejected even when private LAN is allowed on the configured origin.
    let redirect_router = Router::new().route(
        "/System/Info",
        get(|| async {
            (
                StatusCode::TEMPORARY_REDIRECT,
                [(
                    axum::http::header::LOCATION,
                    "https://evil.example/System/Info",
                )],
            )
        }),
    );
    let redirect_base = spawn_server(redirect_router).await;
    let redirect_client = JellyfinEmbyClient::jellyfin(
        &redirect_base,
        Secret::new(VALID_TOKEN),
        PathMapper::identity(),
    )
    .unwrap();
    let redirect_err = redirect_client.system_info().await.unwrap_err();
    assert_eq!(redirect_err.class(), &ErrorClass::Invalid);
}
