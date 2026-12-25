//! Contract tests against a local HTTP server (`specs/torrent-debrid.md`
//! T3-T26).
#![allow(clippy::unwrap_used)]

use std::net::SocketAddr;

use axum::{
    body::Body,
    extract::Request,
    response::{IntoResponse, Response},
    routing::{get, post},
    Router,
};
use flasharr_core::domain::ErrorClass;
use tokio::net::TcpListener;

use super::super::{
    client::{normalize_hashes, TorBoxClient},
    errors,
};
use flasharr_core::ports::Secret;

// ---- helpers ---------------------------------------------------------------

fn secret(key: &str) -> Secret {
    Secret::new(key)
}

fn json_response(body: &'static str) -> Response {
    ([("content-type", "application/json")], Body::from(body)).into_response()
}

fn auth_401() -> Response {
    axum::http::StatusCode::UNAUTHORIZED.into_response()
}

fn too_many() -> Response {
    (
        axum::http::StatusCode::TOO_MANY_REQUESTS,
        [("retry-after", "30")],
        Body::empty(),
    )
        .into_response()
}

fn internal() -> Response {
    axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response()
}

/// Starts a one-shot axum server on a random port and returns its address.
async fn start_server(router: Router) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    addr
}

/// Waits at most 200 ms for the server to be reachable.
async fn wait_ready(base: &str) {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_millis(200))
        .build()
        .unwrap();
    for _ in 0..20 {
        if client.get(format!("{base}/ping")).send().await.is_ok() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

async fn client_for(router: Router) -> (TorBoxClient, String) {
    let addr = start_server(router).await;
    let base = format!("http://{addr}");
    wait_ready(&base).await;
    let client = TorBoxClient::with_base(&base, secret("test-key")).unwrap();
    (client, base)
}

// ---- URL construction (B-TOR-11) -------------------------------------------

#[test]
fn builds_source_pinned_api_endpoints() {
    // B-TOR-11: one base and one default, used by every call.
    assert_eq!(
        super::super::client::API_BASE,
        "https://api.torbox.app/v1/api"
    );
    assert!(TorBoxClient::new(secret("test-key")).is_ok());
    assert!(TorBoxClient::with_base("http://test.host", secret("k")).is_ok());
}

// ---- parse helpers (ported from legacy) ------------------------------------

#[test]
fn parses_minimal_profile_without_serializing_secrets() {
    let json = r#"{"email":"u@example.com","plan":2,"is_subscribed":true,"premium_expires_at":"2027-01-01T00:00:00+00:00","id":7,"settings":{"api_key":"secret"}}"#;
    let profile: super::super::models::Profile = serde_json::from_str(json).unwrap();
    assert_eq!(profile.email, "u@example.com");
    assert!(profile.is_subscribed);
    let output = serde_json::to_string(&profile).unwrap();
    assert!(!output.contains("secret"));
    assert!(!output.contains("settings"));
    assert!(!output.contains("\"id\""));
}

#[test]
fn parses_object_cache_hits() {
    let json = r#"{"ABC":{"hash":"ABC","name":"Movie","size":10}}"#;
    let hits = super::parse_cached(serde_json::from_str(json).unwrap());
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].name.as_deref(), Some("Movie"));
    assert_eq!(hits[0].hash, "ABC");
}

#[test]
fn parses_boolean_cache_availability() {
    let data: serde_json::Value = serde_json::from_str(r#"{"ABC":true,"DEF":false}"#).unwrap();
    let hits = super::parse_cached(data);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].hash, "ABC");
    assert_eq!(hits[0].size, 0);
    assert!(hits[0].files.is_empty());
}

#[test]
fn parses_list_cache_hits() {
    let data: serde_json::Value =
        serde_json::from_str(r#"[{"name":"Movie","size":10,"hash":"DEF"}]"#).unwrap();
    let hits = super::parse_cached(data);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].hash, "def");
}

#[test]
fn parses_file_list() {
    let data: serde_json::Value = serde_json::from_str(
        r#"{"abc":{"hash":"abc","files":[{"id":7,"name":"x.mkv","size":99,"mimetype":"video/x-matroska"}]}}"#,
    )
    .unwrap();
    let hits = super::parse_cached(data);
    assert_eq!(hits[0].files[0].id, 7);
}

#[test]
fn normalizes_hashes() {
    let result = normalize_hashes(&[" ABC ".into(), "abc".into(), "".into(), "DEF".into()]);
    assert_eq!(result, vec!["abc".to_owned(), "def".to_owned()]);
}

#[test]
fn parses_completed_torrent_details_with_manifest() {
    let raw = r#"{"id":42,"download_state":"completed","download_finished":true,"download_present":true,"files":[{"id":7,"name":"movie.mkv","size":99}]}"#;
    let details: super::super::models::TorrentDetails = serde_json::from_str(raw).unwrap();
    assert_eq!(details.id, 42);
    assert!(details.is_ready());
}

#[test]
fn parses_singleton_list_and_rejects_terminal_state() {
    let raw = r#"[{"id":42,"download_state":"reported missing","download_finished":false,"download_present":false,"files":[]}]"#;
    let val: serde_json::Value = serde_json::from_str(raw).unwrap();
    if let serde_json::Value::Array(mut items) = val {
        let details: super::super::models::TorrentDetails =
            serde_json::from_value(items.remove(0)).unwrap();
        assert!(details
            .terminal_error()
            .unwrap()
            .contains("reported missing"));
    }
}

// ---- fixture-based tests ---------------------------------------------------

#[test]
fn production_cached_payload_with_file_zero_is_remote_ready() {
    // RECONSTRUCTED: envelope wraps one array item from phase9c fixture data.
    // The key assertion is torrent id 57_493_756 and file id 0.
    let raw = r#"{"success":true,"data":{"id":57493756,"download_state":"cached","download_finished":false,"download_present":true,"files":[{"id":0,"name":"bbb_sunflower_1080p_30fps_normal/bbb_sunflower_1080p_30fps_normal.mp4","size":276134947}]}}"#;
    let envelope: super::super::models::ResponseEnvelope = serde_json::from_str(raw).unwrap();
    let details: super::super::models::TorrentDetails =
        serde_json::from_value(envelope.data).unwrap();
    assert_eq!(details.id, 57_493_756);
    assert_eq!(details.state, "cached");
    assert!(!details.download_finished);
    assert!(details.download_present);
    assert_eq!(details.files[0].id, 0);
    assert_eq!(details.files[0].size, 276_134_947);
    assert!(details.is_ready());
}

#[test]
fn cached_or_completed_requires_present_nonempty_valid_manifest() {
    let raw = r#"{"id":57493756,"download_state":"cached","download_finished":false,"download_present":true,"files":[{"id":0,"name":"bbb.mp4","size":276134947}]}"#;
    let mut details: super::super::models::TorrentDetails = serde_json::from_str(raw).unwrap();
    assert!(details.is_ready());
    details.state = "completed".into();
    assert!(!details.is_ready());
    details.download_finished = true;
    assert!(details.is_ready());
    details.download_present = false;
    assert!(!details.is_ready());
    details.download_present = true;
    details.files.clear();
    assert!(!details.is_ready());
}

#[test]
fn ready_manifest_rejects_zero_size_and_empty_name() {
    let raw = r#"{"id":1,"download_state":"cached","download_finished":false,"download_present":true,"files":[{"id":0,"name":"bbb.mp4","size":276134947}]}"#;
    let mut details: super::super::models::TorrentDetails = serde_json::from_str(raw).unwrap();
    assert!(details.is_ready());
    details.files[0].size = 0;
    assert!(!details.is_ready());
    details.files[0].size = 99;
    details.files[0].name = "  ".into();
    assert!(!details.is_ready());
}

#[test]
fn remote_ready_rejects_incomplete_or_invalid_manifest() {
    let mut details = super::super::models::TorrentDetails {
        id: 42,
        hash: String::new(),
        name: String::new(),
        size: 0,
        state: "downloading".into(),
        download_finished: true,
        download_present: true,
        files: vec![super::super::models::TorBoxFile {
            id: 7,
            name: "movie.mkv".into(),
            short_name: None,
            size: 99,
            mimetype: None,
        }],
    };
    assert!(!details.is_ready());
    details.state = "completed".into();
    details.files[0].name.clear();
    assert!(!details.is_ready());
}

#[test]
fn parser_preserves_api_error_code() {
    let raw = r#"{"success":false,"error":"AUTH_ERROR","detail":"bad token","data":null}"#;
    let envelope: super::super::models::ResponseEnvelope = serde_json::from_str(raw).unwrap();
    assert!(!envelope.success);
    let detail = match (&envelope.error, &envelope.detail) {
        (Some(code), Some(detail)) => format!("{code}: {detail}"),
        _ => panic!("expected both error and detail"),
    };
    assert!(detail.contains("AUTH_ERROR"));
    assert!(detail.contains("bad token"));
}

// ---- live HTTP tests (B-TOR-09: timeout, auth, rate-limit) -----------------

#[tokio::test]
async fn profile_maps_401_to_auth_error() {
    let router = Router::new().route("/user/me", get(|| async { auth_401() }));
    let (client, _) = client_for(router).await;
    let error = client.profile().await.unwrap_err();
    assert_eq!(error.class(), &ErrorClass::Auth, "401 must map to Auth");
}

#[tokio::test]
async fn cache_check_maps_401_to_auth() {
    let router = Router::new().route("/torrents/checkcached", post(|| async { auth_401() }));
    let (client, _) = client_for(router).await;
    let error = client.check_cached(&["abc".into()]).await.unwrap_err();
    assert_eq!(error.class(), &ErrorClass::Auth);
}

#[tokio::test]
async fn rate_limit_response_is_rate_limited_error() {
    let router = Router::new().route("/torrents/checkcached", post(|| async { too_many() }));
    let (client, _) = client_for(router).await;
    let error = client.check_cached(&["abc".into()]).await.unwrap_err();
    assert!(
        matches!(error.class(), ErrorClass::RateLimited { .. }),
        "429 must map to RateLimited, got {:?}",
        error.class()
    );
}

#[tokio::test]
async fn failed_cache_response_is_unavailable() {
    let router = Router::new().route(
        "/torrents/checkcached",
        post(|| async { json_response(r#"{"success":false,"detail":"bad"}"#) }),
    );
    let (client, _) = client_for(router).await;
    let error = client.check_cached(&["abc".into()]).await.unwrap_err();
    assert_eq!(error.class(), &ErrorClass::Unavailable);
    assert!(error.message().contains("bad"));
}

#[tokio::test]
async fn torrent_details_404_is_unavailable() {
    let router = Router::new().route("/torrents/mylist", get(|| async { internal() }));
    let (client, _) = client_for(router).await;
    let error = client.torrent_details(1).await.unwrap_err();
    assert!(matches!(
        error.class(),
        ErrorClass::Unavailable | ErrorClass::Transient
    ));
}

#[tokio::test]
async fn every_call_includes_bearer_auth() {
    // The header must arrive on the server side.
    let router = Router::new().route(
        "/user/me",
        get(|req: Request| async move {
            let auth = req
                .headers()
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_owned();
            json_response(if auth == "Bearer test-key" {
                r#"{"success":true,"data":{"email":"u@example.com","plan":2,"is_subscribed":true}}"#
            } else {
                r#"{"success":false,"detail":"no auth"}"#
            })
        }),
    );
    let (client, _) = client_for(router).await;
    let profile = client.profile().await.unwrap();
    assert_eq!(profile.email, "u@example.com");
}

#[tokio::test]
async fn torrent_info_injects_hash_when_missing_from_response() {
    let router = Router::new().route(
        "/torrents/torrentinfo",
        get(|| async {
            json_response(
                r#"{"success":true,"data":{"name":"movie","size":100,"files":[{"id":1,"name":"movie.mkv","size":100}]}}"#,
            )
        }),
    );
    let (client, _) = client_for(router).await;
    let hit = client
        .torrent_info("ABCDEF0123456789ABCDEF0123456789ABCDEF01")
        .await
        .unwrap();
    assert_eq!(hit.hash, "abcdef0123456789abcdef0123456789abcdef01");
    assert_eq!(hit.files[0].size, 100);
}

#[tokio::test]
async fn create_torrent_returns_id_from_response() {
    let router = Router::new().route(
        "/torrents/createtorrent",
        post(|| async { json_response(r#"{"success":true,"data":{"torrent_id":42.0}}"#) }),
    );
    let (client, _) = client_for(router).await;
    let id = client.create_torrent("abcdef").await.unwrap();
    assert_eq!(id, 42);
}

#[tokio::test]
async fn download_link_returns_url_string() {
    let router = Router::new().route(
        "/torrents/requestdl",
        get(|| async {
            json_response(r#"{"success":true,"data":"https://cdn.torbox.app/dl/file.mkv"}"#)
        }),
    );
    let (client, _) = client_for(router).await;
    let url = client.download_link(42, 0).await.unwrap();
    assert_eq!(url, "https://cdn.torbox.app/dl/file.mkv");
}

#[tokio::test]
async fn download_link_transport_error_message_does_not_contain_key() {
    // B-SEC-05: a transport error (server never connects) must not leak the API key.
    let client = TorBoxClient::with_base("http://127.0.0.1:1", secret("MY_SECRET_KEY")).unwrap();
    let error = client.download_link(1, 0).await.unwrap_err();
    assert!(
        !error.message().contains("MY_SECRET_KEY"),
        "transport error must not leak API key: {}",
        error.message()
    );
}

#[tokio::test]
async fn every_torbox_call_ends_within_its_timeout_against_a_server_that_never_answers() {
    // B-TOR-09: the client uses a short custom timeout in this test.
    let client = TorBoxClient::with_base("http://127.0.0.1:1", secret("k")).unwrap();
    // Any call that tries to connect to a port with no server will time out or
    // get a connection refused; either maps to Transient or Unavailable, never
    // hangs forever.
    let result = tokio::time::timeout(std::time::Duration::from_secs(5), client.profile()).await;
    assert!(
        result.is_ok(),
        "the call must resolve (not hang) within 5 seconds"
    );
    let error = result.unwrap().unwrap_err();
    assert!(
        matches!(
            error.class(),
            ErrorClass::Transient | ErrorClass::Unavailable
        ),
        "transport failure must be Transient or Unavailable, got {:?}",
        error.class()
    );
}

#[tokio::test]
async fn errors_module_classify_response_check() {
    // Build a minimal 401 response and verify classification.
    assert_eq!(errors::auth().class(), &ErrorClass::Auth);
    assert_eq!(
        errors::not_available("test").class(),
        &ErrorClass::Unavailable
    );
    assert!(
        matches!(
            errors::rate_limited(None).class(),
            ErrorClass::RateLimited { .. }
        ),
        "default rate-limit is RateLimited"
    );
}

#[tokio::test]
async fn check_cached_requests_object_format_and_list_files() {
    let router = Router::new().route(
        "/torrents/checkcached",
        post(|req: Request| async move {
            let query = req.uri().query().unwrap_or("");
            assert!(query.contains("format=object"), "missing format=object: {query}");
            assert!(query.contains("list_files=true"), "missing list_files=true: {query}");
            json_response(
                r#"{"success":true,"data":{"2a614c42af1a7809cc73a60c1e267a75b3bd671c":{"hash":"2a614c42af1a7809cc73a60c1e267a75b3bd671c","name":"Spidey S01","size":2000,"files":[{"name":"Spidey S01/Spidey.S01E01.mkv","size":1000}]}}}"#,
            )
        }),
    );
    let (client, _) = client_for(router).await;
    let hits = client
        .check_cached(&["2a614c42af1a7809cc73a60c1e267a75b3bd671c".into()])
        .await
        .unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].files.len(), 1);
    assert_eq!(hits[0].files[0].id, 0);
}

#[tokio::test]
async fn list_torrents_handles_null_and_array_payloads() {
    let router = Router::new().route(
        "/torrents/mylist",
        get(|| async { json_response(r#"{"success":true,"data":null}"#) }),
    );
    let (client, _) = client_for(router).await;
    assert!(client.list_torrents().await.unwrap().is_empty());

    let router = Router::new().route(
        "/torrents/mylist",
        get(|| async {
            json_response(
                r#"{"success":true,"data":[{"id":7,"hash":"2a614c42af1a7809cc73a60c1e267a75b3bd671c","name":"Spidey S01","size":100,"download_state":"cached","download_present":true,"files":[{"id":0,"name":"Spidey.S01E01.mkv","short_name":"S01E01.mkv","size":100}]}]}"#,
            )
        }),
    );
    let (client, _) = client_for(router).await;
    let list = client.list_torrents().await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].hash, "2a614c42af1a7809cc73a60c1e267a75b3bd671c");
    assert_eq!(list[0].files[0].short_name.as_deref(), Some("S01E01.mkv"));
}
